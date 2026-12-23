use serde::{Deserialize, Serialize};
use tantivy::TantivyDocument;
use tantivy::schema::Value;

use crate::index::schema::IndexFields;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFileDoc {
    /// Clé unique de déduplication : "{project_id}:{file_path}:{blob_sha}"
    /// Sert de clé primaire pour `delete_term()` lors des mises à jour.
    pub doc_id: String,

    /// ID numérique du projet dans GitLab (ex: 142)
    pub project_id: u64,

    /// Checksum Git du contenu du fichier (ex: "a1b2c3d4e5f6...")
    pub blob_sha: String,

    /// Chemin complet dans le dépôt (ex: "src/main/scala/utils/Helpers.scala")
    pub file_path: String,

    /// Nom seul du fichier (ex: "Helpers.scala") -> fallback si classe anonyme Scala
    pub file_name: String,

    /// Contenu du fichier.
    pub file_content: String,

    /// Liste des noms complets (package + classe/objet/trait) déclarés dans ce fichier
    /// Multi-valué car un fichier Scala contient souvent plusieurs classes/objets !
    /// FQCN = Fully Qualified Class Name
    /// Ex: ["com.toto.a.b.c.StringUtils", "com.toto.a.b.c.StringUtils$"]
    pub fqcns: Vec<String>,

    /// Liste des branches et tags pointant vers cette version exacte du fichier
    /// Ex: ["main", "v1.2.0", "v1.2.1"]
    pub git_refs: Vec<String>,
}

impl SourceFileDoc {
    pub fn from_tantivy_doc(doc: &TantivyDocument, fields: &IndexFields) -> Option<Self> {
        Some(Self {
            doc_id: doc.get_first(fields.doc_id)?.as_str()?.to_string(),
            project_id: doc.get_first(fields.project_id)?.as_u64()?,
            blob_sha: doc.get_first(fields.blob_sha)?.as_str()?.to_string(),
            file_path: doc.get_first(fields.file_path)?.as_str()?.to_string(),
            file_name: doc.get_first(fields.file_name)?.as_str()?.to_string(),
            file_content: doc.get_first(fields.file_content)?.as_str()?.to_string(),

            // get_all() récupère toutes les valeurs ajoutées en boucle
            fqcns: doc.get_all(fields.fqcns).filter_map(|v| v.as_str().map(String::from)).collect(),
            git_refs: doc
                .get_all(fields.git_refs)
                .filter_map(|v| v.as_str().map(String::from))
                .collect(),
        })
    }

    pub fn to_tantivy_doc(&self, fields: &IndexFields) -> TantivyDocument {
        // 1. On crée un document vide
        let mut doc = TantivyDocument::default();

        // 2. On ajoute les champs simples
        doc.add_text(fields.doc_id, &self.doc_id);
        doc.add_u64(fields.project_id, self.project_id);
        doc.add_text(fields.blob_sha, &self.blob_sha);
        doc.add_text(fields.file_path, &self.file_path);
        doc.add_text(fields.file_name, &self.file_name);
        doc.add_text(fields.file_content, &self.file_content);

        // 3. On boucle sur les Vec<String> pour ajouter chaque valeur individuellement
        for fqcn in &self.fqcns {
            doc.add_text(fields.fqcns, fqcn);
        }

        for git_ref in &self.git_refs {
            doc.add_text(fields.git_refs, git_ref);
        }

        doc
    }
}
