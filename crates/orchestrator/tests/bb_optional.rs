use std::str::FromStr;
use std::sync::Arc;

use pmflow_cache::Cache;
use pmflow_common::config::JiraConfig;
use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::{Credential, SecretString};
use pmflow_confluence_client::ConfluenceClient;
use pmflow_domain::{Project, ProjectKey};
use pmflow_jira_client::JiraClient;
use pmflow_orchestrator::{ProjectOrchestrator, SprintScope};
use tempfile::TempDir;
use wiremock::MockServer;

struct Harness {
    _tmp: TempDir,
    orchestrator: ProjectOrchestrator,
}

async fn harness_without_bb() -> Harness {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cache = Arc::new(
        Cache::open(tmp.path().join("pmflow.sqlite"))
            .await
            .expect("cache"),
    );
    let jira = MockServer::start().await;
    let conf = MockServer::start().await;
    let jira_client = Arc::new(JiraClient::new(
        url::Url::parse(&jira.uri()).expect("jira url"),
        Credential::new("user".to_string(), "pass".to_string()),
    ));
    let conf_client = Arc::new(
        ConfluenceClient::new(
            &conf.uri(),
            SecretString::from("token".to_string()),
            ReadOnlyHttpClient::new(),
        )
        .expect("conf client"),
    );
    let orchestrator = ProjectOrchestrator::new(
        project(),
        jira_client,
        None,
        conf_client,
        Arc::clone(&cache),
        7,
        SprintScope::All,
        JiraConfig::default(),
    );

    Harness {
        _tmp: tmp,
        orchestrator,
    }
}

fn project() -> Project {
    Project {
        key: ProjectKey::from_str("PROJ").expect("project key"),
        name: "Project".to_string(),
        board_ids: vec![7],
        meta: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_orchestrator_constructs_without_bb() {
    let h = harness_without_bb().await;
    let (_, bb, _) = h.orchestrator.clients();
    assert!(bb.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn test_pr_operations_noop_when_bb_none() {
    let h = harness_without_bb().await;
    let repos = vec!["repo-one".to_string()];
    let refreshed = h
        .orchestrator
        .refresh_pull_requests(&repos)
        .await
        .expect("pr refresh should skip without bitbucket");
    assert_eq!(refreshed, 0);
}
