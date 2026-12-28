pub(crate) mod config;
pub(crate) mod crawler;
pub(crate) mod gitlab_client;
pub(crate) mod index;
pub(crate) mod reconciliation;
pub(crate) mod restapi;

use std::sync::Arc;

use tokio::signal;
use tokio_util::sync::CancellationToken;
use tracing::info;
use tracing_subscriber::{EnvFilter, fmt};

use crate::config::AppConfig;
use crate::crawler::create_crawler;
use crate::gitlab_client::GitlabClientAsync;
use crate::reconciliation::create_reconciliation;
use crate::restapi::create_http_server;

/// Application entry point.
///
/// Sets up global tracing, loads the application configuration, builds the multithreaded
/// Tokio runtime, and blocks on the main asynchronous execution loop.
///
/// # Errors
///
/// Returns an error if the configuration fails to load or if the asynchronous runtime
/// exits with an error.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    initialize_tracing();
    info!("Initializing application");

    let app_config = AppConfig::new()?;
    let tokio_runtime = initialize_tokio_runtime(&app_config);

    tokio_runtime.block_on(main_async(app_config))
}

/// Asynchronous runtime.
///
/// # Arguments
///
/// * `app_config` - Configuration settings for the index, crawler, and HTTP server.
///
/// # Errors
///
/// Returns an error if the search index fails to open or create, or if either the
/// crawler or HTTP server task panics or fails to join.
async fn main_async(app_config: AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    let (indexer, searcher) = index::create_or_open_index(&app_config.index)?;
    let searcher = Arc::new(searcher);

    // Handle application shutdown signals.
    let cancellation_token = CancellationToken::new();
    let shutdown_cancellation_token = cancellation_token.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        info!("Shutdown signal received, shutting down...");
        shutdown_cancellation_token.cancel();
    });

    // Create the Gitlab client
    let gitlab_client =
        Arc::new(GitlabClientAsync::new(&app_config.gitlab.host, &app_config.gitlab.token).await);

    // Start the crawler.
    let (channel_sender, crawler) =
        create_crawler(gitlab_client.clone(), cancellation_token.clone(), indexer, searcher.clone());
    let crawler_task = tokio::spawn(crawler);

    // Start the reconciliation
    let reconciliation = create_reconciliation(
        gitlab_client.clone(),
        cancellation_token.clone(),
        searcher.clone(),
        channel_sender.clone(),
        app_config.crawler.gitlab_project,
    );
    tokio::spawn(reconciliation);

    // Start the HTTP server.
    let http_server =
        create_http_server(app_config.http, cancellation_token.clone(), searcher, channel_sender);
    let http_task = tokio::spawn(http_server);

    // Wait for both tasks (crawler, http) to finish.
    let (crawler_res, http_res) = tokio::join!(crawler_task, http_task);
    http_res?;
    crawler_res?;

    // Exit successfully.
    Ok(())
}

/// Initializes the global `tracing` subscriber for structured logging.
///
/// Configures log filtering via the `RUST_LOG` environment variable, falling back
/// to the `info` level if unset or invalid. Target module paths are omitted from output.
fn initialize_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).with_target(false).init();
}

/// Builds and configures the multithreaded Tokio runtime.
///
/// # Arguments
///
/// * `app_config` - Application configuration containing thread pool limits.
///
/// # Panics
///
/// Panics if the underlying OS threads or Tokio runtime cannot be initialized.
fn initialize_tokio_runtime(app_config: &AppConfig) -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .thread_name("tokio-rt")
        .worker_threads(app_config.tokio_runtime.worker_threads)
        .max_blocking_threads(app_config.tokio_runtime.max_blocking_threads)
        .enable_all()
        .build()
        .unwrap()
}

/// Asynchronously waits for an OS termination signal to trigger a graceful shutdown.
///
/// Listens for `Ctrl+C` (`SIGINT`) on all platforms, and additionally listens for
/// `SIGTERM` on Unix-like systems.
///
/// # Panics
///
/// Panics if the process fails to register the OS signal handlers.
async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c().await.expect("failed to listen Ctrl+C");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to listen SIGTERM")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
