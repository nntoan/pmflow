use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pmflow_domain::alert::AlertSeverity;
use pmflow_tui::models::dashboard::{DashboardModel, PluginWidget};
use pmflow_tui::models::zone_a::{
    CommitmentDelivery, EstimateBurn, Pace, RiskyTicket, SpilloverRisk, SprintProgress, ZoneAModel,
};
use pmflow_tui::models::zone_b::{
    BugCount, BuildSignals, EscapedDefects, PrReviewLatency, ReopenedCount, ZoneBModel,
};
use pmflow_tui::models::zone_c::{AgingEntry, AgingWip, CycleTime, Throughput, Wip, ZoneCModel};
use pmflow_tui::plugins::contributions::RenderSpec;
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

pub(crate) fn dashboard_model(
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

pub(crate) fn fixed_time() -> DateTime<Utc> {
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

// W3.Z: minimal compile-fix; full e2e fixture rebuild deferred to W5.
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
        c3: Wip {
            has_data: true,
            counts: vec![("In Progress".to_owned(), 2), ("In Review".to_owned(), 1)],
            total: 3,
            limit: Some(5),
        },
        c4: AgingWip {
            has_data: true,
            entries: vec![AgingEntry {
                key: "E2E-1".to_owned(),
                status: "In Progress".to_owned(),
                days: 2,
                assignee: Some("Bob".to_owned()),
            }],
            more_count: 0,
            stuck_threshold_days: 7,
        },
    }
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
