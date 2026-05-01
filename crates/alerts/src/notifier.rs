use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::{DateTime, Utc};
use futures::stream::{self, StreamExt};
use pmflow_domain::{AlertSeverity, Issue, RuleId};
use sha2::{Digest, Sha256};
use tracing::{debug, warn};

use crate::channels::NotificationChannel;
use crate::payload::build_payload;
pub use crate::payload::NotificationPayload;

const DEFAULT_THROTTLE_SECS: u64 = 4 * 60 * 60;
const MAX_PARALLEL_CHANNELS: usize = 3;

#[derive(Debug, Clone)]
pub struct AlertFacts {
    pub ticket_url: String,
    pub severity: AlertSeverity,
    pub sprint_name: Option<String>,
    pub fired_at: DateTime<Utc>,
    pub age_days: u32,
    pub threshold_value: Option<i64>,
    pub extra_facts: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone)]
pub struct AlertEvent {
    pub rule_id: RuleId,
    pub ticket: Issue,
    pub facts: AlertFacts,
}

#[derive(Debug)]
pub enum DispatchResult {
    Sent {
        channels_ok: Vec<&'static str>,
        channels_failed: Vec<(String, String)>,
    },
    Throttled {
        last_fired: DateTime<Utc>,
        next_eligible: DateTime<Utc>,
    },
    Snoozed {
        until: DateTime<Utc>,
    },
}

pub struct NotifierConfig {
    pub throttle_window: Duration,
    pub per_rule_throttle: HashMap<String, Duration>,
}

impl Default for NotifierConfig {
    fn default() -> Self {
        Self {
            throttle_window: Duration::from_secs(DEFAULT_THROTTLE_SECS),
            per_rule_throttle: HashMap::new(),
        }
    }
}

pub struct Notifier {
    channels: Vec<Arc<dyn NotificationChannel>>,
    pool: sqlx::SqlitePool,
    config: NotifierConfig,
}

impl Notifier {
    pub fn new(
        channels: Vec<Arc<dyn NotificationChannel>>,
        pool: sqlx::SqlitePool,
        config: NotifierConfig,
    ) -> Self {
        Self {
            channels,
            pool,
            config,
        }
    }

    fn compute_payload_hash(rule_id: &RuleId, ticket_key: &str, facts: &AlertFacts) -> String {
        let facts_json = serde_json::to_string(&facts.extra_facts).unwrap_or_default();
        let input = format!("{}{}{}", rule_id.as_str(), ticket_key, facts_json);
        let digest = Sha256::digest(input.as_bytes());
        format!("{digest:x}")
    }

    fn throttle_window(&self, rule_id: &RuleId) -> Duration {
        self.config
            .per_rule_throttle
            .get(rule_id.as_str())
            .copied()
            .unwrap_or(self.config.throttle_window)
    }

    pub async fn is_snoozed(&self, rule_id: &RuleId, ticket_key: &str) -> bool {
        match pmflow_cache::dao::alerts::get_alert_state(&self.pool, rule_id.as_str(), ticket_key)
            .await
        {
            Ok(Some(row)) => {
                if let Some(until) = row.snooze_until {
                    until > Utc::now()
                } else {
                    false
                }
            }
            Ok(None) => false,
            Err(e) => {
                warn!(error = %e, "failed to query snooze state");
                false
            }
        }
    }

    pub async fn dispatch(&self, event: AlertEvent) -> Result<DispatchResult> {
        let rule_id = &event.rule_id;
        let ticket_key = event.ticket.key.to_string();

        if let Some(until) = self.snooze_until(rule_id, &ticket_key).await {
            return Ok(DispatchResult::Snoozed { until });
        }

        let window = self.throttle_window(rule_id);
        if let Some(last_fired) = pmflow_cache::dao::notifications::last_notification(
            &self.pool,
            rule_id.as_str(),
            &ticket_key,
        )
        .await?
        {
            let next_eligible = last_fired + chrono::Duration::from_std(window)?;
            if next_eligible > Utc::now() {
                debug!(
                    rule_id = %rule_id,
                    ticket_key = %ticket_key,
                    "notification throttled"
                );
                return Ok(DispatchResult::Throttled {
                    last_fired,
                    next_eligible,
                });
            }
        }

        let payload = build_payload(rule_id, &event.ticket, &event.facts);
        let payload_hash = Self::compute_payload_hash(rule_id, &ticket_key, &event.facts);

        let results: Vec<(&'static str, Result<()>)> = stream::iter(self.channels.iter())
            .map(|ch| {
                let payload_ref = &payload;
                async move { (ch.name(), ch.send(payload_ref).await) }
            })
            .buffer_unordered(MAX_PARALLEL_CHANNELS)
            .collect()
            .await;

        let mut channels_ok = Vec::new();
        let mut channels_failed = Vec::new();
        let mut any_ok = false;

        for (name, result) in results {
            match result {
                Ok(()) => {
                    channels_ok.push(name);
                    any_ok = true;
                }
                Err(e) => {
                    warn!(channel = name, error = %e, "channel send failed");
                    channels_failed.push((name.to_owned(), e.to_string()));
                }
            }
        }

        if any_ok {
            for name in &channels_ok {
                if let Err(e) = pmflow_cache::dao::notifications::record_notification(
                    &self.pool,
                    rule_id.as_str(),
                    &ticket_key,
                    name,
                    &payload_hash,
                )
                .await
                {
                    warn!(error = %e, "failed to record notification log");
                }
            }
        }

        Ok(DispatchResult::Sent {
            channels_ok,
            channels_failed,
        })
    }

    async fn snooze_until(&self, rule_id: &RuleId, ticket_key: &str) -> Option<DateTime<Utc>> {
        match pmflow_cache::dao::alerts::get_alert_state(&self.pool, rule_id.as_str(), ticket_key)
            .await
        {
            Ok(Some(row)) => row.snooze_until.filter(|&until| until > Utc::now()),
            Ok(None) => None,
            Err(e) => {
                warn!(error = %e, "failed to query snooze state");
                None
            }
        }
    }
}
