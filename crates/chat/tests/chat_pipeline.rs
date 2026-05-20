use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use async_trait::async_trait;
use chrono::Utc;
use futures::stream::{self, BoxStream};
use pmflow_cache::dao::alerts::{upsert_alert_state, AlertStateRow};
use pmflow_cache::dao::issues::{upsert_issue, IssueRow};
use pmflow_cache::dao::pages::{upsert_page, ConfluencePageRow};
use pmflow_cache::dao::prs::{
    upsert_pr, upsert_pr_jira_link, PrJiraLinkRow, PrLinkSource, PullRequestRow,
};
use pmflow_cache::dao::sprints::{upsert_sprint, SprintRow};
use pmflow_cache::Cache;
use pmflow_chat::commands::{CommandOutcome, CommandRegistry, SlashCommandAction};
use pmflow_chat::executor::execute;
use pmflow_chat::history::{ChatHistory, InMemoryHistory, SqliteHistory};
use pmflow_chat::router::{
    plan, ChatRouter, ContextDepth, Filter, Intent, QueryPlan, SprintRef, StaticContextAssembler,
    ToolDispatcher,
};
use pmflow_chat::summarizer::{summarize, summarize_checked, CostConfirmation};
use pmflow_common::config::JiraConfig;
use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::{Credential, SecretString};
use pmflow_domain::{Project, ProjectKey};
use pmflow_llm::{
    ChatChunk, ChatCompletionRequest, ChatCompletionResponse, LlmError, LlmProvider, Message,
    PromptCostGuard, ToolCall, ToolDef,
};
use pmflow_orchestrator::{ProjectOrchestrator, SprintScope};
use serde_json::{json, Value};
use tempfile::TempDir;
use url::Url;

struct MockProvider {
    responses: Arc<Mutex<Vec<std::result::Result<ChatCompletionResponse, LlmError>>>>,
    requests: Arc<Mutex<Vec<ChatCompletionRequest>>>,
    chunks: Vec<ChatChunk>,
}

impl MockProvider {
    fn new(contents: Vec<&str>) -> Self {
        Self {
            responses: Arc::new(Mutex::new(
                contents
                    .into_iter()
                    .map(|content| Ok(response(content)))
                    .collect(),
            )),
            requests: Arc::new(Mutex::new(Vec::new())),
            chunks: Vec::new(),
        }
    }

    fn with_response_objects(responses: Vec<ChatCompletionResponse>) -> Self {
        Self {
            responses: Arc::new(Mutex::new(responses.into_iter().map(Ok).collect())),
            requests: Arc::new(Mutex::new(Vec::new())),
            chunks: Vec::new(),
        }
    }

    fn with_error() -> Self {
        Self {
            responses: Arc::new(Mutex::new(vec![Err(LlmError::Stream("boom".to_owned()))])),
            requests: Arc::new(Mutex::new(Vec::new())),
            chunks: Vec::new(),
        }
    }

    fn with_chunks(chunks: Vec<&str>) -> Self {
        Self {
            responses: Arc::new(Mutex::new(vec![Ok(response("stream final"))])),
            requests: Arc::new(Mutex::new(Vec::new())),
            chunks: chunks
                .into_iter()
                .map(|content_delta| ChatChunk {
                    content_delta: content_delta.to_owned(),
                    finish_reason: None,
                    tool_calls: None,
                })
                .collect(),
        }
    }

    fn requests(&self) -> Vec<ChatCompletionRequest> {
        self.requests.lock().expect("requests lock").clone()
    }
}

#[async_trait]
impl LlmProvider for MockProvider {
    async fn complete(
        &self,
        request: ChatCompletionRequest,
    ) -> pmflow_llm::Result<ChatCompletionResponse> {
        self.requests.lock().expect("requests lock").push(request);
        self.responses.lock().expect("responses lock").remove(0)
    }

    async fn stream_complete(
        &self,
        request: ChatCompletionRequest,
    ) -> pmflow_llm::Result<BoxStream<'static, pmflow_llm::Result<ChatChunk>>> {
        self.requests.lock().expect("requests lock").push(request);
        Ok(Box::pin(stream::iter(
            self.chunks.clone().into_iter().map(Ok),
        )))
    }

    fn name(&self) -> &str {
        "mock"
    }

    fn model(&self) -> &str {
        "mock-model"
    }
}

#[derive(Default)]
struct RecordingTools {
    calls: Mutex<Vec<ToolCall>>,
}

#[async_trait]
impl ToolDispatcher for RecordingTools {
    async fn dispatch(&self, call: ToolCall) -> Result<String> {
        self.calls.lock().expect("calls lock").push(call.clone());
        Ok(json!({"name": call.name, "ok": true}).to_string())
    }

    fn tool_defs(&self) -> Vec<ToolDef> {
        vec![ToolDef {
            name: "jira_get_issue".to_owned(),
            description: "Get cached Jira issue".to_owned(),
            parameters: json!({"type":"object"}),
        }]
    }
}

impl RecordingTools {
    fn count(&self) -> usize {
        self.calls.lock().expect("calls lock").len()
    }
}

fn response(content: &str) -> ChatCompletionResponse {
    ChatCompletionResponse {
        message: Message::new("assistant", content),
        finish_reason: Some("stop".to_owned()),
        tool_calls: None,
    }
}

fn tool_response() -> ChatCompletionResponse {
    ChatCompletionResponse {
        message: Message {
            role: "assistant".to_owned(),
            content: "need tool".to_owned(),
            tool_calls: Some(vec![ToolCall {
                id: Some("1".to_owned()),
                name: "jira_get_issue".to_owned(),
                arguments: json!({"key":"PM-1"}),
            }]),
        },
        finish_reason: Some("tool_calls".to_owned()),
        tool_calls: None,
    }
}

async fn fixture_cache() -> (TempDir, Cache) {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = Cache::open(dir.path().join("cache.sqlite"))
        .await
        .expect("cache open");
    seed_cache(&cache).await;
    (dir, cache)
}

async fn seed_cache(cache: &Cache) {
    let now = Utc::now();
    upsert_issue(
        cache.pool(),
        &IssueRow {
            key: "PM-1".to_owned(),
            project_key: "PM".to_owned(),
            summary: Some("Fix login".to_owned()),
            status: Some("In Progress".to_owned()),
            assignee: Some("Ada".to_owned()),
            sprint_id: Some(10),
            story_points: Some(5.0),
            original_estimate_hours: None,
            time_spent_hours: None,
            severity: Some("Critical".to_owned()),
            issue_type: Some("Bug".to_owned()),
            created_at: Some(now),
            updated_at: Some(now),
            raw_json: json!({"fields":{"components":[{"name":"auth"}]}}),
            fetched_at: now,
        },
    )
    .await
    .expect("upsert issue");
    upsert_issue(
        cache.pool(),
        &IssueRow {
            key: "PM-2".to_owned(),
            project_key: "PM".to_owned(),
            summary: Some("Ship dashboard".to_owned()),
            status: Some("Done".to_owned()),
            assignee: Some("Grace".to_owned()),
            sprint_id: Some(10),
            story_points: Some(3.0),
            original_estimate_hours: None,
            time_spent_hours: None,
            severity: Some("Major".to_owned()),
            issue_type: Some("Story".to_owned()),
            created_at: Some(now),
            updated_at: Some(now),
            raw_json: json!({}),
            fetched_at: now,
        },
    )
    .await
    .expect("upsert issue 2");
    upsert_sprint(
        cache.pool(),
        &SprintRow {
            id: 10,
            board_id: 1,
            project_key: "PM".to_owned(),
            name: Some("Sprint 10".to_owned()),
            state: Some("active".to_owned()),
            start_date: Some(now),
            end_date: Some(now),
            complete_date: None,
            fetched_at: now,
        },
    )
    .await
    .expect("upsert sprint");
    upsert_pr(
        cache.pool(),
        &PullRequestRow {
            id: "42".to_owned(),
            repo: "pmflow".to_owned(),
            title: Some("Fix PM-1".to_owned()),
            state: Some("OPEN".to_owned()),
            author: Some("Ada".to_owned()),
            source_branch: Some("PM-1-fix".to_owned()),
            target_branch: Some("main".to_owned()),
            created_at: Some(now),
            updated_at: Some(now),
            raw_json: json!({}),
            fetched_at: now,
        },
    )
    .await
    .expect("upsert pr");
    upsert_pr_jira_link(
        cache.pool(),
        &PrJiraLinkRow {
            pr_id: "42".to_owned(),
            ticket_key: "PM-1".to_owned(),
            source: PrLinkSource::Branch,
            confidence: 0.9,
        },
    )
    .await
    .expect("upsert link");
    upsert_page(
        cache.pool(),
        &ConfluencePageRow {
            id: "abc".to_owned(),
            space_key: Some("PM".to_owned()),
            title: Some("Runbook".to_owned()),
            body_storage: Some("auth details".to_owned()),
            version: Some(1),
            updated_at: Some(now),
            fetched_at: now,
        },
    )
    .await
    .expect("upsert page");
    upsert_alert_state(
        cache.pool(),
        &AlertStateRow {
            rule_id: "stale".to_owned(),
            ticket_key: "PM-1".to_owned(),
            snooze_until: None,
            ack_at: Some(now),
        },
    )
    .await
    .expect("upsert alert");
}

fn orchestrator(cache: Cache) -> (Arc<Cache>, ProjectOrchestrator) {
    let cache = Arc::new(cache);
    let project = Project {
        key: "PM".parse::<ProjectKey>().expect("project key"),
        name: "PM".to_owned(),
        board_ids: vec![1],
        meta: None,
    };
    let jira = Arc::new(pmflow_jira_client::JiraClient::new(
        Url::parse("https://jira.invalid").expect("url"),
        Credential::new("user".to_owned(), "token".to_owned()),
    ));
    let bb = Arc::new(pmflow_bitbucket_client::BitbucketClient::new_with_base_url(
        ReadOnlyHttpClient::new(),
        "workspace".to_owned(),
        Credential::new("user".to_owned(), "token".to_owned()),
        "https://bitbucket.invalid".to_owned(),
    ));
    let conf = Arc::new(
        pmflow_confluence_client::ConfluenceClient::new(
            "https://confluence.invalid",
            SecretString::from("token".to_owned()),
            ReadOnlyHttpClient::new(),
        )
        .expect("confluence"),
    );
    let orch = ProjectOrchestrator::new(
        project,
        jira,
        Some(bb),
        conf,
        Arc::clone(&cache),
        1,
        SprintScope::All,
        JiraConfig::default(),
    );
    (cache, orch)
}

fn plan_for(intent: Intent) -> QueryPlan {
    QueryPlan {
        intent,
        project: Some("PM".to_owned()),
        sprint: None,
        time_range: None,
        filters: Vec::new(),
        group_by: None,
        limit: Some(20),
        error: None,
    }
}

#[tokio::test]
async fn routing_happy_path_persists_turn() {
    let provider = MockProvider::new(vec!["PM-1 is in progress"]);
    let history = InMemoryHistory::default();
    let tools = RecordingTools::default();
    let context = StaticContextAssembler::new("project PM");
    let router = ChatRouter::new(
        &provider,
        &history,
        &context,
        &tools,
        "s1",
        ContextDepth::Standard,
    );
    let reply = router.route("status PM-1").await.expect("route");
    assert!(reply.content.contains("PM-1"));
    assert_eq!(history.recent("s1", 10).await.expect("history").len(), 2);
}

#[tokio::test]
async fn multi_turn_history_preservation() {
    let provider = MockProvider::new(vec!["second answer"]);
    let history = InMemoryHistory::default();
    history
        .append("s1", "user", "first question", None)
        .await
        .expect("append");
    history
        .append("s1", "assistant", "first answer", None)
        .await
        .expect("append");
    let tools = RecordingTools::default();
    let context = StaticContextAssembler::new("ctx");
    ChatRouter::new(
        &provider,
        &history,
        &context,
        &tools,
        "s1",
        ContextDepth::Standard,
    )
    .route("second question")
    .await
    .expect("route");
    let request = provider.requests().remove(0);
    assert!(request
        .messages
        .iter()
        .any(|m| m.content == "first question"));
}

#[tokio::test]
async fn tool_call_dispatch_invocation() {
    let provider =
        MockProvider::with_response_objects(vec![tool_response(), response("tool says PM-1")]);
    let history = InMemoryHistory::default();
    let tools = RecordingTools::default();
    let context = StaticContextAssembler::new("ctx");
    let reply = ChatRouter::new(
        &provider,
        &history,
        &context,
        &tools,
        "s1",
        ContextDepth::Standard,
    )
    .route("inspect PM-1")
    .await
    .expect("route");
    assert_eq!(tools.count(), 1);
    assert!(reply.tool_results[0].contains("jira_get_issue"));
}

#[tokio::test]
async fn provider_error_propagates_from_chat_router() {
    let provider = MockProvider::with_error();
    let history = InMemoryHistory::default();
    let tools = RecordingTools::default();
    let context = StaticContextAssembler::new("ctx");
    let err = ChatRouter::new(
        &provider,
        &history,
        &context,
        &tools,
        "s1",
        ContextDepth::Standard,
    )
    .route("fail")
    .await
    .expect_err("error");
    assert!(err.to_string().contains("boom"));
}

#[tokio::test]
async fn streaming_chunk_assembly() {
    let provider = MockProvider::with_chunks(vec!["PM", "-1 ", "done"]);
    let history = InMemoryHistory::default();
    let tools = RecordingTools::default();
    let context = StaticContextAssembler::new("ctx");
    let reply = ChatRouter::new(
        &provider,
        &history,
        &context,
        &tools,
        "s1",
        ContextDepth::Standard,
    )
    .route_streaming("stream")
    .await
    .expect("stream");
    assert_eq!(reply.content, "PM-1 done");
}

#[tokio::test]
async fn context_window_truncation() {
    let provider = MockProvider::new(vec!["ok"]);
    let history = InMemoryHistory::default();
    history
        .append("s1", "user", "old", None)
        .await
        .expect("append");
    history
        .append("s1", "assistant", "new", None)
        .await
        .expect("append");
    let tools = RecordingTools::default();
    let context = StaticContextAssembler::new("ctx");
    ChatRouter::new(
        &provider,
        &history,
        &context,
        &tools,
        "s1",
        ContextDepth::Standard,
    )
    .with_limits(10, 4)
    .route("now")
    .await
    .expect("route");
    let request = provider.requests().remove(0);
    assert!(!request.messages.iter().any(|m| m.content == "old"));
    assert!(request.messages.iter().any(|m| m.content == "new"));
}

#[tokio::test]
async fn router_parses_well_formed_llm_json() {
    let provider = MockProvider::new(vec![
        r#"{"intent":"ticket_status","project":"PM","sprint":null,"time_range":null,"filters":[{"TicketKey":"PM-1"}],"group_by":null,"limit":1}"#,
    ]);
    let parsed = plan("status PM-1", &provider, ContextDepth::Standard)
        .await
        .expect("plan");
    assert_eq!(parsed.intent, Intent::TicketStatus);
}

#[tokio::test]
async fn malformed_json_fallback() {
    let provider = MockProvider::new(vec!["not json"]);
    let parsed = plan("status PM-1", &provider, ContextDepth::Standard)
        .await
        .expect("plan");
    assert_eq!(parsed.intent, Intent::Help);
    assert!(parsed.error.expect("error").contains("malformed"));
}

#[tokio::test]
async fn summarizer_respects_depth() {
    let plan = plan_for(Intent::TicketStatus);
    let result = pmflow_chat::executor::ExecutionResult {
        rows: vec![HashMap::from([("key".to_owned(), json!("PM-1"))])],
        summary_facts: HashMap::new(),
    };
    let provider = MockProvider::new(vec![
        "minimal",
        "standard with facts",
        "full with facts and context",
    ]);
    let minimal = summarize(&plan, &result, &provider, ContextDepth::Minimal)
        .await
        .expect("minimal");
    let standard = summarize(&plan, &result, &provider, ContextDepth::Standard)
        .await
        .expect("standard");
    let full = summarize(&plan, &result, &provider, ContextDepth::Full)
        .await
        .expect("full");
    assert!(minimal.len() < standard.len());
    assert!(standard.len() < full.len());
}

#[tokio::test]
async fn slash_commands() {
    let mut registry = CommandRegistry::new();
    registry
        .register_plugin_command("/triage", "Run triage plugin")
        .expect("plugin");
    assert!(registry.help_text().contains("/triage"));
    let depth = registry.parse("/depth full").expect("parse").expect("cmd");
    assert_eq!(
        depth.action,
        SlashCommandAction::SetDepth(ContextDepth::Full)
    );
    let plugin = registry.parse("/triage PM-1").expect("parse").expect("cmd");
    assert!(matches!(plugin.action, SlashCommandAction::Plugin { .. }));
    let history = InMemoryHistory::default();
    let outcome = registry
        .handle_builtin(
            &registry.parse("/help").expect("parse").expect("cmd"),
            "s1",
            &history,
        )
        .await
        .expect("handle");
    assert!(matches!(outcome, CommandOutcome::Handled(text) if text.contains("/help")));
}

#[tokio::test]
async fn history_persists_and_reverse_searches() {
    let (_dir, cache) = fixture_cache().await;
    let history = SqliteHistory::new(Arc::new(cache));
    history
        .append("s1", "user", "status PM-1", Some(3))
        .await
        .expect("append");
    history
        .append("s1", "assistant", "PM-1 is open", Some(4))
        .await
        .expect("append");
    let found = history.search("status", 5).await.expect("search");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].content, "status PM-1");
}

#[tokio::test]
async fn cost_confirm_prompt() {
    let plan = plan_for(Intent::TicketStatus);
    let big = "x".repeat(25_000);
    let result = pmflow_chat::executor::ExecutionResult {
        rows: vec![HashMap::from([("blob".to_owned(), Value::String(big))])],
        summary_facts: HashMap::new(),
    };
    let provider = MockProvider::new(vec!["should not be called"]);
    let summary = summarize_checked(
        &plan,
        &result,
        &provider,
        ContextDepth::Full,
        &PromptCostGuard::for_cloud_default(),
        false,
    )
    .await
    .expect("summary");
    assert!(matches!(
        summary.cost_confirmation,
        CostConfirmation::Required(_)
    ));
    assert!(provider.requests().is_empty());
}

#[tokio::test]
async fn executor_ticket_status() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let mut plan = plan_for(Intent::TicketStatus);
    plan.filters = vec![Filter::TicketKey("PM-1".to_owned())];
    let result = execute(&plan, &orch, &cache).await.expect("execute");
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0]["key"], json!("PM-1"));
}

#[tokio::test]
async fn executor_sprint_health() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let mut plan = plan_for(Intent::SprintHealth);
    plan.sprint = Some(SprintRef::Active);
    let result = execute(&plan, &orch, &cache).await.expect("execute");
    assert_eq!(result.rows[0]["issue_count"], json!(2));
}

#[tokio::test]
async fn executor_assignee_workload() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let result = execute(&plan_for(Intent::AssigneeWorkload), &orch, &cache)
        .await
        .expect("execute");
    assert_eq!(result.rows.len(), 2);
}

#[tokio::test]
async fn executor_bug_report() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let result = execute(&plan_for(Intent::BugReport), &orch, &cache)
        .await
        .expect("execute");
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0]["issue_type"], json!("Bug"));
}

#[tokio::test]
async fn executor_pr_review() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let mut plan = plan_for(Intent::PrReview);
    plan.filters = vec![Filter::TicketKey("PM-1".to_owned())];
    let result = execute(&plan, &orch, &cache).await.expect("execute");
    assert_eq!(result.rows[0]["pr_id"], json!("42"));
}

#[tokio::test]
async fn executor_confluence_search() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let result = execute(&plan_for(Intent::ConfluenceSearch), &orch, &cache)
        .await
        .expect("execute");
    assert_eq!(result.rows[0]["title"], json!("Runbook"));
}

#[tokio::test]
async fn executor_alert_history() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let mut plan = plan_for(Intent::AlertHistory);
    plan.filters = vec![
        Filter::TicketKey("PM-1".to_owned()),
        Filter::Component("stale".to_owned()),
    ];
    let result = execute(&plan, &orch, &cache).await.expect("execute");
    assert_eq!(result.rows[0]["rule_id"], json!("stale"));
}

#[tokio::test]
async fn e2e_ticket_status() {
    let (_dir, cache) = fixture_cache().await;
    let (cache, orch) = orchestrator(cache);
    let router_llm = MockProvider::new(vec![
        r#"{"intent":"ticket_status","project":"PM","sprint":null,"time_range":null,"filters":[{"TicketKey":"PM-1"}],"group_by":null,"limit":1}"#,
    ]);
    let summary_llm = MockProvider::new(vec!["PM-1 Fix login is In Progress"]);
    let planned = plan("what is PM-1 status?", &router_llm, ContextDepth::Standard)
        .await
        .expect("plan");
    let result = execute(&planned, &orch, &cache).await.expect("execute");
    let summary = summarize(&planned, &result, &summary_llm, ContextDepth::Standard)
        .await
        .expect("summary");
    assert_eq!(result.rows.len(), 1);
    assert!(summary.contains("PM-1"));
}
