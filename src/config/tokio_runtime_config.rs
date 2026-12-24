use std::num::NonZeroUsize;

use serde::Deserialize;

/// Thread limits used to configure the Tokio runtime.
#[derive(Debug, Deserialize)]
pub struct TokioRuntimeConfig {
    /// Number of worker threads in the Tokio runtime.
    #[serde(default = "default_worker_threads")]
    pub worker_threads: usize,

    /// Maximum number of blocking threads in the Tokio runtime.
    #[serde(default = "default_max_blocking_threads")]
    pub max_blocking_threads: usize,
}

/// Returns the available CPU parallelism, or one worker if it cannot be determined.
fn default_worker_threads() -> usize {
    std::thread::available_parallelism().map(NonZeroUsize::get).unwrap_or(1)
}

/// Returns the default maximum number of blocking threads.
fn default_max_blocking_threads() -> usize {
    512
}

impl Default for TokioRuntimeConfig {
    /// Creates a runtime configuration using the system-based defaults.
    fn default() -> Self {
        Self {
            worker_threads: default_worker_threads(),
            max_blocking_threads: default_max_blocking_threads(),
        }
    }
}
