use crate::error::Result;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct IssueRow {
    pub key: String,
    pub project_key: String,
    pub summary: Option<String>,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub sprint_id: Option<i64>,
    pub story_points: Option<f64>,
    pub original_estimate_hours: Option<f64>,
    pub time_spent_hours: Option<f64>,
    pub severity: Option<String>,
    pub issue_type: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub raw_json: Value,
    pub fetched_at: DateTime<Utc>,
}

pub async fn upsert_issue(pool: &SqlitePool, issue: &IssueRow) -> Result<()> {
    let raw_json = serde_json::to_string(&issue.raw_json)?;
    let created_at = issue.created_at.map(|dt| dt.to_rfc3339());
    let updated_at = issue.updated_at.map(|dt| dt.to_rfc3339());
    let fetched_at = issue.fetched_at.to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO issues (key, project_key, summary, status, assignee, sprint_id,
            story_points, original_estimate_hours, time_spent_hours, severity,
            issue_type, created_at, updated_at, raw_json, fetched_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
        ON CONFLICT(key) DO UPDATE SET
            project_key = excluded.project_key,
            summary = excluded.summary,
            status = excluded.status,
            assignee = excluded.assignee,
            sprint_id = excluded.sprint_id,
            story_points = excluded.story_points,
            original_estimate_hours = excluded.original_estimate_hours,
            time_spent_hours = excluded.time_spent_hours,
            severity = excluded.severity,
            issue_type = excluded.issue_type,
            created_at = excluded.created_at,
            updated_at = excluded.updated_at,
            raw_json = excluded.raw_json,
            fetched_at = excluded.fetched_at
        "#,
    )
    .bind(&issue.key)
    .bind(&issue.project_key)
    .bind(&issue.summary)
    .bind(&issue.status)
    .bind(&issue.assignee)
    .bind(issue.sprint_id)
    .bind(issue.story_points)
    .bind(issue.original_estimate_hours)
    .bind(issue.time_spent_hours)
    .bind(&issue.severity)
    .bind(&issue.issue_type)
    .bind(&created_at)
    .bind(&updated_at)
    .bind(&raw_json)
    .bind(&fetched_at)
    .execute(pool)
    .await?;

    Ok(())
}

type IssueRowTuple = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

fn parse_issue_tuple(r: IssueRowTuple) -> Result<IssueRow> {
    Ok(IssueRow {
        key: r.0,
        project_key: r.1,
        summary: r.2,
        status: r.3,
        assignee: r.4,
        sprint_id: r.5,
        story_points: r.6,
        original_estimate_hours: r.7,
        time_spent_hours: r.8,
        severity: r.9,
        issue_type: r.10,
        created_at: r
            .11
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        updated_at: r
            .12
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        raw_json: serde_json::from_str(&r.13)?,
        fetched_at: r
            .14
            .parse::<DateTime<Utc>>()
            .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))?,
    })
}

const ISSUE_SELECT: &str = r#"SELECT key, project_key, summary, status, assignee, sprint_id,
    story_points, original_estimate_hours, time_spent_hours, severity,
    issue_type, created_at, updated_at, raw_json, fetched_at FROM issues"#;

pub async fn get_issue(pool: &SqlitePool, key: &str) -> Result<Option<IssueRow>> {
    let row: Option<IssueRowTuple> = sqlx::query_as(&format!("{} WHERE key = ?1", ISSUE_SELECT))
        .bind(key)
        .fetch_optional(pool)
        .await?;

    row.map(parse_issue_tuple).transpose()
}

pub async fn list_issues_by_sprint(pool: &SqlitePool, sprint_id: i64) -> Result<Vec<IssueRow>> {
    let rows: Vec<IssueRowTuple> =
        sqlx::query_as(&format!("{} WHERE sprint_id = ?1", ISSUE_SELECT))
            .bind(sprint_id)
            .fetch_all(pool)
            .await?;

    rows.into_iter().map(parse_issue_tuple).collect()
}

pub async fn list_issues_by_project(pool: &SqlitePool, project_key: &str) -> Result<Vec<IssueRow>> {
    let rows: Vec<IssueRowTuple> =
        sqlx::query_as(&format!("{} WHERE project_key = ?1", ISSUE_SELECT))
            .bind(project_key)
            .fetch_all(pool)
            .await?;

    rows.into_iter().map(parse_issue_tuple).collect()
}

pub async fn delete_issue(pool: &SqlitePool, key: &str) -> Result<()> {
    sqlx::query("DELETE FROM issues WHERE key = ?1")
        .bind(key)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn delete_issues_older_than(pool: &SqlitePool, cutoff: &DateTime<Utc>) -> Result<u64> {
    let cutoff_str = cutoff.to_rfc3339();
    let result = sqlx::query("DELETE FROM issues WHERE fetched_at < ?1")
        .bind(&cutoff_str)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}
