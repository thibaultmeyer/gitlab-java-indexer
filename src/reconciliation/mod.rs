use std::sync::Arc;

use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;
use tracing::error;

use crate::crawler::task::{CrawlerTask, IndexProjectTask};
use crate::gitlab_client::GitlabClientAsync;
use crate::index::Searcher;

/// Reconciles unscanned Git tags for a project and enqueues indexing tasks.
///
/// Fetches all tags for the specified GitLab project and checks whether each tag
/// has already been indexed by the [`Searcher`]. Any tag not yet scanned is
/// dispatched as a [`CrawlerTask::IndexProject`] message through `channel_sender`.
///
/// If fetching tags fails (and was not cancelled), the error is logged and the
/// function returns early without dispatching any tasks. The loop also stops
/// early if `cancellation_token` is triggered.
///
/// # Arguments
///
/// * `gitlab_client` - Shared asynchronous GitLab API client used to fetch project tags.
/// * `cancellation_token` - Token monitored to abort the reconciliation loop gracefully.
/// * `searcher` - Shared search index interface used to check if a Git reference is already indexed.
/// * `channel_sender` - Async channel sender used to enqueue new indexing tasks.
/// * `project_id` - Numeric ID of the target GitLab project.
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
    project_id: u64,
) {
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
