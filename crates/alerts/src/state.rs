use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::Row;
use tracing::warn;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertStatus {
    Active,
    Snoozed,
    Acked,
    Resolved,
}

impl AlertStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            AlertStatus::Active => "active",
            AlertStatus::Snoozed => "snoozed",
            AlertStatus::Acked => "acked",
            AlertStatus::Resolved => "resolved",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "snoozed" => AlertStatus::Snoozed,
            "acked" => AlertStatus::Acked,
            "resolved" => AlertStatus::Resolved,
            _ => AlertStatus::Active,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AlertStateRow {
    pub rule_id: String,
    pub ticket_key: String,
    pub status: AlertStatus,
    pub snooze_until: Option<DateTime<Utc>>,
    pub acked_at: Option<DateTime<Utc>>,
    pub acked_by: Option<String>,
    pub last_fired_at: Option<DateTime<Utc>>,
    pub payload_hash: Option<String>,
}

#[async_trait]
pub trait AlertStateReader: Send + Sync {
    async fn is_snoozed_or_acked(
        &self,
        rule_id: &str,
        ticket_key: &str,
        now: DateTime<Utc>,
    ) -> Result<bool>;
}

pub struct AlertStateManager {
    cache: Arc<pmflow_cache::Cache>,
}

impl AlertStateManager {
    pub fn new(cache: Arc<pmflow_cache::Cache>) -> Self {
        Self { cache }
    }

    pub async fn snooze(
        &self,
        rule_id: &str,
        ticket_key: &str,
        duration: chrono::Duration,
        by: &str,
    ) -> Result<()> {
        let snooze_until = Utc::now() + duration;
        let snooze_str = snooze_until.to_rfc3339();
        let acked_by = by;

        sqlx::query(
            r#"
            INSERT INTO alert_state (rule_id, ticket_key, status, snooze_until, acked_by)
            VALUES (?1, ?2, 'snoozed', ?3, ?4)
            ON CONFLICT(rule_id, ticket_key) DO UPDATE SET
                status = 'snoozed',
                snooze_until = excluded.snooze_until,
                acked_by = excluded.acked_by
            "#,
        )
        .bind(rule_id)
        .bind(ticket_key)
        .bind(&snooze_str)
        .bind(acked_by)
        .execute(self.cache.pool())
        .await?;

        Ok(())
    }

    pub async fn ack(&self, rule_id: &str, ticket_key: &str, by: &str) -> Result<()> {
        let acked_at = Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO alert_state (rule_id, ticket_key, status, ack_at, acked_by)
            VALUES (?1, ?2, 'acked', ?3, ?4)
            ON CONFLICT(rule_id, ticket_key) DO UPDATE SET
                status = 'acked',
                ack_at = excluded.ack_at,
                acked_by = excluded.acked_by
            "#,
        )
        .bind(rule_id)
        .bind(ticket_key)
        .bind(&acked_at)
        .bind(by)
        .execute(self.cache.pool())
        .await?;

        Ok(())
    }

    pub async fn resolve(&self, rule_id: &str, ticket_key: &str) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO alert_state (rule_id, ticket_key, status)
            VALUES (?1, ?2, 'resolved')
            ON CONFLICT(rule_id, ticket_key) DO UPDATE SET
                status = 'resolved',
                snooze_until = NULL
            "#,
        )
        .bind(rule_id)
        .bind(ticket_key)
        .execute(self.cache.pool())
        .await?;

        Ok(())
    }

    pub async fn is_snoozed_or_acked(
        &self,
        rule_id: &str,
        ticket_key: &str,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let row: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT status, snooze_until FROM alert_state WHERE rule_id = ?1 AND ticket_key = ?2",
        )
        .bind(rule_id)
        .bind(ticket_key)
        .fetch_optional(self.cache.pool())
        .await?;

        match row {
            None => Ok(false),
            Some((status, snooze_until)) => {
                let st = AlertStatus::from_str(&status);
                match st {
                    AlertStatus::Acked => Ok(true),
                    AlertStatus::Snoozed => {
                        if let Some(until_str) = snooze_until {
                            match until_str.parse::<DateTime<Utc>>() {
                                Ok(until) => Ok(until > now),
                                Err(e) => {
                                    warn!(error = %e, "failed to parse snooze_until");
                                    Ok(false)
                                }
                            }
                        } else {
                            Ok(false)
                        }
                    }
                    _ => Ok(false),
                }
            }
        }
    }

    pub async fn record_fired(
        &self,
        rule_id: &str,
        ticket_key: &str,
        payload_hash: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO alert_state (rule_id, ticket_key, status, last_fired_at, payload_hash)
            VALUES (?1, ?2, 'active', ?3, ?4)
            ON CONFLICT(rule_id, ticket_key) DO UPDATE SET
                last_fired_at = excluded.last_fired_at,
                payload_hash = excluded.payload_hash
            "#,
        )
        .bind(rule_id)
        .bind(ticket_key)
        .bind(&now)
        .bind(payload_hash)
        .execute(self.cache.pool())
        .await?;

        Ok(())
    }

    pub async fn list_active(&self) -> Result<Vec<AlertStateRow>> {
        let rows = sqlx::query(
            "SELECT rule_id, ticket_key, status, snooze_until, ack_at, acked_by, last_fired_at, payload_hash \
             FROM alert_state WHERE status != 'resolved'",
        )
        .fetch_all(self.cache.pool())
        .await?;

        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let status_str: String = row.try_get("status")?;
            let snooze_str: Option<String> = row.try_get("snooze_until")?;
            let ack_str: Option<String> = row.try_get("ack_at")?;
            let acked_by: Option<String> = row.try_get("acked_by")?;
            let fired_str: Option<String> = row.try_get("last_fired_at")?;
            let payload_hash: Option<String> = row.try_get("payload_hash")?;

            let snooze_until = snooze_str
                .as_deref()
                .map(|s| s.parse::<DateTime<Utc>>())
                .transpose()
                .map_err(|e| anyhow::anyhow!("invalid snooze_until: {e}"))?;

            let acked_at = ack_str
                .as_deref()
                .map(|s| s.parse::<DateTime<Utc>>())
                .transpose()
                .map_err(|e| anyhow::anyhow!("invalid ack_at: {e}"))?;

            let last_fired_at = fired_str
                .as_deref()
                .map(|s| s.parse::<DateTime<Utc>>())
                .transpose()
                .map_err(|e| anyhow::anyhow!("invalid last_fired_at: {e}"))?;

            result.push(AlertStateRow {
                rule_id: row.try_get("rule_id")?,
                ticket_key: row.try_get("ticket_key")?,
                status: AlertStatus::from_str(&status_str),
                snooze_until,
                acked_at,
                acked_by,
                last_fired_at,
                payload_hash,
            });
        }

        Ok(result)
    }
}

#[async_trait]
impl AlertStateReader for AlertStateManager {
    async fn is_snoozed_or_acked(
        &self,
        rule_id: &str,
        ticket_key: &str,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        self.is_snoozed_or_acked(rule_id, ticket_key, now).await
    }
}

pub fn parse_duration(s: &str) -> Result<chrono::Duration> {
    if s.is_empty() {
        return Err(anyhow::anyhow!("duration string is empty"));
    }

    let (num_str, unit) = s.split_at(s.len() - 1);
    let n: i64 = num_str
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid duration: {s}"))?;

    match unit {
        "m" => Ok(chrono::Duration::minutes(n)),
        "h" => Ok(chrono::Duration::hours(n)),
        "d" => Ok(chrono::Duration::days(n)),
        other => Err(anyhow::anyhow!(
            "unsupported duration unit '{other}' in '{s}'"
        )),
    }
}
