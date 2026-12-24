use serde::Deserialize;

/// Settings for the Tantivy index and its on-disk storage.
#[derive(Debug, Deserialize)]
pub struct IndexConfig {
    /// Directory used to store the index; defaults to `./data/`.
    #[serde(default = "default_data_path")]
    pub data_path: String,

    /// Tantivy writer memory budget in bytes; defaults to 15,000,000 bytes.
    #[serde(default = "default_writer_memory_budget_in_bytes")]
    pub writer_memory_budget_in_bytes: usize,
}

/// Returns the default directory used to store the index.
fn default_data_path() -> String {
    String::from("./data/")
}

/// Returns the default Tantivy writer memory budget in bytes.
fn default_writer_memory_budget_in_bytes() -> usize {
    15_000_000
}

impl Default for IndexConfig {
    /// Creates an index configuration using the default storage path and memory budget.
    fn default() -> Self {
        Self {
            data_path: default_data_path(),
            writer_memory_budget_in_bytes: default_writer_memory_budget_in_bytes(),
        }
    }
}
