use anyhow::Result;
use async_trait::async_trait;
use tracing::debug;

use crate::channels::NotificationChannel;
use crate::payload::NotificationPayload;

const TITLE_MAX: usize = 60;
const BODY_MAX: usize = 200;

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let truncated: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{truncated}\u{2026}")
    }
}

#[derive(Debug, Clone)]
pub struct DesktopChannelConfig {
    pub icon_path: Option<String>,
}

pub struct DesktopChannel {
    config: DesktopChannelConfig,
}

impl DesktopChannel {
    pub fn new(config: DesktopChannelConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl NotificationChannel for DesktopChannel {
    fn name(&self) -> &'static str {
        "desktop"
    }

    async fn send(&self, payload: &NotificationPayload) -> Result<()> {
        let title = truncate(
            &format!("[{}] {}", payload.severity, payload.ticket_key),
            TITLE_MAX,
        );
        let body = truncate(&payload.summary, BODY_MAX);

        debug!(channel = "desktop", ticket_key = %payload.ticket_key, "sending desktop notification");

        let mut notif = notify_rust::Notification::new();
        notif.summary(&title).body(&body);

        if let Some(ref icon) = self.config.icon_path {
            notif.icon(icon);
        }

        notif
            .show()
            .map_err(|e| anyhow::anyhow!("desktop notify error: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
pub struct MockDesktopChannel {
    pub sent: std::sync::Mutex<Vec<NotificationPayload>>,
}

#[cfg(test)]
impl MockDesktopChannel {
    pub fn new() -> Self {
        Self {
            sent: std::sync::Mutex::new(Vec::new()),
        }
    }
}

#[cfg(test)]
#[async_trait]
impl NotificationChannel for MockDesktopChannel {
    fn name(&self) -> &'static str {
        "desktop-mock"
    }

    async fn send(&self, payload: &NotificationPayload) -> Result<()> {
        self.sent.lock().unwrap().push(payload.clone());
        Ok(())
    }
}
