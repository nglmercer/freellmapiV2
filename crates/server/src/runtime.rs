//! Embeddable server lifecycle.
//!
//! The process still owns shared SQLite/auth/provider state, so one process
//! should run one server configuration at a time. This module makes that
//! lifecycle explicit instead of requiring embedders to copy the binary's
//! startup sequence.

use std::net::SocketAddr;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::config::Config;

const STATE_SAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
const VIDEO_SWEEP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
const METADATA_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(300);
const HEALTH_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5 * 60);
const MODEL_SYNC_INTERVAL: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

#[derive(Debug)]
pub enum ServerError {
    InvalidConfig(String),
    ConfigInit(crate::config::InitError),
    Database(rusqlite::Error),
    Auth(String),
    Io(std::io::Error),
    StatePersistence(String),
    Join(tokio::task::JoinError),
}

impl std::fmt::Display for ServerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid server configuration: {message}"),
            Self::ConfigInit(error) => write!(f, "{error}"),
            Self::Database(error) => write!(f, "database initialization failed: {error}"),
            Self::Auth(error) => write!(f, "authentication initialization failed: {error}"),
            Self::Io(error) => write!(f, "server I/O failed: {error}"),
            Self::StatePersistence(error) => {
                write!(
                    f,
                    "failed to persist runtime state during shutdown: {error}"
                )
            }
            Self::Join(error) => write!(f, "server task failed to join: {error}"),
        }
    }
}

impl std::error::Error for ServerError {}

impl From<rusqlite::Error> for ServerError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

impl From<std::io::Error> for ServerError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Builds and starts an embedded FreeLLMAPI server.
///
/// The defaults match the `server` binary: logging is initialized, process
/// signals request shutdown, and background health/model-sync/persistence
/// tasks run. Tests and embedding applications can disable those pieces.
pub struct ServerBuilder {
    config: Config,
    initialize_logging: bool,
    process_signals: bool,
    background_tasks: bool,
}

impl Default for ServerBuilder {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl ServerBuilder {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            initialize_logging: true,
            process_signals: true,
            background_tasks: true,
        }
    }

    /// Loads `FREELLMAPI_CONFIG` or the project `config.toml` and uses it for
    /// the embedded server. Missing files produce the documented defaults.
    pub fn from_config_file() -> Result<Self, String> {
        crate::config::load_from(&crate::config::config_path()).map(Self::new)
    }

    /// Whether to initialize the crate's tracing subscriber. Applications
    /// with their own logging should set this to `false`.
    pub fn with_logging(mut self, enabled: bool) -> Self {
        self.initialize_logging = enabled;
        self
    }

    /// Whether Ctrl-C/SIGTERM should request graceful shutdown.
    pub fn with_process_signals(mut self, enabled: bool) -> Self {
        self.process_signals = enabled;
        self
    }

    /// Whether to run periodic health checks, state persistence, model
    /// synchronization, metadata refresh, and durable media-job sweeping.
    /// These tasks are scoped to the server lifetime instead of leaking past
    /// an embedded shutdown.
    pub fn with_background_tasks(mut self, enabled: bool) -> Self {
        self.background_tasks = enabled;
        self
    }

    /// Initializes shared state, binds the listener, starts background work,
    /// and returns once the HTTP server is ready to accept connections.
    pub async fn start(self) -> Result<ServerHandle, ServerError> {
        self.config.validate().map_err(ServerError::InvalidConfig)?;

        // Bind before installing process-wide configuration or mutating
        // database/auth state. A port conflict must not poison a later retry
        // with a different port.
        let listener = tokio::net::TcpListener::bind((
            self.config.server.bind_address.as_str(),
            self.config.server.port,
        ))
        .await?;
        let local_addr = listener.local_addr()?;

        crate::config::init_with(self.config.clone()).map_err(ServerError::ConfigInit)?;
        if self.initialize_logging {
            crate::logger::init();
        }

        crate::db::init_db(None)?;
        crate::db::run_in_transaction(|conn| {
            crate::db::run_migrations(conn);
            Ok::<(), rusqlite::Error>(())
        })
        .await?;

        crate::services::integrations::load_from_db().await;
        crate::auth::start_with_file(&crate::db::db_path())
            .await
            .map_err(ServerError::Auth)?;
        crate::services::state_persistence::restore_runtime_state();

        let app = crate::app::create_app();
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let background_task = self
            .background_tasks
            .then(|| spawn_background_tasks(shutdown_rx.clone()));

        let shutdown = wait_for_shutdown(shutdown_rx, self.process_signals);
        let background_stop_tx = shutdown_tx.clone();
        let task = tokio::spawn(async move {
            let result = axum::serve(listener, app)
                .with_graceful_shutdown(shutdown)
                .await
                .map_err(ServerError::from);
            let _ = background_stop_tx.send(true);
            result
        });

        Ok(ServerHandle {
            local_addr,
            shutdown_tx,
            task,
            background_task,
        })
    }
}

/// A running embedded server. Drop-only shutdown is intentionally not
/// implemented: call [`ServerHandle::shutdown`] or [`ServerHandle::wait`] so
/// persistence errors and serve failures can be observed.
pub struct ServerHandle {
    local_addr: SocketAddr,
    shutdown_tx: watch::Sender<bool>,
    task: JoinHandle<Result<(), ServerError>>,
    background_task: Option<JoinHandle<()>>,
}

impl ServerHandle {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.local_addr)
    }

    pub fn openai_base_url(&self) -> String {
        format!("{}/v1", self.url())
    }

    /// Requests graceful shutdown and waits for HTTP and background work.
    pub async fn shutdown(self) -> Result<(), ServerError> {
        let _ = self.shutdown_tx.send(true);
        self.wait().await
    }

    /// Waits until shutdown is requested through the process signal or
    /// `/api/shutdown`, then joins HTTP and scoped background work.
    pub async fn wait(self) -> Result<(), ServerError> {
        let serve_result = self.task.await.map_err(ServerError::Join);
        if let Some(background_task) = self.background_task {
            background_task.await.map_err(ServerError::Join)?;
        }
        let serve_result = serve_result?;
        let save_result = crate::services::state_persistence::save_runtime_state()
            .map_err(ServerError::StatePersistence);
        match (serve_result, save_result) {
            (Err(error), _) => Err(error),
            (Ok(()), Err(error)) => Err(error),
            (Ok(()), Ok(())) => Ok(()),
        }
    }
}

fn spawn_background_tasks(mut shutdown: watch::Receiver<bool>) -> JoinHandle<()> {
    tokio::spawn(async move {
        // Immediate recovery/discovery work runs concurrently and uses the
        // shutdown signal to stop at cancellation-safe boundaries.
        let initial_shutdown = shutdown.clone();
        let mut initial = tokio::spawn(async move {
            let video_shutdown = initial_shutdown.clone();
            tokio::join!(
                async move {
                    let mut video_shutdown = video_shutdown;
                    let _ =
                        cancelled_during(&mut video_shutdown, crate::services::video_jobs::sweep())
                            .await;
                },
                async move {
                    let mut sync_shutdown = initial_shutdown.clone();
                    let metadata_shutdown = initial_shutdown.clone();
                    if cancelled_during(
                        &mut sync_shutdown,
                        crate::services::model_sync::run_initial_sync(),
                    )
                    .await
                    {
                        return;
                    }
                    let metadata_results =
                        crate::services::model_metadata::refresh::refresh_with_shutdown(
                            false,
                            metadata_shutdown,
                        )
                        .await;
                    tracing::info!(
                        "[ModelMetadata] Initial refresh done: {} sources, {} fetched, {} errors",
                        metadata_results.len(),
                        metadata_results
                            .iter()
                            .filter(|result| result.status == "fetched")
                            .count(),
                        metadata_results
                            .iter()
                            .filter(|result| result.error.is_some())
                            .count(),
                    );
                }
            );
        });
        let mut state_ticker = tokio::time::interval(STATE_SAVE_INTERVAL);
        let mut video_ticker = tokio::time::interval(VIDEO_SWEEP_INTERVAL);
        let mut metadata_ticker = tokio::time::interval(METADATA_REFRESH_INTERVAL);
        let mut health_ticker = tokio::time::interval(HEALTH_CHECK_INTERVAL);
        let mut model_ticker = tokio::time::interval(MODEL_SYNC_INTERVAL);
        // Interval timers fire immediately; preserve the previous scheduler
        // semantics where periodic work waits for its first interval.
        state_ticker.tick().await;
        video_ticker.tick().await;
        metadata_ticker.tick().await;
        health_ticker.tick().await;
        model_ticker.tick().await;

        loop {
            tokio::select! {
                changed = shutdown.changed() => {
                    if shutdown_changed(changed, &shutdown) {
                        stop_initial(&mut initial).await;
                        break;
                    }
                }
                initial_result = &mut initial, if !initial.is_finished() => {
                    if let Err(error) = initial_result {
                        tracing::error!("[Server] Initial background work failed: {error}");
                    }
                }
                _ = state_ticker.tick() => {
                    if let Err(error) = crate::services::state_persistence::save_runtime_state() {
                        tracing::error!("[StatePersistence] Periodic save failed: {error}");
                    }
                }
                _ = video_ticker.tick() => {
                    if cancelled_during(&mut shutdown, crate::services::video_jobs::sweep()).await {
                        stop_initial(&mut initial).await;
                        break;
                    }
                }
                _ = metadata_ticker.tick() => {
                    let refresh = crate::services::model_metadata::refresh::refresh_with_shutdown(
                        false,
                        shutdown.clone(),
                    );
                    refresh.await;
                }
                _ = health_ticker.tick() => {
                    if cancelled_during(&mut shutdown, crate::services::health::check_all_keys()).await {
                        stop_initial(&mut initial).await;
                        break;
                    }
                }
                _ = model_ticker.tick() => {
                    let sync = log_model_sync_result();
                    if cancelled_during(&mut shutdown, sync).await {
                        stop_initial(&mut initial).await;
                        break;
                    }
                }
            }
        }
    })
}

async fn log_model_sync_result() {
    match crate::services::model_sync::sync_models_without_metadata_refresh().await {
        Ok(result) => tracing::info!(
            "[ModelSync] Sync done: {} added, {} updated, {} disabled",
            result.added,
            result.updated,
            result.disabled
        ),
        Err(error) => tracing::error!("[ModelSync] Scheduled sync failed: {error}"),
    }
}

async fn cancelled_during<F>(shutdown: &mut watch::Receiver<bool>, operation: F) -> bool
where
    F: std::future::Future,
{
    tokio::select! {
        changed = shutdown.changed() => shutdown_changed(changed, shutdown),
        _ = operation => false,
    }
}

async fn stop_initial(initial: &mut JoinHandle<()>) {
    if !initial.is_finished() {
        if let Err(error) = (&mut *initial).await {
            tracing::error!("[Server] Initial background work failed during shutdown: {error}");
        }
    }
}

fn shutdown_changed(
    changed: Result<(), watch::error::RecvError>,
    shutdown: &watch::Receiver<bool>,
) -> bool {
    changed.is_err() || *shutdown.borrow()
}

async fn wait_for_shutdown(mut local: watch::Receiver<bool>, process_signals: bool) {
    let signals = async move {
        if process_signals {
            process_signal().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        _ = crate::services::shutdown::wait() => {},
        changed = local.changed() => {
            let _ = shutdown_changed(changed, &local);
        },
        _ = signals => {},
    }
}

#[cfg(unix)]
async fn process_signal() {
    use tokio::signal::unix::{signal, SignalKind};

    match signal(SignalKind::terminate()) {
        Ok(mut sigterm) => {
            tokio::select! {
                result = tokio::signal::ctrl_c() => {
                    if let Err(error) = result {
                        tracing::error!("failed to listen for SIGINT: {error}");
                    }
                }
                _ = sigterm.recv() => {}
            }
        }
        Err(error) => {
            tracing::error!("failed to install SIGTERM handler: {error}");
            if let Err(error) = tokio::signal::ctrl_c().await {
                tracing::error!("failed to listen for SIGINT: {error}");
            }
        }
    }
}

#[cfg(not(unix))]
async fn process_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!("failed to listen for Ctrl-C: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn maintenance_operation_is_cancelled_promptly_by_shutdown() {
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let cancelled = tokio::spawn(async move {
            cancelled_during(
                &mut shutdown_rx,
                tokio::time::sleep(std::time::Duration::from_secs(60)),
            )
            .await
        });

        shutdown_tx.send(true).unwrap();
        let cancelled = tokio::time::timeout(std::time::Duration::from_millis(100), cancelled)
            .await
            .expect("maintenance cancellation is prompt")
            .unwrap();
        assert!(cancelled);
    }
}
