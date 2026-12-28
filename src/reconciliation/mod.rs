use std::sync::Arc;

use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;
use tracing::error;

use crate::crawler::task::{CrawlerTask, IndexProjectTask};
use crate::gitlab_client::GitlabClientAsync;
use crate::index::Searcher;

/// Reconciles unscanned Git tags across all GitLab projects and enqueues indexing tasks.
///
/// Fetches all accessible project IDs from GitLab, retrieves the tags for each
/// project, and checks whether each tag has already been indexed by the [`Searcher`].
/// Any tag not yet scanned is dispatched as a [`CrawlerTask::IndexProject`] message
/// through `channel_sender`.
///
/// If fetching project IDs or a project's tags fails (and was not cancelled),
/// the error is logged and the function returns early, aborting the reconciliation
/// for any remaining projects. The inner tag loop also stops early if
/// `cancellation_token` is triggered.
///
/// # Arguments
///
/// * `gitlab_client` - Shared asynchronous GitLab API client used to fetch project IDs and tags.
/// * `cancellation_token` - Token monitored to abort the reconciliation process gracefully.
/// * `searcher` - Shared search index interface used to check if a Git reference is already indexed.
/// * `channel_sender` - Async channel sender used to enqueue new indexing tasks.
///
/// # Panics
///
/// Panics if `channel_sender` fails to send a task because the receiving end of
/// the channel has been closed.
pub async fn create_reconciliation(
    gitlab_client: Arc<GitlabClientAsync>,
    cancellation_token: CancellationToken,
    searcher: Arc<Searcher>,
    channel_sender: Sender<CrawlerTask>,
) {
    let project_ids = match gitlab_client.find_all_project_ids(&cancellation_token).await {
        Ok(project_ids) => project_ids,
        Err(err) => {
            if !cancellation_token.is_cancelled() {
                error!(error = %err, "failed to fetch project ids");
            }
            return;
        }
    };

    for project_id in project_ids {
        let tags = match gitlab_client.find_all_tags(&cancellation_token, project_id).await {
            Ok(tags) => tags,
            Err(err) => {
                if !cancellation_token.is_cancelled() {
                    error!(project_id, error = %err, "failed to fetch tags for project");
                }
                return;
            }
        };

        for tag in tags {
            if cancellation_token.is_cancelled() {
                break;
            } else if searcher.is_git_ref_indexed(project_id, &tag) {
                continue;
            }

            channel_sender
                .send(CrawlerTask::IndexProject(IndexProjectTask { project_id, git_ref: tag.to_owned() }))
                .await
                .unwrap()
        }
    }
}
