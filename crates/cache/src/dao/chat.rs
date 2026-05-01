use crate::error::Result;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct ChatMessageRow {
    pub id: Option<i64>,
    pub session_id: String,
    pub role: ChatRole,
    pub content: String,
    pub tokens: Option<i64>,
    pub ts: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    System,
    Tool,
}

impl ChatRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            ChatRole::User => "user",
            ChatRole::Assistant => "assistant",
            ChatRole::System => "system",
            ChatRole::Tool => "tool",
        }
    }

    pub fn parse_role(s: &str) -> Self {
        match s {
            "assistant" => ChatRole::Assistant,
            "system" => ChatRole::System,
            "tool" => ChatRole::Tool,
            _ => ChatRole::User,
        }
    }
}

pub async fn insert_chat_message(pool: &SqlitePool, msg: &ChatMessageRow) -> Result<i64> {
    let role = msg.role.as_str();
    let ts = msg.ts.to_rfc3339();

    let result = sqlx::query(
        r#"
        INSERT INTO chat_messages (session_id, role, content, tokens, ts)
        VALUES (?1, ?2, ?3, ?4, ?5)
        "#,
    )
    .bind(&msg.session_id)
    .bind(role)
    .bind(&msg.content)
    .bind(msg.tokens)
    .bind(&ts)
    .execute(pool)
    .await?;

    Ok(result.last_insert_rowid())
}

pub async fn list_chat_messages(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<Vec<ChatMessageRow>> {
    let rows: Vec<(i64, String, String, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT id, session_id, role, content, tokens, ts FROM chat_messages WHERE session_id = ?1 ORDER BY id ASC",
    )
    .bind(session_id)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|r| {
            Ok(ChatMessageRow {
                id: Some(r.0),
                session_id: r.1,
                role: ChatRole::parse_role(&r.2),
                content: r.3,
                tokens: r.4,
                ts: r
                    .5
                    .parse::<DateTime<Utc>>()
                    .map_err(|e| crate::error::CacheError::InvalidTimestamp(e.to_string()))?,
            })
        })
        .collect()
}

pub async fn delete_chat_session(pool: &SqlitePool, session_id: &str) -> Result<()> {
    sqlx::query("DELETE FROM chat_messages WHERE session_id = ?1")
        .bind(session_id)
        .execute(pool)
        .await?;
    Ok(())
}
