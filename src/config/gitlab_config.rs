use serde::Deserialize;

/// Configuration settings for GitLab.
#[derive(Clone, Debug, Deserialize)]
pub struct GitlabConfig {
    /// Hostname of the GitLab instance to crawl.
    #[serde(default = "default_host")]
    pub host: String,

    /// Personal access token or API token used to authenticate with the GitLab API.
    #[serde(default = "default_token")]
    pub token: String,
}

/// Returns the default GitLab host (`"gitlab.com"`).
fn default_host() -> String {
    String::from("gitlab.com")
}

/// Returns the default placeholder GitLab access token (`"CHANGE_ME"`).
fn default_token() -> String {
    String::from("CHANGE_ME")
}

impl Default for GitlabConfig {
    // Creates a Gitlab configuration using the default values.
    fn default() -> Self {
        Self { host: default_host(), token: default_token() }
    }
}
