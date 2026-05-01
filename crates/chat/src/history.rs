use anyhow::Result;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pmflow_cache::dao::chat::{insert_chat_message, list_chat_messages, ChatMessageRow, ChatRole};
use pmflow_cache::Cache;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    pub tokens: Option<i64>,
    pub timestamp: DateTime<Utc>,
}

impl ChatMessage {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            tokens: None,
            timestamp: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub user_query: String,
    pub query_plan_json: Value,
    pub result_summary: String,
    pub model: String,
    pub tokens: Option<i64>,
    pub cost_usd: Option<f64>,
    pub depth: String,
    pub timestamp: DateTime<Utc>,
}

#[async_trait]
pub trait ChatHistory: Send + Sync {
    async fn append(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        tokens: Option<i64>,
    ) -> Result<()>;
    async fn recent(&self, session_id: &str, limit: usize) -> Result<Vec<ChatMessage>>;
    async fn clear(&self, session_id: &str) -> Result<()>;
    async fn search(&self, prefix: &str, limit: usize) -> Result<Vec<ChatMessage>>;
    async fn persist_entry(&self, session_id: &str, entry: HistoryEntry) -> Result<()>;
}

#[derive(Debug, Default)]
pub struct InMemoryHistory {
    messages: Mutex<Vec<(String, ChatMessage)>>,
    entries: Mutex<Vec<(String, HistoryEntry)>>,
}

#[async_trait]
impl ChatHistory for InMemoryHistory {
    async fn append(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        tokens: Option<i64>,
    ) -> Result<()> {
        let mut message = ChatMessage::new(role, content);
        message.tokens = tokens;
        self.messages
            .lock()
            .await
            .push((session_id.to_owned(), message));
        Ok(())
    }

    async fn recent(&self, session_id: &str, limit: usize) -> Result<Vec<ChatMessage>> {
        let messages = self.messages.lock().await;
        let mut selected = messages
            .iter()
            .filter(|(id, _)| id == session_id)
            .map(|(_, message)| message.clone())
            .collect::<Vec<_>>();
        let keep_from = selected.len().saturating_sub(limit);
        Ok(selected.split_off(keep_from))
    }

    async fn clear(&self, session_id: &str) -> Result<()> {
        self.messages
            .lock()
            .await
            .retain(|(id, _)| id != session_id);
        self.entries.lock().await.retain(|(id, _)| id != session_id);
        Ok(())
    }

    async fn search(&self, prefix: &str, limit: usize) -> Result<Vec<ChatMessage>> {
        let messages = self.messages.lock().await;
        Ok(messages
            .iter()
            .rev()
            .filter(|(_, msg)| msg.content.starts_with(prefix))
            .take(limit)
            .map(|(_, msg)| msg.clone())
            .collect())
    }

    async fn persist_entry(&self, session_id: &str, entry: HistoryEntry) -> Result<()> {
        self.entries
            .lock()
            .await
            .push((session_id.to_owned(), entry));
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqliteHistory {
    cache: Arc<Cache>,
}

impl SqliteHistory {
    pub fn new(cache: Arc<Cache>) -> Self {
        Self { cache }
    }
}

#[async_trait]
impl ChatHistory for SqliteHistory {
    async fn append(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        tokens: Option<i64>,
    ) -> Result<()> {
        let msg = ChatMessageRow {
            id: None,
            session_id: session_id.to_owned(),
            role: ChatRole::parse_role(role),
            content: content.to_owned(),
            tokens,
            ts: Utc::now(),
        };
        insert_chat_message(self.cache.pool(), &msg).await?;
        Ok(())
    }

    async fn recent(&self, session_id: &str, limit: usize) -> Result<Vec<ChatMessage>> {
        let mut rows = list_chat_messages(self.cache.pool(), session_id).await?;
        let keep_from = rows.len().saturating_sub(limit);
        Ok(rows
            .split_off(keep_from)
            .into_iter()
            .map(|row| ChatMessage {
                role: row.role.as_str().to_owned(),
                content: row.content,
                tokens: row.tokens,
                timestamp: row.ts,
            })
            .collect())
    }

    async fn clear(&self, session_id: &str) -> Result<()> {
        pmflow_cache::dao::chat::delete_chat_session(self.cache.pool(), session_id).await?;
        Ok(())
    }

    async fn search(&self, prefix: &str, limit: usize) -> Result<Vec<ChatMessage>> {
        let like_prefix = format!("{prefix}%");
        let rows: Vec<(String, String, Option<i64>, String)> = sqlx::query_as(
            "SELECT role, content, tokens, ts FROM chat_messages WHERE content LIKE ?1 ORDER BY id DESC LIMIT ?2",
        )
        .bind(like_prefix)
        .bind(limit as i64)
        .fetch_all(self.cache.pool())
        .await?;

        rows.into_iter()
            .map(|row| {
                Ok(ChatMessage {
                    role: row.0,
                    content: row.1,
                    tokens: row.2,
                    timestamp: row.3.parse::<DateTime<Utc>>()?,
                })
            })
            .collect()
    }

    async fn persist_entry(&self, session_id: &str, entry: HistoryEntry) -> Result<()> {
        let content = serde_json::to_string(&entry)?;
        self.append(session_id, "system", &content, entry.tokens)
            .await
    }
}

pub fn search(prefix: &str, limit: usize, messages: &[ChatMessage]) -> Vec<ChatMessage> {
    messages
        .iter()
        .rev()
        .filter(|message| message.content.starts_with(prefix))
        .take(limit)
        .cloned()
        .collect()
}
