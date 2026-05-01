use pmflow_common::secrets::Credential;
use pmflow_jira_client::JiraClient;
use url::Url;

#[tokio::test]
#[ignore]
async fn live_probe() {
    let url = std::env::var("JIRA_URL").expect("JIRA_URL required");
    let user = std::env::var("JIRA_USER").expect("JIRA_USER required");
    let pass = std::env::var("JIRA_PASS").expect("JIRA_PASS required");
    let client = JiraClient::new(
        Url::parse(&url).expect("JIRA_URL parse"),
        Credential::new(user, pass),
    );
    let projects = client.list_projects().await.expect("live projects");
    assert!(!projects.is_empty());
}
