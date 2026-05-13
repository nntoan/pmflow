use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use chrono::Utc;
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;

pub async fn in_memory_sqlite() -> SqlitePool {
    in_memory_pool()
        .await
        .expect("in-memory SQLite fixture should initialize")
}

pub async fn in_memory_pool() -> Result<SqlitePool> {
    static NEXT_DB: AtomicU64 = AtomicU64::new(1);
    let db_id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
    let options = SqliteConnectOptions::new()
        .filename(format!("file:pmflow-e2e-{db_id}?mode=memory&cache=shared"))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .min_connections(1)
        .max_connections(8)
        .connect_with(options)
        .await?;
    sqlx::migrate!("../cache/migrations").run(&pool).await?;
    Ok(pool)
}

pub async fn seed_cache(pool: &SqlitePool) -> Result<()> {
    sqlx::query("INSERT INTO issues (key, project_key, summary, status, assignee, sprint_id, story_points, original_estimate_hours, time_spent_hours, severity, issue_type, created_at, updated_at, raw_json, fetched_at) VALUES (?1, 'PRJ', ?2, ?3, ?4, 101, ?5, ?6, ?7, ?8, ?9, ?10, ?11, '{}', ?12)")
        .bind("PRJ-1234").bind("Ship dashboard").bind("Done").bind("Alice").bind(5.0).bind(8.0).bind(8.0).bind("major").bind("Story").bind("2026-04-01T00:00:00Z").bind("2026-04-15T00:00:00Z").bind(Utc::now().to_rfc3339()).execute(pool).await?;
    sqlx::query("INSERT INTO alert_state (rule_id, ticket_key, status, last_fired_at, payload_hash) VALUES ('stuck_issue', 'PRJ-1238', 'active', ?1, 'fixture')")
        .bind(Utc::now().to_rfc3339()).execute(pool).await?;
    Ok(())
}

pub(crate) async fn upsert_alert_status(
    pool: &SqlitePool,
    rule_id: &str,
    ticket_key: &str,
    status: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO alert_state (rule_id, ticket_key, status, last_fired_at, payload_hash) VALUES (?1, ?2, ?3, ?4, 'fixture') ON CONFLICT(rule_id, ticket_key) DO UPDATE SET status = excluded.status")
        .bind(rule_id)
        .bind(ticket_key)
        .bind(status)
        .bind(Utc::now().to_rfc3339())
        .execute(pool)
        .await?;
    Ok(())
}

pub(crate) async fn query_json(pool: &SqlitePool, query: &str) -> Result<Value> {
    let row: (String,) = sqlx::query_as(query).fetch_one(pool).await?;
    serde_json::from_str(&row.0).or_else(|_| Ok(Value::String(row.0)))
}

#[cfg(test)]
mod tests {
    use super::in_memory_sqlite;

    #[tokio::test]
    async fn in_memory_db_runs_migrations() -> anyhow::Result<()> {
        let pool = in_memory_sqlite().await;
        let row: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='issues'",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(row.0, 1, "expected 'issues' table created by migrations");
        Ok(())
    }
}
