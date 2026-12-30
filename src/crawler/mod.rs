mod parser;
pub mod task;

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::sync::mpsc::Sender;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info};

use crate::crawler::parser::java;
use crate::crawler::task::CrawlerTask;
use crate::gitlab_client::GitlabClientAsync;
use crate::index::model::SourceFileDoc;
use crate::index::{Indexer, Searcher};

/// Creates a background crawler worker and its associated task channel.
///
/// Sets up a bounded MPSC channel (capacity `1024`) for submitting [`CrawlerTask`] items
/// and returns a future representing the worker loop. The worker processes incoming tasks
/// sequentially until all senders are dropped or `cancellation_token` is triggered.
///
/// Errors encountered while processing an individual task are logged without terminating
/// the worker loop.
///
/// # Arguments
///
/// * `gitlab_client` - Shared asynchronous GitLab API client used to fetch repository data.
/// * `cancellation_token` - Token monitored to shut down the worker loop gracefully.
/// * `indexer` - Mutable search indexer instance owned by the worker to write documents.
/// * `searcher` - Shared search index reader used to check for existing documents.
///
/// # Returns
///
/// A tuple containing:
/// * A [`Sender<CrawlerTask>`] used by producers to enqueue indexing tasks.
/// * An `impl Future<Output = ()>` driving the worker loop, which should be spawned onto an async runtime.
pub fn create_crawler(
    gitlab_client: Arc<GitlabClientAsync>,
    cancellation_token: CancellationToken,
    mut indexer: Indexer,
    searcher: Arc<Searcher>,
) -> (Sender<CrawlerTask>, impl Future<Output = ()>) {
    // Pub/Sub channel
    let (channel_sender, mut channel_receiver) = mpsc::channel::<CrawlerTask>(1024);

    // Worker (sub)
    (channel_sender, async move {
        loop {
            tokio::select! {
                maybe_task = channel_receiver.recv() => {
                    if cancellation_token.is_cancelled() {
                        break;
                    }

                    match maybe_task {
                        Some(CrawlerTask::IndexProject(task)) => {
                            // Received a new task
                            if let Err(error) = index_project(
                                &searcher,
                                &mut indexer,
                                &cancellation_token,
                                &gitlab_client,
                                task.project_id,
                                task.git_ref).await {

                                error!(%error, "project indexation failed");
                            }
                        },
                        None => {
                            // All producers are done
                            break;
                        }
                    }
                }
                _ = cancellation_token.cancelled() => {
                    // Application is shutting down
                    break;
                },
                _ = sleep(Duration::from_millis(500)) => {
                    // Nothing to do here
                }
            }
        }
    })
}

/// Fetches and indexes all Java source files in a GitLab project at a given Git reference.
///
/// Iterates through the repository tree for `git_ref`, filtering for `.java` blobs:
/// * If a document matching `<project_id>:<file_path>:<blob_sha>` already exists in the
///   index, its `git_refs` list is updated to include `git_ref` without re-downloading the file.
/// * Otherwise, the raw file is fetched from GitLab, Java fully qualified class names (FQCNs)
///   are extracted, and a new [`SourceFileDoc`] is indexed.
///
/// Changes are committed to the [`Indexer`] in batches of 50 documents, with a final commit
/// at the end. If the operation completes without cancellation, `git_ref` is marked as scanned.
///
/// # Arguments
///
/// * `searcher` - Shared search index reader used to look up existing documents.
/// * `indexer` - Mutable search indexer used to add/update documents and commit changes.
/// * `cancellation_token` - Token checked between files to allow early abort.
/// * `gitlab_client` - Shared asynchronous GitLab API client.
/// * `project_id` - Numeric ID of the target GitLab project.
/// * `git_ref` - Branch name, tag name, or commit SHA to index.
///
/// # Errors
///
/// Returns an error if fetching the repository tree or raw file contents from GitLab fails,
/// or if committing changes to the [`Indexer`] fails.
async fn index_project(
    searcher: &Arc<Searcher>,
    indexer: &mut Indexer,
    cancellation_token: &CancellationToken,
    gitlab_client: &Arc<GitlabClientAsync>,
    project_id: u64,
    git_ref: String,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!(project_id, tag = &git_ref, "Indexing project");
    let mut indexed_doc_before_commit = 50;
    for tree_entry in gitlab_client.get_tree(cancellation_token, project_id, &git_ref).await? {
        if cancellation_token.is_cancelled() {
            break;
        }

        if tree_entry.is_blob() && tree_entry.path.ends_with(".java") {
            // Retrieve existing documents (if applicable)
            let document_id = format!("{}:{}:{}", project_id, tree_entry.path, tree_entry.id);
            if let Some(mut document) = searcher.find_source_file_doc_by_id(&document_id) {
                // Update existing document
                if !document.git_refs.contains(&git_ref) {
                    document.git_refs.push(git_ref.clone());
                    indexer.index_source_file_doc(&document);
                    debug!(project_id, tag = &git_ref, path = tree_entry.path, "Index updated");
                }
            } else {
                // New document
                let file_content = gitlab_client
                    .get_raw_file(cancellation_token, project_id, &git_ref, &tree_entry.path)
                    .await?;
                let fqcns = java::extract_all_fqcns(&file_content);
                let document = SourceFileDoc {
                    doc_id: document_id,
                    project_id,
                    blob_sha: tree_entry.id,
                    file_name: tree_entry.path.split("/").last().unwrap().to_owned(),
                    file_path: tree_entry.path.clone(),
                    file_content,
                    fqcns,
                    git_refs: vec![git_ref.to_owned()],
                };

                indexer.index_source_file_doc(&document);
                debug!(project_id, tag = &git_ref, path = tree_entry.path, "Index created");
            }

            indexed_doc_before_commit -= 1;
            if indexed_doc_before_commit <= 0 {
                // Intermediate commit
                indexer.commit()?;
                indexed_doc_before_commit = 50;
            }
        }
    }

    if !cancellation_token.is_cancelled() {
        // Mark git_ref as fully scanned
        indexer.mark_git_ref_as_scanned(project_id, &git_ref);
    }

    // Commit left uncommitted elements
    indexer.commit()?;

    Ok(())
}
