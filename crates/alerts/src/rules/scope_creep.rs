use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::{AlertSeverity, SprintState};
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{json_array, make_event};

pub struct ScopeCreepRule;

#[async_trait]
impl AlertRule for ScopeCreepRule {
    fn id(&self) -> &str {
        "scope_creep"
    }

    fn name(&self) -> &str {
        "Scope creep"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        let Some(sprint) = ctx.sprint else {
            return Ok(None);
        };
        if sprint.state != SprintState::Active || ctx.ticket.sprint_id != Some(sprint.id) {
            return Ok(None);
        }
        let Some(start_date) = sprint.start_date else {
            return Ok(None);
        };

        let added_keys: Vec<String> = ctx
            .issues
            .iter()
            .filter(|issue| issue.sprint_id == Some(sprint.id) && issue.created_at > start_date)
            .map(|issue| issue.key.to_string())
            .collect();

        if added_keys.is_empty() || ctx.ticket.created_at <= start_date {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("added_after_start".to_owned(), json!(added_keys.len()));
        facts.insert("added_keys".to_owned(), json_array(added_keys));

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Warn,
            ctx,
            0,
            None,
            facts,
        )))
    }
}
