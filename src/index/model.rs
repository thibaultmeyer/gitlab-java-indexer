use serde::{Deserialize, Serialize};
use tantivy::TantivyDocument;
use tantivy::schema::Value;

use crate::index::schema::IndexFields;

/// Source file metadata and content stored in the search index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFileDoc {
    /// Unique deduplication key in the form `{project_id}:{file_path}:{blob_sha}`.
    /// Used as the primary key when replacing documents in the index.
    pub doc_id: String,

    /// Numeric GitLab project ID (e.g., `142`).
    pub project_id: u64,

    /// Git checksum of the file contents.
    pub blob_sha: String,

    /// Full path of the file within the repository.
    pub file_path: String,

    /// File name, used as a fallback for anonymous Scala classes.
    pub file_name: String,

    /// Contents of the source file.
    pub file_content: String,

    /// Fully qualified names (package plus class/object/trait) declared in this file.
    /// Multiple values are supported because a Scala file can declare several types.
    /// FQCN means Fully Qualified Class Name.
    pub fqcns: Vec<String>,

    /// Branches and tags that point to this exact version of the file.
    pub git_refs: Vec<String>,
}

impl SourceFileDoc {
    /// Reconstructs a [`SourceFileDoc`] from a retrieved [`TantivyDocument`].
    ///
    /// # Arguments
    ///
    /// * `doc` - The raw Tantivy document fetched from the index.
    /// * `fields` - The schema field definitions used to extract each field value.
    ///
    /// # Returns
    ///
    /// `Some(SourceFileDoc)` if all required single-valued fields are present with their
    /// expected types, or `None` if any required field is missing or malformed.
    pub fn from_tantivy_doc(doc: &TantivyDocument, fields: &IndexFields) -> Option<Self> {
        Some(Self {
            doc_id: doc.get_first(fields.doc_id)?.as_str()?.to_string(),
            project_id: doc.get_first(fields.project_id)?.as_u64()?,
            blob_sha: doc.get_first(fields.blob_sha)?.as_str()?.to_string(),
            file_path: doc.get_first(fields.file_path)?.as_str()?.to_string(),
            file_name: doc.get_first(fields.file_name)?.as_str()?.to_string(),
            file_content: doc.get_first(fields.file_content)?.as_str()?.to_string(),

            // Read all values added for these multivalued fields.
            fqcns: doc.get_all(fields.fqcns).filter_map(|v| v.as_str().map(String::from)).collect(),
            git_refs: doc
                .get_all(fields.git_refs)
                .filter_map(|v| v.as_str().map(String::from))
                .collect(),
        })
    }

    /// Serializes this [`SourceFileDoc`] into a [`TantivyDocument`] ready for indexing.
    ///
    /// # Arguments
    ///
    /// * `fields` - The schema field definitions used to map struct attributes to index fields.
    ///
    /// # Returns
    ///
    /// A populated [`TantivyDocument`] containing both single-valued and multivalued fields.
    pub fn to_tantivy_doc(&self, fields: &IndexFields) -> TantivyDocument {
        // 1. Create an empty document.
        let mut doc = TantivyDocument::default();

        // 2. Add the single-valued fields.
        doc.add_text(fields.doc_id, &self.doc_id);
        doc.add_u64(fields.project_id, self.project_id);
        doc.add_text(fields.blob_sha, &self.blob_sha);
        doc.add_text(fields.file_path, &self.file_path);
        doc.add_text(fields.file_name, &self.file_name);
        doc.add_text(fields.file_content, &self.file_content);

        // 3. Add each value in the multivalued fields.
        for fqcn in &self.fqcns {
            doc.add_text(fields.fqcns, fqcn);
        }

        for git_ref in &self.git_refs {
            doc.add_text(fields.git_refs, git_ref);
        }

        doc
    }
}
