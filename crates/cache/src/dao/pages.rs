use crate::error::{CacheError, Result};
use crate::schema::MAX_CONFLUENCE_BODY_BYTES;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use tracing::warn;

#[derive(Debug, Clone)]
pub struct ConfluencePageRow {
    pub id: String,
    pub space_key: Option<String>,
    pub title: Option<String>,
    pub body_storage: Option<String>,
    pub version: Option<i64>,
    pub updated_at: Option<DateTime<Utc>>,
    pub fetched_at: DateTime<Utc>,
}

type PageTuple = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
    String,
);

fn parse_page_tuple(r: PageTuple) -> Result<ConfluencePageRow> {
    Ok(ConfluencePageRow {
        id: r.0,
        space_key: r.1,
        title: r.2,
        body_storage: r.3,
        version: r.4,
        updated_at: r
            .5
            .as_deref()
            .map(|s| {
                s.parse::<DateTime<Utc>>()
                    .map_err(|e| CacheError::InvalidTimestamp(e.to_string()))
            })
            .transpose()?,
        fetched_at: r
            .6
            .parse::<DateTime<Utc>>()
            .map_err(|e| CacheError::InvalidTimestamp(e.to_string()))?,
    })
}

pub async fn upsert_page(pool: &SqlitePool, page: &ConfluencePageRow) -> Result<()> {
    let body = match &page.body_storage {
        Some(body) if body.len() > MAX_CONFLUENCE_BODY_BYTES => {
            warn!(
                page_id = %page.id,
                body_len = body.len(),
                "Confluence page body exceeds 1MB, truncating"
            );
            return Err(CacheError::PageBodyTruncated);
        }
        other => other.clone(),
    };

    let updated_at = page.updated_at.map(|dt| dt.to_rfc3339());
    let fetched_at = page.fetched_at.to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO confluence_pages (id, space_key, title, body_storage, version, updated_at, fetched_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(id) DO UPDATE SET
            space_key = excluded.space_key,
            title = excluded.title,
            body_storage = excluded.body_storage,
            version = excluded.version,
            updated_at = excluded.updated_at,
            fetched_at = excluded.fetched_at
        "#,
    )
    .bind(&page.id)
    .bind(&page.space_key)
    .bind(&page.title)
    .bind(&body)
    .bind(page.version)
    .bind(&updated_at)
    .bind(&fetched_at)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn get_page(pool: &SqlitePool, id: &str) -> Result<Option<ConfluencePageRow>> {
    let row: Option<PageTuple> = sqlx::query_as(
        "SELECT id, space_key, title, body_storage, version, updated_at, fetched_at FROM confluence_pages WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    row.map(parse_page_tuple).transpose()
}

pub async fn list_pages_by_space(
    pool: &SqlitePool,
    space_key: &str,
) -> Result<Vec<ConfluencePageRow>> {
    let rows: Vec<PageTuple> = sqlx::query_as(
        "SELECT id, space_key, title, body_storage, version, updated_at, fetched_at FROM confluence_pages WHERE space_key = ?1",
    )
    .bind(space_key)
    .fetch_all(pool)
    .await?;

    rows.into_iter().map(parse_page_tuple).collect()
}

pub async fn delete_page(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM confluence_pages WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}
