use futures::StreamExt;
use pmflow_common::http::WebhookHttpClient;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tracing::debug;

use crate::provider::{
    ChatChunk, ChatCompletionRequest, ChatCompletionResponse, Message, ResponseFormat, ToolCall,
    ToolDef,
};
use crate::{LlmError, LlmProvider, Result};

pub struct OpenAiCompatProvider {
    base_url: String,
    model: String,
    api_key: String,
    client: WebhookHttpClient,
}

impl OpenAiCompatProvider {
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
        format!("{}/v1/chat/completions", self.base_url)
    }

    fn headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        let value = HeaderValue::from_str(&format!("Bearer {}", self.api_key))
            .map_err(|e| LlmError::Stream(format!("invalid authorization header: {e}")))?;
        headers.insert(AUTHORIZATION, value);
        Ok(headers)
    }
}

#[async_trait::async_trait]
impl LlmProvider for OpenAiCompatProvider {
    async fn complete(&self, request: ChatCompletionRequest) -> Result<ChatCompletionResponse> {
        debug!(model = %request.model, token_messages = request.messages.len(), "llm complete request");
        let body = openai_body(&request, false);
        let response: OpenAiResponse = self
            .client
            .post_json(&self.endpoint(), self.headers()?, &body)
            .await?;
        response.try_into()
    }

    async fn stream_complete(
        &self,
        request: ChatCompletionRequest,
    ) -> Result<futures::stream::BoxStream<'static, Result<ChatChunk>>> {
        let mut body = openai_body(&request, true);
        body["stream"] = Value::Bool(true);
        let response: String = self
            .client
            .post_json(&self.endpoint(), self.headers()?, &body)
            .await?;
        Ok(futures::stream::iter(parse_openai_sse(&response).into_iter().map(Ok)).boxed())
    }

    fn name(&self) -> &str {
        "openai"
    }

    fn model(&self) -> &str {
        &self.model
    }
}

pub(crate) fn openai_tool(tool: &ToolDef) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": tool.description,
            "parameters": tool.parameters,
        }
    })
}

pub(crate) fn openai_body(request: &ChatCompletionRequest, stream: bool) -> Value {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages,
        "stream": stream,
    });
    if let Some(temperature) = request.temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(max_tokens) = request.max_tokens {
        body["max_tokens"] = json!(max_tokens);
    }
    if let Some(tools) = &request.tools {
        body["tools"] = Value::Array(tools.iter().map(openai_tool).collect());
    }
    if let Some(format) = &request.response_format {
        body["response_format"] = match format {
            ResponseFormat::Text => json!({"type": "text"}),
            ResponseFormat::JsonSchema { json_schema } => {
                json!({"type": "json_schema", "json_schema": json_schema})
            }
        };
    }
    body
}

#[derive(Debug, Deserialize)]
struct OpenAiResponse {
    choices: Vec<OpenAiChoice>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: OpenAiMessage,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
struct OpenAiMessage {
    role: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<OpenAiToolCall>>,
}

#[derive(Debug, Deserialize, Serialize)]
struct OpenAiToolCall {
    id: Option<String>,
    function: OpenAiFunctionCall,
}

#[derive(Debug, Deserialize, Serialize)]
struct OpenAiFunctionCall {
    name: String,
    arguments: Value,
}

impl From<OpenAiToolCall> for ToolCall {
    fn from(call: OpenAiToolCall) -> Self {
        Self {
            id: call.id,
            name: call.function.name,
            arguments: call.function.arguments,
        }
    }
}

impl TryFrom<OpenAiResponse> for ChatCompletionResponse {
    type Error = LlmError;

    fn try_from(value: OpenAiResponse) -> Result<Self> {
        let choice = value
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| LlmError::Stream("missing choice".to_string()))?;
        let tool_calls = choice
            .message
            .tool_calls
            .map(|calls| calls.into_iter().map(ToolCall::from).collect::<Vec<_>>());
        let message = Message {
            role: choice.message.role,
            content: choice.message.content.unwrap_or_default(),
            tool_calls: tool_calls.clone(),
        };
        Ok(Self {
            message,
            finish_reason: choice.finish_reason,
            tool_calls,
        })
    }
}

pub fn parse_openai_sse(input: &str) -> Vec<ChatChunk> {
    input
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .take_while(|data| data.trim() != "[DONE]")
        .filter_map(|data| serde_json::from_str::<Value>(data).ok())
        .filter_map(|value| {
            let choice = value.get("choices")?.as_array()?.first()?;
            let delta = choice.get("delta")?;
            Some(ChatChunk {
                content_delta: delta
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                finish_reason: choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                tool_calls: None,
            })
        })
        .collect()
}
