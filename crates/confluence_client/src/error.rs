use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfluenceError {
    #[error("HTTP error: {0}")]
    Http(#[from] anyhow::Error),

    #[error("Confluence API error {status}: {message}")]
    Api { status: u16, message: String },

    #[error("Page not found: id={id}")]
    PageNotFound { id: String },

    #[error("Deserialization error: {0}")]
    Deserialize(String),

    #[error("Body too large: {size} bytes exceeds limit {limit}")]
    BodyTooLarge { size: usize, limit: usize },

    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
}
