use futures::StreamExt;
use pmflow_common::http::WebhookHttpClient;
use reqwest::header::HeaderMap;
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::debug;

use crate::openai::openai_tool;
use crate::provider::{
    ChatChunk, ChatCompletionRequest, ChatCompletionResponse, Message, ToolCall,
};
use crate::{LlmProvider, Result};

pub struct OllamaProvider {
    base_url: String,
    model: String,
    client: WebhookHttpClient,
}

impl OllamaProvider {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            model: model.into(),
            client: WebhookHttpClient::new(),
        }
    }

    fn endpoint(&self) -> String {
        format!("{}/api/chat", self.base_url)
    }
}

#[async_trait::async_trait]
impl LlmProvider for OllamaProvider {
    async fn complete(&self, request: ChatCompletionRequest) -> Result<ChatCompletionResponse> {
        debug!(model = %request.model, token_messages = request.messages.len(), "llm complete request");
        let body = ollama_body(&request, false);
        let response: OllamaResponse = self
            .client
            .post_json(&self.endpoint(), HeaderMap::new(), &body)
            .await?;
        Ok(response.into())
    }

    async fn stream_complete(
        &self,
        request: ChatCompletionRequest,
    ) -> Result<futures::stream::BoxStream<'static, Result<ChatChunk>>> {
        let response: String = self
            .client
            .post_json(
                &self.endpoint(),
                HeaderMap::new(),
                &ollama_body(&request, true),
            )
            .await?;
        Ok(futures::stream::iter(parse_ollama_jsonl(&response).into_iter().map(Ok)).boxed())
    }

    fn name(&self) -> &str {
        "ollama"
    }

    fn model(&self) -> &str {
        &self.model
    }
}

fn ollama_body(request: &ChatCompletionRequest, stream: bool) -> Value {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages,
        "stream": stream,
    });
    if let Some(tools) = &request.tools {
        body["tools"] = Value::Array(tools.iter().map(openai_tool).collect());
    }
    if let Some(format) = &request.response_format {
        body["format"] = serde_json::to_value(format).unwrap_or(Value::Null);
    }
    body
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    message: Message,
    #[serde(default)]
    done_reason: Option<String>,
}

impl From<OllamaResponse> for ChatCompletionResponse {
    fn from(value: OllamaResponse) -> Self {
        Self {
            tool_calls: value.message.tool_calls.clone(),
            message: value.message,
            finish_reason: value.done_reason,
        }
    }
}

pub fn parse_ollama_jsonl(input: &str) -> Vec<ChatChunk> {
    input
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .map(|value| ChatChunk {
            content_delta: value
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            finish_reason: value
                .get("done_reason")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            tool_calls: value
                .get("message")
                .and_then(|m| m.get("tool_calls"))
                .cloned()
                .and_then(|v| serde_json::from_value::<Vec<ToolCall>>(v).ok()),
        })
        .collect()
}
