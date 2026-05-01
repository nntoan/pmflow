use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use tracing::warn;

use crate::context::AlertContext;
use crate::notifier::{AlertEvent, Notifier};
use crate::rules;
use crate::state::AlertStateReader;

#[async_trait]
pub trait AlertRule: Send + Sync {
    fn id(&self) -> &str;

    fn name(&self) -> &str {
        self.id()
    }

    async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Option<AlertEvent>>;
}

pub struct AlertEngine {
    rules: Vec<Box<dyn AlertRule>>,
    plugin_rules: Vec<Box<dyn AlertRule>>,
    state: Arc<dyn AlertStateReader>,
    notifier: Arc<Notifier>,
}

impl AlertEngine {
    pub fn new(state: Arc<dyn AlertStateReader>, notifier: Arc<Notifier>) -> Self {
        Self {
            rules: rules::builtin_rules(),
            plugin_rules: Vec::new(),
            state,
            notifier,
        }
    }

    pub fn empty(state: Arc<dyn AlertStateReader>, notifier: Arc<Notifier>) -> Self {
        Self {
            rules: Vec::new(),
            plugin_rules: Vec::new(),
            state,
            notifier,
        }
    }

    pub fn register_rule(&mut self, rule: Box<dyn AlertRule>) {
        self.rules.push(rule);
    }

    pub fn register_plugin_rule(&mut self, rule: Box<dyn AlertRule>) {
        self.plugin_rules.push(rule);
    }

    pub async fn evaluate(&self, ctx: &AlertContext<'_>) -> Result<Vec<AlertEvent>> {
        let mut events = Vec::new();

        for rule in self.rules.iter().chain(self.plugin_rules.iter()) {
            match rule.evaluate(ctx).await {
                Ok(Some(event)) => {
                    let ticket_key = event.ticket.key.as_str();
                    if self
                        .state
                        .is_snoozed_or_acked(rule.id(), ticket_key, ctx.now)
                        .await?
                    {
                        continue;
                    }
                    events.push(event);
                }
                Ok(None) => {}
                Err(error) => {
                    warn!(rule_id = rule.id(), %error, "alert rule evaluation failed");
                }
            }
        }

        Ok(events)
    }

    pub async fn run_cycle(&self, ctx: &AlertContext<'_>) -> Result<Vec<AlertEvent>> {
        let events = self.evaluate(ctx).await?;
        for event in events.iter().cloned() {
            self.notifier.dispatch(event).await?;
        }
        Ok(events)
    }
}
