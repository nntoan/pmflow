use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::{AlertSeverity, SprintState};
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, is_in_progress, make_event};

pub struct SpilloverRiskRule;

#[async_trait]
impl AlertRule for SpilloverRiskRule {
    fn id(&self) -> &str {
        "spillover_risk"
    }

    fn name(&self) -> &str {
        "Spillover risk"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        let Some(sprint) = ctx.sprint else {
            return Ok(None);
        };
        let Some(end_date) = sprint.end_date else {
            return Ok(None);
        };
        if sprint.state != SprintState::Active
            || ctx.ticket.sprint_id != Some(sprint.id)
            || !is_in_progress(ctx.ticket)
        {
            return Ok(None);
        }

        let original = ctx.ticket.original_estimate_hours.unwrap_or(0.0);
        let spent = ctx.ticket.time_spent_hours.unwrap_or(0.0);
        let remaining = (original - spent).max(0.0);
        let hours_left = (end_date - ctx.now).num_hours();
        let days_left = (end_date - ctx.now).num_days();
        if remaining <= 0.0
            || hours_left <= 0
            || days_left >= ctx.config.spillover_days
            || remaining / hours_left as f64 <= 1.0
        {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("remaining_estimate_hours".to_owned(), json!(remaining));
        facts.insert("hours_left_in_sprint".to_owned(), json!(hours_left));
        facts.insert("days_left".to_owned(), json!(days_left));

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Warn,
            ctx,
            age_days(ctx.ticket.created_at, ctx.now),
            Some(ctx.config.spillover_days),
            facts,
        )))
    }
}
