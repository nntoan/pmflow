use anyhow::Result;
use async_trait::async_trait;

use crate::payload::NotificationPayload;

#[async_trait]
pub trait NotificationChannel: Send + Sync {
    fn name(&self) -> &'static str;
    async fn send(&self, payload: &NotificationPayload) -> Result<()>;
}

pub mod desktop;
pub mod teams;
pub mod webhook;
