mod indexer;
pub mod model;
mod schema;
mod searcher;

use std::error::Error;
use std::path::Path;

pub use indexer::Indexer;
pub use searcher::Searcher;
use tantivy::directory::MmapDirectory;
use tantivy::{Index, ReloadPolicy};

use crate::config::IndexConfig;

/// Opens an existing Tantivy index or creates a new one at the configured directory,
/// initializing both an [`Indexer`] and a [`Searcher`].
///
/// The index reader is configured with [`ReloadPolicy::OnCommitWithDelay`] so that
/// committed changes become visible to searchers automatically.
///
/// # Arguments
///
/// * `index_config` - Configuration specifying the index directory path and the
///   writer's memory budget in bytes.
///
/// # Returns
///
/// A tuple `(Indexer, Searcher)` bound to the opened or newly created Tantivy index.
///
/// # Errors
///
/// Returns a boxed [`Error`] if:
/// * The data directory cannot be opened as an [`MmapDirectory`].
/// * The Tantivy [`Index`] fails to open or initialize with the schema.
/// * The index reader or index writer cannot be created (e.g., invalid memory budget or lock conflict).
pub fn create_or_open_index(index_config: &IndexConfig) -> Result<(Indexer, Searcher), Box<dyn Error>> {
    // Create the Tantivy index.
    let (schema, fields) = schema::build_index_schema();
    let path = Path::new(&index_config.data_path);
    let dir = MmapDirectory::open(path)?;
    let index = Index::open_or_create(dir, schema)?;

    // Create Tantivy Reader & Writer
    let index_reader = index
        .reader_builder()
        .reload_policy(ReloadPolicy::OnCommitWithDelay)
        .try_into()?;

    let index_writer = index.writer(index_config.writer_memory_budget_in_bytes)?;

    // Create Indexer & Searcher
    Ok((Indexer::new(fields.clone(), index_writer), Searcher::new(fields.clone(), index_reader)))
}
