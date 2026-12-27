use config::{Config, ConfigError, Environment, File};
use serde::Deserialize;

use crate::config::{CrawlerConfig, GitlabConfig, HttpConfig, IndexConfig, TokioRuntimeConfig};

/// Top-level application configuration.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// Crawler configuration.
    #[serde(default)]
    pub crawler: CrawlerConfig,

    /// Gitlab configuration.
    #[serde(default)]
    pub gitlab: GitlabConfig,

    /// HTTP server configuration.
    #[serde(default)]
    pub http: HttpConfig,

    /// Tantivy index configuration.
    #[serde(default)]
    pub index: IndexConfig,

    /// Tokio runtime configuration.
    #[serde(default)]
    pub tokio_runtime: TokioRuntimeConfig,
}

impl AppConfig {
    /// Loads configuration from `.env`, TOML files, and environment variables.
    ///
    /// Sources are merged in the following order of precedence (later sources override earlier ones):
    /// 1. `config.toml` (optional)
    /// 2. `config.local.toml` (optional, loaded only in debug builds)
    /// 3. Environment variables (including variables loaded from a `.env` file) prefixed with `APP__`,
    ///    using `__` as a nested key separator and `,` as a list separator (e.g., `APP__HTTP__PORT=3000`).
    ///
    /// # Returns
    ///
    /// An [`AppConfig`] instance populated with the resolved settings.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if a configuration file cannot be parsed or if the merged
    /// values fail to deserialize into [`AppConfig`].
    pub fn new() -> Result<Self, ConfigError> {
        dotenvy::dotenv().ok();

        let mut config_builder = Config::builder();

        // Load settings from TOML files.
        config_builder = config_builder.add_source(File::with_name("config").required(false));
        #[cfg(debug_assertions)]
        {
            config_builder = config_builder.add_source(File::with_name("config.local").required(false));
        }

        let config = config_builder
            // Override settings with environment variables (e.g., APP__HTTP__PORT=3000).
            .add_source(Environment::with_prefix("APP").separator("__").list_separator(","))
            // Build the configuration.
            .build()?;

        config.try_deserialize()
    }
}
