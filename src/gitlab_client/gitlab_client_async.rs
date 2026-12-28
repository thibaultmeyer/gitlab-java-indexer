use std::time::Duration;

use gitlab::api::projects::Projects;
use gitlab::api::projects::repository::tags::Tags;
use gitlab::api::{ApiError, AsyncClient, AsyncQuery, projects};
use gitlab::{AsyncGitlab, GitlabBuilder, api};
use http::StatusCode;
use tokio::time;
use tokio_util::sync::CancellationToken;
use tracing::debug;

use crate::gitlab_client::entity::{ProjectEntry, TagEntry, TreeEntry};

/// Asynchronous wrapper around the GitLab API client.
///
/// Provides high-level, rate-limit-aware methods to query repository metadata
/// and file contents while supporting cooperative cancellation.
pub struct GitlabClientAsync {
    client: AsyncGitlab,
}

impl GitlabClientAsync {
    /// Creates a new [`GitlabClientAsync`] instance.
    ///
    /// # Arguments
    ///
    /// * `host` - The GitLab instance hostname (e.g., `"gitlab.com"`).
    /// * `token` - Personal or project access token used for authentication.
    ///
    /// # Panics
    ///
    /// Panics if the underlying [`GitlabBuilder`] fails to initialize the client
    /// (for example, due to an invalid host URL or TLS configuration error).
    pub async fn new(host: &str, token: &str) -> Self {
        let client = GitlabBuilder::new(host, token).build_async().await.unwrap();
        GitlabClientAsync { client }
    }

    /// Retrieves the numeric IDs of all non-archived GitLab projects the authenticated user is a member of.
    ///
    /// Automatically handles pagination to collect every matching project across all pages.
    ///
    /// # Arguments
    ///
    /// * `cancellation_token` - Token used to abort the request if cancellation is requested.
    ///
    /// # Errors
    ///
    /// Returns an error if the projects endpoint cannot be built, if the network or GitLab API
    /// request fails, or if the query fails to return results without being cancelled.
    pub async fn find_all_project_ids(
        &self,
        cancellation_token: &CancellationToken,
    ) -> Result<Vec<u64>, Box<dyn std::error::Error + Send + Sync>> {
        let project_endpoint = Projects::builder().archived(false).membership(true).build()?;
        let Some(project_entries): Option<Vec<ProjectEntry>> = query_with_rate_limit_async(
            &api::paged(project_endpoint, api::Pagination::All),
            &self.client,
            cancellation_token,
        )
        .await?
        else {
            if cancellation_token.is_cancelled() {
                // Not an error, just return empty result
                return Ok(Vec::new());
            }
            return Err("failed to fetch project ids".into());
        };

        Ok(project_entries.into_iter().map(|p| p.id).collect())
    }

    /// Retrieves all tag names for a given GitLab project.
    ///
    /// Automatically handles pagination to collect every tag across all pages.
    ///
    /// # Arguments
    ///
    /// * `cancellation_token` - Token used to abort the request if cancellation is requested.
    /// * `project_id` - Numeric ID of the target GitLab project.
    ///
    /// # Errors
    ///
    /// Returns an error if the API endpoint cannot be built, if the network or GitLab API
    /// request fails, or if the operation is cancelled before completing.
    pub async fn find_all_tags(
        &self,
        cancellation_token: &CancellationToken,
        project_id: u64,
    ) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
        let tag_endpoint = Tags::builder().project(project_id).build()?;
        let Some(tag_entries): Option<Vec<TagEntry>> = query_with_rate_limit_async(
            &api::paged(tag_endpoint, api::Pagination::All),
            &self.client,
            cancellation_token,
        )
        .await?
        else {
            if cancellation_token.is_cancelled() {
                // Not an error, just return empty result
                return Ok(Vec::new());
            }
            return Err(format!("failed to fetch tags for project '{}'", project_id).into());
        };

        Ok(tag_entries.into_iter().map(|t| t.name).collect())
    }

    /// Recursively retrieves the full repository tree for a project at a specific Git reference.
    ///
    /// Automatically handles pagination to return all entries, including files (`"blob"`),
    /// directories (`"tree"`), and submodules (`"commit"`).
    ///
    /// # Arguments
    ///
    /// * `cancellation_token` - Token used to abort the request if cancellation is requested.
    /// * `project_id` - Numeric ID of the target GitLab project.
    /// * `git_ref` - Branch name, tag name, or commit SHA to inspect.
    ///
    /// # Errors
    ///
    /// Returns an error if the tree endpoint cannot be built, if the GitLab API request
    /// fails, or if the operation is cancelled before completing.
    pub async fn get_tree(
        &self,
        cancellation_token: &CancellationToken,
        project_id: u64,
        git_ref: &str,
    ) -> Result<Vec<TreeEntry>, Box<dyn std::error::Error + Send + Sync>> {
        let tree_endpoint = projects::repository::Tree::builder()
            .project(project_id)
            .ref_(git_ref)
            .recursive(true)
            .build()?;

        let Some(entries): Option<Vec<TreeEntry>> = query_with_rate_limit_async(
            &api::paged(tree_endpoint, api::Pagination::All),
            &self.client,
            cancellation_token,
        )
        .await?
        else {
            if cancellation_token.is_cancelled() {
                // Not an error, just return empty result
                return Ok(Vec::new());
            }

            return Err(format!(
                "failed to fetch all blob paths for project '{}' (ref='{}')",
                project_id, git_ref
            )
            .into());
        };

        Ok(entries)
    }

    /// Fetches the raw text content of a single file from a repository.
    ///
    /// Any invalid UTF-8 sequences in the raw file bytes are replaced with the
    /// Unicode replacement character (`U+FFFD`).
    ///
    /// # Arguments
    ///
    /// * `cancellation_token` - Token used to abort the request if cancellation is requested.
    /// * `project_id` - Numeric ID of the target GitLab project.
    /// * `git_ref` - Branch name, tag name, or commit SHA containing the file.
    /// * `file_path` - Path to the file relative to the repository root.
    ///
    /// # Errors
    ///
    /// Returns an error if the file endpoint cannot be built, if the file does not exist
    /// or cannot be fetched from GitLab, or if the operation is cancelled.
    pub async fn get_raw_file(
        &self,
        cancellation_token: &CancellationToken,
        project_id: u64,
        git_ref: &str,
        file_path: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let blob_endpoint = projects::repository::files::FileRaw::builder()
            .project(project_id)
            .ref_(git_ref)
            .file_path(file_path)
            .build()?;

        let Some(raw_bytes) =
            query_with_rate_limit_async(&api::raw(blob_endpoint), &self.client, cancellation_token).await?
        else {
            if cancellation_token.is_cancelled() {
                // Not an error, just return empty result
                return Ok(String::new());
            }

            return Err(format!(
                "failed to fetch raw file '{}' for project '{}' (ref='{}')",
                file_path, project_id, git_ref
            )
            .into());
        };

        Ok(String::from_utf8_lossy(&raw_bytes).to_string())
    }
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
