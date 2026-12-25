use std::sync::Arc;
use std::time::Duration;

use gitlab::api::projects::repository::tags::Tags;
use gitlab::api::{ApiError, AsyncClient, AsyncQuery, projects};
use gitlab::{GitlabBuilder, api};
use http::StatusCode;
use serde::Deserialize;
use tokio::time;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info};

use crate::config::CrawlerConfig;
use crate::index::model::SourceFileDoc;
use crate::index::{Indexer, Searcher};
use crate::parser::java;

/// Builds the periodic background task that crawls configured GitLab repositories and updates the search index.
///
/// # Arguments
///
/// * `crawler_config` — Configuration specifying the GitLab instance, authentication, and target projects.
/// * `cancellation_token` — Token used to gracefully stop the crawler loop when triggered.
/// * `indexer` — Mutable index writer used to persist parsed source files.
/// * `searcher` — Shared search index reader used to check existing documents and avoid redundant indexing.
///
/// # Panics
///
/// Panics if called outside Tokio runtime context, as [`time::interval`] requires an active timer driver.
pub fn create_crawler(
    crawler_config: CrawlerConfig,
    cancellation_token: CancellationToken,
    mut indexer: Indexer,
    searcher: Arc<Searcher>,
) -> impl Future<Output = ()> {
    let mut interval = time::interval(Duration::from_hours(12));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

    async move {
        loop {
            tokio::select! {
                _ = cancellation_token.cancelled() => {
                    break;
                }
                _ = interval.tick() => {
                    if let Err(error) = crawl(&searcher, &mut indexer, &cancellation_token, &crawler_config).await {
                        error!(%error, "Crawler run failed");
                    }
                }
            }
        }
    }
}

async fn crawl(
    searcher: &Arc<Searcher>,
    indexer: &mut Indexer,
    crawler_cancellation_token: &CancellationToken,
    crawler_config: &CrawlerConfig,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let client = GitlabBuilder::new(&crawler_config.gitlab_host, &crawler_config.gitlab_token)
        .build_async()
        .await?;

    let project_id = crawler_config.gitlab_project;

    let tag_endpoint = Tags::builder().project(project_id).build()?;
    let Some(tags): Option<Vec<TagEntry>> = query_with_rate_limit_async(
        &api::paged(tag_endpoint, api::Pagination::All),
        &client,
        crawler_cancellation_token,
    )
    .await?
    else {
        return Ok(());
    };

    for tag in tags {
        if crawler_cancellation_token.is_cancelled() {
            break;
        } else if searcher.is_git_ref_scanned(project_id, &tag.name) {
            continue;
        }

        let tree_endpoint = projects::repository::Tree::builder()
            .project(project_id)
            .ref_(&tag.name)
            .recursive(true)
            .build()?;

        // TODO: api::Pagination::All : iterate over each page
        info!("Indexing project {} ({})", project_id, tag.name);
        let Some(entries): Option<Vec<TreeEntry>> = query_with_rate_limit_async(
            &api::paged(tree_endpoint, api::Pagination::All),
            &client,
            crawler_cancellation_token,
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
                // Retrieve existing documents (if applicable)
                let document_id = format!("{}:{}:{}", project_id, entry.path, entry.id);
                if let Some(mut document) = searcher.find_source_file_doc_by_id(&document_id) {
                    // Update existing document
                    if !document.git_refs.contains(&tag.name) {
                        document.git_refs.push(tag.name.clone());
                        indexer.index_source_file_doc(&document);
                        debug!(project_id, tag = &tag.name, path = entry.path, "Index updated");
                    }
                } else {
                    // New document
                    let blob_endpoint = projects::repository::files::FileRaw::builder()
                        .project(project_id)
                        .ref_(&tag.name)
                        .file_path(&entry.path)
                        .build()?;

                    let Some(raw_bytes) = query_with_rate_limit_async(
                        &api::raw(blob_endpoint),
                        &client,
                        crawler_cancellation_token,
                    )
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
                    indexer.index_source_file_doc(&document);
                    debug!(project_id, tag = &tag.name, path = entry.path, "Index created");
                }

                indexed_doc_before_commit -= 1;
                if indexed_doc_before_commit <= 0 {
                    // Intermediate commit
                    indexer.commit()?;
                    indexed_doc_before_commit = 50;
                }
            }
        }

        if !crawler_cancellation_token.is_cancelled() {
            // Mark git_ref as fully scanned
            indexer.mark_git_ref_as_scanned(project_id, &tag.name);
        }

        // Commit left elements
        indexer.commit()?;
    }

    Ok(())
}

/// Represents a single item in a GitLab repository tree listing.
///
/// Deserialized from the GitLab Repository Trees API (`/projects/:id/repository/tree`).
#[derive(Debug, Deserialize)]
struct TreeEntry {
    /// The Git object SHA-1 hash for this entry (e.g., the `blob_sha` for files).
    id: String,

    /// Relative path of the file or directory within the repository
    /// (e.g., `"src/main/scala/utils/Helpers.scala"`).
    path: String,

    /// The Git object type: `"blob"` for files, `"tree"` for directories,
    /// or `"commit"` for submodules.
    #[serde(rename = "type")]
    entry_type: String,
}

/// Represents a Git tag returned by the GitLab Tags API.
#[derive(Debug, Deserialize)]
struct TagEntry {
    /// The name of the Git tag (e.g., `"v1.0.0"`).
    name: String,
}

/// Executes an asynchronous GitLab API query with automatic rate-limit retries and cancellation support.
///
/// Retries up to 3 times using linear backoff (`30s`, `60s`, `90s`) when the server responds with
/// `429 Too Many Requests`. Both the network request and the backoff sleep are interruptible via
/// `crawler_cancellation_token`.
///
/// # Arguments
///
/// * `endpoint` — The GitLab API endpoint to execute.
/// * `client` — The asynchronous GitLab client used to perform the request.
/// * `crawler_cancellation_token` — Token used to abort the request or retry delay early.
///
/// # Returns
///
/// * `Ok(Some(T))` — The deserialized API response if the request succeeded.
/// * `Ok(None)` — If execution was aborted because `crawler_cancellation_token` was triggered.
/// * `Err(ApiError)` — If a non-retriable error occurred or the maximum number of retries was exceeded.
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
        let Some(result) =
            run_until_cancelled(crawler_cancellation_token, endpoint.query_async(client)).await
        else {
            return Ok(None);
        };

        match result {
            Ok(res) => return Ok(Some(res)),
            Err(ApiError::GitlabService { status: StatusCode::TOO_MANY_REQUESTS, .. })
                if attempts < max_retries =>
            {
                attempts += 1;
                let wait_secs = 30 * attempts as u64;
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

/// Races a [`Future`] against a [`CancellationToken`], prioritizing cancellation if both are ready.
///
/// # Arguments
///
/// * `cancellation_token` — Token monitored to abort execution early.
/// * `future` — The asynchronous operation to drive to completion.
///
/// # Returns
///
/// * `Some(T)` — The output of `future` if it completed before cancellation.
/// * `None` — If `cancellation_token` was triggered first.
async fn run_until_cancelled<T>(
    cancellation_token: &CancellationToken,
    future: impl Future<Output = T>,
) -> Option<T> {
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
