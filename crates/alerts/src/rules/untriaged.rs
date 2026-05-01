use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::AlertSeverity;
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, make_event};

pub struct UntriagedRule;

#[async_trait]
impl AlertRule for UntriagedRule {
    fn id(&self) -> &str {
        "untriaged"
    }

    fn name(&self) -> &str {
        "Untriaged"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        if (ctx.now - ctx.ticket.created_at).num_hours() <= 24
            || (ctx.ticket.priority.is_some() && ctx.ticket.assignee.is_some())
        {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert(
            "missing_priority".to_owned(),
            json!(ctx.ticket.priority.is_none()),
        );
        facts.insert(
            "missing_assignee".to_owned(),
            json!(ctx.ticket.assignee.is_none()),
        );

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Info,
            ctx,
            age_days(ctx.ticket.created_at, ctx.now),
            Some(24),
            facts,
        )))
    }
}
