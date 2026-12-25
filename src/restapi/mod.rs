use std::sync::Arc;

use axum::Router;
use axum::routing::post;
use tokio_util::sync::CancellationToken;
use tracing::info;

use crate::config::HttpConfig;
use crate::index::Searcher;

mod handler;

/// Builds and configures the HTTP server future with all application routes and graceful shutdown.
///
/// # Arguments
///
/// * `http_config` — Network configuration specifying the host and port to bind to.
/// * `cancellation_token` — Token used to trigger a graceful shutdown of the server.
/// * `searcher` — Shared search index instance injected into route handlers as application state.
///
/// # Panics
///
/// Panics if the TCP listener fails to bind to the configured address or if the Axum server
/// encounters a fatal error while running.
pub fn create_http_server(
    http_config: HttpConfig,
    cancellation_token: CancellationToken,
    searcher: Arc<Searcher>,
) -> impl Future<Output = ()> {
    // Registering all routes
    let router = Router::new()
        .route("/api/v1/search", post(handler::search_document_handler))
        .with_state(searcher);

    async move {
        // Creating TCP listener
        let listener = tokio::net::TcpListener::bind(format!("{}:{}", http_config.host, http_config.port))
            .await
            .unwrap();
        info!("Listening on: {}", listener.local_addr().unwrap());

        // Start Axum HTTP server
        axum::serve(listener, router)
            .with_graceful_shutdown(cancellation_token.cancelled_owned())
            .await
            .unwrap();
    }
}
