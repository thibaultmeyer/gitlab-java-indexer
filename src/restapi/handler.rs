use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use http::StatusCode;
use serde::Deserialize;
use tokio::sync::mpsc::Sender;

use crate::crawler::task::{CrawlerTask, IndexProjectTask};
use crate::index::Searcher;

/// Represents the JSON payload sent by a GitLab tag push webhook event.
#[derive(Deserialize, Debug)]
pub struct GitlabTagEventPayload {
    /// The full Git reference name (e.g., `refs/tags/v1.0.0`).
    #[serde(rename = "ref")]
    git_ref: String,

    /// The unique identifier of the GitLab project.
    project_id: u64,
}

/// Handles incoming GitLab tag webhook requests.
///
/// Extracts the project ID and Git reference from the payload, dispatches an
/// [`IndexProjectTask`] to the background crawler channel, and immediately
/// responds with [`StatusCode::ACCEPTED`] (`202`).
///
/// # Note
/// Any channel send errors (e.g., if the receiver has been dropped) are currently
/// ignored so the webhook always acknowledges receipt.
pub async fn gitlab_web_hook_tags(
    State(channel_sender): State<Sender<CrawlerTask>>,
    Json(payload): Json<GitlabTagEventPayload>,
) -> StatusCode {
    let _ = channel_sender
        .send(CrawlerTask::IndexProject(IndexProjectTask {
            project_id: payload.project_id,
            git_ref: payload.git_ref,
        }))
        .await;

    StatusCode::ACCEPTED
}

/// Search parameters for looking up a Java class in a Git ref.
#[derive(Deserialize, Debug)]
pub struct SearchJavaClassPayload {
    /// Fully qualified name of the Java type to find.
    fqcn: String,
    /// Branch or tag in which to search.
    git_ref: String,
}

/// Axum HTTP handler that retrieves the source code of a Java class.
///
/// # Responses
///
/// * `200 OK` — Returns the raw source file content as plain text if a matching class is found.
/// * `404 Not Found` — Returns a descriptive error message if no matching class exists for the given reference.
pub async fn search_document_handler(
    State(searcher): State<Arc<Searcher>>,
    Json(payload): Json<SearchJavaClassPayload>,
) -> (StatusCode, String) {
    let source_docs = searcher.find_source_file_doc_by_fqcn_and_git_ref(&payload.fqcn, &payload.git_ref);
    if let Some(source_doc) = source_docs.into_iter().next() {
        return (StatusCode::OK, source_doc.file_content);
    }

    (StatusCode::NOT_FOUND, format!("{} for git_ref={} does not exist", payload.fqcn, payload.git_ref))
}
