use crate::error::Result;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

pub async fn record_notification(
    pool: &SqlitePool,
    rule_id: &str,
    ticket_key: &str,
    channel: &str,
    payload_hash: &str,
) -> Result<()> {
    let fired_at = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT OR IGNORE INTO notification_log (rule_id, ticket_key, channel, fired_at, payload_hash)
        VALUES (?1, ?2, ?3, ?4, ?5)
        "#,
    )
    .bind(rule_id)
    .bind(ticket_key)
    .bind(channel)
    .bind(&fired_at)
    .bind(payload_hash)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn last_notification(
    pool: &SqlitePool,
    rule_id: &str,
    ticket_key: &str,
) -> Result<Option<DateTime<Utc>>> {
    let row: Option<(String,)> = sqlx::query_as(
        r#"
        SELECT fired_at FROM notification_log
        WHERE rule_id = ?1 AND ticket_key = ?2
        ORDER BY fired_at DESC
        LIMIT 1
        "#,
    )
    .bind(rule_id)
    .bind(ticket_key)
    .fetch_optional(pool)
    .await?;

    row.map(|r| {
        r.0.parse::<DateTime<Utc>>()
            .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
    })
    .transpose()
}

pub async fn list_recent_notifications(
    pool: &SqlitePool,
    rule_id: &str,
    ticket_key: &str,
    since: &DateTime<Utc>,
) -> Result<Vec<String>> {
    let since_str = since.to_rfc3339();
    let rows: Vec<(String,)> = sqlx::query_as(
        r#"
        SELECT fired_at FROM notification_log
        WHERE rule_id = ?1 AND ticket_key = ?2 AND fired_at >= ?3
        ORDER BY fired_at DESC
        "#,
    )
    .bind(rule_id)
    .bind(ticket_key)
    .bind(&since_str)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(|r| r.0).collect())
}
