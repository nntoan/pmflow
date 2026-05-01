use thiserror::Error;

pub type Result<T> = std::result::Result<T, LlmError>;

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("unsupported llm provider: {0}")]
    UnsupportedProvider(String),
    #[error("missing llm base_url for provider {0}")]
    MissingBaseUrl(String),
    #[error("secret lookup failed for {provider}: {source}")]
    SecretLookup {
        provider: String,
        #[source]
        source: anyhow::Error,
    },
    #[error("http request failed: {0}")]
    Http(#[from] anyhow::Error),
    #[error("json conversion failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("tokenizer initialization failed: {0}")]
    Tokenizer(String),
    #[error("stream parse failed: {0}")]
    Stream(String),
}
