use pmflow_llm::{ChatCompletionRequest, LlmProvider, Message, ResponseFormat, ToolDef};
use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn tool_call_parse() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{"id":"call_1","function":{"name":"lookup","arguments":{"id":7}}}]
                },
                "finish_reason": "tool_calls"
            }]
        })))
        .mount(&server)
        .await;

    let provider = pmflow_llm::OpenAiCompatProvider::new(server.uri(), "gpt-4", "sk-test");
    let mut request = ChatCompletionRequest::new("gpt-4", vec![Message::new("user", "lookup")]);
    request.tools = Some(vec![ToolDef {
        name: "lookup".to_string(),
        description: "Lookup item".to_string(),
        parameters: json!({"type":"object"}),
    }]);
    let response = provider.complete(request).await.unwrap();
    let calls = response.tool_calls.unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "lookup");
    assert_eq!(calls[0].arguments["id"], 7);
}

#[tokio::test]
async fn openai_json_schema_response_format_is_sent() {
    let server = MockServer::start().await;
    let expected = json!({
        "model":"gpt-4",
        "messages":[{"role":"user","content":"json"}],
        "stream":false,
        "response_format":{"type":"json_schema","json_schema":{"name":"Answer","schema":{"type":"object"}}}
    });
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_json(expected))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": "{}"}, "finish_reason": "stop"}]
        })))
        .mount(&server)
        .await;

    let provider = pmflow_llm::OpenAiCompatProvider::new(server.uri(), "gpt-4", "sk-test");
    let mut request = ChatCompletionRequest::new("gpt-4", vec![Message::new("user", "json")]);
    request.response_format = Some(ResponseFormat::JsonSchema {
        json_schema: json!({"name":"Answer","schema":{"type":"object"}}),
    });
    let response = provider.complete(request).await.unwrap();
    assert_eq!(response.message.content, "{}");
}
