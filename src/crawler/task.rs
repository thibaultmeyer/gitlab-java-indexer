use std::fmt::{Display, Formatter};

/// Represents a unit of work sent to the crawler worker loop.
pub enum CrawlerTask {
    IndexProject(IndexProjectTask),
}

/// Payload specifying the target GitLab project and Git reference to index.
pub struct IndexProjectTask {
    /// Unique identifier of the project to index.
    pub(crate) project_id: u64,

    /// Target Git reference (branch name, tag, or commit hash).
    pub(crate) git_ref: String,
}

impl Display for IndexProjectTask {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "IndexProjectTask(project_id={}, git_ref={})", self.project_id, self.git_ref)
    }
}
