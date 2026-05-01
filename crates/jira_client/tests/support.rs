#![allow(dead_code)]

use pmflow_common::secrets::{Credential, MockSecretStore, SecretStore, Service};
use pmflow_jira_client::JiraClient;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub async fn client(server: &MockServer) -> JiraClient {
    let store = MockSecretStore::new();
    store
        .set(
            &Service::Jira,
            Credential::new("user".to_string(), "pass".to_string()),
        )
        .expect("mock secret set");
    JiraClient::from_secret_store(Url::parse(&server.uri()).expect("mock url"), &store)
        .expect("client from mock secrets")
}

pub async fn mount_json(server: &MockServer, path_value: &str, body: &'static str) {
    Mock::given(method("GET"))
        .and(path(path_value))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
        .mount(server)
        .await;
}

pub async fn mount_status(server: &MockServer, path_value: &str, status: u16) {
    Mock::given(method("GET"))
        .and(path(path_value))
        .respond_with(ResponseTemplate::new(status))
        .mount(server)
        .await;
}
