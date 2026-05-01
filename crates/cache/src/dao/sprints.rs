use crate::error::Result;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct SprintRow {
    pub id: i64,
    pub board_id: i64,
    pub project_key: String,
    pub name: Option<String>,
    pub state: Option<String>,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub complete_date: Option<DateTime<Utc>>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct SprintMembershipRow {
    pub sprint_id: i64,
    pub issue_key: String,
    pub added_at: DateTime<Utc>,
    pub removed_at: Option<DateTime<Utc>>,
}

type SprintTuple = (
    i64,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

fn parse_sprint_tuple(r: SprintTuple) -> Result<SprintRow> {
    Ok(SprintRow {
        id: r.0,
        board_id: r.1,
        project_key: r.2,
        name: r.3,
        state: r.4,
        start_date: r
            .5
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        end_date: r
            .6
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        complete_date: r
            .7
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        fetched_at: r
            .8
            .parse::<DateTime<Utc>>()
            .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))?,
    })
}

pub async fn upsert_sprint(pool: &SqlitePool, sprint: &SprintRow) -> Result<()> {
    let start_date = sprint.start_date.map(|dt| dt.to_rfc3339());
    let end_date = sprint.end_date.map(|dt| dt.to_rfc3339());
    let complete_date = sprint.complete_date.map(|dt| dt.to_rfc3339());
    let fetched_at = sprint.fetched_at.to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO sprints (id, board_id, project_key, name, state, start_date, end_date, complete_date, fetched_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        ON CONFLICT(id) DO UPDATE SET
            board_id = excluded.board_id,
            project_key = excluded.project_key,
            name = excluded.name,
            state = excluded.state,
            start_date = excluded.start_date,
            end_date = excluded.end_date,
            complete_date = excluded.complete_date,
            fetched_at = excluded.fetched_at
        "#,
    )
    .bind(sprint.id)
    .bind(sprint.board_id)
    .bind(&sprint.project_key)
    .bind(&sprint.name)
    .bind(&sprint.state)
    .bind(&start_date)
    .bind(&end_date)
    .bind(&complete_date)
    .bind(&fetched_at)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn get_sprint(pool: &SqlitePool, id: i64) -> Result<Option<SprintRow>> {
    let row: Option<SprintTuple> = sqlx::query_as(
        "SELECT id, board_id, project_key, name, state, start_date, end_date, complete_date, fetched_at FROM sprints WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    row.map(parse_sprint_tuple).transpose()
}

pub async fn list_sprints_by_project(
    pool: &SqlitePool,
    project_key: &str,
) -> Result<Vec<SprintRow>> {
    let rows: Vec<SprintTuple> = sqlx::query_as(
        "SELECT id, board_id, project_key, name, state, start_date, end_date, complete_date, fetched_at FROM sprints WHERE project_key = ?1",
    )
    .bind(project_key)
    .fetch_all(pool)
    .await?;

    rows.into_iter().map(parse_sprint_tuple).collect()
}

pub async fn delete_sprint(pool: &SqlitePool, id: i64) -> Result<()> {
    sqlx::query("DELETE FROM sprints WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn record_sprint_membership(
    pool: &SqlitePool,
    membership: &SprintMembershipRow,
) -> Result<()> {
    let added_at = membership.added_at.to_rfc3339();
    let removed_at = membership.removed_at.map(|dt| dt.to_rfc3339());

    sqlx::query(
        r#"
        INSERT OR IGNORE INTO sprint_membership_history (sprint_id, issue_key, added_at, removed_at)
        VALUES (?1, ?2, ?3, ?4)
        "#,
    )
    .bind(membership.sprint_id)
    .bind(&membership.issue_key)
    .bind(&added_at)
    .bind(&removed_at)
    .execute(pool)
    .await?;

    Ok(())
}
