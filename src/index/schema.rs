use tantivy::schema::{Field, INDEXED, STORED, STRING, Schema};

pub struct IndexFields {
    pub doc_id: Field,
    pub project_id: Field,
    pub blob_sha: Field,
    pub file_path: Field,
    pub file_name: Field,
    pub file_content: Field,
    pub fqcns: Field,
    pub git_refs: Field,
}

pub fn build_index_schema() -> (Schema, IndexFields) {
    let mut schema_builder = Schema::builder();

    // STRING = indexé tel quel (sans découpage en mots), idéal pour les IDs et correspondances exactes
    let doc_id = schema_builder.add_text_field("doc_id", STRING | STORED);
    let project_id = schema_builder.add_u64_field("project_id", INDEXED | STORED);
    let blob_sha = schema_builder.add_text_field("blob_sha", STRING | STORED);
    let file_path = schema_builder.add_text_field("file_path", STRING | STORED);
    let file_name = schema_builder.add_text_field("file_name", STRING | STORED);
    let file_content = schema_builder.add_text_field("file_content", STORED);

    // Multi-valué par défaut dans Tantivy (on ajoute plusieurs valeurs avec le même Field)
    // On utilise STRING pour matcher exactement "com.toto.a.b.c.StringUtils"
    let fqcns = schema_builder.add_text_field("fqcns", STRING | STORED);
    let git_refs = schema_builder.add_text_field("git_refs", STRING | STORED);

    let schema = schema_builder.build();
    let fields = IndexFields { doc_id, project_id, blob_sha, file_path, file_name, file_content, fqcns, git_refs };

    (schema, fields)
}
