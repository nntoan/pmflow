use std::collections::HashMap;

use chrono::{DateTime, Utc};
use pmflow_domain::{AlertSeverity, Issue, RuleId};
use serde_json::{json, Value};

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::{AlertEvent, AlertFacts};

pub mod blocked;
pub mod closed_not_closed;
pub mod done_but_pr_not_merged;
pub mod estimate_blowout;
pub mod scope_creep;
pub mod spillover_risk;
pub mod sprint_silent;
pub mod stale_pr;
pub mod stuck_ticket;
pub mod untriaged;

pub use blocked::BlockedRule;
pub use closed_not_closed::ClosedNotClosedRule;
pub use done_but_pr_not_merged::DoneButPrNotMergedRule;
pub use estimate_blowout::EstimateBlowoutRule;
pub use scope_creep::ScopeCreepRule;
pub use spillover_risk::SpilloverRiskRule;
pub use sprint_silent::SprintSilentRule;
pub use stale_pr::StalePrRule;
pub use stuck_ticket::StuckTicketRule;
pub use untriaged::UntriagedRule;

pub fn builtin_rules() -> Vec<Box<dyn AlertRule>> {
    vec![
        Box::new(ScopeCreepRule),
        Box::new(StuckTicketRule),
        Box::new(BlockedRule),
        Box::new(EstimateBlowoutRule),
        Box::new(SpilloverRiskRule),
        Box::new(StalePrRule),
        Box::new(UntriagedRule),
        Box::new(SprintSilentRule),
        Box::new(ClosedNotClosedRule),
        Box::new(DoneButPrNotMergedRule),
    ]
}

pub(crate) fn make_event(
    rule_id: &str,
    ticket: &Issue,
    severity: AlertSeverity,
    ctx: &AlertContext<'_>,
    age_days: u32,
    threshold_value: Option<i64>,
    extra_facts: HashMap<String, Value>,
) -> AlertEvent {
    AlertEvent {
        rule_id: RuleId::new(rule_id),
        ticket: ticket.clone(),
        facts: AlertFacts {
            ticket_url: format!(
                "{}/browse/{}",
                ctx.config.jira_base_url.trim_end_matches('/'),
                ticket.key
            ),
            severity,
            sprint_name: ctx.sprint.map(|sprint| sprint.name.clone()),
            fired_at: ctx.now,
            age_days,
            threshold_value,
            extra_facts,
        },
    }
}

pub(crate) fn age_days(start: DateTime<Utc>, now: DateTime<Utc>) -> u32 {
    (now - start).num_days().max(0) as u32
}

pub(crate) fn json_array(values: impl IntoIterator<Item = String>) -> Value {
    json!(values.into_iter().collect::<Vec<_>>())
}

pub(crate) fn is_done_status(issue: &Issue) -> bool {
    matches!(
        issue.status,
        pmflow_domain::IssueStatus::Done | pmflow_domain::IssueStatus::Closed
    )
}

pub(crate) fn is_in_progress(issue: &Issue) -> bool {
    matches!(
        issue.status,
        pmflow_domain::IssueStatus::InProgress | pmflow_domain::IssueStatus::InReview
    )
}
