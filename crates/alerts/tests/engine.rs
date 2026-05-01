use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use pmflow_alerts::channels::NotificationChannel;
use pmflow_alerts::context::{AlertConfig, AlertContext};
use pmflow_alerts::engine::{AlertEngine, AlertRule};
use pmflow_alerts::notifier::{AlertEvent, AlertFacts, Notifier, NotifierConfig};
use pmflow_alerts::payload::NotificationPayload;
use pmflow_alerts::state::AlertStateReader;
use pmflow_domain::{AlertSeverity, Issue, IssueKey, IssueStatus, IssueType, RuleId};

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 5, 1, 12, 0, 0).unwrap()
}

fn issue(key: &str) -> Issue {
    Issue {
        key: key.parse::<IssueKey>().unwrap(),
        project_key: "PROJ".to_owned(),
        summary: "Test issue".to_owned(),
        status: IssueStatus::InProgress,
        issue_type: IssueType::Story,
        priority: None,
        resolution: None,
        assignee: None,
        reporter: None,
        sprint_id: None,
        story_points: None,
        original_estimate_hours: None,
        time_spent_hours: None,
        labels: vec![],
        created_at: now() - chrono::Duration::days(3),
        updated_at: now() - chrono::Duration::days(3),
    }
}

fn facts() -> AlertFacts {
    AlertFacts {
        ticket_url: "https://jira.example.com/browse/PROJ-1".to_owned(),
        severity: AlertSeverity::Warn,
        sprint_name: None,
        fired_at: now(),
        age_days: 1,
        threshold_value: None,
        extra_facts: std::collections::HashMap::new(),
    }
}

fn event(rule_id: &str, key: &str) -> AlertEvent {
    AlertEvent {
        rule_id: RuleId::new(rule_id),
        ticket: issue(key),
        facts: facts(),
    }
}

#[derive(Default)]
struct MockState {
    suppressed: Mutex<HashSet<(String, String)>>,
}

impl MockState {
    fn suppress(&self, rule_id: &str, ticket_key: &str) {
        self.suppressed
            .lock()
            .unwrap()
            .insert((rule_id.to_owned(), ticket_key.to_owned()));
    }
}

#[async_trait]
impl AlertStateReader for MockState {
    async fn is_snoozed_or_acked(
        &self,
        rule_id: &str,
        ticket_key: &str,
        _now: chrono::DateTime<Utc>,
    ) -> Result<bool> {
        Ok(self
            .suppressed
            .lock()
            .unwrap()
            .contains(&(rule_id.to_owned(), ticket_key.to_owned())))
    }
}

struct StaticRule {
    id: &'static str,
    event: Option<AlertEvent>,
    fail: bool,
}

#[async_trait]
impl AlertRule for StaticRule {
    fn id(&self) -> &str {
        self.id
    }

    async fn evaluate(&self, _ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        if self.fail {
            Err(anyhow::anyhow!("boom"))
        } else {
            Ok(self.event.clone())
        }
    }
}

#[derive(Clone)]
struct RecordingChannel {
    sent: Arc<Mutex<Vec<NotificationPayload>>>,
}

#[async_trait]
impl NotificationChannel for RecordingChannel {
    fn name(&self) -> &'static str {
        "recording"
    }

    async fn send(&self, payload: &NotificationPayload) -> Result<()> {
        self.sent.lock().unwrap().push(payload.clone());
        Ok(())
    }
}

async fn notifier(channel: RecordingChannel) -> Notifier {
    let pool = sqlx::SqlitePool::connect(":memory:").await.unwrap();
    sqlx::query(
        "CREATE TABLE notification_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            rule_id TEXT NOT NULL,
            ticket_key TEXT NOT NULL,
            channel TEXT NOT NULL,
            fired_at TEXT NOT NULL,
            payload_hash TEXT NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TABLE alert_state (
            rule_id TEXT NOT NULL,
            ticket_key TEXT NOT NULL,
            snooze_until TEXT,
            ack_at TEXT,
            PRIMARY KEY (rule_id, ticket_key)
        )",
    )
    .execute(&pool)
    .await
    .unwrap();
    Notifier::new(
        vec![Arc::new(channel) as Arc<dyn NotificationChannel>],
        pool,
        NotifierConfig::default(),
    )
}

fn ctx<'a>(
    ticket: &'a Issue,
    state: &'a dyn AlertStateReader,
    config: &'a AlertConfig,
) -> AlertContext<'a> {
    AlertContext {
        ticket,
        state,
        now: now(),
        project: None,
        sprint: None,
        issues: std::slice::from_ref(ticket),
        pull_requests: &[],
        config,
    }
}

async fn engine_with(state: Arc<MockState>) -> (AlertEngine, Arc<Mutex<Vec<NotificationPayload>>>) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let channel = RecordingChannel { sent: sent.clone() };
    let engine = AlertEngine::empty(state, Arc::new(notifier(channel).await));
    (engine, sent)
}

#[tokio::test]
async fn rule_registration_emits_registered_rule() {
    let state = Arc::new(MockState::default());
    let (mut engine, _sent) = engine_with(state.clone()).await;
    engine.register_rule(Box::new(StaticRule {
        id: "registered",
        event: Some(event("registered", "PROJ-1")),
        fail: false,
    }));
    let config = AlertConfig::default();
    let ticket = issue("PROJ-1");
    let events = engine
        .evaluate(&ctx(&ticket, state.as_ref(), &config))
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].rule_id.as_str(), "registered");
}

#[tokio::test]
async fn evaluate_dispatches_to_all_rules() {
    let state = Arc::new(MockState::default());
    let (mut engine, _sent) = engine_with(state.clone()).await;
    for id in ["a", "b"] {
        engine.register_rule(Box::new(StaticRule {
            id,
            event: Some(event(id, "PROJ-2")),
            fail: false,
        }));
    }
    let config = AlertConfig::default();
    let ticket = issue("PROJ-2");
    let events = engine
        .evaluate(&ctx(&ticket, state.as_ref(), &config))
        .await
        .unwrap();
    assert_eq!(events.len(), 2);
}

#[tokio::test]
async fn snoozed_event_skipped() {
    let state = Arc::new(MockState::default());
    state.suppress("snoozed", "PROJ-3");
    let (mut engine, _sent) = engine_with(state.clone()).await;
    engine.register_rule(Box::new(StaticRule {
        id: "snoozed",
        event: Some(event("snoozed", "PROJ-3")),
        fail: false,
    }));
    let config = AlertConfig::default();
    let ticket = issue("PROJ-3");
    let events = engine
        .evaluate(&ctx(&ticket, state.as_ref(), &config))
        .await
        .unwrap();
    assert!(events.is_empty());
}

#[tokio::test]
async fn acked_rule_is_suppressed() {
    let state = Arc::new(MockState::default());
    state.suppress("acked", "PROJ-4");
    let (mut engine, _sent) = engine_with(state.clone()).await;
    engine.register_rule(Box::new(StaticRule {
        id: "acked",
        event: Some(event("acked", "PROJ-4")),
        fail: false,
    }));
    let config = AlertConfig::default();
    let ticket = issue("PROJ-4");
    assert!(engine
        .evaluate(&ctx(&ticket, state.as_ref(), &config))
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn multiple_events_from_one_context() {
    let state = Arc::new(MockState::default());
    let (mut engine, _sent) = engine_with(state.clone()).await;
    engine.register_rule(Box::new(StaticRule {
        id: "one",
        event: Some(event("one", "PROJ-5")),
        fail: false,
    }));
    engine.register_rule(Box::new(StaticRule {
        id: "two",
        event: Some(event("two", "PROJ-5")),
        fail: false,
    }));
    let config = AlertConfig::default();
    let ticket = issue("PROJ-5");
    assert_eq!(
        engine
            .evaluate(&ctx(&ticket, state.as_ref(), &config))
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn error_in_one_rule_does_not_kill_engine() {
    let state = Arc::new(MockState::default());
    let (mut engine, _sent) = engine_with(state.clone()).await;
    engine.register_rule(Box::new(StaticRule {
        id: "bad",
        event: None,
        fail: true,
    }));
    engine.register_rule(Box::new(StaticRule {
        id: "good",
        event: Some(event("good", "PROJ-6")),
        fail: false,
    }));
    let config = AlertConfig::default();
    let ticket = issue("PROJ-6");
    let events = engine
        .evaluate(&ctx(&ticket, state.as_ref(), &config))
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
}

#[tokio::test]
async fn plugin_rule_integration() {
    let state = Arc::new(MockState::default());
    let (mut engine, _sent) = engine_with(state.clone()).await;
    engine.register_plugin_rule(Box::new(StaticRule {
        id: "plugin",
        event: Some(event("plugin", "PROJ-7")),
        fail: false,
    }));
    let config = AlertConfig::default();
    let ticket = issue("PROJ-7");
    let events = engine
        .evaluate(&ctx(&ticket, state.as_ref(), &config))
        .await
        .unwrap();
    assert_eq!(events[0].rule_id.as_str(), "plugin");
}

#[tokio::test]
async fn run_cycle_dispatches_unsuppressed_events() {
    let state = Arc::new(MockState::default());
    let (mut engine, sent) = engine_with(state.clone()).await;
    engine.register_rule(Box::new(StaticRule {
        id: "dispatch",
        event: Some(event("dispatch", "PROJ-8")),
        fail: false,
    }));
    let config = AlertConfig::default();
    let ticket = issue("PROJ-8");
    let events = engine
        .run_cycle(&ctx(&ticket, state.as_ref(), &config))
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(sent.lock().unwrap().len(), 1);
}
