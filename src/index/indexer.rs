use tantivy::{IndexWriter, Opstamp, TantivyError, Term, doc};

use crate::index::model::SourceFileDoc;
use crate::index::schema::IndexFields;

/// Manages document indexing operations against a Tantivy index, including
/// adding source file documents and tracking scanned Git references.
pub struct Indexer {
    fields: IndexFields,
    // If used by multiple threads: Mutex<IndexWriter> + self.index_writer.lock()?.xxxx()
    index_writer: IndexWriter,
}

impl Indexer {
    /// Creates a new `Indexer` instance.
    ///
    /// # Arguments
    ///
    /// * `fields` - The schema field definitions used to serialize documents and construct terms.
    /// * `index_writer` - The Tantivy writer used to add and delete documents in the index.
    pub fn new(fields: IndexFields, index_writer: IndexWriter) -> Self {
        Self { fields, index_writer }
    }

    /// Commits all pending additions and deletions to the Tantivy index, making them
    /// visible to index readers.
    ///
    /// # Returns
    ///
    /// The operation stamp (`u64`) representing the commit sequence number in Tantivy.
    ///
    /// # Panics
    ///
    /// Panics if committing changes to the underlying `IndexWriter` fails.
    pub fn commit(&mut self) -> Result<Opstamp, TantivyError> {
        self.index_writer.commit()
    }

    /// Indexes a source file document, replacing any existing document with the same ID.
    ///
    /// Note that changes are buffered in the `IndexWriter` and are not visible to
    /// readers until `commit()` is called.
    ///
    /// # Arguments
    ///
    /// * `document` - A reference to the [`SourceFileDoc`] to serialize and add to the index.
    ///
    /// # Panics
    ///
    /// Panics if adding the serialized document to the Tantivy `IndexWriter` fails.
    pub fn index_source_file_doc(&self, document: &SourceFileDoc) {
        self.delete_document_by_id(&document.doc_id);

        self.index_writer.add_document(document.to_tantivy_doc(&self.fields)).unwrap();
    }

    /// Marks a specific Git reference for a project as scanned in the index.
    ///
    /// Inserts or replaces a marker document with a `doc_id` formatted as
    /// `"scanned:<project_id>:<git_ref>"`. Note that changes are not persisted
    /// until `commit()` is called on the underlying `IndexWriter`.
    ///
    /// # Arguments
    ///
    /// * `project_id` - The unique identifier of the project.
    /// * `git_ref` - The Git reference (e.g., branch name, tag, or commit SHA) to mark as scanned.
    ///
    /// # Panics
    ///
    /// Panics if adding the marker document to the Tantivy `IndexWriter` fails.
    pub fn mark_git_ref_as_scanned(&self, project_id: u64, git_ref: &str) {
        let doc_id = format!("scanned:{project_id}:{git_ref}");

        self.delete_document_by_id(&doc_id);
        self.index_writer.add_document(doc!(self.fields.doc_id => doc_id)).unwrap();
    }

    /// Deletes document matching the specified `doc_id` from the index.
    ///
    /// # Arguments
    ///
    /// * `document_id` - The exact identifier stored in the `doc_id` field to remove.
    fn delete_document_by_id(&self, document_id: &str) {
        let term = Term::from_field_text(self.fields.doc_id, document_id);
        self.index_writer.delete_term(term);
    }
}
