use tantivy::schema::{Field, INDEXED, STORED, STRING, Schema};

/// Tantivy field handles used to build queries and documents.
#[derive(Clone)]
pub struct IndexFields {
    /// Field containing each source document's unique ID.
    pub doc_id: Field,

    /// Field containing the GitLab project ID.
    pub project_id: Field,

    /// Field containing the file's Git blob SHA.
    pub blob_sha: Field,

    /// Field containing the file's repository path.
    pub file_path: Field,

    /// Field containing the file name.
    pub file_name: Field,

    /// Field containing the source file contents.
    pub file_content: Field,

    /// Field containing fully qualified type names.
    pub fqcns: Field,

    /// Field containing the associated branches and tags.
    pub git_refs: Field,
}

/// Builds the Tantivy [`Schema`] for source file documents and returns its corresponding [`IndexFields`].
///
/// Exact-match text fields use the `STRING` option to avoid tokenization, while `file_content`
/// is marked `STORED` only so its raw text can be retrieved without bloating the inverted index.
///
/// # Returns
///
/// A tuple `(Schema, IndexFields)` containing the compiled Tantivy schema and the field handles
/// mapped to each defined field.
pub fn build_index_schema() -> (Schema, IndexFields) {
    let mut schema_builder = Schema::builder();

    // STRING indexes the entire value without tokenization, which suits IDs and exact matches.
    let doc_id = schema_builder.add_text_field("doc_id", STRING | STORED);
    let project_id = schema_builder.add_u64_field("project_id", INDEXED | STORED);
    let blob_sha = schema_builder.add_text_field("blob_sha", STRING | STORED);
    let file_path = schema_builder.add_text_field("file_path", STRING | STORED);
    let file_name = schema_builder.add_text_field("file_name", STRING | STORED);
    let file_content = schema_builder.add_text_field("file_content", STORED);

    // Tantivy fields can hold multiple values by adding them repeatedly with the same Field.
    // STRING enables exact matching for names such as "com.toto.a.b.c.StringUtils".
    let fqcns = schema_builder.add_text_field("fqcns", STRING | STORED);
    let git_refs = schema_builder.add_text_field("git_refs", STRING | STORED);

    let schema = schema_builder.build();
    let fields =
        IndexFields { doc_id, project_id, blob_sha, file_path, file_name, file_content, fqcns, git_refs };

    (schema, fields)
}
