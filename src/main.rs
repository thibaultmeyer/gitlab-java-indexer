pub(crate) mod config;
pub(crate) mod crawler;
pub(crate) mod index;
pub(crate) mod parser;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use gitlab::api::projects::repository::tags::Tags;
use gitlab::api::{ApiError, AsyncClient, AsyncQuery, projects};
use gitlab::{GitlabBuilder, api};
use http::StatusCode;
use serde::Deserialize;
use tantivy::directory::MmapDirectory;
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, doc};
use tokio::time::MissedTickBehavior;
use tokio::{signal, time};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info};
use tracing_subscriber::{EnvFilter, fmt};

use crate::config::AppConfig;
use crate::index::model::SourceFileDoc;
use crate::index::reader::{exists_by_git_ref, find_document_by_fqcn_and_git_ref, find_document_by_id};
use crate::index::schema::{IndexFields, build_index_schema};
use crate::index::writer::{add_or_replace_document, add_or_replace_git_ref};
use crate::parser::java;

/// Initializes the application and starts its asynchronous runtime.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    initialize_tracing();
    info!("Initializing application");

    let app_config = AppConfig::new()?;
    let tokio_runtime = initialize_tokio_runtime(&app_config);

    tokio_runtime.block_on(main_async(app_config))
}

/// Shared state made available to HTTP request handlers.
#[derive(Clone)]
struct AppState {
    index_reader: Arc<IndexReader>,
    fields: Arc<IndexFields>,
}

/// Asynchronous runtime.
async fn main_async(app_config: AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    // Create the Tantivy index.
    let (schema, fields) = build_index_schema();
    let path = Path::new(&app_config.index.data_path);
    let dir = MmapDirectory::open(path)?;
    let index = Index::open_or_create(dir, schema)?;
    let fields = Arc::new(fields);

    // Handle application shutdown signals.
    let cancellation_token = CancellationToken::new();
    let shutdown_cancellation_token = cancellation_token.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        info!("Shutdown signal received, shutting down...");
        shutdown_cancellation_token.cancel();
    });

    // Start the crawler.
    let index_reader = Arc::new(
        index
            .reader_builder()
            .reload_policy(ReloadPolicy::OnCommitWithDelay)
            .try_into()?,
    );
    let mut index_writer = index.writer(app_config.index.writer_memory_budget_in_bytes)?;
    let crawler_cancellation_token = cancellation_token.clone();
    let s = fields.clone();
    let d = index_reader.clone();
    let crawler_task = tokio::spawn(async move {
        let mut interval = time::interval(Duration::from_hours(12));
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                _ = crawler_cancellation_token.cancelled() => {
                    break;
                }
                _ = interval.tick() => {
                    if let Err(error) = crawl(&d, &mut index_writer, &s, &crawler_cancellation_token).await {
                        error!(%error, "Crawler run failed");
                    }
                }
            }
        }
    });

    // Start the HTTP server.
    let app_state = AppState { index_reader, fields };

    let http_config = app_config.http;
    let http_cancellation_token = cancellation_token.clone();
    let http_task = tokio::spawn(async move {
        // Register routes.
        let router = Router::new()
            .route("/api/v1/search", post(search_document_handler))
            .with_state(app_state);
        // TODO: Add more routes.

        let listener = tokio::net::TcpListener::bind(format!("{}:{}", http_config.host, http_config.port))
            .await
            .unwrap();
        info!("Listening on: {}", listener.local_addr().unwrap());

        axum::serve(listener, router)
            .with_graceful_shutdown(http_cancellation_token.cancelled_owned())
            .await
            .unwrap()
    });

    // Wait for both tasks to finish.
    let (crawler_res, http_res) = tokio::join!(crawler_task, http_task);
    http_res?;
    crawler_res?;

    // Exit successfully.
    Ok(())
}

async fn crawl(
    index_reader: &IndexReader,
    index_writer: &mut IndexWriter,
    fields: &IndexFields,
    crawler_cancellation_token: &CancellationToken,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let gitlab_token = "glpat-iKGdg1itPIo43pwRigR11mM6MQpvOjEKdToyaGplDg.01.1604c744j";
    let client = GitlabBuilder::new("gitlab.com", gitlab_token).build_async().await?;

    let project_id = 90636983;

    let tag_endpoint = Tags::builder().project(project_id).build()?;
    let Some(tags): Option<Vec<TagEntry>> = query_with_rate_limit_async(
        &api::paged(tag_endpoint, api::Pagination::All),
        &client,
        &crawler_cancellation_token,
    )
    .await?
    else {
        return Ok(());
    };

    for tag in tags {
        if crawler_cancellation_token.is_cancelled() {
            break;
        } else if exists_by_git_ref(&index_reader, &fields, &tag.name) {
            continue;
        }

        let tree_endpoint = projects::repository::Tree::builder()
            .project(project_id)
            .ref_(&tag.name)
            .recursive(true)
            .build()?;

        // TODO: api::Pagination::All c'est pourri, il faut faire des page de 100 éléments et itérer dessus
        info!("Indexing project {} ({})", project_id, tag.name);
        let Some(entries): Option<Vec<TreeEntry>> = query_with_rate_limit_async(
            &api::paged(tree_endpoint, api::Pagination::All),
            &client,
            &crawler_cancellation_token,
        )
        .await?
        else {
            return Ok(());
        };

        let mut indexed_doc_before_commit = 50;
        for entry in entries {
            if crawler_cancellation_token.is_cancelled() {
                break;
            }

            if entry.entry_type.eq("blob") && entry.path.ends_with(".java") {
                // Extraction de tous les fqcns

                // Récupération d'un document existant (s'il existe)
                let document_id = format!("{}:{}:{}", project_id, entry.path, entry.id);
                if let Some(mut document) = find_document_by_id(&index_reader, &fields, &document_id) {
                    // Mise à jour du document existant
                    if !document.git_refs.contains(&tag.name) {
                        document.git_refs.push(tag.name.clone());
                        add_or_replace_document(&index_writer, &fields, &document);
                        debug!(project_id, tag = &tag.name, path = entry.path, "Index updated");
                    }
                } else {
                    // Nouveau document
                    // Récupération du fichier sur GitLab
                    let blob_endpoint = projects::repository::files::FileRaw::builder()
                        .project(project_id)
                        .ref_(&tag.name)
                        .file_path(&entry.path)
                        .build()?;

                    let Some(raw_bytes) =
                        query_with_rate_limit_async(&api::raw(blob_endpoint), &client, &crawler_cancellation_token)
                            .await?
                    else {
                        return Ok(());
                    };
                    let content = String::from_utf8_lossy(&raw_bytes);

                    let fqcns = java::extract_all(&content);
                    let document = SourceFileDoc {
                        doc_id: document_id,
                        project_id,
                        blob_sha: entry.id,
                        file_name: entry.path.split("/").last().unwrap().to_owned(),
                        file_path: entry.path.clone(),
                        file_content: content.to_string(),
                        fqcns,
                        git_refs: vec![tag.name.to_owned()],
                    };
                    add_or_replace_document(&index_writer, &fields, &document);
                    debug!(project_id, tag = &tag.name, path = entry.path, "Index created");
                }

                indexed_doc_before_commit -= 1;
                if indexed_doc_before_commit <= 0 {
                    // Valider (commit) les ajouts pour les rendre visibles à la recherche
                    index_writer.commit()?;
                    indexed_doc_before_commit = 50;
                }
            }
        }

        if !crawler_cancellation_token.is_cancelled() {
            // Marque la git_ref comme indexée
            add_or_replace_git_ref(&index_writer, &fields, &tag.name);
        }

        // Valider (commit) les ajouts pour les rendre visibles à la recherche
        index_writer.commit()?;
    }

    Ok(())
}

#[derive(Debug, Deserialize)]
struct TreeEntry {
    id: String,   // C'est le blob_sha !
    path: String, // Ex: "src/main/scala/utils/Helpers.scala"
    #[serde(rename = "type")]
    entry_type: String, // "blob" (fichier) ou "tree" (dossier)
}

#[derive(Debug, Deserialize)]
struct TagEntry {
    name: String,
}

/// Initializes tracing using the default filter or the `RUST_LOG` environment variable.
fn initialize_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).with_target(false).init();
}

/// Builds a Tokio runtime using the configured thread limits.
fn initialize_tokio_runtime(app_config: &AppConfig) -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .thread_name("tokio-rt")
        .worker_threads(app_config.tokio_runtime.worker_threads)
        .max_blocking_threads(app_config.tokio_runtime.max_blocking_threads)
        .enable_all()
        .build()
        .unwrap()
}

/// Waits for Ctrl+C or, on Unix, a SIGTERM signal.
async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c().await.expect("Can't listen for Ctrl+C");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("Can't listen for SIGTERM")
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

/// Search parameters for looking up a Java class in a Git ref.
#[derive(Deserialize, Debug)]
struct SearchJavaClassPayload {
    /// Fully qualified name of the Java type to find.
    fqcn: String,
    /// Branch or tag in which to search.
    git_ref: String,
}

/// Returns the source code for the requested class, or a not-found response.
async fn search_document_handler(
    State(state): State<AppState>,
    Json(request): Json<SearchJavaClassPayload>,
) -> (StatusCode, String) {
    let source_docs =
        find_document_by_fqcn_and_git_ref(&state.index_reader, &state.fields, &request.fqcn, &request.git_ref);

    for source_doc in source_docs {
        return (StatusCode::OK, source_doc.file_content);
    }

    (StatusCode::NOT_FOUND, format!("{} for git_ref={} does not exist", request.fqcn, request.git_ref))
}

async fn query_with_rate_limit_async<E, T, C>(
    endpoint: &E,
    client: &C,
    crawler_cancellation_token: &CancellationToken,
) -> Result<Option<T>, ApiError<C::Error>>
where
    E: AsyncQuery<T, C> + Sync,
    C: AsyncClient + Sync,
    T: Send,
{
    let max_retries = 3;
    let mut attempts = 0;

    loop {
        let Some(result) = run_until_cancelled(crawler_cancellation_token, endpoint.query_async(client)).await else {
            return Ok(None);
        };

        match result {
            Ok(res) => return Ok(Some(res)),
            Err(ApiError::GitlabService { status: StatusCode::TOO_MANY_REQUESTS, .. }) if attempts < max_retries => {
                attempts += 1;
                let wait_secs = 60 * attempts as u64;
                debug!("GitLab rate limit reached. Retrying in {wait_secs}s ({attempts}/{max_retries})...");
                let retry_delay = time::sleep(Duration::from_secs(wait_secs));
                if run_until_cancelled(crawler_cancellation_token, retry_delay).await.is_none() {
                    return Ok(None);
                }
            }
            Err(err) => return Err(err),
        }
    }
}

async fn run_until_cancelled<T>(cancellation_token: &CancellationToken, future: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        _ = cancellation_token.cancelled() => None,
        result = future => Some(result),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancellation_interrupts_pending_operation() {
        let cancellation_token = CancellationToken::new();
        let token_to_cancel = cancellation_token.clone();
        tokio::spawn(async move {
            tokio::task::yield_now().await;
            token_to_cancel.cancel();
        });

        let result = run_until_cancelled(&cancellation_token, std::future::pending::<()>()).await;

        assert!(result.is_none());
    }

    #[tokio::test]
    async fn operation_result_is_returned_when_not_cancelled() {
        let cancellation_token = CancellationToken::new();

        let result = run_until_cancelled(&cancellation_token, async { 42 }).await;

        assert_eq!(result, Some(42));
    }
}
