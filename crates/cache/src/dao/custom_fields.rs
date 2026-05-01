use crate::error::Result;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct CustomFieldRow {
    pub project_key: String,
    pub logical_name: String,
    pub jira_field_id: String,
    pub fetched_at: DateTime<Utc>,
}

pub async fn upsert_custom_field(pool: &SqlitePool, field: &CustomFieldRow) -> Result<()> {
    let fetched_at = field.fetched_at.to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO custom_field_map (project_key, logical_name, jira_field_id, fetched_at)
        VALUES (?1, ?2, ?3, ?4)
        ON CONFLICT(project_key, logical_name) DO UPDATE SET
            jira_field_id = excluded.jira_field_id,
            fetched_at = excluded.fetched_at
        "#,
    )
    .bind(&field.project_key)
    .bind(&field.logical_name)
    .bind(&field.jira_field_id)
    .bind(&fetched_at)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn get_custom_field(
    pool: &SqlitePool,
    project_key: &str,
    logical_name: &str,
) -> Result<Option<CustomFieldRow>> {
    let row: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT project_key, logical_name, jira_field_id, fetched_at FROM custom_field_map WHERE project_key = ?1 AND logical_name = ?2",
    )
    .bind(project_key)
    .bind(logical_name)
    .fetch_optional(pool)
    .await?;

    row.map(|r| {
        Ok(CustomFieldRow {
            project_key: r.0,
            logical_name: r.1,
            jira_field_id: r.2,
            fetched_at: r
                .3
                .parse::<DateTime<Utc>>()
                .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))?,
        })
    })
    .transpose()
}

pub async fn list_custom_fields_by_project(
    pool: &SqlitePool,
    project_key: &str,
) -> Result<Vec<CustomFieldRow>> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT project_key, logical_name, jira_field_id, fetched_at FROM custom_field_map WHERE project_key = ?1",
    )
    .bind(project_key)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|r| {
            Ok(CustomFieldRow {
                project_key: r.0,
                logical_name: r.1,
                jira_field_id: r.2,
                fetched_at: r
                    .3
                    .parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))?,
            })
        })
        .collect()
}
