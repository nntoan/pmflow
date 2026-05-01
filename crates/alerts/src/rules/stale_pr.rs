use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::{AlertSeverity, PrState};
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, json_array, make_event};

pub struct StalePrRule;

#[async_trait]
impl AlertRule for StalePrRule {
    fn id(&self) -> &str {
        "stale_pr"
    }

    fn name(&self) -> &str {
        "Stale pull request"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        let stale_prs: Vec<String> = ctx
            .pull_requests
            .iter()
            .filter(|pr| pr.state == PrState::Open)
            .filter(|pr| {
                pr.linked_tickets
                    .iter()
                    .any(|key| key == ctx.ticket.key.as_str())
            })
            .filter(|pr| (ctx.now - pr.last_activity_at).num_days() > ctx.config.stale_pr_days)
            .map(|pr| format!("{}#{}", pr.repo, pr.id))
            .collect();

        if stale_prs.is_empty() {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("stale_prs".to_owned(), json_array(stale_prs));
        facts.insert("stale_pr_days".to_owned(), json!(ctx.config.stale_pr_days));

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Warn,
            ctx,
            age_days(ctx.ticket.updated_at, ctx.now),
            Some(ctx.config.stale_pr_days),
            facts,
        )))
    }
}
