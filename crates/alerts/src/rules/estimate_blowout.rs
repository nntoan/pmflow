use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_domain::AlertSeverity;
use serde_json::json;

use crate::context::AlertContext;
use crate::engine::AlertRule;
use crate::notifier::AlertEvent;
use crate::rules::{age_days, make_event};

pub struct EstimateBlowoutRule;

#[async_trait]
impl AlertRule for EstimateBlowoutRule {
    fn id(&self) -> &str {
        "estimate_blowout"
    }

    fn name(&self) -> &str {
        "Estimate blowout"
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>> {
        let Some(original) = ctx.ticket.original_estimate_hours else {
            return Ok(None);
        };
        let Some(spent) = ctx.ticket.time_spent_hours else {
            return Ok(None);
        };
        if original <= 0.0 {
            return Ok(None);
        }

        let limit = original * (1.0 + ctx.config.blowout_pct / 100.0);
        if spent <= limit {
            return Ok(None);
        }

        let mut facts = HashMap::new();
        facts.insert("original_estimate_hours".to_owned(), json!(original));
        facts.insert("time_spent_hours".to_owned(), json!(spent));
        facts.insert("limit_hours".to_owned(), json!(limit));
        facts.insert("blowout_pct".to_owned(), json!(ctx.config.blowout_pct));

        Ok(Some(make_event(
            self.id(),
            ctx.ticket,
            AlertSeverity::Warn,
            ctx,
            age_days(ctx.ticket.created_at, ctx.now),
            Some(ctx.config.blowout_pct.round() as i64),
            facts,
        )))
    }
}
