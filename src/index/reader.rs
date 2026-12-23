use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, TermQuery};
use tantivy::schema::IndexRecordOption;
use tantivy::{IndexReader, TantivyDocument, Term};

use crate::index::model::SourceFileDoc;
use crate::index::schema::IndexFields;

/// Checks whether the index contains a document for the specified Git ref.
pub fn exists_by_git_ref(index_reader: &IndexReader, fields: &IndexFields, git_ref: &str) -> bool {
    let doc_id_query =
        TermQuery::new(Term::from_field_text(fields.doc_id, &format!("git_ref:{}", git_ref)), IndexRecordOption::Basic);
    let query = BooleanQuery::new(vec![(Occur::Must, Box::new(doc_id_query))]);

    let searcher = index_reader.searcher();
    let top_docs = searcher.search(&query, &TopDocs::with_limit(1).order_by_score()).unwrap();
    !top_docs.is_empty()
}

/// Finds a source file document by its unique ID.
pub fn find_document_by_id(index_reader: &IndexReader, fields: &IndexFields, id: &str) -> Option<SourceFileDoc> {
    let doc_id_query = TermQuery::new(Term::from_field_text(fields.doc_id, id), IndexRecordOption::Basic);
    let query = BooleanQuery::new(vec![(Occur::Must, Box::new(doc_id_query))]);

    // Run the search and reconstruct the source file document.
    let searcher = index_reader.searcher();
    let top_docs = searcher.search(&query, &TopDocs::with_limit(5).order_by_score()).unwrap();

    if let Some(s) = top_docs.first() {
        let retrieved_doc: TantivyDocument = searcher.doc(s.1).unwrap();
        return SourceFileDoc::from_tantivy_doc(&retrieved_doc, &fields);
    }

    None
}

/// Finds source file documents matching both a fully qualified class name and Git ref.
pub fn find_document_by_fqcn_and_git_ref(
    index_reader: &IndexReader,
    fields: &IndexFields,
    fqcn: &str,
    git_ref: &str,
) -> Vec<SourceFileDoc> {
    let fqcn_query = TermQuery::new(Term::from_field_text(fields.fqcns, fqcn), IndexRecordOption::Basic);
    let ref_query = TermQuery::new(Term::from_field_text(fields.git_refs, git_ref), IndexRecordOption::Basic);

    let query = BooleanQuery::new(vec![(Occur::Must, Box::new(fqcn_query)), (Occur::Must, Box::new(ref_query))]);

    // Run the search and reconstruct the source file documents.
    let searcher = index_reader.searcher();
    let top_docs = searcher.search(&query, &TopDocs::with_limit(5).order_by_score()).unwrap();

    let mut docs: Vec<SourceFileDoc> = Vec::new();
    for (_, doc_address) in top_docs {
        let retrieved_doc: TantivyDocument = searcher.doc(doc_address).unwrap();
        if let Some(source_doc) = SourceFileDoc::from_tantivy_doc(&retrieved_doc, &fields) {
            docs.push(source_doc);
        }
    }

    docs
}
