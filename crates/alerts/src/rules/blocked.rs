use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::AlertSeverity;
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, make_event};

pub struct BlockedRule;

#[async_trait]
impl AlertRule for BlockedRule {
    fn id(&self) -> &str {
        "blocked"
    }

    fn name(&self) -> &str {
        "Blocked"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        let label_blocked = ctx
            .ticket
            .labels
            .iter()
            .any(|label| label.eq_ignore_ascii_case("blocked"));
        let unresolved_blocker_key = ctx.ticket.labels.iter().find_map(|label| {
            label
                .strip_prefix("blocked-by:")
                .or_else(|| label.strip_prefix("blocked_by:"))
        });
        let unresolved_blocker = unresolved_blocker_key.is_some_and(|key| {
            ctx.issues
                .iter()
                .any(|issue| issue.key.as_str() == key && !crate::rules::is_done_status(issue))
        });

        if !label_blocked && !unresolved_blocker {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("has_blocked_label".to_owned(), json!(label_blocked));
        if let Some(key) = unresolved_blocker_key {
            facts.insert("blocker_key".to_owned(), json!(key));
        }

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Critical,
            ctx,
            age_days(ctx.ticket.updated_at, ctx.now),
            None,
            facts,
        )))
    }
}
