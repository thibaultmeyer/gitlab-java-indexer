//! Application configuration types and their default values.

mod app_config;
mod crawler_config;
mod gitlab_config;
mod http_config;
mod index_config;
mod tokio_runtime_config;

pub use app_config::AppConfig;
pub use crawler_config::CrawlerConfig;
pub use gitlab_config::GitlabConfig;
pub use http_config::HttpConfig;
pub use index_config::IndexConfig;
pub use tokio_runtime_config::TokioRuntimeConfig;
