use thiserror::Error;

#[derive(Debug, Error)]
pub enum JiraError {
    #[error("http error: {0}")]
    Http(#[from] anyhow::Error),
    #[error("request failed with status {status}: {body}")]
    Status {
        status: reqwest::StatusCode,
        body: String,
    },
    #[error("tempo timesheets API is unavailable")]
    TempoUnavailable,
    #[error("url parse error: {0}")]
    Url(#[from] url::ParseError),
    #[error("domain conversion error: {0}")]
    Domain(#[from] pmflow_domain::DomainError),
    #[error("cache error: {0}")]
    Cache(#[from] pmflow_cache::error::CacheError),
    #[error("invalid response: {0}")]
    InvalidResponse(String),
    #[error("secret store error: {0}")]
    Secret(String),
}

pub type Result<T> = std::result::Result<T, JiraError>;
