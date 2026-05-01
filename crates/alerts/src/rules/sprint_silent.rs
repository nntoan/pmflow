use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::{AlertSeverity, SprintState};
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, is_in_progress, make_event};

pub struct SprintSilentRule;

#[async_trait]
impl AlertRule for SprintSilentRule {
    fn id(&self) -> &str {
        "sprint_silent"
    }

    fn name(&self) -> &str {
        "Sprint silent"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        let Some(sprint) = ctx.sprint else {
            return Ok(None);
        };
        let silent_days = (ctx.now - ctx.ticket.updated_at).num_days();
        if sprint.state != SprintState::Active
            || ctx.ticket.sprint_id != Some(sprint.id)
            || !is_in_progress(ctx.ticket)
            || silent_days <= ctx.config.sprint_silent_days
        {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("silent_days".to_owned(), json!(silent_days));
        facts.insert("last_update_at".to_owned(), json!(ctx.ticket.updated_at));

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Warn,
            ctx,
            age_days(ctx.ticket.updated_at, ctx.now),
            Some(ctx.config.sprint_silent_days),
            facts,
        )))
    }
}
