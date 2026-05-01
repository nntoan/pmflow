use pmflow_llm::anthropic::anthropic_body;
use pmflow_llm::{AnthropicProvider, ChatCompletionRequest, LlmProvider, Message, ResponseFormat};
use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn anthropic_format_conversion_uses_top_level_system() {
    let mut request = ChatCompletionRequest::new(
        "claude",
        vec![Message::new("system", "sys"), Message::new("user", "hello")],
    );
    request.max_tokens = Some(321);
    let body = anthropic_body(&request, false);
    assert_eq!(body["system"], "sys");
    assert_eq!(
        body["messages"],
        json!([{ "role": "user", "content": "hello" }])
    );
    assert_eq!(body["max_tokens"], 321);
}

#[test]
fn anthropic_json_schema_is_injected_into_system_prompt() {
    let mut request = ChatCompletionRequest::new("claude", vec![Message::new("user", "json")]);
    request.response_format = Some(ResponseFormat::JsonSchema {
        json_schema: json!({"type":"object","properties":{"ok":{"type":"boolean"}}}),
    });
    let body = anthropic_body(&request, false);
    assert!(body["system"].as_str().unwrap().contains("JSON Schema"));
    assert!(body["system"].as_str().unwrap().contains("properties"));
}

#[tokio::test]
async fn anthropic_response_array_converts_to_message() {
    let server = MockServer::start().await;
    let expected = json!({
        "model":"claude",
        "max_tokens":1024,
        "messages":[{"role":"user","content":"hello"}],
        "stream":false
    });
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_json(expected))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type":"text","text":"hello back"}],
            "stop_reason":"end_turn"
        })))
        .mount(&server)
        .await;

    let provider = AnthropicProvider::new(server.uri(), "claude", "sk-ant");
    let response = provider
        .complete(ChatCompletionRequest::new(
            "claude",
            vec![Message::new("user", "hello")],
        ))
        .await
        .unwrap();
    assert_eq!(response.message.content, "hello back");
}
