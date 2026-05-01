use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::AlertSeverity;
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, is_done_status, make_event};

pub struct StuckTicketRule;

#[async_trait]
impl AlertRule for StuckTicketRule {
    fn id(&self) -> &str {
        "stuck_ticket"
    }

    fn name(&self) -> &str {
        "Stuck ticket"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        if is_done_status(ctx.ticket) {
            return Ok(None);
        }
        let threshold = ctx.config.stuck_threshold_days;
        let days = (ctx.now - ctx.ticket.updated_at).num_days();
        if days <= threshold {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("status".to_owned(), json!(ctx.ticket.status.to_string()));
        facts.insert("unchanged_days".to_owned(), json!(days));

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Warn,
            ctx,
            age_days(ctx.ticket.updated_at, ctx.now),
            Some(threshold),
            facts,
        )))
    }
}
