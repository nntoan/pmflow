use crate::error::Result;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct WorklogRow {
    pub id: i64,
    pub issue_key: String,
    pub author: Option<String>,
    pub started: Option<DateTime<Utc>>,
    pub time_spent_hours: Option<f64>,
    pub source: WorklogSource,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorklogSource {
    Tempo,
    Jira,
}

impl WorklogSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            WorklogSource::Tempo => "tempo",
            WorklogSource::Jira => "jira",
        }
    }

    pub fn parse_source(s: &str) -> Self {
        match s {
            "tempo" => WorklogSource::Tempo,
            _ => WorklogSource::Jira,
        }
    }
}

type WorklogTuple = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<f64>,
    String,
    String,
);

fn parse_worklog_tuple(r: WorklogTuple) -> Result<WorklogRow> {
    Ok(WorklogRow {
        id: r.0,
        issue_key: r.1,
        author: r.2,
        started: r
            .3
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        time_spent_hours: r.4,
        source: WorklogSource::parse_source(&r.5),
        fetched_at: r
            .6
            .parse::<DateTime<Utc>>()
            .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))?,
    })
}

pub async fn upsert_worklog(pool: &SqlitePool, worklog: &WorklogRow) -> Result<()> {
    let started = worklog.started.map(|dt| dt.to_rfc3339());
    let fetched_at = worklog.fetched_at.to_rfc3339();
    let source = worklog.source.as_str();

    sqlx::query(
        r#"
        INSERT INTO worklogs (id, issue_key, author, started, time_spent_hours, source, fetched_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(id) DO UPDATE SET
            issue_key = excluded.issue_key,
            author = excluded.author,
            started = excluded.started,
            time_spent_hours = excluded.time_spent_hours,
            source = excluded.source,
            fetched_at = excluded.fetched_at
        "#,
    )
    .bind(worklog.id)
    .bind(&worklog.issue_key)
    .bind(&worklog.author)
    .bind(&started)
    .bind(worklog.time_spent_hours)
    .bind(source)
    .bind(&fetched_at)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn list_worklogs_by_issue(pool: &SqlitePool, issue_key: &str) -> Result<Vec<WorklogRow>> {
    let rows: Vec<WorklogTuple> = sqlx::query_as(
        "SELECT id, issue_key, author, started, time_spent_hours, source, fetched_at FROM worklogs WHERE issue_key = ?1",
    )
    .bind(issue_key)
    .fetch_all(pool)
    .await?;

    rows.into_iter().map(parse_worklog_tuple).collect()
}

pub async fn delete_worklog(pool: &SqlitePool, id: i64) -> Result<()> {
    sqlx::query("DELETE FROM worklogs WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}
