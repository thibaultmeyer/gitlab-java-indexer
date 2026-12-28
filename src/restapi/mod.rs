use std::sync::Arc;

use axum::Router;
use axum::routing::post;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;
use tracing::info;

use crate::config::HttpConfig;
use crate::crawler::task::CrawlerTask;
use crate::index::Searcher;

mod handler;

/// Builds and configures the HTTP server future with all application routes and graceful shutdown.
///
/// # Arguments
///
/// * `http_config` — Network configuration specifying the host and port to bind to.
/// * `cancellation_token` — Token used to trigger a graceful shutdown of the server.
/// * `searcher` — Shared search index instance injected into route handlers as application state.
/// * `channel_sender` — Channel sender to dispatch [`CrawlerTask`] jobs to the background worker.
///
/// # Panics
///
/// Panics if the TCP listener fails to bind to the configured address or if the Axum server
/// encounters a fatal error while running.
pub fn create_http_server(
    http_config: HttpConfig,
    cancellation_token: CancellationToken,
    searcher: Arc<Searcher>,
    channel_sender: Sender<CrawlerTask>,
) -> impl Future<Output = ()> {
    // Registering all routes
    let router_searcher = Router::new()
        .route("/api/v1/search", post(handler::search_document_handler))
        .with_state(searcher);

    let router_channel_sender = Router::new()
        .route("/webhooks/gitlab/tag-events", post(handler::gitlab_web_hook_tags))
        .with_state(channel_sender);

    let router = Router::new().merge(router_searcher).merge(router_channel_sender);

    async move {
        // Creating TCP listener
        let listener = tokio::net::TcpListener::bind(format!("{}:{}", http_config.host, http_config.port))
            .await
            .unwrap();
        info!(bind_http = %listener.local_addr().unwrap(), "HTTP server is ready to serve");

        // Start Axum HTTP server
        axum::serve(listener, router)
            .with_graceful_shutdown(cancellation_token.cancelled_owned())
            .await
            .unwrap();
    }
}
