use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pmflow_domain::alert::AlertSeverity;
use pmflow_tui::state::alerts_state::AlertItem;
use pmflow_tui::state::chat_state::{ChatMessage, ChatRole};
use ratatui::backend::TestBackend;
use serde_json::Value;

pub mod driver;
pub mod fixtures_db;
pub mod mock_llm;
pub mod mock_servers;

pub use driver::{Driver, TestApp};
pub use fixtures_db::{in_memory_pool, in_memory_sqlite, seed_cache};
pub use mock_llm::MockLlmClient;
pub use mock_servers::{MockBitbucketServer, MockJiraServer, MockServers};

pub(crate) const WIDTH: u16 = 200;
pub(crate) const HEIGHT: u16 = 60;
pub(crate) const SESSION_ID: &str = "e2e";

#[derive(Default)]
pub struct ConfigOverrides {
    pub plugin_dir: Option<PathBuf>,
    pub jira_503: bool,
    pub bitbucket_probe: BitbucketProbe,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BitbucketProbe {
    None,
    #[default]
    Some,
}

impl ConfigOverrides {
    pub fn plugin_dir(path: impl Into<PathBuf>) -> Self {
        Self {
            plugin_dir: Some(path.into()),
            jira_503: false,
            bitbucket_probe: BitbucketProbe::Some,
        }
    }

    pub fn jira_503() -> Self {
        Self {
            plugin_dir: None,
            jira_503: true,
            bitbucket_probe: BitbucketProbe::Some,
        }
    }

    pub fn jira_only() -> Self {
        Self {
            plugin_dir: None,
            jira_503: false,
            bitbucket_probe: BitbucketProbe::None,
        }
    }

    pub fn jira_plus_bitbucket() -> Self {
        Self {
            plugin_dir: None,
            jira_503: false,
            bitbucket_probe: BitbucketProbe::Some,
        }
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

pub(crate) fn fixture_alert() -> AlertItem {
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

pub(crate) fn chat_msg(role: ChatRole, content: impl Into<String>) -> ChatMessage {
    ChatMessage {
        role,
        content: content.into(),
        timestamp: fixed_time().with_timezone(&chrono::Local),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    }
}

pub(crate) fn fixed_time() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-05-01T15:00:00Z")
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

pub(crate) fn fixture_json(relative: &str) -> Result<Value> {
    let path = fixture_root().join(relative);
    let raw = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
}

pub(crate) fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub(crate) fn dump_backend(backend: &TestBackend, width: u16, height: u16) -> String {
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

pub(crate) fn key_event(key: &str) -> Result<KeyEvent> {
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
