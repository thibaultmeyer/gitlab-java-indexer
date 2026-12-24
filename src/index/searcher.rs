use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, TermQuery};
use tantivy::schema::IndexRecordOption;
use tantivy::{IndexReader, TantivyDocument, Term};

use crate::index::model::SourceFileDoc;
use crate::index::schema::IndexFields;

/// Executes search queries against a Tantivy index to retrieve indexed source files
/// and verify commit/reference metadata.
pub struct Searcher {
    fields: IndexFields,
    index_reader: IndexReader,
}

impl Searcher {
    /// Creates a new `Searcher` instance.
    ///
    /// # Arguments
    ///
    /// * `fields` - The schema field definitions used to construct queries and deserialize documents.
    /// * `index_reader` - The Tantivy reader providing access to the underlying search index.
    pub fn new(fields: IndexFields, index_reader: IndexReader) -> Self {
        Self { fields, index_reader }
    }

    /// Checks whether a Git reference for a given project exists in the index as a formatted document ID.
    ///
    /// Queries the `doc_id` field for an exact match against `"git_ref:<git_ref>"`.
    ///
    /// # Arguments
    ///
    /// * `project_id` - The unique identifier of the project.
    /// * `git_ref` - The Git reference (e.g., branch name, tag, or commit SHA) to check.
    ///
    /// # Returns
    ///
    /// `true` if a document with the prefixed ID exists in the index; `false` otherwise.
    ///
    /// # Panics
    ///
    /// Panics if the underlying Tantivy search execution fails.
    pub fn is_git_ref_scanned(&self, project_id: u64, git_ref: &str) -> bool {
        let doc_id = format!("scanned:{project_id}:{git_ref}");
        let doc_id_query =
            TermQuery::new(Term::from_field_text(self.fields.doc_id, &doc_id), IndexRecordOption::Basic);
        let query = BooleanQuery::new(vec![(Occur::Must, Box::new(doc_id_query))]);

        let searcher = self.index_reader.searcher();
        let top_docs = searcher.search(&query, &TopDocs::with_limit(1).order_by_score()).unwrap();
        !top_docs.is_empty()
    }

    /// Retrieves a single source file document by its unique document identifier.
    ///
    /// # Arguments
    ///
    /// * `id` - The exact document ID stored in the `doc_id` index field.
    ///
    /// # Returns
    ///
    /// `Some(SourceFileDoc)` if a matching document is found and successfully deserialized,
    /// or `None` if no document matches the given ID.
    ///
    /// # Panics
    ///
    /// Panics if the Tantivy search execution or document retrieval fails.
    pub fn find_source_file_doc_by_id(&self, id: &str) -> Option<SourceFileDoc> {
        let doc_id_query =
            TermQuery::new(Term::from_field_text(self.fields.doc_id, id), IndexRecordOption::Basic);
        let query = BooleanQuery::new(vec![(Occur::Must, Box::new(doc_id_query))]);

        // Run the search and reconstruct the source file document.
        let searcher = self.index_reader.searcher();
        let top_docs = searcher.search(&query, &TopDocs::with_limit(1).order_by_score()).unwrap();

        if let Some(s) = top_docs.first() {
            let retrieved_doc: TantivyDocument = searcher.doc(s.1).unwrap();
            return SourceFileDoc::from_tantivy_doc(&retrieved_doc, &self.fields);
        }

        None
    }

    /// Finds up to 10 source file documents matching both a Fully Qualified Class Name (FQCN)
    /// and a specific Git reference.
    ///
    /// # Arguments
    ///
    /// * `fqcn` - The Fully Qualified Class Name to match against the `fqcns` field.
    /// * `git_ref` - The Git reference to match against the `git_refs` field.
    ///
    /// # Returns
    ///
    /// A `Vec<SourceFileDoc>` containing all matching and successfully deserialized documents
    /// (capped at 10 results).
    ///
    /// # Panics
    ///
    /// Panics if the Tantivy search execution or document retrieval fails.
    pub fn find_source_file_doc_by_fqcn_and_git_ref(&self, fqcn: &str, git_ref: &str) -> Vec<SourceFileDoc> {
        let fqcn_query =
            TermQuery::new(Term::from_field_text(self.fields.fqcns, fqcn), IndexRecordOption::Basic);
        let ref_query =
            TermQuery::new(Term::from_field_text(self.fields.git_refs, git_ref), IndexRecordOption::Basic);
        let query =
            BooleanQuery::new(vec![(Occur::Must, Box::new(fqcn_query)), (Occur::Must, Box::new(ref_query))]);

        // Run the search and reconstruct the source file documents.
        let searcher = self.index_reader.searcher();
        let top_docs = searcher.search(&query, &TopDocs::with_limit(10).order_by_score()).unwrap();

        let mut docs: Vec<SourceFileDoc> = Vec::new();
        for (_, doc_address) in top_docs {
            let retrieved_doc: TantivyDocument = searcher.doc(doc_address).unwrap();
            if let Some(source_doc) = SourceFileDoc::from_tantivy_doc(&retrieved_doc, &self.fields) {
                docs.push(source_doc);
            }
        }

        docs
    }
}
