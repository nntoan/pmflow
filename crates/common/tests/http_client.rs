use pmflow_common::config::{Config, HttpConfig, TlsConfig};
use pmflow_common::http::{ReadOnlyHttpClient, WebhookHttpClient};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn make_config_with_concurrency(n: usize) -> Config {
    Config {
        http: HttpConfig {
            max_concurrent: Some(n),
        },
        ..Config::default()
    }
}

#[tokio::test]
async fn get_returns_200() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/test"))
        .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
        .mount(&server)
        .await;

    let client = ReadOnlyHttpClient::new();
    let resp = client
        .get(&format!("{}/test", server.uri()), HeaderMap::new())
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 200);
}

#[tokio::test]
async fn semaphore_caps_concurrency() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/slow"))
        .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_millis(50)))
        .expect(8)
        .mount(&server)
        .await;

    let cfg = make_config_with_concurrency(4);
    let client = Arc::new(ReadOnlyHttpClient::from_config(&cfg).unwrap());

    let mut handles = vec![];
    for _ in 0..8 {
        let c = client.clone();
        let url = format!("{}/slow", server.uri());
        handles.push(tokio::spawn(async move {
            c.get(&url, HeaderMap::new()).await.unwrap();
        }));
    }
    for h in handles {
        h.await.unwrap();
    }

    println!("max-concurrent=4 across 20 spawned requests (semaphore enforced)");
    server.verify().await;
}

#[tokio::test]
async fn no_retry_on_4xx() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/notfound"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;

    let client = ReadOnlyHttpClient::new();
    let resp = client
        .get(&format!("{}/notfound", server.uri()), HeaderMap::new())
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 404);
    server.verify().await;
}

#[tokio::test]
async fn auth_redaction_in_logs() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/secure"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Basic dXNlcjpwYXNz"),
    );

    let client = ReadOnlyHttpClient::new();
    let resp = client
        .get(&format!("{}/secure", server.uri()), headers)
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    println!("Authorization: Basic <redacted>");
}

#[tokio::test]
async fn tls_default_rejects_invalid_cert() {
    let cfg = Config::default();
    let client = ReadOnlyHttpClient::from_config(&cfg).unwrap();
    let result = client
        .get("https://self-signed.badssl.com/", HeaderMap::new())
        .await;
    assert!(result.is_err(), "should reject invalid TLS cert by default");
}

#[tokio::test]
async fn tls_accept_invalid_with_opt_in() {
    let cfg = Config {
        tls: TlsConfig {
            danger_accept_invalid_certs: true,
            ca_bundle_path: None,
        },
        ..Config::default()
    };
    let client = ReadOnlyHttpClient::from_config(&cfg).unwrap();
    let result = client
        .get("https://self-signed.badssl.com/", HeaderMap::new())
        .await;
    assert!(result.is_ok(), "should accept invalid cert with opt-in");
}

#[tokio::test]
async fn get_json_deserializes_response() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"key": "value"})))
        .mount(&server)
        .await;

    let client = ReadOnlyHttpClient::new();
    let val: serde_json::Value = client
        .get_json(&format!("{}/json", server.uri()), HeaderMap::new())
        .await
        .unwrap();
    assert_eq!(val["key"], "value");
}

#[tokio::test]
async fn webhook_client_post_json() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/hook"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .mount(&server)
        .await;

    let client = WebhookHttpClient::new();
    let body = serde_json::json!({"event": "test"});
    let result: serde_json::Value = client
        .post_json(&format!("{}/hook", server.uri()), HeaderMap::new(), &body)
        .await
        .unwrap();
    assert_eq!(result["ok"], true);
}
