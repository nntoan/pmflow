use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Utc};
use crossterm::event::{Event, KeyEvent, MouseEvent};
use pmflow_cache::Cache;
use pmflow_chat::{ChatHistory, HistoryEntry, SqliteHistory};
use pmflow_common::config::Config;
use pmflow_common::secrets::{Credential, MockSecretStore, SecretStore, Service};
use pmflow_llm::{ChatCompletionRequest, LlmProvider, Message};
use pmflow_plugins::ChatCommandContext;
use pmflow_tui::app::{render as render_app, AppState, Msg, View};
use pmflow_tui::keymap::Action;
use pmflow_tui::models::dashboard::DashboardModel;
use pmflow_tui::state::chat_state::{ChatMode, ChatRole, Depth};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::Terminal;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{
    chat_msg, dashboard_model, dump_backend, fixed_time, fixture_alert, key_event, ConfigOverrides,
    MockLlmClient, MockServers, HEIGHT, SESSION_ID, WIDTH,
};

pub struct TestApp {
    pub servers: MockServers,
    pub app: AppState,
    pub db: SqlitePool,
    pub config: Config,
    pub llm: MockLlmClient,
    pub secrets: MockSecretStore,
    pub model: DashboardModel,
    pub(crate) terminal: Terminal<TestBackend>,
    last_frame: String,
    pub(crate) active_project: usize,
    pub(crate) last_sync: DateTime<Utc>,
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
            db,
            config,
            llm: MockLlmClient::new("PRJ-1234 is Done and ready for release."),
            secrets,
            model,
            terminal: Terminal::new(TestBackend::new(WIDTH, HEIGHT))?,
            last_frame: String::new(),
            active_project: 0,
            last_sync,
            footer_error,
        };
        test_app.redraw()?;
        Ok(test_app)
    }

    fn redraw(&mut self) -> Result<()> {
        match self.app.current_view {
            View::Dashboard => {
                let model = self.model.clone();
                self.terminal
                    .draw(|f| pmflow_tui::views::dashboard::render(f, f.area(), &model))?;
            }
            _ => {
                self.terminal.draw(|f| render_app(f, &mut self.app))?;
            }
        }
        self.last_frame = dump_backend(self.terminal.backend(), WIDTH, HEIGHT);
        Ok(())
    }

    pub fn frame_dump(&self) -> String {
        self.last_frame.clone()
    }
}

pub struct Driver<'a> {
    pub app: &'a mut TestApp,
}

impl Driver<'static> {
    pub async fn boot(config: ConfigOverrides) -> Result<Self> {
        let app = Box::new(TestApp::boot(config).await?);
        Ok(Self {
            app: Box::leak(app),
        })
    }
}

impl<'a> Driver<'a> {
    pub fn new(app: &'a mut TestApp) -> Self {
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
            self.refresh_model();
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
                    crate::fixtures_db::upsert_alert_status(
                        &self.app.db,
                        "stuck_issue",
                        "PRJ-1238",
                        "snoozed",
                    )
                    .await?;
                }
                self.app.app.update(Msg::Action(Action::SnoozePrompt));
            }
            Msg::Action(Action::Ack) if self.app.app.current_view == View::Alerts => {
                if let Some(item) = self.app.app.alerts_state.items.first_mut() {
                    item.status = pmflow_alerts::state::AlertStatus::Acked;
                    item.acked_at = Some(Utc::now());
                    crate::fixtures_db::upsert_alert_status(
                        &self.app.db,
                        "stuck_issue",
                        "PRJ-1238",
                        "acked",
                    )
                    .await?;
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
