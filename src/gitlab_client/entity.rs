use serde::Deserialize;

/// Represents a single project returned by the GitLab Projects API.
#[derive(Debug, Deserialize)]
pub struct ProjectEntry {
    /// The unique ID of the project.
    pub id: u64,
}

/// Represents a Git tag returned by the GitLab Tags API.
#[derive(Debug, Deserialize)]
pub struct TagEntry {
    /// The name of the Git tag (e.g., `"v1.0.0"`).
    pub name: String,
}

/// Represents a single item in a GitLab repository tree listing.
#[derive(Debug, Deserialize)]
pub struct TreeEntry {
    /// The Git object SHA-1 hash for this entry (e.g., the `blob_sha` for files).
    pub id: String,

    /// Relative path of the file or directory within the repository
    /// (e.g., `"src/main/scala/utils/Helpers.scala"`).
    pub path: String,

    /// The Git object type: `"blob"` for files, `"tree"` for directories,
    /// or `"commit"` for submodules.
    #[serde(rename = "type")]
    pub entry_type: String,
}

impl TreeEntry {
    /// Returns `true` if this entry represents a file (`"blob"`).
    pub fn is_blob(&self) -> bool {
        self.entry_type.eq("blob")
    }
}
