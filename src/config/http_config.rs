use serde::Deserialize;

/// Configuration for the HTTP server listener.
#[derive(Debug, Deserialize)]
pub struct HttpConfig {
    /// Address on which the HTTP server listens.
    #[serde(default = "default_host")]
    pub host: String,

    /// Port on which the HTTP server listens.
    #[serde(default = "default_port")]
    pub port: usize,
}

/// Returns the default HTTP bind address.
fn default_host() -> String {
    String::from("127.0.0.1")
}

/// Returns the default HTTP server port.
fn default_port() -> usize {
    3000
}

impl Default for HttpConfig {
    /// Creates an HTTP configuration using the default address and port.
    fn default() -> Self {
        Self { host: default_host(), port: default_port() }
    }
}
