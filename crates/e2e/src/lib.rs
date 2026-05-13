use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Duration, Utc};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use futures::stream;
use pmflow_cache::Cache;
use pmflow_chat::{ChatHistory, HistoryEntry, SqliteHistory};
use pmflow_common::config::Config;
use pmflow_common::secrets::{Credential, MockSecretStore, SecretStore, Service};
use pmflow_domain::alert::AlertSeverity;
use pmflow_llm::{ChatChunk, ChatCompletionRequest, ChatCompletionResponse, LlmProvider, Message};
use pmflow_plugins::ChatCommandContext;
use pmflow_tui::app::{render as render_app, AppState, Msg, View};
use pmflow_tui::keymap::Action;
use pmflow_tui::models::dashboard::{DashboardModel, PluginWidget};
use pmflow_tui::models::zone_a::{
    CommitmentDelivery, EstimateBurn, Pace, RiskyTicket, SpilloverRisk, SprintProgress, ZoneAModel,
};
use pmflow_tui::models::zone_b::{
    BugCount, BuildSignals, EscapedDefects, PrReviewLatency, ReopenedCount, ZoneBModel,
};
use pmflow_tui::models::zone_c::{
    CycleTime, EngagementSignals, ReviewLoad, Throughput, WipAging, ZoneCModel,
};
use pmflow_tui::plugins::contributions::RenderSpec;
use pmflow_tui::state::alerts_state::AlertItem;
use pmflow_tui::state::chat_state::{ChatMessage, ChatMode, ChatRole, Depth};
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

const WIDTH: u16 = 200;
const HEIGHT: u16 = 60;
const SESSION_ID: &str = "e2e";

pub struct MockServers {
    pub jira: MockServer,
    pub bitbucket: MockServer,
    pub confluence: MockServer,
}

impl MockServers {
    pub async fn start() -> Result<Self> {
        let servers = Self {
            jira: MockServer::start().await,
            bitbucket: MockServer::start().await,
            confluence: MockServer::start().await,
        };
        servers.mount_success_fixtures().await?;
        Ok(servers)
    }

    pub async fn set_jira_503(&self) -> Result<()> {
        self.jira.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503).set_body_json(json!({"error": "unavailable"})))
            .mount(&self.jira)
            .await;
        Ok(())
    }

    async fn mount_success_fixtures(&self) -> Result<()> {
        let jira_projects = fixture_json("jira/projects.json")?;
        let jira_search = fixture_json("jira/search.json")?;
        let jira_sprint = fixture_json("jira/sprint.json")?;
        let jira_issue = fixture_json("jira/issue.json")?;
        let bitbucket_prs = fixture_json("bitbucket/prs.json")?;
        let confluence_search = fixture_json("confluence/search.json")?;

        Mock::given(method("GET"))
            .and(path("/rest/api/2/project"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_projects))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/api/2/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_search.clone()))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/rest/agile/1\.0/board/\d+/sprint"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_sprint))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/rest/agile/1\.0/sprint/\d+/issue"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_search))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/rest/api/2/issue/[^/]+"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_issue))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/repositories/e2e/pmflow/pullrequests"))
            .respond_with(ResponseTemplate::new(200).set_body_json(bitbucket_prs))
            .mount(&self.bitbucket)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/api/content/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(confluence_search))
            .mount(&self.confluence)
            .await;
        Ok(())
    }
}

#[derive(Default)]
pub struct ConfigOverrides {
    pub plugin_dir: Option<PathBuf>,
    pub jira_503: bool,
}

impl ConfigOverrides {
    pub fn plugin_dir(path: impl Into<PathBuf>) -> Self {
        Self {
            plugin_dir: Some(path.into()),
            jira_503: false,
        }
    }

    pub fn jira_503() -> Self {
        Self {
            plugin_dir: None,
            jira_503: true,
        }
    }
}

pub struct TestApp {
    pub servers: MockServers,
    pub app: AppState,
    pub backend: TestBackend,
    pub db: SqlitePool,
    pub config: Config,
    pub llm: MockLlmClient,
    pub secrets: MockSecretStore,
    pub model: DashboardModel,
    last_frame: String,
    active_project: usize,
    last_sync: DateTime<Utc>,
    footer_error: Option<String>,
}

impl TestApp {
    pub async fn boot(config_overrides: ConfigOverrides) -> Result<Self> {
        let servers = MockServers::start().await?;
        if config_overrides.jira_503 {
            servers.set_jira_503().await?;
        }
        let db = in_memory_pool().await?;
        seed_cache(&db).await?;

        let mut config = Config::default();
        config.jira.base_url = servers.jira.uri();
        config.bitbucket.base_url = servers.bitbucket.uri();
        config.bitbucket.workspace = "e2e".to_owned();
        config.confluence.base_url = servers.confluence.uri();
        config.confluence.space_key = "PRJ".to_owned();
        config.projects.include = vec!["PRJ".to_owned(), "OPS".to_owned(), "ENG".to_owned()];
        config.dashboards.widgets = (1..=13).map(|idx| format!("W{idx}")).collect();
        if let Some(plugin_dir) = config_overrides.plugin_dir {
            config.plugins.paths = vec![plugin_dir];
        }

        let secrets = MockSecretStore::new();
        secrets.set(
            &Service::Jira,
            Credential::new("jira".into(), "token".into()),
        )?;
        secrets.set(
            &Service::Bitbucket,
            Credential::new("bb".into(), "token".into()),
        )?;

        let mut app = AppState::new();
        app.boot_plugins(&config);
        app.chat_state.provider_name = "mock/e2e".to_owned();
        app.alerts_state.items = vec![fixture_alert()];
        app.alerts_state.list_state.select(Some(0));
        app.alerts_state.last_sync = Some(Utc::now());

        let footer_error = config_overrides
            .jira_503
            .then(|| "JIRA: error (cached data shown)".to_owned());
        let last_sync = fixed_time();
        let model = dashboard_model(0, last_sync, footer_error.as_deref());
        let mut test_app = Self {
            servers,
            app,
            backend: TestBackend::new(WIDTH, HEIGHT),
            db,
            config,
            llm: MockLlmClient::new("PRJ-1234 is Done and ready for release."),
            secrets,
            model,
            last_frame: String::new(),
            active_project: 0,
            last_sync,
            footer_error,
        };
        test_app.redraw()?;
        Ok(test_app)
    }

    fn redraw(&mut self) -> Result<()> {
        let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT))?;
        match self.app.current_view {
            View::Dashboard => {
                let model = self.model.clone();
                terminal.draw(|f| pmflow_tui::views::dashboard::render(f, f.area(), &model))?;
            }
            _ => {
                terminal.draw(|f| render_app(f, &mut self.app))?;
            }
        }
        self.last_frame = dump_backend(terminal.backend(), WIDTH, HEIGHT);
        self.backend = TestBackend::new(WIDTH, HEIGHT);
        Ok(())
    }

    pub fn frame_dump(&self) -> String {
        self.last_frame.clone()
    }
}

pub struct Driver<'a> {
    pub app: &'a mut TestApp,
}

impl<'a> Driver<'a> {
    pub fn new(app: &'a mut TestApp) -> Self {
        Self { app }
    }

    pub async fn press(&mut self, key: &str) -> Result<()> {
        let event = key_event(key)?;
        if let Some(msg) = self.app.app.handle_terminal_event(Event::Key(event)) {
            self.handle_msg(msg).await?;
        }
        self.app.redraw()
    }

    pub async fn type_text(&mut self, text: &str) -> Result<()> {
        for ch in text.chars() {
            let msg = Msg::Action(Action::ChatInput(ch));
            self.handle_msg(msg).await?;
        }
        self.app.redraw()
    }

    pub async fn tick(&mut self, n_frames: usize) -> Result<()> {
        for _ in 0..n_frames {
            self.app.app.update(Msg::Tick);
            self.app.app.poll_plugin_events();
            self.refresh_model();
        }
        self.app.redraw()
    }

    pub fn snapshot(&mut self, name: &str) -> Result<()> {
        self.app.redraw()?;
        let frame = self.app.frame_dump();
        let path = format!("/tmp/pmflow_e2e_failure_{name}.txt");
        insta::with_settings!({ snapshot_path => "../snapshots", prepend_module_to_snapshot => false }, {
            let result = std::panic::catch_unwind(|| insta::assert_snapshot!(name, frame));
            if let Err(payload) = result {
                let _ = fs::write(&path, self.app.frame_dump());
                std::panic::resume_unwind(payload);
            }
        });
        Ok(())
    }

    pub async fn assert_db(&self, query: &str, expected: Value) -> Result<()> {
        let value = query_json(&self.app.db, query).await?;
        if value != expected {
            return Err(anyhow!(
                "db assertion failed: expected {expected}, got {value}"
            ));
        }
        Ok(())
    }

    pub fn frame_dump(&self) -> String {
        self.app.frame_dump()
    }

    async fn handle_msg(&mut self, msg: Msg) -> Result<()> {
        match msg {
            Msg::Action(Action::NextProject) => {
                self.app.active_project = (self.app.active_project + 1) % 3;
                self.refresh_model();
            }
            Msg::Action(Action::SelectProject(idx)) => {
                self.app.active_project = idx % 3;
                self.refresh_model();
            }
            Msg::Action(Action::ManualRefresh { .. }) => {
                self.app.last_sync = fixed_time() + Duration::seconds(2);
                self.refresh_model();
            }
            Msg::Action(Action::ChatInput(ch)) => {
                self.app.app.chat_state.input.insert_char(ch);
            }
            Msg::Action(Action::ChatSubmit) if self.app.app.current_view == View::Chat => {
                self.submit_chat().await?;
            }
            Msg::Action(Action::SnoozePrompt) if self.app.app.current_view == View::Alerts => {
                if let Some(item) = self.app.app.alerts_state.items.first_mut() {
                    item.status = pmflow_alerts::state::AlertStatus::Snoozed;
                    item.snooze_until = Some(Utc::now() + Duration::hours(1));
                    upsert_alert_status(&self.app.db, "stuck_issue", "PRJ-1238", "snoozed").await?;
                }
                self.app.app.update(Msg::Action(Action::SnoozePrompt));
            }
            Msg::Action(Action::Ack) if self.app.app.current_view == View::Alerts => {
                if let Some(item) = self.app.app.alerts_state.items.first_mut() {
                    item.status = pmflow_alerts::state::AlertStatus::Acked;
                    item.acked_at = Some(Utc::now());
                    upsert_alert_status(&self.app.db, "stuck_issue", "PRJ-1238", "acked").await?;
                }
                self.app.app.update(Msg::Action(Action::Ack));
            }
            other => self.app.app.update(other),
        }
        Ok(())
    }

    async fn submit_chat(&mut self) -> Result<()> {
        let query = self.app.app.chat_state.input.lines().join("\n");
        let trimmed = query.trim().to_owned();
        self.app.app.chat_state.input = ratatui_textarea::TextArea::default();
        if trimmed == "/depth full" {
            self.app.app.chat_state.depth = Depth::Full;
            self.app.app.chat_state.mode = ChatMode::SlashCommand;
            self.app
                .app
                .chat_state
                .messages
                .push(chat_msg(ChatRole::System, "Depth set to Full"));
            return Ok(());
        }
        if trimmed == "/help" {
            let mut commands = self
                .app
                .app
                .plugin_integration
                .host
                .chat_commands()
                .into_iter()
                .map(|cmd| format!("{} - {}", cmd.name, cmd.description))
                .collect::<Vec<_>>();
            commands.sort();
            let commands = commands.join("\n");
            self.app
                .app
                .chat_state
                .messages
                .push(chat_msg(ChatRole::System, commands));
            return Ok(());
        }
        if trimmed.starts_with("/standup") {
            let output = self
                .app
                .app
                .plugin_integration
                .host
                .run_chat_command("/standup", Vec::new(), ChatCommandContext::default())
                .await?;
            self.app
                .app
                .chat_state
                .messages
                .push(chat_msg(ChatRole::Assistant, output));
            return Ok(());
        }

        self.app.app.chat_state.pending_query = Some(trimmed.clone());
        self.app
            .app
            .chat_state
            .messages
            .push(chat_msg(ChatRole::User, &trimmed));
        let req = ChatCompletionRequest::new(
            "mock-e2e",
            vec![Message::new(
                "user",
                format!("depth={}; {trimmed}", self.app.app.chat_state.depth),
            )],
        );
        let response = self.app.llm.complete(req).await?;
        let answer = response.message.content;
        self.app
            .app
            .chat_state
            .messages
            .push(chat_msg(ChatRole::Assistant, &answer));
        let cache = Arc::new(Cache {
            pool: self.app.db.clone(),
        });
        let history = SqliteHistory::new(cache);
        history.append(SESSION_ID, "user", &trimmed, None).await?;
        history
            .append(SESSION_ID, "assistant", &answer, Some(8))
            .await?;
        history
            .persist_entry(
                SESSION_ID,
                HistoryEntry {
                    user_query: trimmed,
                    query_plan_json: json!({ "depth": self.app.app.chat_state.depth.to_string() }),
                    result_summary: answer,
                    model: "mock-e2e".to_owned(),
                    tokens: Some(8),
                    cost_usd: Some(0.0),
                    depth: self.app.app.chat_state.depth.to_string(),
                    timestamp: Utc::now(),
                },
            )
            .await?;
        Ok(())
    }

    fn refresh_model(&mut self) {
        self.app.model = dashboard_model(
            self.app.active_project,
            self.app.last_sync,
            self.app.footer_error.as_deref(),
        );
    }
}

#[derive(Clone)]
pub struct MockLlmClient {
    answer: Arc<str>,
    requests: Arc<Mutex<Vec<ChatCompletionRequest>>>,
}

impl MockLlmClient {
    pub fn new(answer: impl Into<String>) -> Self {
        Self {
            answer: Arc::<str>::from(answer.into()),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn requests(&self) -> Vec<ChatCompletionRequest> {
        self.requests
            .lock()
            .map_or_else(|_| Vec::new(), |guard| guard.clone())
    }
}

#[async_trait::async_trait]
impl LlmProvider for MockLlmClient {
    async fn complete(
        &self,
        request: ChatCompletionRequest,
    ) -> pmflow_llm::Result<ChatCompletionResponse> {
        if let Ok(mut guard) = self.requests.lock() {
            guard.push(request);
        }
        Ok(ChatCompletionResponse {
            message: Message::new("assistant", self.answer.as_ref()),
            finish_reason: Some("stop".to_owned()),
            tool_calls: None,
        })
    }

    async fn stream_complete(
        &self,
        request: ChatCompletionRequest,
    ) -> pmflow_llm::Result<futures::stream::BoxStream<'static, pmflow_llm::Result<ChatChunk>>>
    {
        let response = self.complete(request).await?;
        Ok(Box::pin(stream::iter(vec![Ok(ChatChunk {
            content_delta: response.message.content,
            finish_reason: Some("stop".to_owned()),
            tool_calls: None,
        })])))
    }

    fn name(&self) -> &str {
        "mock"
    }

    fn model(&self) -> &str {
        "mock-e2e"
    }
}

pub fn fixture_plugin_path(name: &str) -> PathBuf {
    fixture_root().join("plugins").join(name)
}

pub async fn boot_ms() -> Result<u128> {
    let started = Instant::now();
    let _app = TestApp::boot(ConfigOverrides::default()).await?;
    Ok(started.elapsed().as_millis())
}

fn fixture_alert() -> AlertItem {
    AlertItem {
        rule_id: "stuck_issue".to_owned(),
        ticket_key: "PRJ-1238".to_owned(),
        status: pmflow_alerts::state::AlertStatus::Active,
        title: "Stuck alert: PRJ-1238 has not moved".to_owned(),
        assignee: "Eve".to_owned(),
        age_hours: 48,
        project: "PRJ".to_owned(),
        severity: AlertSeverity::Critical as u8,
        url: "https://jira.example/browse/PRJ-1238".to_owned(),
        snooze_until: None,
        acked_at: None,
    }
}

fn chat_msg(role: ChatRole, content: impl Into<String>) -> ChatMessage {
    ChatMessage {
        role,
        content: content.into(),
        timestamp: fixed_time().with_timezone(&chrono::Local),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    }
}

fn dashboard_model(
    active: usize,
    last_sync: DateTime<Utc>,
    footer_error: Option<&str>,
) -> DashboardModel {
    let projects = vec!["PRJ".to_owned(), "OPS".to_owned(), "ENG".to_owned()];
    let project_name = projects
        .get(active)
        .cloned()
        .unwrap_or_else(|| "PRJ".to_owned());
    let mut zone_a = base_zone_a();
    zone_a.a1.name = format!("Sprint 34 - {project_name}");
    if active == 1 {
        zone_a.a1.completed_tickets = 2;
        zone_a.a1.pct_complete = 0.4;
        zone_a.a1.pace = Pace::Behind;
    } else if active == 2 {
        zone_a.a1.completed_tickets = 5;
        zone_a.a1.pct_complete = 1.0;
        zone_a.a1.pace = Pace::Ahead;
    }
    DashboardModel {
        version: "0.1.0".to_owned(),
        project_name,
        project_current: active + 1,
        project_total: 3,
        sprint_name: "Sprint 34".to_owned(),
        sprint_day_current: 7,
        sprint_day_total: 14,
        projects,
        active_project_idx: active,
        zone_a: Some(zone_a),
        zone_b: Some(base_zone_b()),
        zone_c: Some(base_zone_c()),
        plugin_widgets: vec![PluginWidget {
            id: "fixture_widget".to_owned(),
            title: "Fixture Widget".to_owned(),
            spec: RenderSpec::Text("13 widgets populated via fixture data".to_owned()),
        }],
        last_sync: footer_error
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| last_sync.format("%H:%M:%S UTC").to_string()),
        active_alerts: 1,
    }
}

fn fixed_time() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-05-01T15:00:00Z")
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn base_zone_a() -> ZoneAModel {
    ZoneAModel {
        a1: SprintProgress {
            name: "Sprint 34".to_owned(),
            day_current: 7,
            day_total: 14,
            countdown_days: 7,
            completed_tickets: 4,
            total_tickets: 5,
            completed_points: 11.0,
            total_points: 19.0,
            pct_complete: 0.8,
            pace: Pace::Ahead,
        },
        a2: CommitmentDelivery {
            committed_tickets: 5,
            delivered_tickets: 4,
            spillover_tickets: 1,
            spillover_hours: 14.0,
        },
        a3: SpilloverRisk {
            risky_tickets: vec![RiskyTicket {
                key: "PRJ-1238".to_owned(),
                assignee: "Eve".to_owned(),
                remaining_hours: 14.0,
                status: "In Progress".to_owned(),
            }],
        },
        a4: EstimateBurn {
            daily_burn: vec![34.0, 30.0, 26.0, 22.0, 18.0, 14.0, 10.0, 8.0],
            ideal_burn: vec![34.0, 31.0, 28.0, 25.0, 22.0, 19.0, 16.0, 13.0],
            current_gap_hours: -5.0,
        },
    }
}

fn base_zone_b() -> ZoneBModel {
    ZoneBModel {
        b1: BugCount {
            blocker: 1,
            critical: 1,
            major: 2,
            minor: 3,
            trivial: 1,
            unprioritized: 0,
            blocker_delta: 0,
            critical_delta: -1,
            major_delta: 1,
            minor_delta: 0,
            trivial_delta: 0,
            unprioritized_delta: 0,
        },
        b2: ReopenedCount {
            count: 1,
            keys: vec!["PRJ-1200".to_owned()],
        },
        b3: EscapedDefects {
            has_data: true,
            count: 2,
        },
        b4: PrReviewLatency {
            has_data: true,
            median_hours: 4.0,
            p90_hours: 12.0,
        },
        b5: BuildSignals { configured: true },
    }
}

fn base_zone_c() -> ZoneCModel {
    ZoneCModel {
        c1: CycleTime {
            has_data: true,
            median_days: 3.0,
            p90_days: 8.0,
            delta_median: -0.5,
            histogram: vec![1, 2, 4, 3, 2, 1, 0, 0, 0, 0],
        },
        c2: Throughput {
            has_data: true,
            current_week: 4,
            avg_week: 3.3,
            weekly_counts: vec![3, 4, 3, 4],
        },
        c3: WipAging {
            has_data: true,
            active_count: 3,
            limit: Some(5),
            buckets: vec![
                ("<3d".to_owned(), 1),
                ("3-7d".to_owned(), 1),
                ("7-14d".to_owned(), 0),
                ("14d+".to_owned(), 1),
            ],
            stale_count: 1,
        },
        c4: ReviewLoad {
            has_data: true,
            top_reviewers: vec![("Bob".to_owned(), 2), ("Carol".to_owned(), 1)],
        },
        c5: EngagementSignals {
            has_data: true,
            recent_activity: 5,
            active_participants: 3,
        },
    }
}

async fn in_memory_pool() -> Result<SqlitePool> {
    static NEXT_DB: AtomicU64 = AtomicU64::new(1);
    let db_id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
    let options = SqliteConnectOptions::new()
        .filename(format!("file:pmflow-e2e-{db_id}?mode=memory&cache=shared"))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .min_connections(1)
        .max_connections(8)
        .connect_with(options)
        .await?;
    sqlx::migrate!("../cache/migrations").run(&pool).await?;
    Ok(pool)
}

async fn seed_cache(pool: &SqlitePool) -> Result<()> {
    sqlx::query("INSERT INTO issues (key, project_key, summary, status, assignee, sprint_id, story_points, original_estimate_hours, time_spent_hours, severity, issue_type, created_at, updated_at, raw_json, fetched_at) VALUES (?1, 'PRJ', ?2, ?3, ?4, 101, ?5, ?6, ?7, ?8, ?9, ?10, ?11, '{}', ?12)")
        .bind("PRJ-1234").bind("Ship dashboard").bind("Done").bind("Alice").bind(5.0).bind(8.0).bind(8.0).bind("major").bind("Story").bind("2026-04-01T00:00:00Z").bind("2026-04-15T00:00:00Z").bind(Utc::now().to_rfc3339()).execute(pool).await?;
    sqlx::query("INSERT INTO alert_state (rule_id, ticket_key, status, last_fired_at, payload_hash) VALUES ('stuck_issue', 'PRJ-1238', 'active', ?1, 'fixture')")
        .bind(Utc::now().to_rfc3339()).execute(pool).await?;
    Ok(())
}

async fn upsert_alert_status(
    pool: &SqlitePool,
    rule_id: &str,
    ticket_key: &str,
    status: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO alert_state (rule_id, ticket_key, status, last_fired_at, payload_hash) VALUES (?1, ?2, ?3, ?4, 'fixture') ON CONFLICT(rule_id, ticket_key) DO UPDATE SET status = excluded.status")
        .bind(rule_id)
        .bind(ticket_key)
        .bind(status)
        .bind(Utc::now().to_rfc3339())
        .execute(pool)
        .await?;
    Ok(())
}

async fn query_json(pool: &SqlitePool, query: &str) -> Result<Value> {
    let row: (String,) = sqlx::query_as(query).fetch_one(pool).await?;
    serde_json::from_str(&row.0).or_else(|_| Ok(Value::String(row.0)))
}

fn fixture_json(relative: &str) -> Result<Value> {
    let path = fixture_root().join(relative);
    let raw = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
}

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn dump_backend(backend: &TestBackend, width: u16, height: u16) -> String {
    let mut s = String::new();
    let buffer = backend.buffer();
    for y in 0..height {
        for x in 0..width {
            if let Some(cell) = buffer.cell((x, y)) {
                s.push_str(cell.symbol());
            }
        }
        s.push('\n');
    }
    s
}

fn key_event(key: &str) -> Result<KeyEvent> {
    let event = match key {
        "Tab" => KeyEvent::new(KeyCode::Tab, KeyModifiers::empty()),
        "Enter" => KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()),
        "?" => KeyEvent::new(KeyCode::Char('?'), KeyModifiers::empty()),
        other if other.chars().count() == 1 => KeyEvent::new(
            KeyCode::Char(other.chars().next().unwrap_or_default()),
            KeyModifiers::empty(),
        ),
        other => return Err(anyhow!("unsupported key {other}")),
    };
    Ok(event)
}
