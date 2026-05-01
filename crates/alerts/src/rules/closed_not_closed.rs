use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::{AlertSeverity, IssueStatus, PrState};
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, json_array, make_event};

pub struct ClosedNotClosedRule;

#[async_trait]
impl AlertRule for ClosedNotClosedRule {
    fn id(&self) -> &str {
        "closed_not_closed"
    }

    fn name(&self) -> &str {
        "Closed but PR open"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        if ctx.ticket.status != IssueStatus::Done {
            return Ok(None);
        }
        let open_prs: Vec<String> = ctx
            .pull_requests
            .iter()
            .filter(|pr| pr.state == PrState::Open)
            .filter(|pr| {
                pr.linked_tickets
                    .iter()
                    .any(|key| key == ctx.ticket.key.as_str())
            })
            .map(|pr| format!("{}#{}", pr.repo, pr.id))
            .collect();
        if open_prs.is_empty() {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("open_pr_urls".to_owned(), json_array(open_prs));
        facts.insert("status".to_owned(), json!(ctx.ticket.status.to_string()));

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
