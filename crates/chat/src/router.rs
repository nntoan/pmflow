use std::collections::HashSet;

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use futures::StreamExt;
use pmflow_llm::{
    ChatChunk, ChatCompletionRequest, ChatCompletionResponse, LlmProvider, Message, ResponseFormat,
    ToolCall, ToolDef,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::history::{ChatHistory, ChatMessage};

const ROUTER_PROMPT: &str = include_str!("../templates/router_prompt.md");
const DEFAULT_CONTEXT_WINDOW: usize = 12;
const MAX_CONTEXT_BYTES: usize = 24_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContextDepth {
    Minimal,
    #[default]
    Standard,
    Full,
}

impl ContextDepth {
    pub fn token_budget(self) -> usize {
        match self {
            Self::Minimal => 1_500,
            Self::Standard => 4_000,
            Self::Full => 8_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    TicketStatus,
    SprintHealth,
    AssigneeWorkload,
    BugReport,
    PrReview,
    ConfluenceSearch,
    AlertHistory,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SprintRef {
    Active,
    #[serde(alias = "ByName")]
    ByName(String),
    #[serde(alias = "ByNumber")]
    ByNumber(u32),
    Last(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: Option<String>,
    pub end: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    Status(Vec<String>),
    Assignee(String),
    Priority(Vec<String>),
    #[serde(alias = "TicketKey")]
    TicketKey(String),
    Component(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueryPlan {
    pub intent: Intent,
    pub project: Option<String>,
    pub sprint: Option<SprintRef>,
    pub time_range: Option<TimeRange>,
    #[serde(default)]
    pub filters: Vec<Filter>,
    pub group_by: Option<String>,
    pub limit: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl QueryPlan {
    pub fn help_with_error(error: impl Into<String>) -> Self {
        Self {
            intent: Intent::Help,
            project: None,
            sprint: None,
            time_range: None,
            filters: Vec::new(),
            group_by: None,
            limit: Some(5),
            error: Some(error.into()),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.limit == Some(0) {
            return Err(anyhow!("limit must be greater than zero"));
        }
        if let Some(limit) = self.limit {
            if limit > 500 {
                return Err(anyhow!("limit must not exceed 500"));
            }
        }
        Ok(())
    }
}

#[async_trait]
pub trait ContextAssembler: Send + Sync {
    async fn assemble(&self, query: &str, depth: ContextDepth) -> Result<String>;
}

#[derive(Debug, Clone)]
pub struct StaticContextAssembler {
    context: String,
}

impl StaticContextAssembler {
    pub fn new(context: impl Into<String>) -> Self {
        Self {
            context: context.into(),
        }
    }
}

#[async_trait]
impl ContextAssembler for StaticContextAssembler {
    async fn assemble(&self, _query: &str, _depth: ContextDepth) -> Result<String> {
        Ok(self.context.clone())
    }
}

#[async_trait]
pub trait ToolDispatcher: Send + Sync {
    async fn dispatch(&self, call: ToolCall) -> Result<String>;
    fn tool_defs(&self) -> Vec<ToolDef>;
}

#[derive(Debug, Default)]
pub struct NoopToolDispatcher;

#[async_trait]
impl ToolDispatcher for NoopToolDispatcher {
    async fn dispatch(&self, call: ToolCall) -> Result<String> {
        Ok(json!({"tool": call.name, "status": "not_configured"}).to_string())
    }

    fn tool_defs(&self) -> Vec<ToolDef> {
        Vec::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatReply {
    pub content: String,
    pub tool_results: Vec<String>,
}

pub struct ChatRouter<'a> {
    llm: &'a dyn LlmProvider,
    history: &'a dyn ChatHistory,
    context: &'a dyn ContextAssembler,
    tools: &'a dyn ToolDispatcher,
    session_id: String,
    depth: ContextDepth,
    context_window: usize,
    max_context_bytes: usize,
}

impl<'a> ChatRouter<'a> {
    pub fn new(
        llm: &'a dyn LlmProvider,
        history: &'a dyn ChatHistory,
        context: &'a dyn ContextAssembler,
        tools: &'a dyn ToolDispatcher,
        session_id: impl Into<String>,
        depth: ContextDepth,
    ) -> Self {
        Self {
            llm,
            history,
            context,
            tools,
            session_id: session_id.into(),
            depth,
            context_window: DEFAULT_CONTEXT_WINDOW,
            max_context_bytes: MAX_CONTEXT_BYTES,
        }
    }

    pub fn with_limits(mut self, context_window: usize, max_context_bytes: usize) -> Self {
        self.context_window = context_window;
        self.max_context_bytes = max_context_bytes;
        self
    }

    pub async fn route(&self, user_message: &str) -> Result<ChatReply> {
        let response = self.initial_completion(user_message).await?;
        let tool_calls = response
            .tool_calls
            .clone()
            .or_else(|| response.message.tool_calls.clone())
            .unwrap_or_default();
        if tool_calls.is_empty() {
            self.persist_turn(user_message, &response.message.content, None)
                .await?;
            return Ok(ChatReply {
                content: response.message.content,
                tool_results: Vec::new(),
            });
        }

        let mut tool_results = Vec::with_capacity(tool_calls.len());
        for call in tool_calls {
            tool_results.push(self.tools.dispatch(call).await?);
        }

        let final_response = self
            .final_completion(user_message, &response, &tool_results)
            .await?;
        self.persist_turn(
            user_message,
            &final_response.message.content,
            Some(&tool_results),
        )
        .await?;

        Ok(ChatReply {
            content: final_response.message.content,
            tool_results,
        })
    }

    pub async fn route_streaming(&self, user_message: &str) -> Result<ChatReply> {
        let messages = self.build_messages(user_message, &[]).await?;
        let mut request = ChatCompletionRequest::new(self.llm.model(), messages);
        let tools = self.tools.tool_defs();
        if !tools.is_empty() {
            request.tools = Some(tools);
        }
        let mut stream = self.llm.stream_complete(request).await?;
        let mut content = String::new();
        let mut tool_calls = Vec::new();
        while let Some(chunk) = stream.next().await {
            let ChatChunk {
                content_delta,
                tool_calls: chunk_tools,
                ..
            } = chunk?;
            content.push_str(&content_delta);
            if let Some(calls) = chunk_tools {
                tool_calls.extend(calls);
            }
        }

        if tool_calls.is_empty() {
            self.persist_turn(user_message, &content, None).await?;
            return Ok(ChatReply {
                content,
                tool_results: Vec::new(),
            });
        }

        let mut tool_results = Vec::with_capacity(tool_calls.len());
        for call in tool_calls {
            tool_results.push(self.tools.dispatch(call).await?);
        }
        let response = ChatCompletionResponse {
            message: Message::new("assistant", content),
            finish_reason: Some("tool_calls".to_owned()),
            tool_calls: None,
        };
        let final_response = self
            .final_completion(user_message, &response, &tool_results)
            .await?;
        self.persist_turn(
            user_message,
            &final_response.message.content,
            Some(&tool_results),
        )
        .await?;
        Ok(ChatReply {
            content: final_response.message.content,
            tool_results,
        })
    }

    async fn initial_completion(&self, user_message: &str) -> Result<ChatCompletionResponse> {
        let messages = self.build_messages(user_message, &[]).await?;
        let mut request = ChatCompletionRequest::new(self.llm.model(), messages);
        let tools = self.tools.tool_defs();
        if !tools.is_empty() {
            request.tools = Some(tools);
        }
        self.llm.complete(request).await.map_err(Into::into)
    }

    async fn final_completion(
        &self,
        user_message: &str,
        first_response: &ChatCompletionResponse,
        tool_results: &[String],
    ) -> Result<ChatCompletionResponse> {
        let mut messages = self.build_messages(user_message, tool_results).await?;
        messages.push(first_response.message.clone());
        messages.push(Message::new("tool", tool_results.join("\n")));
        self.llm
            .complete(ChatCompletionRequest::new(self.llm.model(), messages))
            .await
            .map_err(Into::into)
    }

    async fn build_messages(
        &self,
        user_message: &str,
        tool_results: &[String],
    ) -> Result<Vec<Message>> {
        let assembled = self.context.assemble(user_message, self.depth).await?;
        let mut messages = vec![Message::new(
            "system",
            format!(
                "You are pmflow chat. Route user requests using cached PM context and tools only. Context depth: {:?}.\n{}",
                self.depth, assembled
            ),
        )];
        let history = self
            .history
            .recent(&self.session_id, self.context_window)
            .await?;
        for msg in truncate_history(history, self.max_context_bytes) {
            messages.push(Message::new(msg.role, msg.content));
        }
        for result in tool_results {
            messages.push(Message::new("tool", result.clone()));
        }
        messages.push(Message::new("user", user_message));
        Ok(messages)
    }

    async fn persist_turn(
        &self,
        user_message: &str,
        assistant_message: &str,
        tool_results: Option<&[String]>,
    ) -> Result<()> {
        self.history
            .append(&self.session_id, "user", user_message, None)
            .await?;
        if let Some(results) = tool_results {
            for result in results {
                self.history
                    .append(&self.session_id, "tool", result, None)
                    .await?;
            }
        }
        self.history
            .append(&self.session_id, "assistant", assistant_message, None)
            .await
    }
}

pub async fn plan(query: &str, llm: &dyn LlmProvider, depth: ContextDepth) -> Result<QueryPlan> {
    let prompt = format!("{ROUTER_PROMPT}\n\nContext depth: {depth:?}\nUser query: {query}");
    let mut request = ChatCompletionRequest::new(
        llm.model(),
        vec![
            Message::new("system", ROUTER_PROMPT),
            Message::new("user", prompt),
        ],
    );
    request.response_format = Some(ResponseFormat::JsonSchema {
        json_schema: query_plan_schema(),
    });
    let response = match llm.complete(request).await {
        Ok(response) => response,
        Err(err) => return Ok(QueryPlan::help_with_error(err.to_string())),
    };
    parse_query_plan(&response.message.content)
}

fn parse_query_plan(content: &str) -> Result<QueryPlan> {
    let value = serde_json::from_str::<Value>(content)
        .with_context(|| format!("router returned malformed JSON: {content}"));
    let value = match value {
        Ok(value) => value,
        Err(err) => return Ok(QueryPlan::help_with_error(err.to_string())),
    };
    if let Err(err) = reject_unknown_top_level_fields(&value) {
        return Ok(QueryPlan::help_with_error(err.to_string()));
    }
    let plan = serde_json::from_value::<QueryPlan>(value);
    match plan {
        Ok(plan) => match plan.validate() {
            Ok(()) => Ok(plan),
            Err(err) => Ok(QueryPlan::help_with_error(err.to_string())),
        },
        Err(err) => Ok(QueryPlan::help_with_error(err.to_string())),
    }
}

fn reject_unknown_top_level_fields(value: &Value) -> Result<()> {
    let allowed: HashSet<&str> = [
        "intent",
        "project",
        "sprint",
        "time_range",
        "filters",
        "group_by",
        "limit",
        "error",
    ]
    .into_iter()
    .collect();
    let object = value
        .as_object()
        .ok_or_else(|| anyhow!("query plan must be a JSON object"))?;
    for key in object.keys() {
        if !allowed.contains(key.as_str()) {
            return Err(anyhow!("unknown query plan field: {key}"));
        }
    }
    Ok(())
}

fn query_plan_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["intent", "filters"],
        "properties": {
            "intent": {"enum": ["ticket_status", "sprint_health", "assignee_workload", "bug_report", "pr_review", "confluence_search", "alert_history", "help"]},
            "project": {"type": ["string", "null"]},
            "sprint": {"type": ["object", "string", "null"]},
            "time_range": {"type": ["object", "null"]},
            "filters": {"type": "array"},
            "group_by": {"type": ["string", "null"]},
            "limit": {"type": ["integer", "null"], "minimum": 1, "maximum": 500}
        }
    })
}

fn truncate_history(history: Vec<ChatMessage>, max_bytes: usize) -> Vec<ChatMessage> {
    let mut selected = Vec::new();
    let mut total = 0usize;
    for message in history.into_iter().rev() {
        let len = message.content.len();
        if total + len > max_bytes && !selected.is_empty() {
            break;
        }
        total += len;
        selected.push(message);
        if total >= max_bytes {
            break;
        }
    }
    selected.reverse();
    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_from_oldest_side() {
        let history = vec![
            ChatMessage::new("user", "first"),
            ChatMessage::new("assistant", "second"),
            ChatMessage::new("user", "third"),
        ];
        let truncated = truncate_history(history, 11);
        assert_eq!(truncated.len(), 2);
        assert_eq!(truncated[0].content, "second");
    }
}
