use chrono::{DateTime, Utc};
use pmflow_domain::{AlertSeverity, Issue, RuleId};
use serde::{Deserialize, Serialize};

use crate::notifier::AlertFacts;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPayload {
    pub ticket_key: String,
    pub ticket_url: String,
    pub summary: String,
    pub status: String,
    pub severity: AlertSeverity,
    pub project_key: String,
    pub sprint_name: Option<String>,
    pub assignee_display: Option<String>,
    pub fired_at: DateTime<Utc>,
    pub age_days: u32,
    pub threshold_value: Option<i64>,
}

pub fn build_payload(
    rule_id: &RuleId,
    ticket: &Issue,
    alert_facts: &AlertFacts,
) -> NotificationPayload {
    let Issue {
        key,
        project_key,
        summary,
        status,
        assignee,
        ..
    } = ticket;

    let _ = rule_id;

    NotificationPayload {
        ticket_key: key.to_string(),
        ticket_url: alert_facts.ticket_url.clone(),
        summary: summary.clone(),
        status: status.to_string(),
        severity: alert_facts.severity,
        project_key: project_key.clone(),
        sprint_name: alert_facts.sprint_name.clone(),
        assignee_display: assignee.clone(),
        fired_at: alert_facts.fired_at,
        age_days: alert_facts.age_days,
        threshold_value: alert_facts.threshold_value,
    }
}
