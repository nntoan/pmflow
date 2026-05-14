use pmflow_common::config::LlmConfig;
use pmflow_common::secrets::{ExposeSecret, SecretStore, Service};

use crate::{
    AnthropicProvider, LlmError, LlmProvider, OllamaProvider, OpenAiCompatProvider, Result,
};

pub fn make_provider(
    cfg: &LlmConfig,
    secret_store: &dyn SecretStore,
) -> Result<Box<dyn LlmProvider>> {
    let provider = cfg.provider.to_lowercase();
    if cfg.base_url.trim().is_empty() {
        return Err(LlmError::MissingBaseUrl(provider));
    }

    match provider.as_str() {
        "ollama" => Ok(Box::new(OllamaProvider::new(&cfg.base_url, &cfg.model))),
        "openai" | "openai-compatible" | "openai_compatible" => {
            let cred = secret_store
                .get(&Service::Llm("openai".to_string()))
                .map_err(|source| LlmError::SecretLookup {
                    provider: "openai".to_string(),
                    source,
                })?;
            Ok(Box::new(OpenAiCompatProvider::new(
                &cfg.base_url,
                &cfg.model,
                cred.secret().expose_secret(),
            )))
        }
        "anthropic" => {
            let cred = secret_store
                .get(&Service::Llm("anthropic".to_string()))
                .map_err(|source| LlmError::SecretLookup {
                    provider: "anthropic".to_string(),
                    source,
                })?;
            Ok(Box::new(AnthropicProvider::new(
                &cfg.base_url,
                &cfg.model,
                cred.secret().expose_secret(),
            )))
        }
        other => Err(LlmError::UnsupportedProvider(other.to_string())),
    }
}
