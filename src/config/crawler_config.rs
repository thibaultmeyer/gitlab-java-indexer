use serde::Deserialize;

/// Configuration settings for the GitLab repository crawler.
#[derive(Clone, Debug, Deserialize)]
pub struct CrawlerConfig {
    /// Numeric ID of the target GitLab project to crawl.
    pub gitlab_project: u64,
}

impl Default for CrawlerConfig {
    // Creates an Crawler configuration using the default values.
    fn default() -> Self {
        Self { gitlab_project: 1 }
    }
}
