use anyhow::Result;
use async_trait::async_trait;
use pmflow_common::http::WebhookHttpClient;
use pmflow_domain::AlertSeverity;
use reqwest::header::HeaderMap;
use serde::Serialize;
use tracing::debug;
use url::Url;

use crate::channels::NotificationChannel;
use crate::payload::NotificationPayload;

fn severity_color(severity: AlertSeverity) -> &'static str {
    match severity {
        AlertSeverity::Critical => "#FF0000",
        AlertSeverity::Warn => "#FFA500",
        AlertSeverity::Info => "#0078D7",
        _ => "#808080",
    }
}

pub fn severity_color_pub(severity: AlertSeverity) -> &'static str {
    severity_color(severity)
}

#[derive(Debug, Serialize)]
struct MessageCardTarget {
    os: &'static str,
    uri: String,
}

#[derive(Debug, Serialize)]
struct MessageCardAction {
    #[serde(rename = "@type")]
    action_type: &'static str,
    name: &'static str,
    targets: Vec<MessageCardTarget>,
}

#[derive(Debug, Serialize)]
struct MessageCardFact {
    name: String,
    value: String,
}

#[derive(Debug, Serialize)]
struct MessageCardSection {
    #[serde(rename = "activityTitle")]
    activity_title: String,
    facts: Vec<MessageCardFact>,
}

#[derive(Debug, Serialize)]
struct MessageCard {
    #[serde(rename = "@type")]
    card_type: &'static str,
    #[serde(rename = "@context")]
    context: &'static str,
    #[serde(rename = "themeColor")]
    theme_color: String,
    summary: String,
    sections: Vec<MessageCardSection>,
    #[serde(rename = "potentialAction")]
    potential_action: Vec<MessageCardAction>,
}

pub struct TeamsChannel {
    webhook_url: String,
    client: WebhookHttpClient,
}

impl TeamsChannel {
    pub fn new(webhook_url: String) -> Self {
        Self {
            webhook_url,
            client: WebhookHttpClient::new(),
        }
    }
}

#[async_trait]
impl NotificationChannel for TeamsChannel {
    fn name(&self) -> &'static str {
        "teams"
    }

    async fn send(&self, payload: &NotificationPayload) -> Result<()> {
        let host = Url::parse(&self.webhook_url)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.to_owned()))
            .unwrap_or_else(|| "<unknown>".to_owned());
        debug!(channel = "teams", host = %host, ticket_key = %payload.ticket_key, "sending teams notification");

        let facts = vec![
            MessageCardFact {
                name: "Ticket".to_owned(),
                value: payload.ticket_key.clone(),
            },
            MessageCardFact {
                name: "Status".to_owned(),
                value: payload.status.clone(),
            },
            MessageCardFact {
                name: "Severity".to_owned(),
                value: payload.severity.to_string(),
            },
            MessageCardFact {
                name: "Project".to_owned(),
                value: payload.project_key.clone(),
            },
            MessageCardFact {
                name: "Age (days)".to_owned(),
                value: payload.age_days.to_string(),
            },
        ];

        let card = MessageCard {
            card_type: "MessageCard",
            context: "https://schema.org/extensions",
            theme_color: severity_color(payload.severity).to_owned(),
            summary: payload.summary.clone(),
            sections: vec![MessageCardSection {
                activity_title: payload.summary.clone(),
                facts,
            }],
            potential_action: vec![MessageCardAction {
                action_type: "OpenUri",
                name: "Open ticket",
                targets: vec![MessageCardTarget {
                    os: "default",
                    uri: payload.ticket_url.clone(),
                }],
            }],
        };

        self.client
            .post_json::<_, serde_json::Value>(&self.webhook_url, HeaderMap::new(), &card)
            .await?;
        Ok(())
    }
}
