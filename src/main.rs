pub(crate) mod crawler;
pub(crate) mod index;
pub(crate) mod parser;

use std::path::Path;
use std::time::Duration;

use gitlab::api::projects::repository::tags::Tags;
use gitlab::api::retry::{BackoffBuilder, Client};
use gitlab::api::{ApiError, Client as GitlabClient, Query, projects};
use gitlab::{GitlabBuilder, api};
use serde::Deserialize;
use tantivy::directory::MmapDirectory;
use tantivy::{Index, ReloadPolicy};
use tracing::{debug, info};
use tracing_subscriber::{EnvFilter, fmt};

use crate::index::model::SourceFileDoc;
use crate::index::reader::{exists_by_git_ref, find_document_by_fqcn_and_git_ref, find_document_by_id};
use crate::index::schema::build_index_schema;
use crate::index::writer::{add_or_replace_document, add_or_replace_git_ref};
use crate::parser::java;

#[derive(Debug, Deserialize)]
struct TreeEntry {
    id: String,   // C'est le blob_sha !
    path: String, // Ex: "src/main/scala/utils/Helpers.scala"
    #[serde(rename = "type")]
    entry_type: String, // "blob" (fichier) ou "tree" (dossier)
}

pub fn query_with_rate_limit<E, T, C>(endpoint: &E, client: &C, max_retries: usize) -> Result<T, ApiError<C::Error>>
where
    E: Query<T, C>,
    C: GitlabClient,
{
    let mut attempts = 0;

    loop {
        match endpoint.query(client) {
            Ok(res) => return Ok(res),
            Err(ApiError::GitlabService { status: http::StatusCode::TOO_MANY_REQUESTS, .. })
                if attempts < max_retries =>
            {
                attempts += 1;
                let wait_secs = 60 * attempts as u64;
                debug!("Rate limit 429 atteint. Nouvel essai dans {wait_secs}s ({attempts}/{max_retries})...");
                std::thread::sleep(Duration::from_secs(wait_secs));
            }
            Err(err) => return Err(err),
        }
    }
}

// pub async fn query_async_with_rate_limit<E, T, C>(
// endpoint: &E,
// client: &C,
// max_retries: usize,
// ) -> Result<T, ApiError<C::Error>>
// where
// E: AsyncQuery<T, C>,
// C: AsyncClient,
// {
// let mut attempts = 0;
//
// loop {
// match endpoint.query_async(client).await {
// Ok(res) => return Ok(res),
// Err(ApiError::GitlabService { status: 429, .. }) if attempts < max_retries => {
// attempts += 1;
// let wait_secs = 60 * attempts as u64;
// eprintln!("Rate limit 429 atteint. Nouvel essai dans {wait_secs}s ({attempts}/{max_retries})...");
// sleep(Duration::from_secs(wait_secs)).await;
// }
// Err(err) => return Err(err),
// }
// }
// }

#[derive(Debug, Deserialize)]
struct TagEntry {
    name: String,
    // target: String,
}
// RUST_LOG=gitlab_java_indexer=debug
fn main() {
    // Initialisation du tracing
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).with_target(false).init();

    // Définition du schéma d'index
    info!("Initialize index");
    let (schema, fields) = build_index_schema();

    // Création d'un index en mémoire (RAM)
    // let index = Index::create_in_ram(schema.clone());
    let path = Path::new("./data/");
    let dir = MmapDirectory::open(path).unwrap();
    let index = Index::open_or_create(dir, schema).unwrap();

    // Création d'un IndexWriter (avec un buffer mémoire de 50 Mo)
    let mut index_writer = index.writer(50_000_000).unwrap();

    // Création d'un IndexReader
    let index_reader = index
        .reader_builder()
        .reload_policy(ReloadPolicy::OnCommitWithDelay)
        .try_into()
        .unwrap();

    // ------- GITLAB -------
    info!("Initialize GitLab Client");
    let base_client = GitlabBuilder::new("gitlab.com", "glpat-iKGdg1itPIo43pwRigR11mM6MQpvOjEKdToyaGplDg.01.1604c744j")
        .build()
        .unwrap();

    let backoff = BackoffBuilder::default()
        .init(Duration::from_secs(30))
        .scale(1.0)
        .limit(5)
        .build()
        .unwrap();

    let client = Client::new(base_client, backoff);

    let project_id = 90636983;

    let tag_endpoint = Tags::builder().project(project_id).build().unwrap();
    let tags: Vec<TagEntry> = api::paged(tag_endpoint, api::Pagination::All).query(&client).unwrap();

    for tag in tags {
        if exists_by_git_ref(&index_reader, &fields, &tag.name) {
            continue;
        }

        let tree_endpoint = projects::repository::Tree::builder()
            .project(project_id)
            .ref_(&tag.name)
            .recursive(true)
            .build()
            .unwrap();

        // TODO: api::Pagination::All c'est pourri, il faut faire des page de 100 éléments et itérer dessus
        // TODO: Faut gérer les erreurs 429, donc pas de suite unwrap
        info!("Indexing project {} ({})", project_id, tag.name);
        let entries: Vec<TreeEntry> =
            query_with_rate_limit(&api::paged(tree_endpoint, api::Pagination::All), &client, 3).unwrap();

        let mut indexed_doc_before_commit = 50;
        for entry in entries {
            if entry.entry_type.eq("blob") && entry.path.ends_with(".java") {
                // Extraction de tous les fqcns

                // Récupération d'un document existant (s'il existe)
                let document_id = format!("{}:{}:{}", project_id, entry.path, entry.id);
                if let Some(mut document) = find_document_by_id(&index_reader, &fields, &document_id) {
                    // Mise à jour du document existant
                    if !document.git_refs.contains(&tag.name) {
                        document.git_refs.push(tag.name.clone());
                        add_or_replace_document(&index_writer, &fields, &document);
                        debug!(project_id, tag = &tag.name, path = entry.path, "Index updated");
                    }
                } else {
                    // Nouveau document
                    // Récupération du fichier sur GitLab
                    let blob_endpoint = projects::repository::files::FileRaw::builder()
                        .project(project_id)
                        .ref_(&tag.name)
                        .file_path(&entry.path)
                        .build()
                        .unwrap();

                    // let raw_bytes = api::raw(blob_endpoint).query(&client).unwrap();
                    let raw_bytes = query_with_rate_limit(&api::raw(blob_endpoint), &client, 3).unwrap();
                    let content = String::from_utf8_lossy(&raw_bytes);

                    let fqcns = java::extract_all(&content);
                    let document = SourceFileDoc {
                        doc_id: document_id,
                        project_id,
                        blob_sha: entry.id,
                        file_name: entry.path.split("/").last().unwrap().to_owned(),
                        file_path: entry.path.clone(),
                        file_content: content.to_string(),
                        fqcns,
                        git_refs: vec![tag.name.to_owned()],
                    };
                    add_or_replace_document(&index_writer, &fields, &document);
                    debug!(project_id, tag = &tag.name, path = entry.path, "Index created");
                }

                indexed_doc_before_commit -= 1;
                if indexed_doc_before_commit <= 0 {
                    // Valider (commit) les ajouts pour les rendre visibles à la recherche
                    index_writer.commit().unwrap();
                    indexed_doc_before_commit = 50;
                }
            }
        }

        // Marque la git_ref comme indexée
        add_or_replace_git_ref(&index_writer, &fields, &tag.name);

        // Valider (commit) les ajouts pour les rendre visibles à la recherche
        index_writer.commit().unwrap();
    }

    // Construire la requête exacte : fqcns == target_fqcn AND git_refs == target_ref
    // let target_fqcn = "dev.voidframework.bucket4j.exception.BucketTokenException$BucketDoesNotExist";
    let target_fqcn = "dev.voidframework.core.exception.LifeCycleException$InvocationFailure";
    let target_ref = "release/1.0.0";

    for source_doc in find_document_by_fqcn_and_git_ref(&index_reader, &fields, target_fqcn, target_ref) {
        info!("Finding Document {}", source_doc.file_path);
        info!("{}", source_doc.file_content);
    }
}
