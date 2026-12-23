use tantivy::{IndexWriter, Term, doc};

use crate::index::model::SourceFileDoc;
use crate::index::schema::IndexFields;

/// Replaces the index marker for the specified Git ref.
pub fn add_or_replace_git_ref(index_writer: &IndexWriter, fields: &IndexFields, git_ref: &str) {
    delete_git_ref(index_writer, fields, git_ref);
    index_writer
        .add_document(doc!(fields.doc_id => format!("git_ref:{}", git_ref)))
        .unwrap();
}

/// Replaces the indexed entry for a source file document.
pub fn add_or_replace_document(index_writer: &IndexWriter, fields: &IndexFields, document: &SourceFileDoc) {
    delete_document(index_writer, fields, document);
    index_writer.add_document(document.to_tantivy_doc(fields)).unwrap();
}

/// Deletes the indexed entry for a source file document.
pub fn delete_document(index_writer: &IndexWriter, fields: &IndexFields, document: &SourceFileDoc) {
    let term = Term::from_field_text(fields.doc_id, &document.doc_id);
    index_writer.delete_term(term);
}

/// Deletes the index marker for the specified Git ref.
pub fn delete_git_ref(index_writer: &IndexWriter, fields: &IndexFields, git_ref: &str) {
    let term = Term::from_field_text(fields.git_refs, &format!("git_ref:{}", git_ref));
    index_writer.delete_term(term);
}
