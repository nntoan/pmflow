use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use chrono::Utc;
use pmflow_domain::{AlertSeverity, Issue, IssueKey, IssueStatus, IssueType, RuleId};

use pmflow_alerts::channels::NotificationChannel;
use pmflow_alerts::notifier::{AlertEvent, AlertFacts, DispatchResult, Notifier, NotifierConfig};
use pmflow_alerts::payload::{build_payload, NotificationPayload};

fn make_issue(key: &str) -> Issue {
    Issue {
        key: key.parse::<IssueKey>().unwrap(),
        project_key: "PROJ".to_owned(),
        summary: "Test issue summary".to_owned(),
        status: IssueStatus::InProgress,
        issue_type: IssueType::Story,
        priority: None,
        resolution: None,
        assignee: Some("alice".to_owned()),
        reporter: None,
        sprint_id: Some(1),
        story_points: None,
        original_estimate_hours: None,
        time_spent_hours: None,
        labels: vec![],
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

fn make_facts(severity: AlertSeverity) -> AlertFacts {
    AlertFacts {
        ticket_url: "https://jira.example.com/browse/PROJ-1".to_owned(),
        severity,
        sprint_name: Some("Sprint 42".to_owned()),
        fired_at: Utc::now(),
        age_days: 5,
        threshold_value: Some(3),
        extra_facts: HashMap::new(),
    }
}

async fn make_pool() -> sqlx::SqlitePool {
    let pool = sqlx::SqlitePool::connect(":memory:").await.unwrap();
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS notification_log (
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
        "CREATE TABLE IF NOT EXISTS alert_state (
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
    pool
}

#[derive(Clone)]
struct RecordingChannel {
    name: &'static str,
    sent: Arc<Mutex<Vec<NotificationPayload>>>,
    fail: bool,
}

impl RecordingChannel {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            sent: Arc::new(Mutex::new(vec![])),
            fail: false,
        }
    }

    fn failing(name: &'static str) -> Self {
        Self {
            name,
            sent: Arc::new(Mutex::new(vec![])),
            fail: true,
        }
    }

    fn count(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

#[async_trait]
impl NotificationChannel for RecordingChannel {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn send(&self, payload: &NotificationPayload) -> Result<()> {
        if self.fail {
            return Err(anyhow::anyhow!("channel error"));
        }
        self.sent.lock().unwrap().push(payload.clone());
        Ok(())
    }
}

#[tokio::test]
async fn test_dispatch_sends_to_all_channels() {
    let pool = make_pool().await;
    let ch1 = Arc::new(RecordingChannel::new("ch1"));
    let ch2 = Arc::new(RecordingChannel::new("ch2"));
    let notifier = Notifier::new(
        vec![
            ch1.clone() as Arc<dyn NotificationChannel>,
            ch2.clone() as Arc<dyn NotificationChannel>,
        ],
        pool,
        NotifierConfig::default(),
    );
    let event = AlertEvent {
        rule_id: RuleId::new("rule-1"),
        ticket: make_issue("PROJ-1"),
        facts: make_facts(AlertSeverity::Warn),
    };
    let result = notifier.dispatch(event).await.unwrap();
    assert!(matches!(result, DispatchResult::Sent { .. }));
    assert_eq!(ch1.count(), 1);
    assert_eq!(ch2.count(), 1);
}

#[tokio::test]
async fn test_dispatch_throttled_after_first_send() {
    let pool = make_pool().await;
    let ch = Arc::new(RecordingChannel::new("ch1"));
    let config = NotifierConfig {
        throttle_window: Duration::from_secs(3600),
        per_rule_throttle: HashMap::new(),
    };
    let notifier = Notifier::new(
        vec![ch.clone() as Arc<dyn NotificationChannel>],
        pool,
        config,
    );
    let event = || AlertEvent {
        rule_id: RuleId::new("rule-throttle"),
        ticket: make_issue("PROJ-2"),
        facts: make_facts(AlertSeverity::Info),
    };
    notifier.dispatch(event()).await.unwrap();
    let result = notifier.dispatch(event()).await.unwrap();
    assert!(matches!(result, DispatchResult::Throttled { .. }));
    assert_eq!(ch.count(), 1);
}

#[tokio::test]
async fn test_dispatch_snoozed_returns_snoozed() {
    let pool = make_pool().await;
    let snooze_until = Utc::now() + chrono::Duration::hours(2);
    sqlx::query("INSERT INTO alert_state (rule_id, ticket_key, snooze_until) VALUES (?1, ?2, ?3)")
        .bind("rule-snooze")
        .bind("PROJ-3")
        .bind(snooze_until.to_rfc3339())
        .execute(&pool)
        .await
        .unwrap();

    let ch = Arc::new(RecordingChannel::new("ch1"));
    let notifier = Notifier::new(
        vec![ch.clone() as Arc<dyn NotificationChannel>],
        pool,
        NotifierConfig::default(),
    );
    let event = AlertEvent {
        rule_id: RuleId::new("rule-snooze"),
        ticket: make_issue("PROJ-3"),
        facts: make_facts(AlertSeverity::Critical),
    };
    let result = notifier.dispatch(event).await.unwrap();
    assert!(matches!(result, DispatchResult::Snoozed { .. }));
    assert_eq!(ch.count(), 0);
}

#[tokio::test]
async fn test_dispatch_expired_snooze_sends() {
    let pool = make_pool().await;
    let snooze_until = Utc::now() - chrono::Duration::hours(1);
    sqlx::query("INSERT INTO alert_state (rule_id, ticket_key, snooze_until) VALUES (?1, ?2, ?3)")
        .bind("rule-expired-snooze")
        .bind("PROJ-4")
        .bind(snooze_until.to_rfc3339())
        .execute(&pool)
        .await
        .unwrap();

    let ch = Arc::new(RecordingChannel::new("ch1"));
    let notifier = Notifier::new(
        vec![ch.clone() as Arc<dyn NotificationChannel>],
        pool,
        NotifierConfig::default(),
    );
    let event = AlertEvent {
        rule_id: RuleId::new("rule-expired-snooze"),
        ticket: make_issue("PROJ-4"),
        facts: make_facts(AlertSeverity::Warn),
    };
    let result = notifier.dispatch(event).await.unwrap();
    assert!(matches!(result, DispatchResult::Sent { .. }));
    assert_eq!(ch.count(), 1);
}

#[tokio::test]
async fn test_dispatch_channel_failure_partial_success() {
    let pool = make_pool().await;
    let ok_ch = Arc::new(RecordingChannel::new("ok"));
    let fail_ch = Arc::new(RecordingChannel::failing("fail"));
    let notifier = Notifier::new(
        vec![
            ok_ch.clone() as Arc<dyn NotificationChannel>,
            fail_ch.clone() as Arc<dyn NotificationChannel>,
        ],
        pool,
        NotifierConfig::default(),
    );
    let event = AlertEvent {
        rule_id: RuleId::new("rule-partial"),
        ticket: make_issue("PROJ-5"),
        facts: make_facts(AlertSeverity::Critical),
    };
    let result = notifier.dispatch(event).await.unwrap();
    match result {
        DispatchResult::Sent {
            channels_ok,
            channels_failed,
        } => {
            assert_eq!(channels_ok.len(), 1);
            assert_eq!(channels_failed.len(), 1);
        }
        _ => panic!("expected Sent"),
    }
}

#[tokio::test]
async fn test_dispatch_all_channels_fail_no_log() {
    let pool = make_pool().await;
    let fail_ch = Arc::new(RecordingChannel::failing("fail"));
    let notifier = Notifier::new(
        vec![fail_ch.clone() as Arc<dyn NotificationChannel>],
        pool.clone(),
        NotifierConfig::default(),
    );
    let event = AlertEvent {
        rule_id: RuleId::new("rule-allfail"),
        ticket: make_issue("PROJ-6"),
        facts: make_facts(AlertSeverity::Info),
    };
    notifier.dispatch(event).await.unwrap();
    let count: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM notification_log WHERE rule_id = 'rule-allfail'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count.0, 0);
}

#[tokio::test]
async fn test_per_rule_throttle_override() {
    let pool = make_pool().await;
    let ch = Arc::new(RecordingChannel::new("ch1"));
    let mut per_rule = HashMap::new();
    per_rule.insert("rule-custom-throttle".to_owned(), Duration::from_secs(7200));
    let config = NotifierConfig {
        throttle_window: Duration::from_secs(60),
        per_rule_throttle: per_rule,
    };
    let notifier = Notifier::new(
        vec![ch.clone() as Arc<dyn NotificationChannel>],
        pool,
        config,
    );
    let event = || AlertEvent {
        rule_id: RuleId::new("rule-custom-throttle"),
        ticket: make_issue("PROJ-7"),
        facts: make_facts(AlertSeverity::Warn),
    };
    notifier.dispatch(event()).await.unwrap();
    let result = notifier.dispatch(event()).await.unwrap();
    assert!(matches!(result, DispatchResult::Throttled { .. }));
}

#[tokio::test]
async fn test_is_snoozed_true() {
    let pool = make_pool().await;
    let snooze_until = Utc::now() + chrono::Duration::hours(1);
    sqlx::query("INSERT INTO alert_state (rule_id, ticket_key, snooze_until) VALUES (?1, ?2, ?3)")
        .bind("rule-snoozed")
        .bind("PROJ-8")
        .bind(snooze_until.to_rfc3339())
        .execute(&pool)
        .await
        .unwrap();

    let notifier = Notifier::new(vec![], pool, NotifierConfig::default());
    assert!(
        notifier
            .is_snoozed(&RuleId::new("rule-snoozed"), "PROJ-8")
            .await
    );
}

#[tokio::test]
async fn test_is_snoozed_false_no_entry() {
    let pool = make_pool().await;
    let notifier = Notifier::new(vec![], pool, NotifierConfig::default());
    assert!(
        !notifier
            .is_snoozed(&RuleId::new("rule-none"), "PROJ-9")
            .await
    );
}

#[tokio::test]
async fn test_payload_whitelist_no_description_field() {
    let issue = make_issue("PROJ-10");
    let facts = make_facts(AlertSeverity::Info);
    let rule_id = RuleId::new("rule-whitelist");
    let payload = build_payload(&rule_id, &issue, &facts);
    let json = serde_json::to_string(&payload).unwrap();
    assert!(!json.contains("\"description\""));
    assert!(!json.contains("\"comments\""));
    assert!(!json.contains("\"attachments\""));
}

#[tokio::test]
async fn test_payload_fields_populated() {
    let issue = make_issue("PROJ-11");
    let facts = make_facts(AlertSeverity::Critical);
    let rule_id = RuleId::new("rule-fields");
    let payload = build_payload(&rule_id, &issue, &facts);
    assert_eq!(payload.ticket_key, "PROJ-11");
    assert_eq!(payload.project_key, "PROJ");
    assert_eq!(payload.severity, AlertSeverity::Critical);
    assert_eq!(payload.age_days, 5);
    assert_eq!(payload.threshold_value, Some(3));
    assert_eq!(payload.sprint_name.as_deref(), Some("Sprint 42"));
    assert_eq!(payload.assignee_display.as_deref(), Some("alice"));
}

#[tokio::test]
async fn test_teams_severity_colors() {
    assert_eq!(
        pmflow_alerts::channels::teams::severity_color_pub(pmflow_domain::AlertSeverity::Critical),
        "#FF0000"
    );
    assert_eq!(
        pmflow_alerts::channels::teams::severity_color_pub(pmflow_domain::AlertSeverity::Warn),
        "#FFA500"
    );
    assert_eq!(
        pmflow_alerts::channels::teams::severity_color_pub(pmflow_domain::AlertSeverity::Info),
        "#0078D7"
    );
}

#[tokio::test]
async fn test_dispatch_records_notification_log() {
    let pool = make_pool().await;
    let ch = Arc::new(RecordingChannel::new("ch1"));
    let notifier = Notifier::new(
        vec![ch.clone() as Arc<dyn NotificationChannel>],
        pool.clone(),
        NotifierConfig::default(),
    );
    let event = AlertEvent {
        rule_id: RuleId::new("rule-log"),
        ticket: make_issue("PROJ-12"),
        facts: make_facts(AlertSeverity::Warn),
    };
    notifier.dispatch(event).await.unwrap();
    let count: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM notification_log WHERE rule_id = 'rule-log'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count.0, 1);
}

#[tokio::test]
async fn test_throttle_next_eligible_in_future() {
    let pool = make_pool().await;
    let ch = Arc::new(RecordingChannel::new("ch1"));
    let config = NotifierConfig {
        throttle_window: Duration::from_secs(3600),
        per_rule_throttle: HashMap::new(),
    };
    let notifier = Notifier::new(
        vec![ch.clone() as Arc<dyn NotificationChannel>],
        pool,
        config,
    );
    let event = || AlertEvent {
        rule_id: RuleId::new("rule-next-eligible"),
        ticket: make_issue("PROJ-13"),
        facts: make_facts(AlertSeverity::Info),
    };
    notifier.dispatch(event()).await.unwrap();
    let result = notifier.dispatch(event()).await.unwrap();
    match result {
        DispatchResult::Throttled {
            last_fired,
            next_eligible,
        } => {
            assert!(next_eligible > last_fired);
            assert!(next_eligible > Utc::now());
        }
        _ => panic!("expected Throttled"),
    }
}
