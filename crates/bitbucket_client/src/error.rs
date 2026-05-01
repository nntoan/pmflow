use thiserror::Error;

#[derive(Debug, Error)]
pub enum BitbucketError {
    #[error("HTTP error: {0}")]
    Http(#[from] anyhow::Error),

    #[error("Deserialization error: {0}")]
    Deserialize(#[from] serde_json::Error),

    #[error("API error {status}: {message}")]
    Api { status: u16, message: String },

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Unauthorized: invalid credentials")]
    Unauthorized,

    #[error("Rate limited: retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u64 },

    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
}
