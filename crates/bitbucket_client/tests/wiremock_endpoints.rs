use futures::StreamExt;
use pmflow_bitbucket_client::{BitbucketClient, PrStateFilter};
use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::Credential;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn make_client(server: &MockServer, workspace: &str) -> BitbucketClient {
    let http = ReadOnlyHttpClient::new();
    let cred = Credential::new("testuser".to_string(), "testpass".to_string());
    BitbucketClient::new_with_base_url(
        http,
        workspace.to_string(),
        cred,
        format!("{}/2.0", server.uri()),
    )
}

#[tokio::test]
async fn test_list_repos_single_page() {
    let server = MockServer::start().await;
    let body = include_str!("fixtures/repos_page1.json");

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server, "myworkspace");
    let repos: Vec<_> = client.list_repos().collect().await;
    let repos: Vec<_> = repos.into_iter().map(|r| r.unwrap()).collect();

    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].slug, "my-repo");
}

#[tokio::test]
async fn test_list_repos_pagination_cursor() {
    let server = MockServer::start().await;

    let page2_url = format!("{}/2.0/repositories/myworkspace?page=2", server.uri());
    let page1_body =
        include_str!("fixtures/repos_page1_cursor.json").replace("__NEXT_URL__", &page2_url);
    let page2_body = include_str!("fixtures/repos_page2_cursor.json");

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(page2_body, "application/json"))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(page1_body, "application/json"))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let client = make_client(&server, "myworkspace");
    let repos: Vec<_> = client.list_repos().collect().await;
    let repos: Vec<_> = repos.into_iter().map(|r| r.unwrap()).collect();

    assert_eq!(repos.len(), 2, "should follow cursor across 2 pages");
    assert_eq!(repos[0].slug, "repo-page1");
    assert_eq!(repos[1].slug, "repo-page2");
    println!(
        "cursor follow: page1 -> page2, total repos = {}",
        repos.len()
    );
}

#[tokio::test]
async fn test_list_pull_requests_open() {
    let server = MockServer::start().await;
    let body = include_str!("fixtures/prs_open.json");

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace/my-repo/pullrequests"))
        .and(query_param("state", "OPEN"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server, "myworkspace");
    let prs: Vec<_> = client
        .list_pull_requests("my-repo", PrStateFilter::Open)
        .collect()
        .await;
    let prs: Vec<_> = prs.into_iter().map(|p| p.unwrap()).collect();

    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].id, 42);
    assert_eq!(prs[0].title, "feat: add login feature");
}

#[tokio::test]
async fn test_pr_list_pagination_cursor() {
    let server = MockServer::start().await;

    let page2_url = format!(
        "{}/2.0/repositories/myworkspace/my-repo/pullrequests?state=OPEN&page=2",
        server.uri()
    );
    let page1_body =
        include_str!("fixtures/prs_page1_cursor.json").replace("__NEXT_URL__", &page2_url);
    let page2_body = include_str!("fixtures/prs_page2_cursor.json");

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace/my-repo/pullrequests"))
        .and(query_param("state", "OPEN"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(page2_body, "application/json"))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace/my-repo/pullrequests"))
        .and(query_param("state", "OPEN"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(page1_body, "application/json"))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let client = make_client(&server, "myworkspace");
    let prs: Vec<_> = client
        .list_pull_requests("my-repo", PrStateFilter::Open)
        .collect()
        .await;
    let prs: Vec<_> = prs.into_iter().map(|p| p.unwrap()).collect();

    assert_eq!(prs.len(), 2, "should follow cursor across 2 PR pages");
    assert_eq!(prs[0].id, 1);
    assert_eq!(prs[1].id, 2);
    println!(
        "PR pagination cursor follow: page1 -> page2, total PRs = {}",
        prs.len()
    );
}

#[tokio::test]
async fn test_get_single_pull_request() {
    let server = MockServer::start().await;
    let body = include_str!("fixtures/pull_request_42.json");

    Mock::given(method("GET"))
        .and(path(
            "/2.0/repositories/myworkspace/my-repo/pullrequests/42",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server, "myworkspace");
    let pr = client.get_pull_request("my-repo", 42).await.unwrap();

    assert_eq!(pr.id, 42);
    assert_eq!(pr.title, "feat: add login feature");
    assert_eq!(pr.source.branch.name, "feat/PROJ-123-add-login");
}

#[tokio::test]
async fn test_list_branches() {
    let server = MockServer::start().await;
    let body = include_str!("fixtures/branches.json");

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace/my-repo/refs/branches"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server, "myworkspace");
    let branches: Vec<_> = client.list_branches("my-repo").collect().await;
    let branches: Vec<_> = branches.into_iter().map(|b| b.unwrap()).collect();

    assert_eq!(branches.len(), 2);
    assert_eq!(branches[0].name, "main");
    assert_eq!(branches[1].name, "feat/PROJ-123-add-login");
}

#[tokio::test]
async fn test_list_commits_since() {
    let server = MockServer::start().await;
    let body = include_str!("fixtures/commits.json");

    Mock::given(method("GET"))
        .and(path("/2.0/repositories/myworkspace/my-repo/commits"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server, "myworkspace");
    let since = chrono::DateTime::parse_from_rfc3339("2024-04-01T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let commits: Vec<_> = client.list_commits("my-repo", since).collect().await;
    let commits: Vec<_> = commits.into_iter().map(|c| c.unwrap()).collect();

    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].hash, "abc1234567890abcdef");
}
