use crate::error::Result;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct AlertStateRow {
    pub rule_id: String,
    pub ticket_key: String,
    pub snooze_until: Option<DateTime<Utc>>,
    pub ack_at: Option<DateTime<Utc>>,
}

pub async fn upsert_alert_state(pool: &SqlitePool, state: &AlertStateRow) -> Result<()> {
    let snooze_until = state.snooze_until.map(|dt| dt.to_rfc3339());
    let ack_at = state.ack_at.map(|dt| dt.to_rfc3339());

    sqlx::query(
        r#"
        INSERT INTO alert_state (rule_id, ticket_key, snooze_until, ack_at)
        VALUES (?1, ?2, ?3, ?4)
        ON CONFLICT(rule_id, ticket_key) DO UPDATE SET
            snooze_until = excluded.snooze_until,
            ack_at = excluded.ack_at
        "#,
    )
    .bind(&state.rule_id)
    .bind(&state.ticket_key)
    .bind(&snooze_until)
    .bind(&ack_at)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn get_alert_state(
    pool: &SqlitePool,
    rule_id: &str,
    ticket_key: &str,
) -> Result<Option<AlertStateRow>> {
    let row: Option<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT rule_id, ticket_key, snooze_until, ack_at FROM alert_state WHERE rule_id = ?1 AND ticket_key = ?2",
    )
    .bind(rule_id)
    .bind(ticket_key)
    .fetch_optional(pool)
    .await?;

    row.map(|r| {
        Ok(AlertStateRow {
            rule_id: r.0,
            ticket_key: r.1,
            snooze_until: r
                .2
                .as_deref()
                .map(|s| {
                    s.parse::<DateTime<Utc>>()
                        .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
                })
                .transpose()?,
            ack_at: r
                .3
                .as_deref()
                .map(|s| {
                    s.parse::<DateTime<Utc>>()
                        .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
                })
                .transpose()?,
        })
    })
    .transpose()
}

pub async fn delete_alert_state(pool: &SqlitePool, rule_id: &str, ticket_key: &str) -> Result<()> {
    sqlx::query("DELETE FROM alert_state WHERE rule_id = ?1 AND ticket_key = ?2")
        .bind(rule_id)
        .bind(ticket_key)
        .execute(pool)
        .await?;
    Ok(())
}
