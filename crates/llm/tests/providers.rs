use pmflow_common::secrets::{Credential, MockSecretStore, SecretStore, Service};
use pmflow_llm::{make_provider, ChatCompletionRequest, LlmProvider, Message};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(model: &str) -> ChatCompletionRequest {
    ChatCompletionRequest::new(model, vec![Message::new("user", "hello")])
}

#[tokio::test]
async fn provider_roundtrips_ollama() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "message": {"role": "assistant", "content": "hi"},
            "done_reason": "stop"
        })))
        .mount(&server)
        .await;

    let provider = pmflow_llm::OllamaProvider::new(server.uri(), "llama3");
    let response = provider.complete(request("llama3")).await.unwrap();
    assert_eq!(response.message.content, "hi");
    assert_eq!(response.finish_reason.as_deref(), Some("stop"));
}

#[tokio::test]
async fn provider_roundtrips_openai() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": "hi openai"}, "finish_reason": "stop"}]
        })))
        .mount(&server)
        .await;

    let provider = pmflow_llm::OpenAiCompatProvider::new(server.uri(), "gpt-4", "sk-test");
    let response = provider.complete(request("gpt-4")).await.unwrap();
    assert_eq!(response.message.content, "hi openai");
}

#[tokio::test]
async fn provider_roundtrips_anthropic() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "hi claude"}],
            "stop_reason": "end_turn"
        })))
        .mount(&server)
        .await;

    let provider = pmflow_llm::AnthropicProvider::new(server.uri(), "claude", "sk-ant");
    let response = provider.complete(request("claude")).await.unwrap();
    assert_eq!(response.message.content, "hi claude");
    assert_eq!(response.finish_reason.as_deref(), Some("end_turn"));
}

#[test]
fn factory_builds_ollama_provider() {
    let cfg = pmflow_common::config::LlmConfig {
        provider: "ollama".to_string(),
        base_url: "http://example.invalid".to_string(),
        model: "llama3".to_string(),
        max_tokens: 100,
    };
    let store = MockSecretStore::new();
    let provider = make_provider(&cfg, &store).unwrap();
    assert_eq!(provider.name(), "ollama");
    assert_eq!(provider.model(), "llama3");
}

#[test]
fn factory_builds_openai_provider_with_secret() {
    let cfg = pmflow_common::config::LlmConfig {
        provider: "openai".to_string(),
        base_url: "http://example.invalid".to_string(),
        model: "gpt-4".to_string(),
        max_tokens: 100,
    };
    let store = MockSecretStore::new();
    store
        .set(
            &Service::Llm("openai".to_string()),
            Credential::new("u".to_string(), "s".to_string()),
        )
        .unwrap();
    let provider = make_provider(&cfg, &store).unwrap();
    assert_eq!(provider.name(), "openai");
}

#[test]
fn factory_builds_anthropic_provider_with_secret() {
    let cfg = pmflow_common::config::LlmConfig {
        provider: "anthropic".to_string(),
        base_url: "http://example.invalid".to_string(),
        model: "claude".to_string(),
        max_tokens: 100,
    };
    let store = MockSecretStore::new();
    store
        .set(
            &Service::Llm("anthropic".to_string()),
            Credential::new("u".to_string(), "s".to_string()),
        )
        .unwrap();
    let provider = make_provider(&cfg, &store).unwrap();
    assert_eq!(provider.name(), "anthropic");
}
