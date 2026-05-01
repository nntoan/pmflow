use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::{AlertSeverity, IssueStatus, PrState};
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, json_array, make_event};

pub struct DoneButPrNotMergedRule;

#[async_trait]
impl AlertRule for DoneButPrNotMergedRule {
    fn id(&self) -> &str {
        "done_but_pr_not_merged"
    }

    fn name(&self) -> &str {
        "Done but PR not merged"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        if ctx.ticket.status != IssueStatus::Done
            || (ctx.now - ctx.ticket.updated_at).num_hours() <= 24
        {
            return Ok(None);
        }
        let not_merged: Vec<String> = ctx
            .pull_requests
            .iter()
            .filter(|pr| pr.state != PrState::Merged)
            .filter(|pr| {
                pr.linked_tickets
                    .iter()
                    .any(|key| key == ctx.ticket.key.as_str())
            })
            .map(|pr| format!("{}#{}", pr.repo, pr.id))
            .collect();
        if not_merged.is_empty() {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("not_merged_prs".to_owned(), json_array(not_merged));
        facts.insert(
            "done_age_hours".to_owned(),
            json!((ctx.now - ctx.ticket.updated_at).num_hours()),
        );

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Critical,
            ctx,
            age_days(ctx.ticket.updated_at, ctx.now),
            Some(24),
            facts,
        )))
    }
}
