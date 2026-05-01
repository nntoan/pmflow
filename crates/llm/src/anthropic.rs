use futures::StreamExt;
use pmflow_common::http::WebhookHttpClient;
use reqwest::header::{HeaderMap, HeaderValue};
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::debug;

use crate::provider::{
    ChatChunk, ChatCompletionRequest, ChatCompletionResponse, Message, ResponseFormat, ToolCall,
    ToolDef,
};
use crate::{LlmError, LlmProvider, Result};

pub struct AnthropicProvider {
    base_url: String,
    model: String,
    api_key: String,
    client: WebhookHttpClient,
}

impl AnthropicProvider {
    pub fn new(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            model: model.into(),
            api_key: api_key.into(),
            client: WebhookHttpClient::new(),
        }
    }

    fn endpoint(&self) -> String {
        format!("{}/v1/messages", self.base_url)
    }

    fn headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        let key = HeaderValue::from_str(&self.api_key)
            .map_err(|e| LlmError::Stream(format!("invalid anthropic api key header: {e}")))?;
        headers.insert("x-api-key", key);
        headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
        Ok(headers)
    }
}

#[async_trait::async_trait]
impl LlmProvider for AnthropicProvider {
    async fn complete(&self, request: ChatCompletionRequest) -> Result<ChatCompletionResponse> {
        debug!(model = %request.model, token_messages = request.messages.len(), "llm complete request");
        let response: AnthropicResponse = self
            .client
            .post_json(
                &self.endpoint(),
                self.headers()?,
                &anthropic_body(&request, false),
            )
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
                self.headers()?,
                &anthropic_body(&request, true),
            )
            .await?;
        Ok(futures::stream::iter(parse_anthropic_sse(&response).into_iter().map(Ok)).boxed())
    }

    fn name(&self) -> &str {
        "anthropic"
    }

    fn model(&self) -> &str {
        &self.model
    }
}

pub fn anthropic_body(request: &ChatCompletionRequest, stream: bool) -> Value {
    let mut system_parts = Vec::new();
    let messages: Vec<Value> = request
        .messages
        .iter()
        .filter_map(|message| {
            if message.role == "system" {
                system_parts.push(message.content.clone());
                None
            } else {
                Some(json!({"role": message.role, "content": message.content}))
            }
        })
        .collect();

    if let Some(ResponseFormat::JsonSchema { json_schema }) = &request.response_format {
        system_parts.push(format!(
            "Return only JSON matching this JSON Schema: {}",
            json_schema
        ));
    }

    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens.unwrap_or(1024),
        "messages": messages,
        "stream": stream,
    });
    if !system_parts.is_empty() {
        body["system"] = Value::String(system_parts.join("\n\n"));
    }
    if let Some(temperature) = request.temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(tools) = &request.tools {
        body["tools"] = Value::Array(tools.iter().map(anthropic_tool).collect());
    }
    body
}

fn anthropic_tool(tool: &ToolDef) -> Value {
    json!({
        "name": tool.name,
        "description": tool.description,
        "input_schema": tool.parameters,
    })
}

#[derive(Debug, Deserialize)]
struct AnthropicResponse {
    content: Vec<AnthropicContent>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum AnthropicContent {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
}

impl From<AnthropicResponse> for ChatCompletionResponse {
    fn from(value: AnthropicResponse) -> Self {
        let mut content = String::new();
        let mut tool_calls = Vec::new();
        for block in value.content {
            match block {
                AnthropicContent::Text { text } => content.push_str(&text),
                AnthropicContent::ToolUse { id, name, input } => tool_calls.push(ToolCall {
                    id: Some(id),
                    name,
                    arguments: input,
                }),
            }
        }
        let tool_calls = (!tool_calls.is_empty()).then_some(tool_calls);
        Self {
            message: Message {
                role: "assistant".to_string(),
                content,
                tool_calls: tool_calls.clone(),
            },
            finish_reason: value.stop_reason,
            tool_calls,
        }
    }
}

pub fn parse_anthropic_sse(input: &str) -> Vec<ChatChunk> {
    input
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|data| serde_json::from_str::<Value>(data).ok())
        .filter_map(|value| {
            let event_type = value.get("type").and_then(Value::as_str)?;
            match event_type {
                "content_block_delta" => Some(ChatChunk {
                    content_delta: value
                        .get("delta")
                        .and_then(|d| d.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    finish_reason: None,
                    tool_calls: None,
                }),
                "message_delta" => Some(ChatChunk {
                    content_delta: String::new(),
                    finish_reason: value
                        .get("delta")
                        .and_then(|d| d.get("stop_reason"))
                        .and_then(Value::as_str)
                        .map(ToString::to_string),
                    tool_calls: None,
                }),
                _ => None,
            }
        })
        .collect()
}
