use config::{Config, ConfigError, Environment, File};
use serde::Deserialize;

use crate::config::{HttpConfig, IndexConfig, TokioRuntimeConfig};

/// Top-level application configuration.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// Tantivy index configuration.
    #[serde(default)]
    pub index: IndexConfig,

    /// HTTP server configuration.
    #[serde(default)]
    pub http: HttpConfig,

    /// Tokio runtime configuration.
    #[serde(default)]
    pub tokio_runtime: TokioRuntimeConfig,
}

impl AppConfig {
    /// Loads configuration from `.env`, TOML files, and environment variables.
    ///
    /// `config.local.toml` is only loaded in debug builds. Environment variables
    /// prefixed with `APP__` override values from the configuration files.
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
