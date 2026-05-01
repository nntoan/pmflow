use crate::error::Result;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct PullRequestRow {
    pub id: String,
    pub repo: String,
    pub title: Option<String>,
    pub state: Option<String>,
    pub author: Option<String>,
    pub source_branch: Option<String>,
    pub target_branch: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub raw_json: Value,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PrJiraLinkRow {
    pub pr_id: String,
    pub ticket_key: String,
    pub source: PrLinkSource,
    pub confidence: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrLinkSource {
    Branch,
    SmartCommit,
    Manual,
}

impl PrLinkSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            PrLinkSource::Branch => "branch",
            PrLinkSource::SmartCommit => "smart_commit",
            PrLinkSource::Manual => "manual",
        }
    }

    pub fn parse_source(s: &str) -> Self {
        match s {
            "branch" => PrLinkSource::Branch,
            "smart_commit" => PrLinkSource::SmartCommit,
            _ => PrLinkSource::Manual,
        }
    }
}

type PrTuple = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

fn parse_pr_tuple(r: PrTuple) -> Result<PullRequestRow> {
    Ok(PullRequestRow {
        id: r.0,
        repo: r.1,
        title: r.2,
        state: r.3,
        author: r.4,
        source_branch: r.5,
        target_branch: r.6,
        created_at: r
            .7
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        updated_at: r
            .8
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        raw_json: serde_json::from_str(&r.9)?,
        fetched_at: r
            .10
            .parse::<DateTime<Utc>>()
            .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))?,
    })
}

pub async fn upsert_pr(pool: &SqlitePool, pr: &PullRequestRow) -> Result<()> {
    let raw_json = serde_json::to_string(&pr.raw_json)?;
    let created_at = pr.created_at.map(|dt| dt.to_rfc3339());
    let updated_at = pr.updated_at.map(|dt| dt.to_rfc3339());
    let fetched_at = pr.fetched_at.to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO pull_requests (id, repo, title, state, author, source_branch, target_branch, created_at, updated_at, raw_json, fetched_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        ON CONFLICT(id) DO UPDATE SET
            repo = excluded.repo,
            title = excluded.title,
            state = excluded.state,
            author = excluded.author,
            source_branch = excluded.source_branch,
            target_branch = excluded.target_branch,
            created_at = excluded.created_at,
            updated_at = excluded.updated_at,
            raw_json = excluded.raw_json,
            fetched_at = excluded.fetched_at
        "#,
    )
    .bind(&pr.id)
    .bind(&pr.repo)
    .bind(&pr.title)
    .bind(&pr.state)
    .bind(&pr.author)
    .bind(&pr.source_branch)
    .bind(&pr.target_branch)
    .bind(&created_at)
    .bind(&updated_at)
    .bind(&raw_json)
    .bind(&fetched_at)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn get_pr(pool: &SqlitePool, id: &str) -> Result<Option<PullRequestRow>> {
    let row: Option<PrTuple> = sqlx::query_as(
        "SELECT id, repo, title, state, author, source_branch, target_branch, created_at, updated_at, raw_json, fetched_at FROM pull_requests WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    row.map(parse_pr_tuple).transpose()
}

pub async fn list_prs_by_repo(pool: &SqlitePool, repo: &str) -> Result<Vec<PullRequestRow>> {
    let rows: Vec<PrTuple> = sqlx::query_as(
        "SELECT id, repo, title, state, author, source_branch, target_branch, created_at, updated_at, raw_json, fetched_at FROM pull_requests WHERE repo = ?1",
    )
    .bind(repo)
    .fetch_all(pool)
    .await?;

    rows.into_iter().map(parse_pr_tuple).collect()
}

pub async fn delete_pr(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM pull_requests WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn upsert_pr_jira_link(pool: &SqlitePool, link: &PrJiraLinkRow) -> Result<()> {
    let source = link.source.as_str();
    sqlx::query(
        r#"
        INSERT INTO pr_jira_links (pr_id, ticket_key, source, confidence)
        VALUES (?1, ?2, ?3, ?4)
        ON CONFLICT(pr_id, ticket_key) DO UPDATE SET
            source = excluded.source,
            confidence = excluded.confidence
        "#,
    )
    .bind(&link.pr_id)
    .bind(&link.ticket_key)
    .bind(source)
    .bind(link.confidence)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_pr_links_by_ticket(
    pool: &SqlitePool,
    ticket_key: &str,
) -> Result<Vec<PrJiraLinkRow>> {
    let rows: Vec<(String, String, String, f64)> = sqlx::query_as(
        "SELECT pr_id, ticket_key, source, confidence FROM pr_jira_links WHERE ticket_key = ?1",
    )
    .bind(ticket_key)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| PrJiraLinkRow {
            pr_id: r.0,
            ticket_key: r.1,
            source: PrLinkSource::parse_source(&r.2),
            confidence: r.3,
        })
        .collect())
}
