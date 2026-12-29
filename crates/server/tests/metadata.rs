//! Integration fixtures contain synthetic values, never production benchmark defaults.
mod common;
use serde_json::{json, Value};
use server::{
    db::db,
    services::model_metadata::{
        persistence,
        routing::{self, RoutingPolicy},
        sources,
        types::MetricValue,
    },
};
fn fixture(id: &str) -> Vec<server::services::model_metadata::types::MetadataObservation> {
    let text = match id {
        "models-dev" => include_str!("fixtures/metadata/models-dev.json"),
        "public-index" => include_str!("fixtures/metadata/public-index.json"),
        "openrouter" => include_str!("fixtures/metadata/openrouter.json"),
        _ => include_str!("fixtures/metadata/litellm.json"),
    };
    sources::parse(id, &serde_json::from_str(text).unwrap()).unwrap()
}
async fn model_id() -> i64 {
    db().lock()
        .await
        .query_row(
            "SELECT id FROM models WHERE platform='google' AND model_id='gemini-2.5-pro'",
            [],
            |r| r.get(0),
        )
        .unwrap()
}
#[tokio::test]
async fn fixture_ingestion_is_idempotent_and_preserves_partial_evidence() {
    let _app = common::setup().await;
    let id = model_id().await;
    let mut conn = db().lock().await;
    let rows = fixture("models-dev");
    let first = persistence::ingest(&mut conn, "models-dev", &rows).unwrap();
    assert_eq!(first.matched, rows.len());
    assert!(first.changed > 0);
    assert_eq!(
        persistence::ingest(&mut conn, "models-dev", &rows)
            .unwrap()
            .changed,
        0
    );
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM model_metadata_observations",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, rows.len() as i64);
    let history: i64 = conn
        .query_row("SELECT COUNT(*) FROM model_metric_history", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(history, rows.len() as i64);
    let partial = sources::parse(
        "models-dev",
        &json!({"google":{"models":{"gemini-2.5-pro":{"tool_call":false}}}}),
    )
    .unwrap();
    persistence::ingest(&mut conn, "models-dev", &partial).unwrap();
    let metrics = persistence::metrics_for(&conn, id).unwrap();
    assert!(metrics
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["metric"] == "context.total"));
    assert!(metrics
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["metric"] == "capability.tools" && r["value"]["value"] == false));
}
#[tokio::test]
async fn source_precedence_and_disabling_recompute_without_network() {
    let _app = common::setup().await;
    let id = model_id().await;
    let mut conn = db().lock().await;
    conn.execute(
        "UPDATE metadata_sources SET enabled=1 WHERE id='litellm'",
        [],
    )
    .unwrap();
    persistence::ingest(&mut conn, "models-dev", &fixture("models-dev")).unwrap();
    persistence::ingest(&mut conn, "litellm", &fixture("litellm")).unwrap();
    let values = persistence::metrics_for(&conn, id).unwrap();
    let price = values
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["metric"] == "price.input")
        .unwrap();
    assert_eq!(price["source"], "models-dev");
    assert_eq!(price["conflict"], true);
    conn.execute(
        "UPDATE metadata_sources SET enabled=0 WHERE id='models-dev'",
        [],
    )
    .unwrap();
    persistence::recompute(&conn).unwrap();
    let values = persistence::metrics_for(&conn, id).unwrap();
    assert!(values
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["metric"] == "price.input"
            && r["source"] == "litellm"
            && r["value"]["value"] == 3.0));
}
#[tokio::test]
async fn corrupt_numeric_values_do_not_replace_known_good() {
    let _app = common::setup().await;
    let mut conn = db().lock().await;
    let rows = fixture("models-dev");
    persistence::ingest(&mut conn, "models-dev", &rows).unwrap();
    let mut bad = rows
        .iter()
        .find(|o| o.metric == "price.input")
        .unwrap()
        .clone();
    bad.value = MetricValue::Number(f64::NAN);
    let r = persistence::ingest(&mut conn, "models-dev", &[bad.clone()]).unwrap();
    assert_eq!(r.valid, 0);
    bad.value = MetricValue::Number(-1.0);
    assert_eq!(
        persistence::ingest(&mut conn, "models-dev", &[bad])
            .unwrap()
            .valid,
        0
    );
}
#[tokio::test]
async fn public_index_preserves_scores_and_does_not_invent_missing_fields() {
    let _app = common::setup().await;
    let rows = fixture("public-index");
    assert!(rows
        .iter()
        .any(|r| r.metric == "performance.ttft_ms" && r.value == MetricValue::Number(650.0)));
    assert!(rows.iter().any(|r| r.metric == "benchmark.public.coding"));
    assert!(!rows.iter().any(|r| r.metric == "benchmark.public.agentic"));
    assert!(rows
        .iter()
        .all(|r| r.benchmark_version.as_deref() == Some("1.0.0")));
    assert!(rows.iter().any(|r| {
        r.source_model_id == "gemini-2.5-pro"
            && r.metric.starts_with("benchmark.public.")
            && r.scope == server::services::model_metadata::types::MetricScope::CanonicalModel
    }));
    assert!(rows.iter().any(|r| {
        r.source_model_id == "gemini-2.5-pro::google::gemini-2.5-pro"
            && r.provider.as_deref() == Some("google")
            && r.scope == server::services::model_metadata::types::MetricScope::ProviderDeployment
    }));
}

#[tokio::test]
async fn public_index_output_limit_is_deployment_scoped_and_enforced_by_routing() {
    let _app = common::setup().await;
    let id = model_id().await;
    let mut index: Value =
        serde_json::from_str(include_str!("fixtures/metadata/public-index.json")).unwrap();
    let deployment = &mut index["models"][0]["deployments"][0];
    deployment["maxOutput"] = json!(8192);
    let rows = sources::parse("public-index", &index).unwrap();
    let mut conn = db().lock().await;
    persistence::ingest(&mut conn, "public-index", &rows).unwrap();
    for (output_tokens, exceeds_limit) in [(8192, false), (8193, true)] {
        let policy = RoutingPolicy {
            input_tokens: 100,
            output_tokens,
            ..Default::default()
        };
        let decision = routing::evaluate(&conn, id, &policy).unwrap();
        assert_eq!(
            decision
                .rejection_reasons
                .iter()
                .any(|r| r == "insufficientOutputLimit"),
            exceeds_limit
        );
    }
}

#[test]
fn public_index_omits_unknown_output_limits() {
    let index = json!({"models": [{"id": "example", "deployments": [
        {"platform": "google", "modelId": "example", "contextWindow": 8192},
        {"platform": "groq", "modelId": "example", "maxOutput": null},
        {"platform": "github", "modelId": "example", "maxOutput": 0}
    ]}]});
    let rows = sources::parse("public-index", &index).unwrap();
    assert!(!rows.iter().any(|r| r.metric == "context.output"));
}

#[tokio::test]
async fn reviewed_aliases_survive_source_refresh_and_index_updates() {
    let app = common::setup().await;
    let rows = fixture("public-index");
    let id = model_id().await;
    {
        let mut conn = db().lock().await;
        persistence::ingest(&mut conn, "public-index", &rows).unwrap();
    }
    let (canonical, observation, source_model_id) = {
        let conn = db().lock().await;
        let observation = conn
            .query_row(
                "SELECT MIN(id) FROM model_metadata_observations WHERE source='public-index' AND source_model_id LIKE '%::%'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        let source_model_id = conn
            .query_row(
                "SELECT source_model_id FROM model_metadata_observations WHERE id=?1",
                [observation],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        let canonical = conn
            .query_row(
                "SELECT canonical_model_id FROM models WHERE id=?1",
                [id],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        (canonical, observation, source_model_id)
    };
    let response = common::post_json(
        &app.app,
        &format!("/api/metadata/matches/{observation}/resolve"),
        &app.api_key,
        json!({"canonicalModelId":canonical,"reason":"Reviewed exact upstream identity"}),
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text);
    let mut conn = db().lock().await;
    persistence::ingest(&mut conn, "public-index", &rows).unwrap();
    let alias:(i64,bool)=conn.query_row(
        "SELECT canonical_model_id,verified FROM model_aliases WHERE source='public-index' AND source_model_id=?1",
        [&source_model_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ).unwrap();
    assert_eq!(alias, (canonical, true));
    let audits: i64 = conn
        .query_row("SELECT COUNT(*) FROM metadata_match_audit", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(audits, 1);
}
#[tokio::test]
async fn rejected_match_does_not_return_on_next_sync() {
    let app = common::setup().await;
    {
        let mut c = db().lock().await;
        persistence::ingest(&mut c, "public-index", &fixture("public-index")).unwrap();
    }
    let id: i64 = db()
        .lock()
        .await
        .query_row("SELECT MIN(id) FROM model_metadata_observations", [], |r| {
            r.get(0)
        })
        .unwrap();
    let response = common::post_json(
        &app.app,
        &format!("/api/metadata/matches/{id}/resolve"),
        &app.api_key,
        json!({"reject":true,"reason":"Different variant"}),
    )
    .await;
    assert_eq!(response.status, 200);
    let mut c = db().lock().await;
    persistence::ingest(&mut c, "public-index", &fixture("public-index")).unwrap();
    let status: String = c
        .query_row(
            "SELECT match_status FROM model_metadata_observations WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "rejected");
}
#[tokio::test]
async fn api_is_admin_only_validates_and_bounds_queries() {
    let app = common::setup().await;
    for path in [
        "/api/metadata/sources",
        "/api/metadata/explorer",
        "/api/metadata/matches",
    ] {
        let r = common::request(&app.app, "GET", path, None, None).await;
        assert_eq!(r.status, 401);
    }
    assert_eq!(
        common::get(&app.app, "/api/metadata/explorer?limit=-100&offset=-5")
            .await
            .body["limit"],
        1
    );
    assert_eq!(
        common::get(&app.app, "/api/models/search?limit=-100&offset=-5")
            .await
            .body["meta"]["limit"],
        1
    );
    assert_eq!(
        common::get(&app.app, "/api/models/compare?ids=1,2,3,4,5")
            .await
            .status,
        400
    );
    assert_eq!(
        common::get(&app.app, "/api/models/999999/metadata")
            .await
            .status,
        404
    );
    assert_eq!(
        common::get(&app.app, "/api/metadata/explorer?capability=not-real")
            .await
            .status,
        400
    );
    let r = common::request(
        &app.app,
        "PATCH",
        "/api/metadata/sources/models-dev",
        Some(&common::owner_credential()),
        Some(json!({"ttlSeconds":-1})),
    )
    .await;
    assert_eq!(r.status, 400);
}
#[tokio::test]
async fn metadata_api_search_compare_and_history_return_provenance() {
    let app = common::setup().await;
    let id = model_id().await;
    {
        let mut c = db().lock().await;
        persistence::ingest(&mut c, "models-dev", &fixture("models-dev")).unwrap();
    }
    let response = common::get(&app.app, &format!("/api/models/{id}/metadata")).await;
    assert_eq!(response.status, 200);
    assert!(response.body["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["source"] == "models-dev" && m["scope"] == "providerDeployment"));
    let response = common::get(
        &app.app,
        "/api/metadata/explorer?capability=tools&query=Gemini",
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text);
    assert!(response.body["total"].as_i64().unwrap() > 0);
    let history = common::get(
        &app.app,
        &format!("/api/models/{id}/history?metric=price.input"),
    )
    .await;
    assert_eq!(history.status, 200);
    assert_eq!(history.body["data"][0]["unit"], "USD/1M tokens");
}
#[tokio::test]
async fn schema_reopen_and_repeat_preserve_keys_priorities_and_evidence() {
    let _app = common::setup().await;
    let mut conn = db().lock().await;
    persistence::ingest(&mut conn, "models-dev", &fixture("models-dev")).unwrap();
    conn.execute(
        "INSERT INTO settings(key,value) VALUES('test-preserved-key','secret-placeholder')",
        [],
    )
    .unwrap();
    conn.execute("UPDATE fallback_config SET manual_priority=137 WHERE id=(SELECT MIN(id) FROM fallback_config)",[]).unwrap();
    persistence::migrate(&conn).unwrap();
    persistence::migrate(&conn).unwrap();
    let file = std::env::temp_dir().join(format!("metadata-backup-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&file);
    conn.execute("VACUUM INTO ?1", [file.to_str().unwrap()])
        .unwrap();
    let reopened = rusqlite::Connection::open(&file).unwrap();
    persistence::migrate(&reopened).unwrap();
    assert_eq!(
        reopened
            .query_row(
                "SELECT value FROM settings WHERE key='test-preserved-key'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "secret-placeholder"
    );
    assert_eq!(
        reopened
            .query_row(
                "SELECT manual_priority FROM fallback_config ORDER BY id LIMIT 1",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        137
    );
    assert_eq!(
        reopened
            .query_row(
                "SELECT COUNT(*) FROM model_metadata_observations",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        fixture("models-dev").len() as i64
    );
    drop(reopened);
    std::fs::remove_file(file).unwrap();
}
#[tokio::test]
async fn routing_rejects_unknown_caps_cost_context_and_paid_fallback() {
    let _app = common::setup().await;
    let id = model_id().await;
    let mut conn = db().lock().await;
    persistence::ingest(&mut conn, "models-dev", &fixture("models-dev")).unwrap();
    let p = RoutingPolicy {
        required_capabilities: vec!["structured_output".into()],
        free_only: true,
        max_cost_usd: Some(0.0),
        input_tokens: 2_000_000,
        ..Default::default()
    };
    let d = routing::evaluate(&conn, id, &p).unwrap();
    assert!(!d.eligible);
    assert!(d.rejection_reasons.contains(&"freeOnly".to_string()));
    assert!(d
        .rejection_reasons
        .iter()
        .any(|s| s.contains("structured_output")));
    assert!(d
        .rejection_reasons
        .contains(&"insufficientOrUnknownContext".to_string()));
    assert!(d
        .rejection_reasons
        .contains(&"costLimitOrUnknownPrice".to_string()));
    let p = RoutingPolicy {
        input_tokens: 1000,
        output_tokens: 500,
        ..Default::default()
    };
    let d = routing::evaluate(&conn, id, &p).unwrap();
    assert_eq!(d.estimated_cost_usd, Some(0.00625));
    assert!(d.score.is_none());
}
#[tokio::test]
async fn explicit_model_policy_allows_unknown_context_while_auto_policy_rejects_it() {
    let _app = common::setup().await;
    let conn = db().lock().await;
    conn.execute(
        "INSERT INTO models(platform,model_id,display_name,intelligence_rank,speed_rank,context_window,free_tier,enabled,source,supported_features) VALUES('pollinations','unknown-context-model','Unknown Context',99,99,NULL,1,1,'getmodelsapi','[\"chat\",\"tools\"]')",
        [],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    let (encrypted, iv, tag) = server::crypto::encrypt("anonymous");
    conn.execute(
        "INSERT INTO api_keys(platform,label,encrypted_key,iv,auth_tag,status,enabled) VALUES('pollinations','anonymous',?1,?2,?3,'healthy',1)",
        rusqlite::params![encrypted, iv, tag],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO fallback_config(model_db_id,priority,manual_priority,enabled) VALUES(?1,1,1,1)",
        [id],
    )
    .unwrap();

    let automatic = RoutingPolicy {
        input_tokens: 100,
        output_tokens: 10,
        required_capabilities: vec!["tools".into()],
        ..Default::default()
    };
    let automatic_decision = routing::evaluate(&conn, id, &automatic).unwrap();
    assert!(!automatic_decision.eligible);
    assert!(automatic_decision
        .rejection_reasons
        .contains(&"insufficientOrUnknownContext".to_string()));

    let explicit = RoutingPolicy {
        allow_unknown_context: true,
        ..automatic
    };
    let explicit_decision = routing::evaluate(&conn, id, &explicit).unwrap();
    assert_eq!(
        explicit_decision.rejection_reasons,
        Vec::<String>::new(),
        "explicit decisions should only bypass unknown context"
    );
    assert!(explicit_decision.eligible);
}

#[tokio::test]
async fn telemetry_without_decode_timing_does_not_fabricate_tps() {
    let _app = common::setup().await;
    use server::services::telemetry::*;
    record_observation(
        "google",
        "gemini-2.5-pro",
        RuntimeObservation {
            outcome: ObservationOutcome::Success,
            latency_ms: Some(2000),
            ttft_ms: None,
            output_tokens: Some(100),
            generation_duration_ms: None,
        },
    )
    .await
    .unwrap();
    let conn = db().lock().await;
    let snapshot = load_performance(&conn, "google", "gemini-2.5-pro")
        .unwrap()
        .unwrap();
    assert!(snapshot.ewma_output_tps.is_none());
    let windows = rolling_summaries(&conn, "google", "gemini-2.5-pro").unwrap();
    assert_eq!(windows[0]["sampleCount"], 1);
    assert!(windows[0]["p95LatencyMs"].is_null());
}
#[test]
fn variants_are_never_collapsed_by_matching() {
    use server::services::rankings::match_ids::canonicalize;
    for (a, b) in [
        ("model-preview", "model"),
        ("model-2026-10-01", "model"),
        ("model@abc123def", "model"),
        ("model-thinking", "model-instruct"),
        ("model-q4", "model-q8"),
    ] {
        assert_ne!(canonicalize(a), canonicalize(b));
    }
}
#[test]
fn all_adapters_support_empty_partial_and_invalid_shapes() {
    for (source, data) in [
        ("models-dev", json!({})),
        ("litellm", json!({})),
        ("openrouter", json!({"data":[]})),
        (
            "public-index",
            json!({
                "version": "1.0.0",
                "generatedAt": "2026-04-28T00:00:00Z",
                "generator": "agent",
                "models": []
            }),
        ),
    ] {
        assert!(sources::parse(source, &data).unwrap().is_empty());
        assert!(sources::parse(source, &Value::Null).is_err());
    }
    let rows = fixture("openrouter");
    assert!(rows
        .iter()
        .any(|r| r.metric == "availability.free" && r.value == MetricValue::Boolean(true)));
    assert!(rows.iter().all(|r| r.model_id.ends_with(":free")));
}

#[test]
fn hf_is_opt_in_identity_evidence_never_deployment_availability() {
    use server::services::model_metadata::types::MetricScope;
    let rows=sources::parse("huggingface",&json!({"id":"example/model-preview","cardData":{"license":"apache-2.0"},"config":{"model_type":"llama"},"safetensors":{"total":7000000000_u64}})).unwrap();
    assert!(rows
        .iter()
        .all(|o| o.scope == MetricScope::CanonicalModel && o.provider.is_none()));
    assert!(rows.iter().any(|o| o.metric == "identity.parameters"));
    assert!(!rows.iter().any(|o| o.metric.starts_with("availability.")));
    assert!(!sources::safe_url(
        "huggingface",
        "https://huggingface.co/api/models/../../secrets"
    ));
    assert!(sources::safe_url(
        "huggingface",
        "https://huggingface.co/api/models/example/model-preview"
    ));
}
#[tokio::test]
async fn failed_source_state_keeps_last_good_and_marks_old_evidence_stale() {
    let _app = common::setup().await;
    let id = model_id().await;
    let mut conn = db().lock().await;
    persistence::ingest(&mut conn, "models-dev", &fixture("models-dev")).unwrap();
    conn.execute("UPDATE metadata_sources SET status='rateLimited',last_error='rateLimited' WHERE id='models-dev'",[]).unwrap();
    conn.execute("UPDATE model_metadata_observations SET fetched_at='2020-01-01T00:00:00Z' WHERE source='models-dev'",[]).unwrap();
    persistence::recompute(&conn).unwrap();
    let metrics = persistence::metrics_for(&conn, id).unwrap();
    assert!(!metrics.as_array().unwrap().is_empty());
    assert!(metrics
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["freshness"] == "stale"));
}
#[tokio::test]
async fn fts_alias_changes_and_like_fallback_are_maintained() {
    let app = common::setup().await;
    let id = model_id().await;
    {
        let mut conn = db().lock().await;
        persistence::ingest(&mut conn, "models-dev", &fixture("models-dev")).unwrap();
        let canonical: i64 = conn
            .query_row(
                "SELECT canonical_model_id FROM models WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute("INSERT INTO model_aliases(canonical_model_id,source,source_model_id,verified) VALUES(?1,'manual','uniquesearchalias',1)",[canonical]).unwrap();
    }
    let r = common::get(&app.app, "/api/metadata/explorer?query=uniquesearchalias").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body["total"], 1);
    {
        let conn = db().lock().await;
        conn.execute("UPDATE model_aliases SET source_model_id='replacedsearchalias' WHERE source_model_id='uniquesearchalias'",[]).unwrap();
    }
    assert_eq!(
        common::get(&app.app, "/api/metadata/explorer?query=uniquesearchalias")
            .await
            .body["total"],
        0
    );
    {
        let conn = db().lock().await;
        conn.execute_batch("DROP TRIGGER metadata_models_insert;DROP TRIGGER metadata_models_update;DROP TRIGGER metadata_models_delete;DROP TRIGGER metadata_alias_insert;DROP TRIGGER metadata_alias_update;DROP TRIGGER metadata_alias_delete;DROP TABLE model_catalog_fts;").unwrap();
    }
    assert_eq!(
        common::get(&app.app, "/api/metadata/explorer?query=replacedsearchalias")
            .await
            .body["total"],
        1
    );
}

#[tokio::test]
#[ignore = "explicit opt-in live catalog fetch; no inference requests"]
async fn live_models_dev_schema_smoke() {
    use server::services::model_metadata::{
        sources::CatalogSource,
        types::{CacheHeaders, ModelMetadataSource},
    };
    let fetched = CatalogSource("models-dev")
        .fetch(CacheHeaders::default())
        .await
        .expect("public catalog fetch");
    let rows = fetched.observations.unwrap();
    assert!(!rows.is_empty());
    let valid = rows
        .iter()
        .filter(|o| server::services::model_metadata::metrics::validate(o))
        .count();
    assert!(valid > 100);
    let providers: std::collections::HashSet<_> =
        rows.iter().filter_map(|o| o.provider.as_deref()).collect();
    assert!(providers.len() > 1);
    println!(
        "Live Models.dev: {} observations, {} valid, {} providers",
        rows.len(),
        valid,
        providers.len()
    );
}

#[tokio::test]
async fn cached_metadata_matches_new_deployments_without_refetch() {
    let _app = common::setup().await;
    let rows = sources::parse(
        "models-dev",
        &json!({"groq":{"models":{"new-model-preview":{"tool_call":true}}}}),
    )
    .unwrap();
    let mut conn = db().lock().await;
    let result = persistence::ingest(&mut conn, "models-dev", &rows).unwrap();
    assert_eq!(result.matched, 0);
    let original: String = conn
        .query_row(
            "SELECT fetched_at FROM model_metadata_observations LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    conn.execute("INSERT INTO models(platform,model_id,display_name,intelligence_rank,speed_rank) VALUES('groq','new-model-preview','New',99,99)",[]).unwrap();
    persistence::rematch(&mut conn).unwrap();
    let (status, date): (String, String) = conn
        .query_row(
            "SELECT match_status,fetched_at FROM model_metadata_observations LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(status, "matched");
    assert_eq!(date, original);
}
#[test]
#[ignore = "explicit schema check against a separately downloaded public catalog"]
fn downloaded_models_dev_schema_smoke() {
    let path =
        std::env::var("METADATA_CATALOG_FIXTURE_PATH").expect("set METADATA_CATALOG_FIXTURE_PATH");
    let body = std::fs::read_to_string(path).unwrap();
    let data: Value = serde_json::from_str(&body).unwrap();
    let rows = sources::parse("models-dev", &data).unwrap();
    let valid = rows
        .iter()
        .filter(|o| server::services::model_metadata::metrics::validate(o))
        .count();
    assert!(valid > 100);
    let providers: std::collections::HashSet<_> =
        rows.iter().filter_map(|o| o.provider.as_deref()).collect();
    assert!(providers.len() > 1);
    println!(
        "Downloaded Models.dev: {} observations, {} valid, {} providers",
        rows.len(),
        valid,
        providers.len()
    );
}

#[tokio::test]
#[ignore = "explicit integration performance check with a downloaded public catalog"]
async fn downloaded_catalog_ingestion_smoke() {
    let _app = common::setup().await;
    let path =
        std::env::var("METADATA_CATALOG_FIXTURE_PATH").expect("set METADATA_CATALOG_FIXTURE_PATH");
    let data: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let rows = sources::parse("models-dev", &data).unwrap();
    let mut conn = db().lock().await;
    let start = std::time::Instant::now();
    let result = persistence::ingest(&mut conn, "models-dev", &rows).unwrap();
    assert_eq!(result.valid, rows.len());
    println!(
        "Ingested {} observations in {:?}; {} matched",
        result.valid,
        start.elapsed(),
        result.matched
    );
}

#[tokio::test]
async fn simulator_and_live_selection_share_cost_policy_and_never_fall_back_to_paid() {
    // Selection only: no provider method or health check is invoked.
    let app = common::setup().await;
    let policy = RoutingPolicy {
        strategy: Some("cheapest".into()),
        input_tokens: 1000,
        output_tokens: 500,
        free_only: true,
        ..Default::default()
    };
    let expected = {
        let mut conn = db().lock().await;
        conn.execute(
            "UPDATE metadata_sources SET enabled=1 WHERE id='openrouter'",
            [],
        )
        .unwrap();
        persistence::ingest(&mut conn, "models-dev", &fixture("models-dev")).unwrap();
        persistence::ingest(&mut conn, "openrouter", &fixture("openrouter")).unwrap();
        for platform in ["google", "openrouter"] {
            let (e, iv, tag) = server::crypto::encrypt("offline-test-key");
            conn.execute("INSERT INTO api_keys(platform,label,encrypted_key,iv,auth_tag,status,enabled) VALUES(?1,'offline selection only',?2,?3,?4,'healthy',1)",rusqlite::params![platform,e,iv,tag]).unwrap();
        }
        let selected =
            server::services::router::route_request_with_policy(&conn, 1500, None, None, &policy)
                .unwrap();
        assert_eq!(selected.platform, "openrouter");
        selected.model_db_id
    };
    let simulated = common::post_json(
        &app.app,
        "/api/routing/simulate",
        &app.api_key,
        json!(policy),
    )
    .await;
    assert_eq!(simulated.status, 200);
    assert_eq!(simulated.body["selectedModelId"], expected);
    let conn = db().lock().await;
    conn.execute(
        "UPDATE fallback_config SET enabled=0 WHERE model_db_id=?1",
        [expected],
    )
    .unwrap();
    assert!(
        server::services::router::route_request_with_policy(&conn, 1500, None, None, &policy)
            .is_err()
    );
}
#[tokio::test]
async fn saved_policy_validates_and_enforces_shared_constraints() {
    let app = common::setup().await;
    let invalid = common::request(
        &app.app,
        "PATCH",
        "/api/routing/policy",
        Some(&common::owner_credential()),
        Some(json!({"weights":{"quality":-1}})),
    )
    .await;
    assert_eq!(invalid.status, 400);
    let response=common::request(&app.app,"PATCH","/api/routing/policy",Some(&common::owner_credential()),Some(json!({"strategy":"weighted","freeOnly":true,"maxCostUsd":0,"requiredCapabilities":["vision"]}))).await;
    assert_eq!(response.status, 200);
    let conn = db().lock().await;
    let request = RoutingPolicy {
        max_cost_usd: Some(100.0),
        ..Default::default()
    };
    let merged = routing::configured_policy(&conn, &request);
    assert!(merged.free_only);
    assert_eq!(merged.max_cost_usd, Some(0.0));
    assert_eq!(merged.required_capabilities, vec!["vision"]);
}

#[tokio::test]
async fn case_collisions_are_reviewable_instead_of_last_row_wins() {
    let _app = common::setup().await;
    let mut conn = db().lock().await;
    for model in ["case-model", "CASE-MODEL"] {
        conn.execute("INSERT INTO models(platform,model_id,display_name,intelligence_rank,speed_rank) VALUES('groq',?1,?1,99,99)",[model]).unwrap();
    }
    let rows = sources::parse(
        "models-dev",
        &json!({"groq":{"models":{"case-model":{"tool_call":true}}}}),
    )
    .unwrap();
    let result = persistence::ingest(&mut conn, "models-dev", &rows).unwrap();
    assert_eq!(result.ambiguous, 1);
    assert_eq!(result.matched, 0);
}

#[tokio::test]
async fn case_distinct_reviewed_decisions_do_not_overwrite_each_other() {
    let _app = common::setup().await;
    let conn = db().lock().await;
    conn.execute(
        "INSERT INTO canonical_models(canonical_id,display_name) VALUES('case-one','case-one'),('case-two','case-two')",
        [],
    )
    .unwrap();
    let first: i64 = conn
        .query_row(
            "SELECT id FROM canonical_models WHERE canonical_id='case-one'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let second: i64 = conn
        .query_row(
            "SELECT id FROM canonical_models WHERE canonical_id='case-two'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    for (key, canonical) in [("Case-Model", first), ("case-model", second)] {
        conn.execute(
            "INSERT INTO metadata_match_decisions(source,source_model_id,decision,canonical_model_id,reason,updated_at) VALUES('case-source',?1,'matched',?2,'test','2026-01-01T00:00:00Z')",
            rusqlite::params![key, canonical],
        )
        .unwrap();
    }
    let index = server::services::model_metadata::matching::MatchIndex::load(&conn).unwrap();
    let upper = index.resolve_identity(
        "case-source",
        "Case-Model",
        "Case-Model",
        None,
        server::services::model_metadata::types::MetricScope::CanonicalModel,
    );
    let lower = index.resolve_identity(
        "case-source",
        "case-model",
        "case-model",
        None,
        server::services::model_metadata::types::MetricScope::CanonicalModel,
    );
    let third = index.resolve_identity(
        "case-source",
        "CASE-MODEL",
        "CASE-MODEL",
        None,
        server::services::model_metadata::types::MetricScope::CanonicalModel,
    );
    assert_eq!(upper.canonical, Some(first));
    assert_eq!(lower.canonical, Some(second));
    assert_eq!(third.status, "ambiguous");
}

#[tokio::test]
async fn canonical_and_provider_model_requests_have_distinct_review_identities() {
    let app = common::setup().await;
    let canonical = common::post_json(
        &app.app,
        "/api/models/requests",
        &app.api_key,
        json!({"modelId":"google/case-target","reason":"canonical scoped request"}),
    )
    .await;
    assert_eq!(canonical.status, 200, "{}", canonical.text);
    let provider = common::post_json(
        &app.app,
        "/api/models/requests",
        &app.api_key,
        json!({"modelId":"case-target","provider":"google","reason":"provider scoped request"}),
    )
    .await;
    assert_eq!(provider.status, 200, "{}", provider.text);
    assert_ne!(
        canonical.body["sourceModelId"].as_str().unwrap(),
        provider.body["sourceModelId"].as_str().unwrap()
    );
    let decisions: i64 = db()
        .lock()
        .await
        .query_row(
            "SELECT COUNT(*) FROM metadata_match_decisions WHERE source='model-requests' AND source_model_id IN (?1,?2)",
            rusqlite::params![
                canonical.body["sourceModelId"].as_str().unwrap(),
                provider.body["sourceModelId"].as_str().unwrap()
            ],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(decisions, 2);
}

#[tokio::test]
async fn model_request_enters_match_queue_and_resolution_updates_effective_value() {
    let app = common::setup().await;
    {
        let mut conn = db().lock().await;
        persistence::ingest(&mut conn, "models-dev", &[]).unwrap();
    }
    let response = common::post_json(
        &app.app,
        "/api/models/requests",
        &app.api_key,
        json!({
            "modelId":"gemini-2.5-pro",
            "provider":"google",
            "fields":{"contextWindow":128000,"freeTier":false},
            "reason":"Correct the catalog deployment metadata",
            "submitter":"integration-test"
        }),
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text);
    assert_eq!(response.body["observations"], 2);

    let queue = common::get(&app.app, "/api/metadata/matches?status=unmatched").await;
    assert_eq!(queue.status, 200);
    let item = queue.body["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["source"] == "model-requests" && row["sourceModelId"] == "google/gemini-2.5-pro"
        })
        .expect("pending model request in unmatched queue")
        .clone();
    let observation_id = item["id"].as_i64().unwrap();
    let proposed = item["fields"].as_array().expect("proposed fields in queue");
    assert!(proposed.iter().any(|field| {
        field["metric"] == "context.total" && field["value"]["value"] == 128000.0
    }));
    assert!(proposed.iter().any(|field| {
        field["metric"] == "availability.free" && field["value"]["value"] == false
    }));

    let (deployment, canonical): (i64, i64) = {
        let conn = db().lock().await;
        conn.query_row(
            "SELECT id,canonical_model_id FROM models WHERE platform='google' AND model_id='gemini-2.5-pro'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    let resolved = common::post_json(
        &app.app,
        &format!("/api/metadata/matches/{observation_id}/resolve"),
        &app.api_key,
        json!({"canonicalModelId":canonical,"reason":"Reviewed contributed correction"}),
    )
    .await;
    assert_eq!(resolved.status, 200, "{}", resolved.text);

    let detail = common::get(&app.app, &format!("/api/models/{deployment}/metadata")).await;
    assert_eq!(detail.status, 200);
    let metrics = detail.body["metrics"].as_array().unwrap();
    assert!(metrics.iter().any(|row| {
        row["metric"] == "context.total"
            && row["source"] == "model-requests"
            && row["value"]["value"] == 128000.0
            && row["verified"] == true
    }));
    let status: String = db()
        .lock()
        .await
        .query_row(
            "SELECT match_status FROM model_metadata_observations WHERE source='model-requests' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "matched");
}

#[tokio::test]
async fn rejected_model_request_survives_contributed_resync() {
    let app = common::setup().await;
    let response = common::post_json(
        &app.app,
        "/api/models/requests",
        &app.api_key,
        json!({
            "modelId":"unknown-contributed-model",
            "fields":{"contextWindow":8192},
            "reason":"Possible missing model"
        }),
    )
    .await;
    assert_eq!(response.status, 200);
    let observation_id: i64 = db()
        .lock()
        .await
        .query_row(
            "SELECT MIN(id) FROM model_metadata_observations WHERE source='model-requests'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let resolved = common::post_json(
        &app.app,
        &format!("/api/metadata/matches/{observation_id}/resolve"),
        &app.api_key,
        json!({"reject":true,"reason":"Not a supported model"}),
    )
    .await;
    assert_eq!(resolved.status, 200);

    let row = server::services::model_metadata::submissions::build_observation(
        "model-requests",
        "canonical:unknown-contributed-model",
        "unknown-contributed-model",
        None,
        None,
        "context.total",
        &json!(8192),
        server::services::model_metadata::types::MetricScope::CanonicalModel,
        "resync",
        "integration-test",
        0.4,
        None,
        None,
    )
    .unwrap();
    let mut conn = db().lock().await;
    persistence::ingest(&mut conn, "model-requests", &[row]).unwrap();
    let status: String = conn
        .query_row(
            "SELECT match_status FROM model_metadata_observations WHERE source='model-requests'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "rejected");
}

#[tokio::test]
async fn agent_observations_are_low_confidence_unverified_and_audited() {
    let app = common::setup().await;
    let unauthenticated = common::request(
        &app.app,
        "POST",
        "/api/metadata/observations",
        None,
        Some(json!({"agentId":"research-agent","reason":"x","observations":[]})),
    )
    .await;
    assert_eq!(unauthenticated.status, 401);
    let inference_key = common::request(
        &app.app,
        "POST",
        "/api/metadata/observations",
        Some(&app.api_key),
        Some(json!({"agentId":"research-agent","reason":"x","observations":[]})),
    )
    .await;
    assert_eq!(inference_key.status, 403);
    let owner = common::owner_credential();
    let created_key = common::request(
        &app.app,
        "POST",
        "/api/auth/api-key/create",
        Some(&owner),
        Some(json!({"name":"metadata-test","scopes":["metadata:write"]})),
    )
    .await;
    assert_eq!(created_key.status, 200, "{}", created_key.text);
    let scoped_key = created_key.body["key"].as_str().unwrap().to_string();
    let metadata_key_cannot_infer =
        common::request(&app.app, "GET", "/v1/models", Some(&scoped_key), None).await;
    assert_eq!(metadata_key_cannot_infer.status, 403);
    let response = common::request(
        &app.app,
        "POST",
        "/api/metadata/observations",
        Some(&scoped_key),
        Some(json!({
            "agentId":"research-agent",
            "reason":"Machine-readable provider documentation review",
            "observations":[{
                "sourceModelId":"google/gemini-2.5-pro",
                "modelId":"gemini-2.5-pro",
                "provider":"google",
                "metric":"price.input",
                "value":0,
                "confidence":0.95
            }]
        })),
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text);
    assert_eq!(response.body["matched"], 1);
    let source = response.body["source"].as_str().unwrap().to_string();
    assert!(source.starts_with("agent:research-agent@"));
    assert_ne!(source, "agent:research-agent");
    let second_key = common::request(
        &app.app,
        "POST",
        "/api/auth/api-key/create",
        Some(&owner),
        Some(json!({"name":"metadata-other","scopes":["metadata:write"]})),
    )
    .await;
    assert_eq!(second_key.status, 200);
    let second_response = common::request(
        &app.app,
        "POST",
        "/api/metadata/observations",
        Some(second_key.body["key"].as_str().unwrap()),
        Some(json!({
            "agentId":"research-agent",
            "reason":"Independent credential",
            "observations":[{
                "sourceModelId":"google/gemini-2.5-pro",
                "modelId":"gemini-2.5-pro",
                "provider":"google",
                "metric":"price.input",
                "value":0
            }]
        })),
    )
    .await;
    assert_eq!(second_response.status, 200);
    assert_ne!(
        second_response.body["source"].as_str().unwrap(),
        source.as_str()
    );
    let versioned = common::request(
        &app.app,
        "POST",
        "/api/metadata/observations",
        Some(&scoped_key),
        Some(json!({
            "agentId":"research-agent",
            "reason":"Versioned benchmark evidence",
            "observations":[{
                "sourceModelId":"google/gemini-2.5-pro",
                "modelId":"gemini-2.5-pro",
                "provider":"google",
                "metric":"price.input",
                "value":0,
                "benchmarkVersion":"v2"
            }]
        })),
    )
    .await;
    assert_eq!(versioned.status, 200);
    let matched_queue = common::get(&app.app, "/api/metadata/matches?status=matched").await;
    let review_item = matched_queue.body["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["source"].as_str() == Some(source.as_str()))
        .expect("matched agent identity");
    let versions: Vec<_> = review_item["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|field| field["metric"] == "price.input")
        .map(|field| field["benchmarkVersion"].as_str().unwrap().to_string())
        .collect();
    assert!(versions.contains(&String::new()));
    assert!(versions.contains(&"v2".to_string()));
    let sources_response = common::get(&app.app, "/api/metadata/sources").await;
    assert_eq!(sources_response.status, 200);
    assert!(sources_response
        .body
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["id"].as_str() == Some(source.as_str())
            && row["attribution"] == "User or agent contribution"));

    let conn = db().lock().await;
    let (confidence, verified, original): (f64, bool, String) = conn
        .query_row(
            "SELECT confidence,verified,original_json FROM model_metadata_observations WHERE source=?1",
            rusqlite::params![source],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?.unwrap())),
        )
        .unwrap();
    assert!(confidence <= 0.4);
    assert!(!verified);
    assert!(original.contains("research-agent"));
    assert!(original.contains("Machine-readable provider documentation review"));
    let source_enabled: bool = conn
        .query_row(
            "SELECT enabled FROM metadata_sources WHERE id=?1",
            rusqlite::params![source],
            |r| r.get(0),
        )
        .unwrap();
    assert!(source_enabled);
    let audit: String = conn
        .query_row(
            "SELECT decision FROM metadata_match_audit WHERE source=?1",
            rusqlite::params![source],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audit, "submitted");
}

#[tokio::test]
async fn verified_agent_values_do_not_write_discarded_resubmissions_to_history() {
    let _app = common::setup().await;
    let source = "agent:verified-history";
    let build = |value: i64| {
        server::services::model_metadata::submissions::build_observation(
            source,
            "google/gemini-2.5-pro",
            "gemini-2.5-pro",
            Some("google"),
            None,
            "price.input",
            &json!(value),
            server::services::model_metadata::types::MetricScope::ProviderDeployment,
            "history regression",
            "verified-history",
            0.4,
            None,
            None,
        )
        .unwrap()
    };
    let mut conn = db().lock().await;
    server::services::model_metadata::submissions::ensure_source(&conn, source).unwrap();
    persistence::ingest(&mut conn, source, &[build(1)]).unwrap();
    conn.execute(
        "UPDATE model_metadata_observations SET verified=1 WHERE source=?1",
        [source],
    )
    .unwrap();
    let result = persistence::ingest(&mut conn, source, &[build(2)]).unwrap();
    assert_eq!(result.changed, 0);
    let (stored, history_count): (String, i64) = conn
        .query_row(
            "SELECT o.value_json,(SELECT COUNT(*) FROM model_metric_history h WHERE h.source=o.source AND h.metric=o.metric) FROM model_metadata_observations o WHERE o.source=?1",
            [source],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(stored.contains(r#""value":1"#));
    assert_eq!(history_count, 1);
}

#[tokio::test]
async fn conflicting_enabled_sources_are_queued_without_automatic_resolution() {
    let _app = common::setup().await;
    let id = model_id().await;
    let mut conn = db().lock().await;
    persistence::ingest(&mut conn, "litellm", &fixture("litellm")).unwrap();
    persistence::ingest(&mut conn, "models-dev", &fixture("models-dev")).unwrap();

    let queued = server::services::model_metadata::conflicts::detect_conflicts(&conn, 0).unwrap();
    assert!(queued > 0);
    let (decision, status): (String, String) = conn
        .query_row(
            "SELECT d.decision,o.match_status FROM metadata_match_decisions d JOIN model_metadata_observations o ON o.source=d.source AND o.source_model_id=d.source_model_id WHERE d.source='litellm' LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(decision, "ambiguous");
    assert_eq!(status, "matched");
    let audit_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM metadata_match_audit WHERE decision='ambiguous'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(audit_count > 0);

    let metrics = persistence::metrics_for(&conn, id).unwrap();
    let price = metrics
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["metric"] == "price.input")
        .unwrap();
    assert_eq!(price["source"], "models-dev");
    assert_eq!(price["conflict"], true);
    drop(conn);

    let queue = common::get(&_app.app, "/api/metadata/matches?status=ambiguous").await;
    assert_eq!(queue.status, 200, "{}", queue.text);
    assert!(queue.body["data"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["source"] == "litellm"));
}

#[test]
fn machine_readable_catalog_sources_are_enabled_by_default_and_hf_remains_opt_in() {
    let definitions: std::collections::HashMap<_, _> = sources::registry()
        .into_iter()
        .map(|source| {
            let definition = source.definition();
            (definition.id, definition.default_enabled)
        })
        .collect();
    assert_eq!(definitions.get("openrouter"), Some(&true));
    assert_eq!(definitions.get("litellm"), Some(&true));
    assert_eq!(definitions.get("huggingface"), Some(&false));
}

#[tokio::test]
async fn model_request_without_fields_creates_pending_identity_evidence() {
    let app = common::setup().await;
    let response = common::post_json(
        &app.app,
        "/api/models/requests",
        &app.api_key,
        json!({"modelId":"new-model-candidate","reason":"Please evaluate this model"}),
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text);
    let (metric, status): (String, String) = db()
        .lock()
        .await
        .query_row(
            "SELECT metric,match_status FROM model_metadata_observations WHERE source='model-requests' AND source_model_id='canonical:new-model-candidate'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(metric, "identity.name");
    assert_eq!(status, "unmatched");
    let decision: String = db()
        .lock()
        .await
        .query_row(
            "SELECT decision FROM metadata_match_decisions WHERE source='model-requests' AND source_model_id='canonical:new-model-candidate'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(decision, "pending");
}

#[tokio::test]
async fn model_index_caps_are_exact_optional_and_never_grant_free_access() {
    let _app = common::setup().await;
    let conn = db().lock().await;
    let add = |model: &str| {
        conn.execute("INSERT INTO models (platform,model_id,display_name,intelligence_rank,speed_rank,context_window) VALUES ('openrouter',?1,'test',901,901,2000000)", [model]).unwrap();
        conn.last_insert_rowid()
    };
    let id = add("anthropic/claude-haiku-5.5");
    let other = add("anthropic/claude-haiku-5.5:free");
    let zero_price = add("google/gemma-4-26b-a4b-it:free");
    let free_only = routing::evaluate(
        &conn,
        zero_price,
        &RoutingPolicy {
            free_only: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(free_only
        .rejection_reasons
        .iter()
        .any(|reason| reason == "freeOnly"));
    assert!(free_only.estimated_cost_usd.is_none());
    let decide = |id, input_tokens, output_tokens| {
        routing::evaluate(
            &conn,
            id,
            &RoutingPolicy {
                input_tokens,
                output_tokens,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let at_limit = decide(id, 872000, 128000);
    assert_eq!(at_limit.metrics["modelIndexCaps"]["context"], 1000000);
    assert!(at_limit.metrics["quality"].is_null());
    assert!(at_limit.metrics["speed"].is_null());
    assert!(at_limit.estimated_cost_usd.is_none());
    let rejects = |id, input, output, reason: &str| {
        decide(id, input, output)
            .rejection_reasons
            .iter()
            .any(|r| r == reason)
    };
    assert!(!rejects(id, 872000, 128000, "insufficientOrUnknownContext"));
    assert!(!rejects(id, 872000, 128000, "insufficientOutputLimit"));
    assert!(rejects(id, 872001, 128000, "insufficientOrUnknownContext"));
    assert!(rejects(id, 1, 128001, "insufficientOutputLimit"));
    assert!(!rejects(other, 1, 128001, "insufficientOutputLimit"));
    assert!(decide(other, 1, 128001).metrics["modelIndexCaps"].is_null());
    conn.execute("UPDATE models SET context_window=NULL WHERE id=?1", [id])
        .unwrap();
    assert!(rejects(id, 1, 1, "insufficientOrUnknownContext"));
    let explicit = |input_tokens| {
        routing::evaluate(
            &conn,
            id,
            &RoutingPolicy {
                input_tokens,
                allow_unknown_context: true,
                ..Default::default()
            },
        )
        .unwrap()
        .rejection_reasons
        .iter()
        .any(|r| r == "insufficientOrUnknownContext")
    };
    assert!(!explicit(1));
    assert!(explicit(1000001));
    conn.execute(
        "UPDATE metadata_sources SET enabled=0 WHERE id='public-index'",
        [],
    )
    .unwrap();
    assert!(!rejects(id, 1, 128001, "insufficientOutputLimit"));
    assert!(decide(id, 1, 128001).metrics["modelIndexCaps"].is_null());
}
