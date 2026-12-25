use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use http::StatusCode;
use serde::Deserialize;

use crate::index::Searcher;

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
    Json(request): Json<SearchJavaClassPayload>,
) -> (StatusCode, String) {
    let source_docs = searcher.find_source_file_doc_by_fqcn_and_git_ref(&request.fqcn, &request.git_ref);
    if let Some(source_doc) = source_docs.into_iter().next() {
        return (StatusCode::OK, source_doc.file_content);
    }

    (StatusCode::NOT_FOUND, format!("{} for git_ref={} does not exist", request.fqcn, request.git_ref))
}
