use serde::Deserialize;

/// Configuration settings for the GitLab repository crawler.
#[derive(Debug, Deserialize)]
pub struct CrawlerConfig {
    /// Hostname of the GitLab instance to crawl.
    #[serde(default = "default_gitlab_host")]
    pub gitlab_host: String,

    /// Personal access token or API token used to authenticate with the GitLab API.
    #[serde(default = "default_gitlab_token")]
    pub gitlab_token: String,

    /// Numeric ID of the target GitLab project to crawl.
    pub gitlab_project: u64,
}

/// Returns the default GitLab host (`"gitlab.com"`).
fn default_gitlab_host() -> String {
    String::from("gitlab.com")
}

/// Returns the default placeholder GitLab access token (`"CHANGE_ME"`).
fn default_gitlab_token() -> String {
    String::from("CHANGE_ME")
}

impl Default for CrawlerConfig {
    // Creates an HTTP configuration using the default values.
    fn default() -> Self {
        Self { gitlab_host: default_gitlab_host(), gitlab_token: default_gitlab_token(), gitlab_project: 0 }
    }
}
