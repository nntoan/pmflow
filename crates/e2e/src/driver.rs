use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use chrono::{Duration, Utc};
use crossterm::event::{Event, KeyEvent, MouseEvent};
use pmflow_alerts::state::AlertStateManager;
use pmflow_bitbucket_client::BitbucketClient;
use pmflow_cache::Cache;
use pmflow_chat::router::{NoopToolDispatcher, StaticContextAssembler};
use pmflow_chat::{ChatRouter, CommandRegistry, ContextDepth, SqliteHistory};
use pmflow_common::config::{BitbucketConfig, Config};
use pmflow_common::secrets::{Credential, ExposeSecret, MockSecretStore, SecretStore, Service};
use pmflow_confluence_client::ConfluenceClient;
use pmflow_domain::{Project, ProjectKey, Sprint, SprintState};
use pmflow_jira_client::JiraClient;
use pmflow_plugins::ChatCommandContext;
use pmflow_poller::{
    ManualRefresh, OrchestratorRefresh, Poller, PollerConfig, PollerHandle, PollerStatus,
};
use pmflow_tui::app::{render as render_app, AppState, Msg, View};
use pmflow_tui::keymap::Action;
use pmflow_tui::models::dashboard::{DashboardModel, PluginWidget};
use pmflow_tui::models::zone_a::build_zone_a_model;
use pmflow_tui::models::zone_b::build_zone_b_model;
use pmflow_tui::models::zone_c::build_zone_c_model;
use pmflow_tui::plugins::contributions::RenderSpec;
use pmflow_tui::state::chat_state::{ChatMode, ChatRole, Depth};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::Terminal;
use serde_json::Value;
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::{
    chat_msg, dump_backend, fixed_time, fixture_alert, key_event, BitbucketProbe, ConfigOverrides,
    MockLlmClient, MockServers, HEIGHT, SESSION_ID, WIDTH,
};

pub struct TestApp {
    pub servers: MockServers,
    pub app: AppState,
    pub db: SqlitePool,
    pub config: Config,
    pub llm: MockLlmClient,
    pub secrets: MockSecretStore,
    cache: Arc<Cache>,
    orchestrators: Vec<Arc<E2eProjectOrchestrator>>,
    poller_join: tokio::task::JoinHandle<()>,
    poller: PollerHandle,
    last_sync_revision: u64,
    pub(crate) terminal: Terminal<TestBackend>,
    last_frame: String,
    pub(crate) footer_error: Option<String>,
}

impl TestApp {
    pub async fn boot(config_overrides: ConfigOverrides) -> Result<Self> {
        let servers = MockServers::start().await?;
        if config_overrides.jira_503 {
            servers.set_jira_503().await?;
        }
        let db = crate::fixtures_db::in_memory_pool().await?;
        crate::fixtures_db::seed_cache(&db).await?;
        let cache = Arc::new(Cache { pool: db.clone() });

        let mut config = Config::default();
        config.jira.base_url = servers.jira.uri();
        config.bitbucket = Some(BitbucketConfig {
            base_url: servers.bitbucket.uri(),
            workspace: "e2e".to_owned(),
        });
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
        secrets.set(
            &Service::Confluence,
            Credential::new("conf".into(), "token".into()),
        )?;

        let mut app = AppState::new_from_config(&config);
        app.boot_plugins(&config);
        app.chat_state.provider_name = "mock/e2e".to_owned();
        app.alerts_state.items = vec![fixture_alert()];
        app.alerts_state.list_state.select(Some(0));
        app.alerts_state.last_sync = Some(Utc::now());

        let footer_error = config_overrides
            .jira_503
            .then(|| "JIRA: error (cached data shown)".to_owned());

        let orchestrators = build_orchestrators(
            &config,
            &secrets,
            Arc::clone(&cache),
            config_overrides.bitbucket_probe,
        )?;
        refresh_all_orchestrators(&orchestrators).await?;
        app.dashboard =
            build_dashboard_model(&config, &orchestrators, 0, 0, footer_error.as_deref()).await?;

        let poller_orchestrators = orchestrators
            .iter()
            .cloned()
            .map(|orchestrator| orchestrator as Arc<dyn pmflow_poller::OrchestratorRefresh>)
            .collect::<Vec<_>>();
        let (poller_join, mut poller) = Poller::spawn(
            poller_orchestrators,
            Arc::new(NoopPollerPluginHost),
            Arc::clone(&cache),
            PollerConfig {
                interval: std::time::Duration::from_secs(60),
                project_keys: config.projects.include.clone(),
                max_concurrent: 3,
            },
        );
        while poller.status_rx.try_recv().is_ok() {}

        let mut test_app = Self {
            servers,
            app,
            db,
            config,
            llm: MockLlmClient::new("PRJ-1234 is Done and ready for release."),
            secrets,
            cache,
            orchestrators,
            poller_join,
            poller,
            last_sync_revision: 0,
            terminal: Terminal::new(TestBackend::new(WIDTH, HEIGHT))?,
            last_frame: String::new(),
            footer_error,
        };
        test_app.redraw()?;
        Ok(test_app)
    }

    fn redraw(&mut self) -> Result<()> {
        self.terminal.draw(|f| render_app(f, &mut self.app))?;
        self.last_frame = dump_backend(self.terminal.backend(), WIDTH, HEIGHT);
        Ok(())
    }

    pub fn model(&self) -> &DashboardModel {
        &self.app.dashboard
    }

    pub fn frame_dump(&self) -> String {
        self.last_frame.clone()
    }

    async fn sync_dashboard_from_cache(&mut self) -> Result<()> {
        self.last_sync_revision = self.last_sync_revision.saturating_add(1);
        self.app.dashboard = build_dashboard_model(
            &self.config,
            &self.orchestrators,
            self.app.dashboard.active_project_idx,
            self.last_sync_revision,
            self.footer_error.as_deref(),
        )
        .await?;
        Ok(())
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        self.poller.shutdown.cancel();
        self.poller_join.abort();
    }
}

pub struct Driver {
    pub app: TestApp,
}

impl Driver {
    pub async fn boot(config: ConfigOverrides) -> Result<Self> {
        let app = TestApp::boot(config).await?;
        Ok(Self { app })
    }

    pub fn new(app: TestApp) -> Self {
        Self { app }
    }

    pub async fn send_key(&mut self, key: KeyEvent) -> Result<()> {
        if let Some(msg) = self.app.app.handle_terminal_event(Event::Key(key)) {
            self.handle_msg(msg).await?;
        }
        self.app.redraw()
    }

    pub async fn send_mouse(&mut self, mouse: MouseEvent) -> Result<()> {
        if let Some(msg) = self.app.app.handle_terminal_event(Event::Mouse(mouse)) {
            self.handle_msg(msg).await?;
        }
        self.app.redraw()
    }

    pub async fn press(&mut self, key: &str) -> Result<()> {
        self.send_key(key_event(key)?).await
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
            self.drain_poller_status().await?;
        }
        self.app.redraw()
    }

    pub fn frame(&self) -> &Buffer {
        self.app.terminal.backend().buffer()
    }

    pub fn assert_contains(&self, text: &str) -> Result<()> {
        let frame = self.frame_dump();
        if !frame.contains(text) {
            return Err(anyhow!(
                "expected frame to contain {text:?}, but it did not.\n\n{frame}"
            ));
        }
        Ok(())
    }

    pub fn assert_not_contains(&self, text: &str) -> Result<()> {
        let frame = self.frame_dump();
        if frame.contains(text) {
            return Err(anyhow!(
                "expected frame not to contain {text:?}, but it did.\n\n{frame}"
            ));
        }
        Ok(())
    }

    pub fn screenshot(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.frame_dump())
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
        let value = crate::fixtures_db::query_json(&self.app.db, query).await?;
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
            Msg::Action(Action::NextProject)
            | Msg::Action(Action::PrevProject)
            | Msg::Action(Action::SelectProject(_)) => {
                self.app.app.update(msg);
                self.app.sync_dashboard_from_cache().await?;
            }
            Msg::Action(Action::ManualRefresh { all }) => {
                let refresh = if all {
                    ManualRefresh::All
                } else {
                    ManualRefresh::Project(self.app.app.dashboard.project_name.clone())
                };
                self.app.poller.manual_trigger_tx.send(refresh).await?;
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                let synced = self.drain_poller_status().await?;
                if !synced {
                    self.app.sync_dashboard_from_cache().await?;
                }
            }
            Msg::Action(Action::ChatInput(ch)) => {
                self.app.app.chat_state.input.insert_char(ch);
            }
            Msg::Action(Action::ChatSubmit) if self.app.app.current_view == View::Chat => {
                self.submit_chat().await?;
            }
            Msg::Action(Action::SnoozePrompt) if self.app.app.current_view == View::Alerts => {
                self.snooze_selected_alert().await?;
                self.app.app.update(Msg::Action(Action::SnoozePrompt));
            }
            Msg::Action(Action::Ack) if self.app.app.current_view == View::Alerts => {
                self.ack_selected_alert().await?;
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
            let registry = self.command_registry()?;
            let command = registry
                .parse(&trimmed)?
                .ok_or_else(|| anyhow!("slash command did not parse"))?;
            let history = SqliteHistory::new(Arc::clone(&self.app.cache));
            let _ = registry
                .handle_builtin(&command, SESSION_ID, &history)
                .await?;
            self.app.app.chat_state.depth = tui_depth(ContextDepth::Full);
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
        let history = SqliteHistory::new(Arc::clone(&self.app.cache));
        let context = StaticContextAssembler::new(format!(
            "depth={}; project={}; sprint={}",
            self.app.app.chat_state.depth,
            self.app.app.dashboard.project_name,
            self.app.app.dashboard.sprint_name
        ));
        let tools = NoopToolDispatcher;
        let router = ChatRouter::new(
            &self.app.llm,
            &history,
            &context,
            &tools,
            SESSION_ID,
            chat_depth(self.app.app.chat_state.depth),
        );
        let reply = router.route(&trimmed).await?;
        let answer = reply.content;
        self.app
            .app
            .chat_state
            .messages
            .push(chat_msg(ChatRole::Assistant, &answer));
        Ok(())
    }

    fn command_registry(&self) -> Result<CommandRegistry> {
        let mut registry = CommandRegistry::new();
        for command in self.app.app.plugin_integration.host.chat_commands() {
            registry.register_plugin_command(&command.name, &command.description)?;
        }
        Ok(registry)
    }

    async fn snooze_selected_alert(&mut self) -> Result<()> {
        let Some(item) = self.app.app.alerts_state.get_selected() else {
            return Ok(());
        };
        let manager = AlertStateManager::new(Arc::clone(&self.app.cache));
        manager
            .snooze(&item.rule_id, &item.ticket_key, Duration::hours(1), "e2e")
            .await?;
        if let Some(item) = selected_alert_mut(&mut self.app.app.alerts_state) {
            item.status = pmflow_alerts::state::AlertStatus::Snoozed;
            item.snooze_until = Some(Utc::now() + Duration::hours(1));
        }
        Ok(())
    }

    async fn ack_selected_alert(&mut self) -> Result<()> {
        let Some(item) = self.app.app.alerts_state.get_selected() else {
            return Ok(());
        };
        let manager = AlertStateManager::new(Arc::clone(&self.app.cache));
        manager.ack(&item.rule_id, &item.ticket_key, "e2e").await?;
        if let Some(item) = selected_alert_mut(&mut self.app.app.alerts_state) {
            item.status = pmflow_alerts::state::AlertStatus::Acked;
            item.acked_at = Some(Utc::now());
        }
        Ok(())
    }

    async fn drain_poller_status(&mut self) -> Result<bool> {
        let mut refresh_seen = false;
        for _ in 0..20 {
            loop {
                match self.app.poller.status_rx.try_recv() {
                    Ok(PollerStatus::Completed { .. }) | Ok(PollerStatus::Error { .. }) => {
                        refresh_seen = true;
                    }
                    Ok(_) => {}
                    Err(broadcast::error::TryRecvError::Empty) => break,
                    Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                    Err(broadcast::error::TryRecvError::Closed) => break,
                }
            }
            if refresh_seen {
                break;
            }
            tokio::task::yield_now().await;
        }
        if refresh_seen {
            self.app.sync_dashboard_from_cache().await?;
        }
        Ok(refresh_seen)
    }
}

struct NoopPollerPluginHost;

impl pmflow_poller::PollerPluginHost for NoopPollerPluginHost {
    fn fire_hook(&self, _event: pmflow_plugins::HookEvent) {}
}

struct E2eProjectOrchestrator {
    inner: pmflow_orchestrator::ProjectOrchestrator,
    repos: Vec<String>,
    cql: String,
}

impl E2eProjectOrchestrator {
    fn new(
        inner: pmflow_orchestrator::ProjectOrchestrator,
        repos: Vec<String>,
        cql: String,
    ) -> Self {
        Self { inner, repos, cql }
    }

    fn project_key(&self) -> &str {
        self.inner.project().key.as_str()
    }

    fn inner(&self) -> &pmflow_orchestrator::ProjectOrchestrator {
        &self.inner
    }
}

#[async_trait]
impl pmflow_poller::OrchestratorRefresh for E2eProjectOrchestrator {
    fn project_key(&self) -> &str {
        self.inner.project().key.as_str()
    }

    async fn refresh_sprints(&self) -> anyhow::Result<()> {
        self.inner.refresh_sprints().await?;
        Ok(())
    }

    async fn refresh_issues_for_active_sprint(&self) -> anyhow::Result<usize> {
        match self.inner.refresh_issues_for_active_sprint().await {
            Ok(count) => Ok(count),
            Err(pmflow_orchestrator::OrchestratorError::NoActiveSprint { .. }) => {
                seed_project_sprint(&self.inner).await?;
                Ok(self.inner.refresh_issues_for_active_sprint().await?)
            }
            Err(err) => Err(err.into()),
        }
    }

    async fn refresh_worklogs_since_last(&self) -> anyhow::Result<usize> {
        let since = Utc::now().date_naive() - Duration::days(30);
        Ok(self.inner.refresh_worklogs(since).await?)
    }

    fn has_bitbucket(&self) -> bool {
        self.inner.has_bitbucket()
    }

    async fn refresh_pull_requests(&self) -> anyhow::Result<usize> {
        Ok(self.inner.refresh_pull_requests(&self.repos).await?)
    }

    async fn refresh_confluence_pages(&self) -> anyhow::Result<usize> {
        Ok(self.inner.refresh_confluence_pages(&self.cql).await?)
    }
}

fn build_orchestrators(
    config: &Config,
    secrets: &dyn SecretStore,
    cache: Arc<Cache>,
    bitbucket_probe: BitbucketProbe,
) -> Result<Vec<Arc<E2eProjectOrchestrator>>> {
    let jira_cred = secrets.get(&Service::Jira)?;
    let confluence_cred = secrets.get(&Service::Confluence)?;
    let jira = Arc::new(JiraClient::new(config.jira.base_url.parse()?, jira_cred));
    let bitbucket = match bitbucket_probe {
        BitbucketProbe::Some => config
            .bitbucket
            .as_ref()
            .map(|bitbucket| -> Result<Arc<BitbucketClient>> {
                Ok(Arc::new(BitbucketClient::new_with_base_url(
                    pmflow_common::http::ReadOnlyHttpClient::new(),
                    bitbucket.workspace.clone(),
                    secrets.get(&Service::Bitbucket)?,
                    bitbucket.base_url.clone(),
                )))
            })
            .transpose()?,
        BitbucketProbe::None => None,
    };
    let confluence = Arc::new(ConfluenceClient::new(
        &config.confluence.base_url,
        confluence_cred.secret().expose_secret().to_owned().into(),
        pmflow_common::http::ReadOnlyHttpClient::new(),
    )?);

    config
        .projects
        .include
        .iter()
        .enumerate()
        .map(|(idx, project_key)| {
            let board_id = 101 + idx as i64;
            let project = Project {
                key: project_key.parse::<ProjectKey>()?,
                name: project_key.clone(),
                board_ids: vec![board_id],
                meta: None,
            };
            let inner = pmflow_orchestrator::ProjectOrchestrator::new(
                project,
                Arc::clone(&jira),
                bitbucket.clone(),
                Arc::clone(&confluence),
                Arc::clone(&cache),
                board_id,
                pmflow_orchestrator::SprintScope::ActivePlusLastN(1),
                config.jira.clone(),
            );
            Ok(Arc::new(E2eProjectOrchestrator::new(
                inner,
                vec!["pmflow".to_owned()],
                format!("space = {}", config.confluence.space_key),
            )))
        })
        .collect()
}

/// Refresh all orchestrators during e2e boot.
///
/// Network-bound refresh calls (`refresh_sprints`, `refresh_issues_for_active_sprint`,
/// `refresh_worklogs_since_last`, `refresh_pull_requests`, `refresh_confluence_pages`)
/// are tolerated: failures are logged with the source name + project key + error,
/// then execution continues. This honors pmflow's graceful-degradation contract
/// (a single upstream API outage must not abort dashboard boot — the UI shows a
/// footer banner like "JIRA: error (cached data shown)" instead).
///
/// DB-write seed calls (`seed_project_sprint`, `seed_project_issues`) keep `?` —
/// these are local SQLite writes that must succeed for fixture integrity; their
/// failure indicates a real test setup bug, not an upstream outage.
async fn refresh_all_orchestrators(orchestrators: &[Arc<E2eProjectOrchestrator>]) -> Result<()> {
    for orchestrator in orchestrators {
        let project = orchestrator.project_key().to_owned();
        if let Err(err) = orchestrator.refresh_sprints().await {
            eprintln!("[e2e] refresh_sprints[{project}] tolerated error: {err:#}");
        }
        seed_project_sprint(orchestrator.inner()).await?;
        if let Err(err) = orchestrator.refresh_issues_for_active_sprint().await {
            eprintln!("[e2e] refresh_issues_for_active_sprint[{project}] tolerated error: {err:#}");
        }
        seed_project_issues(orchestrator.inner()).await?;
        if let Err(err) = orchestrator.refresh_worklogs_since_last().await {
            eprintln!("[e2e] refresh_worklogs_since_last[{project}] tolerated error: {err:#}");
        }
        if let Err(err) = orchestrator.refresh_pull_requests().await {
            eprintln!("[e2e] refresh_pull_requests[{project}] tolerated error: {err:#}");
        }
        if let Err(err) = orchestrator.refresh_confluence_pages().await {
            eprintln!("[e2e] refresh_confluence_pages[{project}] tolerated error: {err:#}");
        }
    }
    Ok(())
}

async fn seed_project_issues(
    orchestrator: &pmflow_orchestrator::ProjectOrchestrator,
) -> Result<()> {
    let project = orchestrator.project().key.as_str();
    let issues = [
        (
            "1234",
            "Ship dashboard",
            "Done",
            "Story",
            "Major",
            "Alice",
            5.0,
            8.0,
            8.0,
        ),
        (
            "1235",
            "Fix blocker",
            "Done",
            "Bug",
            "Blocker",
            "Bob",
            3.0,
            4.0,
            4.0,
        ),
        (
            "1236",
            "Review API",
            "Done",
            "Story",
            "Minor",
            "Carol",
            2.0,
            2.0,
            2.0,
        ),
        (
            "1237",
            "Document runbook",
            "Done",
            "Task",
            "Trivial",
            "Dana",
            1.0,
            1.0,
            1.0,
        ),
        (
            "1238",
            "Stuck integration",
            "In Progress",
            "Story",
            "Critical",
            "Eve",
            8.0,
            14.0,
            0.0,
        ),
    ];
    for (num, summary, status, issue_type, priority, assignee, points, estimate, spent) in issues {
        let key = format!("{project}-{num}");
        pmflow_cache::dao::issues::upsert_issue(
            orchestrator.cache().pool(),
            &pmflow_cache::dao::issues::IssueRow {
                key: key.clone(),
                project_key: project.to_owned(),
                summary: Some(summary.to_owned()),
                status: Some(status.to_owned()),
                assignee: Some(assignee.to_owned()),
                sprint_id: Some(orchestrator.board_id()),
                story_points: Some(points),
                original_estimate_hours: Some(estimate),
                time_spent_hours: Some(spent),
                severity: Some(priority.to_owned()),
                issue_type: Some(issue_type.to_owned()),
                created_at: "2026-04-01T00:00:00Z".parse().ok(),
                updated_at: "2026-04-10T00:00:00Z".parse().ok(),
                raw_json: serde_json::json!({
                    "id": num,
                    "key": key,
                    "fields": {
                        "summary": summary,
                        "project": { "key": project },
                        "status": { "name": status },
                        "issuetype": { "name": issue_type },
                        "priority": { "name": priority },
                        "assignee": { "displayName": assignee },
                        "reporter": { "displayName": "Lead" },
                        "labels": [],
                        "created": "2026-04-01T00:00:00Z",
                        "updated": "2026-04-10T00:00:00Z",
                        "customfield_10016": points,
                        "customfield_10020": [{ "id": orchestrator.board_id() }],
                        "timespent": (spent * 3600.0) as i64,
                        "timeoriginalestimate": (estimate * 3600.0) as i64,
                        "resolution": if status == "Done" || status == "Closed" { serde_json::json!({"name":"Done"}) } else { serde_json::Value::Null },
                    },
                    "changelog": { "histories": [{ "created": "2026-04-01T00:00:00Z", "items": [{ "field": "Sprint", "to": orchestrator.board_id().to_string(), "toString": format!("id={}", orchestrator.board_id()) }] }] }
                }),
                fetched_at: Utc::now(),
            },
        )
        .await?;
    }
    Ok(())
}

async fn seed_project_sprint(
    orchestrator: &pmflow_orchestrator::ProjectOrchestrator,
) -> Result<()> {
    let sprint = Sprint {
        id: orchestrator.board_id(),
        board_id: orchestrator.board_id(),
        project_key: orchestrator.project().key.as_str().to_owned(),
        name: "Sprint 34".to_owned(),
        state: SprintState::Active,
        start_date: "2026-04-01T00:00:00Z".parse().ok(),
        end_date: "2026-04-15T00:00:00Z".parse().ok(),
        complete_date: None,
    };
    pmflow_cache::dao::sprints::upsert_sprint(
        orchestrator.cache().pool(),
        &pmflow_cache::dao::sprints::SprintRow {
            id: sprint.id,
            board_id: sprint.board_id,
            project_key: sprint.project_key,
            name: Some(sprint.name),
            state: Some(sprint.state.to_string()),
            start_date: sprint.start_date,
            end_date: sprint.end_date,
            complete_date: sprint.complete_date,
            fetched_at: Utc::now(),
        },
    )
    .await?;
    Ok(())
}

async fn build_dashboard_model(
    config: &Config,
    orchestrators: &[Arc<E2eProjectOrchestrator>],
    active_project_idx: usize,
    revision: u64,
    footer_error: Option<&str>,
) -> Result<DashboardModel> {
    let mut model = DashboardModel::from_config(config);
    let project_count = model.projects.len().max(1);
    model.active_project_idx = active_project_idx % project_count;
    model.project_current = model.active_project_idx + 1;
    model.project_total = project_count;
    model.project_name = model
        .projects
        .get(model.active_project_idx)
        .cloned()
        .unwrap_or_else(|| "PRJ".to_owned());

    if let Some(orchestrator) = orchestrators
        .iter()
        .find(|orchestrator| orchestrator.project_key() == model.project_name)
    {
        let sprint = active_sprint(orchestrator.inner()).await?;
        let now = fixed_time() + Duration::days(13);
        model.sprint_name = sprint.name.clone();
        model.zone_a = Some(build_zone_a_model(orchestrator.inner(), &sprint, now).await?);
        if let Some(zone_a) = model.zone_a.as_mut() {
            zone_a.a1.name = format!("{} - {}", sprint.name, model.project_name);
        }
        model.zone_b = Some(build_zone_b_model(orchestrator.inner(), &sprint, now).await?);
        model.zone_c =
            Some(build_zone_c_model(orchestrator.inner(), &sprint, now, &config.flow).await?);
        model.sprint_day_current = model
            .zone_a
            .as_ref()
            .map(|zone| zone.a1.day_current)
            .unwrap_or_default();
        model.sprint_day_total = model
            .zone_a
            .as_ref()
            .map(|zone| zone.a1.day_total)
            .unwrap_or_default();
        model.last_sync = footer_error.map(ToOwned::to_owned).unwrap_or_else(|| {
            (fixed_time() + Duration::seconds(revision as i64 * 2))
                .format("%H:%M:%S UTC")
                .to_string()
        });
    } else if let Some(error) = footer_error {
        model.last_sync = error.to_owned();
    }

    model.active_alerts = 1;
    model.plugin_widgets = vec![PluginWidget {
        id: "fixture_widget".to_owned(),
        title: "Fixture Widget".to_owned(),
        spec: RenderSpec::Text(format!(
            "{} widgets populated via fixture data",
            config.dashboards.widgets.len()
        )),
    }];
    Ok(model)
}

async fn active_sprint(
    orchestrator: &pmflow_orchestrator::ProjectOrchestrator,
) -> Result<pmflow_domain::Sprint> {
    let rows = pmflow_cache::dao::sprints::list_sprints_by_project(
        orchestrator.cache().pool(),
        orchestrator.project().key.as_str(),
    )
    .await?;
    let row = match rows
        .into_iter()
        .find(|row| row.state.as_deref() == Some("active"))
    {
        Some(row) => row,
        None => {
            seed_project_sprint(orchestrator).await?;
            pmflow_cache::dao::sprints::list_sprints_by_project(
                orchestrator.cache().pool(),
                orchestrator.project().key.as_str(),
            )
            .await?
            .into_iter()
            .find(|row| row.state.as_deref() == Some("active"))
            .ok_or_else(|| {
                anyhow!(
                    "no active sprint for {}",
                    orchestrator.project().key.as_str()
                )
            })?
        }
    };
    Ok(pmflow_domain::Sprint {
        id: row.id,
        board_id: row.board_id,
        project_key: row.project_key,
        name: row.name.unwrap_or_default(),
        state: pmflow_domain::SprintState::Active,
        start_date: row.start_date,
        end_date: row.end_date,
        complete_date: row.complete_date,
    })
}

fn chat_depth(depth: Depth) -> ContextDepth {
    match depth {
        Depth::Minimal => ContextDepth::Minimal,
        Depth::Standard => ContextDepth::Standard,
        Depth::Full => ContextDepth::Full,
    }
}

fn tui_depth(depth: ContextDepth) -> Depth {
    match depth {
        ContextDepth::Minimal => Depth::Minimal,
        ContextDepth::Standard => Depth::Standard,
        ContextDepth::Full => Depth::Full,
    }
}

fn selected_alert_mut(
    state: &mut pmflow_tui::state::alerts_state::AlertsState,
) -> Option<&mut pmflow_tui::state::alerts_state::AlertItem> {
    let selected = state.get_selected()?;
    state
        .items
        .iter_mut()
        .find(|item| item.rule_id == selected.rule_id && item.ticket_key == selected.ticket_key)
}

#[cfg(test)]
mod tests {
    use crate::{ConfigOverrides, Driver};

    #[tokio::test]
    async fn driver_boots_to_dashboard() -> anyhow::Result<()> {
        let mut driver = Driver::boot(ConfigOverrides::default()).await?;
        driver.tick(1).await?;
        driver.assert_contains("Sprint 34")?;
        Ok(())
    }
}
