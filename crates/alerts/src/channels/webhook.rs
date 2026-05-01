use std::collections::HashMap;

use anyhow::Result;
use async_trait::async_trait;
use pmflow_common::http::WebhookHttpClient;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::Serialize;
use serde_json::Value as JsonValue;
use tracing::debug;
use url::Url;

use crate::channels::NotificationChannel;
use crate::payload::NotificationPayload;

#[derive(Debug, Serialize)]
struct WebhookBody<'a> {
    rule_id: &'a str,
    ticket_key: &'a str,
    ticket_url: &'a str,
    severity: String,
    summary: &'a str,
    fired_at: String,
    project_key: &'a str,
    facts: &'a HashMap<String, JsonValue>,
}

pub struct WebhookChannel {
    url: String,
    headers: HashMap<String, String>,
    client: WebhookHttpClient,
}

impl WebhookChannel {
    pub fn new(url: String, headers: HashMap<String, String>) -> Self {
        Self {
            url,
            headers,
            client: WebhookHttpClient::new(),
        }
    }

    fn build_headers(&self) -> Result<HeaderMap> {
        let mut map = HeaderMap::new();
        for (k, v) in &self.headers {
            let name = HeaderName::from_bytes(k.as_bytes())
                .map_err(|e| anyhow::anyhow!("invalid header name {k}: {e}"))?;
            let value = HeaderValue::from_str(v)
                .map_err(|e| anyhow::anyhow!("invalid header value for {k}: {e}"))?;
            map.insert(name, value);
        }
        Ok(map)
    }
}

#[async_trait]
impl NotificationChannel for WebhookChannel {
    fn name(&self) -> &'static str {
        "webhook"
    }

    async fn send(&self, payload: &NotificationPayload) -> Result<()> {
        let host = Url::parse(&self.url)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.to_owned()))
            .unwrap_or_else(|| "<unknown>".to_owned());
        debug!(channel = "webhook", host = %host, ticket_key = %payload.ticket_key, "sending webhook notification");

        let headers = self.build_headers()?;
        let body = WebhookBody {
            rule_id: "",
            ticket_key: &payload.ticket_key,
            ticket_url: &payload.ticket_url,
            severity: payload.severity.to_string(),
            summary: &payload.summary,
            fired_at: payload.fired_at.to_rfc3339(),
            project_key: &payload.project_key,
            facts: &HashMap::new(),
        };

        self.client
            .post_json::<_, serde_json::Value>(&self.url, headers, &body)
            .await?;
        Ok(())
    }
}
