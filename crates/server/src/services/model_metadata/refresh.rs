use super::{conflicts, persistence, sources, types::*};
use crate::db::connection::db;
use futures::{stream, FutureExt, StreamExt};
use rusqlite::params;
use std::sync::OnceLock;
use tokio::sync::{watch, Mutex};
fn locks() -> &'static std::collections::HashMap<&'static str, Mutex<()>> {
    static LOCKS: OnceLock<std::collections::HashMap<&'static str, Mutex<()>>> = OnceLock::new();
    LOCKS.get_or_init(|| {
        sources::registry()
            .iter()
            .map(|s| (s.definition().id, Mutex::new(())))
            .collect()
    })
}
pub async fn refresh(force: bool) -> Vec<SyncResult> {
    refresh_inner(force, None).await
}

pub async fn refresh_with_shutdown(
    force: bool,
    shutdown: watch::Receiver<bool>,
) -> Vec<SyncResult> {
    refresh_inner(force, Some(shutdown)).await
}

async fn refresh_inner(force: bool, shutdown: Option<watch::Receiver<bool>>) -> Vec<SyncResult> {
    let jobs: Vec<_> = sources::registry()
        .into_iter()
        .map(|source| refresh_source(source, force, shutdown.clone()).boxed())
        .collect();
    stream::iter(jobs).buffer_unordered(2).collect().await
}

async fn refresh_source(
    source: Box<dyn ModelMetadataSource>,
    force: bool,
    shutdown: Option<watch::Receiver<bool>>,
) -> SyncResult {
    let def = source.definition();
    let Some(lock) = locks().get(def.id) else {
        return SyncResult::default();
    };
    let Ok(_guard) = lock.try_lock() else {
        return SyncResult {
            source: def.id.into(),
            status: "busy".into(),
            ..Default::default()
        };
    };
    let started = chrono::Utc::now();
    let timer = std::time::Instant::now();
    let cache = {
        let conn = db().lock().await;
        let config=conn.query_row("SELECT enabled,ttl_seconds,last_success,next_attempt,etag,modified FROM metadata_sources WHERE id=?1",[def.id],|r|Ok((r.get::<_,bool>(0)?,r.get::<_,i64>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,i64>(3)?,r.get::<_,Option<String>>(4)?,r.get::<_,Option<String>>(5)?))).ok();
        let Some((enabled, ttl, last, next, etag, modified)) = config else {
            return SyncResult {
                source: def.id.into(),
                status: "failed".into(),
                ..Default::default()
            };
        };
        let status = if !enabled {
            Some("disabled")
        } else if next > started.timestamp() {
            Some("backoff")
        } else if !force
            && last
                .and_then(|v| chrono::DateTime::parse_from_rfc3339(&v).ok())
                .is_some_and(|d| (started - d.with_timezone(&chrono::Utc)).num_seconds() < ttl)
        {
            Some("cached")
        } else {
            None
        };
        if let Some(status) = status {
            return SyncResult {
                source: def.id.into(),
                status: status.into(),
                ..Default::default()
            };
        }
        let _ = conn.execute(
            "UPDATE metadata_sources SET status='refreshing' WHERE id=?1",
            [def.id],
        );
        CacheHeaders { etag, modified }
    };
    if shutdown_requested(&shutdown) {
        return cancelled_result(def.id, timer);
    }

    // Network, parsing and bounded concurrency are outside the database guard.
    let fetch = source.fetch(cache);
    let mut fetched = if let Some(mut rx) = shutdown.clone() {
        tokio::select! {
            changed = rx.changed() => {
                let _ = changed;
                return cancelled_result(def.id, timer);
            }
            result = fetch => result,
        }
    } else {
        fetch.await
    };
    if shutdown_requested(&shutdown) {
        return cancelled_result(def.id, timer);
    }
    let ingestion = if let Ok(f) = &mut fetched {
        if let Some(rows) = f.observations.take() {
            Some(persist_off_runtime(def.id, rows, shutdown.clone()).await)
        } else {
            None
        }
    } else {
        None
    };
    let conn = db().lock().await;
    let mut result = match fetched {
        Ok(f) => {
            let ingested = ingestion.unwrap_or_else(|| {
                Ok(SyncResult {
                    source: def.id.into(),
                    status: "notModified".into(),
                    ..Default::default()
                })
            });
            match ingested {
                Ok(r) => {
                    let now = chrono::Utc::now().to_rfc3339();
                    if r.status == "cancelled" {
                        // Cancellation can happen before ingestion starts. Do not
                        // record it as a successful fetch or advance cache
                        // validators for data that was never persisted.
                        let _ = conn.execute(
                            "UPDATE metadata_sources SET status='cancelled',last_error=NULL,next_attempt=0 WHERE id=?1",
                            params![def.id],
                        );
                    } else {
                        let _=conn.execute("UPDATE metadata_sources SET status=?1,last_success=?2,last_error=NULL,failures=0,next_attempt=0,etag=?3,modified=?4 WHERE id=?5",params![r.status,now,f.cache.etag,f.cache.modified,def.id]);
                        if r.status == "notModified" {
                            let _ = conn.execute(
                                "UPDATE model_metadata_observations SET fetched_at=?1 WHERE source=?2",
                                params![now, def.id],
                            );
                        }
                    }
                    r
                }
                Err(error) => {
                    // Keep the database reason: a bare status hides whether the
                    // cause is a lock timeout, a constraint, or something else.
                    tracing::error!(source = def.id, %error, "metadata ingestion failed");
                    SyncResult {
                        source: def.id.into(),
                        status: "persistenceFailed".into(),
                        error: Some(error.to_string()),
                        ..Default::default()
                    }
                }
            }
        }
        Err(e) => {
            let failures: i64 = conn
                .query_row(
                    "SELECT failures FROM metadata_sources WHERE id=?1",
                    [def.id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let delay = if e.status == "notConfigured" {
                0
            } else {
                e.retry_after.unwrap_or_else(|| {
                    (60_i64.saturating_mul(1_i64 << failures.clamp(0, 10))).min(21600)
                        + i64::from(rand::random::<u8>())
                })
            };
            let _=conn.execute("UPDATE metadata_sources SET status=?1,last_failure=?2,last_error=?1,failures=CASE WHEN ?1='notConfigured' THEN failures ELSE failures+1 END,next_attempt=?3 WHERE id=?4",params![e.status,chrono::Utc::now().to_rfc3339(),chrono::Utc::now().timestamp()+delay,def.id]);
            SyncResult {
                source: def.id.into(),
                status: e.status.into(),
                error: Some(e.status.into()),
                ..Default::default()
            }
        }
    };
    if result.status == "persistenceFailed" {
        let reason = result
            .error
            .clone()
            .unwrap_or_else(|| "persistenceFailed".into());
        let _ = conn.execute(
            "UPDATE metadata_sources SET status='persistenceFailed',last_failure=?1,last_error=?2 WHERE id=?3",
            params![chrono::Utc::now().to_rfc3339(), reason, def.id],
        );
    }
    result.duration_ms = timer.elapsed().as_millis() as u64;
    let _=conn.execute("INSERT INTO metadata_sync_runs(source,started_at,completed_at,status,summary_json) VALUES(?1,?2,?3,?4,?5)",params![def.id,started.to_rfc3339(),chrono::Utc::now().to_rfc3339(),result.status,serde_json::to_string(&result).unwrap_or_default()]);
    if result.status == "fetched" {
        let tolerance = crate::config::get()
            .metadata
            .conflict_numeric_tolerance_percent;
        if let Err(error) = conflicts::detect_conflicts(&conn, tolerance) {
            tracing::error!(source = def.id, %error, "metadata conflict detection failed");
        }
    }
    result
}
pub fn start_scheduler() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            ticker.tick().await;
            refresh(false).await;
        }
    });
}

// File-backed installations use a separate WAL writer on the blocking pool: large
// catalogs must not hold the global connection mutex or block an async executor.
async fn persist_off_runtime(
    source: &'static str,
    rows: Vec<MetadataObservation>,
    shutdown: Option<watch::Receiver<bool>>,
) -> rusqlite::Result<SyncResult> {
    let path = {
        let conn = db().lock().await;
        conn.path()
            .filter(|p| !p.is_empty() && *p != ":memory:")
            .map(str::to_owned)
    };
    if let Some(path) = path {
        persist_file_off_runtime(path, source, rows, shutdown).await
    } else {
        let mut conn = db().lock().await;
        persistence::ingest(&mut conn, source, &rows)
    }
}

async fn persist_file_off_runtime(
    path: String,
    source: &'static str,
    rows: Vec<MetadataObservation>,
    shutdown: Option<watch::Receiver<bool>>,
) -> rusqlite::Result<SyncResult> {
    let row_count = rows.len();
    let (interrupt_tx, interrupt_rx) = tokio::sync::oneshot::channel();
    let (start_tx, start_rx) = tokio::sync::oneshot::channel();
    let mut join = tokio::task::spawn_blocking(move || {
        let mut conn = rusqlite::Connection::open(path)?;
        let interrupt = conn.get_interrupt_handle();
        let _ = interrupt_tx.send(interrupt);
        if start_rx.blocking_recv().is_err() {
            return Ok(cancelled_sync_result(source, row_count));
        }
        conn.busy_timeout(crate::db::connection::BUSY_TIMEOUT)?;
        conn.execute_batch("PRAGMA foreign_keys=ON")?;
        match persistence::ingest(&mut conn, source, &rows) {
            Err(error) if is_interrupted(&error) => Ok(cancelled_sync_result(source, row_count)),
            result => result,
        }
    });

    let interrupt = match interrupt_rx.await {
        Ok(interrupt) => interrupt,
        Err(_) => {
            return join.await.map_err(|_| rusqlite::Error::InvalidQuery)?;
        }
    };

    if let Some(mut rx) = shutdown {
        if rx.has_changed().is_err() || *rx.borrow() {
            drop(start_tx);
            interrupt.interrupt();
            return join.await.map_err(|_| rusqlite::Error::InvalidQuery)?;
        }
        let _ = start_tx.send(());
        tokio::select! {
            result = &mut join => result.map_err(|_| rusqlite::Error::InvalidQuery)?,
            _ = rx.changed() => {
                interrupt.interrupt();
                loop {
                    tokio::select! {
                        result = &mut join => return result.map_err(|_| rusqlite::Error::InvalidQuery)?,
                        _ = tokio::time::sleep(std::time::Duration::from_millis(10)) => interrupt.interrupt(),
                    }
                }
            }
        }
    } else {
        let _ = start_tx.send(());
        join.await.map_err(|_| rusqlite::Error::InvalidQuery)?
    }
}

fn shutdown_requested(shutdown: &Option<watch::Receiver<bool>>) -> bool {
    shutdown
        .as_ref()
        .is_some_and(|rx| rx.has_changed().is_err() || *rx.borrow())
}

fn cancelled_result(source: &str, timer: std::time::Instant) -> SyncResult {
    SyncResult {
        source: source.into(),
        status: "cancelled".into(),
        error: Some("shutdown requested".into()),
        duration_ms: timer.elapsed().as_millis() as u64,
        ..Default::default()
    }
}

fn cancelled_sync_result(source: &str, fetched: usize) -> SyncResult {
    SyncResult {
        source: source.into(),
        status: "cancelled".into(),
        fetched,
        error: Some("shutdown requested".into()),
        ..Default::default()
    }
}

fn is_interrupted(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(inner, _)
            if inner.code == rusqlite::ErrorCode::OperationInterrupted
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ingest_test_path(name: &str) -> String {
        std::env::temp_dir()
            .join(format!(
                "freellmapi-metadata-{name}-{}-{}.db",
                std::process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
            ))
            .to_string_lossy()
            .into_owned()
    }

    fn create_ingest_test_schema(path: &str) {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE models(
             id INTEGER PRIMARY KEY, platform TEXT NOT NULL, model_id TEXT NOT NULL, display_name TEXT NOT NULL, description TEXT,
             canonical_model_id INTEGER, intelligence_score REAL, intelligence_rank INTEGER,
             external_speed_tps REAL, observed_speed_tps REAL, speed_tokens_per_sec REAL, speed_rank INTEGER,
             quality_source TEXT, speed_source TEXT, ranking_confidence REAL, quality_confidence REAL,
             speed_confidence REAL, quality_updated_at TEXT, external_speed_updated_at TEXT,
             observed_speed_updated_at TEXT, last_ranked_at TEXT
            );
            CREATE TABLE canonical_models(
             id INTEGER PRIMARY KEY, canonical_id TEXT NOT NULL UNIQUE, display_name TEXT, publisher TEXT,
             created_at TEXT NOT NULL DEFAULT '', updated_at TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE model_aliases(
             id INTEGER PRIMARY KEY, canonical_model_id INTEGER NOT NULL, source TEXT NOT NULL,
             source_model_id TEXT NOT NULL, confidence REAL NOT NULL DEFAULT 1.0, verified INTEGER NOT NULL DEFAULT 0,
             UNIQUE(source,source_model_id)
            );
            CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        persistence::migrate(&conn).unwrap();
    }

    fn test_observation(source: &str) -> MetadataObservation {
        MetadataObservation {
            source: source.into(),
            source_model_id: "test-model".into(),
            model_id: "test-model".into(),
            provider: Some("test-provider".into()),
            canonical_hint: None,
            metric: "price.input".into(),
            value: MetricValue::Number(0.0),
            unit: "USD/1M tokens".into(),
            scope: MetricScope::ProviderDeployment,
            fetched_at: chrono::Utc::now(),
            observed_at: None,
            benchmark_version: None,
            confidence: 0.8,
            verified: false,
            original_value: None,
        }
    }

    #[tokio::test]
    async fn cancellation_before_file_ingest_prevents_writes() {
        let path_string = ingest_test_path("cancel");
        let path = std::path::PathBuf::from(&path_string);
        let (_shutdown_tx, shutdown_rx) = watch::channel(true);

        let result = persist_file_off_runtime(
            path_string.clone(),
            "models-dev",
            Vec::new(),
            Some(shutdown_rx),
        )
        .await
        .expect("cancelled ingest should finish cleanly");

        assert_eq!(result.status, "cancelled");
        let conn = rusqlite::Connection::open(&path_string).unwrap();
        let observations_table: Option<String> = conn
            .query_row(
                "SELECT name FROM sqlite_master WHERE type='table' AND name='model_metadata_observations'",
                [],
                |row| row.get(0),
            )
            .ok();
        assert!(observations_table.is_none());
        let _ = std::fs::remove_file(path);
    }
    #[tokio::test]
    async fn file_ingest_completes_through_start_gate() {
        let path_string = ingest_test_path("complete");
        create_ingest_test_schema(&path_string);

        let result = persist_file_off_runtime(
            path_string.clone(),
            "models-dev",
            vec![test_observation("models-dev")],
            None,
        )
        .await
        .expect("file ingest should complete");

        assert_eq!(result.status, "fetched");
        assert_eq!(result.valid, 1);
        let conn = rusqlite::Connection::open(&path_string).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM model_metadata_observations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        let _ = std::fs::remove_file(path_string);
    }
    #[tokio::test]
    async fn concurrent_file_ingests_serialize_instead_of_lock_failing() {
        let path_string = ingest_test_path("concurrent");
        create_ingest_test_schema(&path_string);
        let rows_for = |source: &str, prefix: &str| {
            (0..1_000)
                .map(|index| {
                    let mut row = test_observation(source);
                    row.source_model_id = format!("{prefix}-{index}");
                    row.model_id = row.source_model_id.clone();
                    row
                })
                .collect::<Vec<_>>()
        };

        let first_path = path_string.clone();
        let first = tokio::spawn(async move {
            persist_file_off_runtime(
                first_path,
                "models-dev",
                rows_for("models-dev", "first"),
                None,
            )
            .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let second_path = path_string.clone();
        let second = tokio::spawn(async move {
            persist_file_off_runtime(second_path, "litellm", rows_for("litellm", "second"), None)
                .await
        });

        let first = first.await.unwrap().expect("first ingest should complete");
        let second = second
            .await
            .unwrap()
            .expect("second ingest should complete");
        assert_eq!(first.status, "fetched", "{first:?}");
        assert_eq!(second.status, "fetched", "{second:?}");
        let conn = rusqlite::Connection::open(&path_string).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM model_metadata_observations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 2_000);
        let _ = std::fs::remove_file(path_string);
    }

    #[tokio::test]
    async fn shutdown_scopes_file_ingest_without_partial_writes() {
        let path_string = ingest_test_path("interrupt");
        create_ingest_test_schema(&path_string);
        let rows = (0..20_000)
            .map(|index| {
                let mut row = test_observation("models-dev");
                row.source_model_id = format!("test-model-{index}");
                row.model_id = row.source_model_id.clone();
                row
            })
            .collect();
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let ingest_path = path_string.clone();
        let ingest = tokio::spawn(async move {
            persist_file_off_runtime(ingest_path, "models-dev", rows, Some(shutdown_rx)).await
        });

        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        shutdown_tx.send(true).unwrap();
        let result = tokio::time::timeout(std::time::Duration::from_secs(2), ingest)
            .await
            .expect("scoped ingest should finish promptly")
            .unwrap()
            .expect("file ingest should complete or cancel cleanly");

        let conn = rusqlite::Connection::open(&path_string).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM model_metadata_observations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        match result.status.as_str() {
            "cancelled" => assert_eq!(count, 0),
            "fetched" => assert_eq!(count, 20_000),
            status => panic!("unexpected ingest status: {status}"),
        }
        let _ = std::fs::remove_file(path_string);
    }
}
