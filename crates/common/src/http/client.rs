use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use reqwest::header::HeaderMap;
use reqwest::{Certificate, Client, Response};
use reqwest_middleware::{ClientBuilder, ClientWithMiddleware};
use reqwest_retry::{policies::ExponentialBackoff, RetryTransientMiddleware};
use tokio::sync::Semaphore;
use tracing::debug;

use crate::config::Config;

fn redact_auth_headers(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(k, v)| {
            let key = k.as_str().to_lowercase();
            let val = if key == "authorization" {
                let raw = v.to_str().unwrap_or("");
                if raw.to_lowercase().starts_with("bearer ") {
                    "Bearer <redacted>".to_string()
                } else if raw.to_lowercase().starts_with("basic ") {
                    "Basic <redacted>".to_string()
                } else {
                    "<redacted>".to_string()
                }
            } else {
                v.to_str().unwrap_or("<non-utf8>").to_string()
            };
            (k.as_str().to_string(), val)
        })
        .collect()
}

/// Strip userinfo (user:password@) from a URL before logging.
/// Prevents credential leakage if a caller ever passes a URL containing embedded auth.
fn redact_url(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(mut u) => {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.to_string()
        }
        Err(_) => raw.to_string(),
    }
}

pub struct ReadOnlyHttpClient {
    inner: ClientWithMiddleware,
    semaphore: Arc<Semaphore>,
}

impl ReadOnlyHttpClient {
    pub fn new() -> Self {
        let retry_policy = ExponentialBackoff::builder().build_with_max_retries(3);
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("default reqwest client build is infallible");
        let inner = ClientBuilder::new(client)
            .with(RetryTransientMiddleware::new_with_policy(retry_policy))
            .build();
        Self {
            inner,
            semaphore: Arc::new(Semaphore::new(4)),
        }
    }

    pub fn from_config(cfg: &Config) -> Result<Self> {
        let max_concurrent = cfg.http.max_concurrent.unwrap_or(4);
        let mut builder = Client::builder().timeout(Duration::from_secs(30));

        if cfg.tls.danger_accept_invalid_certs {
            builder = builder.danger_accept_invalid_certs(true);
        }

        if let Some(ref ca_path) = cfg.tls.ca_bundle_path {
            let pem = std::fs::read(ca_path)
                .with_context(|| format!("reading CA bundle {}", ca_path.display()))?;
            let cert = Certificate::from_pem(&pem).context("parsing CA bundle PEM")?;
            builder = builder.add_root_certificate(cert);
        }

        let client = builder.build().context("building reqwest client")?;
        let retry_policy = ExponentialBackoff::builder().build_with_max_retries(3);
        let inner = ClientBuilder::new(client)
            .with(RetryTransientMiddleware::new_with_policy(retry_policy))
            .build();

        Ok(Self {
            inner,
            semaphore: Arc::new(Semaphore::new(max_concurrent)),
        })
    }

    pub async fn get(&self, url: &str, headers: HeaderMap) -> Result<Response> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|e| anyhow!("semaphore closed: {e}"))?;

        let redacted = redact_auth_headers(&headers);
        let log_url = redact_url(url);
        let redacted_url = log_url.as_str();
        debug!(method = "GET", url = %log_url, ?redacted, "sending request");

        let start = std::time::Instant::now();
        let resp = self
            .inner
            .get(url)
            .headers(headers)
            .send()
            .await
            .with_context(|| format!("GET {redacted_url}"))?;

        let status = resp.status().as_u16();
        let latency_ms = start.elapsed().as_millis();
        debug!(method = "GET", url = %log_url, status, latency_ms, "response received");

        Ok(resp)
    }

    pub async fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        headers: HeaderMap,
    ) -> Result<T> {
        let resp = self.get(url, headers).await?;
        let redacted_url = redact_url(url);
        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("GET {redacted_url} returned {status}"));
        }
        resp.json::<T>()
            .await
            .with_context(|| format!("deserializing response from {redacted_url}"))
    }

    pub async fn get_with_query(
        &self,
        url: &str,
        query: &[(&str, &str)],
        headers: HeaderMap,
    ) -> Result<Response> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|e| anyhow!("semaphore closed: {e}"))?;

        let redacted = redact_auth_headers(&headers);
        let log_url = redact_url(url);
        let redacted_url = log_url.as_str();
        debug!(method = "GET", url = %log_url, ?redacted, "sending request with query");

        let start = std::time::Instant::now();
        let resp = self
            .inner
            .get(url)
            .headers(headers)
            .query(query)
            .send()
            .await
            .with_context(|| format!("GET {redacted_url}"))?;

        let status = resp.status().as_u16();
        let latency_ms = start.elapsed().as_millis();
        debug!(method = "GET", url = %log_url, status, latency_ms, "response received");

        Ok(resp)
    }
}

impl Default for ReadOnlyHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

pub struct WebhookHttpClient {
    inner: ClientWithMiddleware,
}

impl WebhookHttpClient {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("default reqwest client build is infallible");
        let inner = ClientBuilder::new(client).build();
        Self { inner }
    }

    pub async fn post_json<B: serde::Serialize, T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        headers: HeaderMap,
        body: &B,
    ) -> Result<T> {
        let redacted = redact_auth_headers(&headers);
        let log_url = redact_url(url);
        let redacted_url = log_url.as_str();
        debug!(method = "POST", url = %log_url, ?redacted, "sending webhook request");

        let body_bytes = serde_json::to_vec(body).context("serializing POST body")?;
        let resp = self
            .inner
            .post(url)
            .headers(headers)
            .header("content-type", "application/json")
            .body(body_bytes)
            .send()
            .await
            .with_context(|| format!("POST {redacted_url}"))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("POST {redacted_url} returned {status}"));
        }
        resp.json::<T>()
            .await
            .with_context(|| format!("deserializing POST response from {redacted_url}"))
    }
}

impl Default for WebhookHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::redact_url;

    #[test]
    fn redact_url_strips_userinfo() {
        assert_eq!(
            redact_url("https://user:pass@host.example/path?q=1"),
            "https://host.example/path?q=1"
        );
        assert_eq!(redact_url("https://host.example/"), "https://host.example/");
        assert_eq!(redact_url("not a url"), "not a url");
    }
}
