use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::SecretString;
use pmflow_confluence_client::{ConfluenceClient, ConfluenceError};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn make_client(base_url: &str) -> ConfluenceClient {
    let token = SecretString::from("test-pat-token".to_string());
    let http = ReadOnlyHttpClient::new();
    ConfluenceClient::new(base_url, token, http).expect("client creation should succeed")
}

#[tokio::test]
async fn test_search_cql_returns_results() {
    let server = MockServer::start().await;
    let fixture = include_str!("fixtures/cql_search_result.json");

    Mock::given(method("GET"))
        .and(path("/rest/api/content/search"))
        .and(header("Authorization", "Bearer test-pat-token"))
        .and(query_param("cql", "type=page AND space=\"PMFLOW\""))
        .respond_with(ResponseTemplate::new(200).set_body_raw(fixture, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let result = client
        .search_cql("type=page AND space=\"PMFLOW\"", 25, None)
        .await
        .expect("search should succeed");

    assert_eq!(result.results.len(), 2);
    assert_eq!(result.results[0].id, "123456");
    assert_eq!(result.results[0].title, "Getting Started with pmflow");
    assert_eq!(result.results[1].id, "789012");
}

#[tokio::test]
async fn test_search_cql_empty_results() {
    let server = MockServer::start().await;
    let fixture = include_str!("fixtures/cql_empty.json");

    Mock::given(method("GET"))
        .and(path("/rest/api/content/search"))
        .and(header("Authorization", "Bearer test-pat-token"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(fixture, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let result = client
        .search_cql("type=page AND title=\"nonexistent\"", 10, None)
        .await
        .expect("empty search should succeed");

    assert_eq!(result.results.len(), 0);
    assert_eq!(result.size, 0);
}

#[tokio::test]
async fn test_search_cql_limit_capped_at_50() {
    let server = MockServer::start().await;
    let fixture = include_str!("fixtures/cql_empty.json");

    Mock::given(method("GET"))
        .and(path("/rest/api/content/search"))
        .and(query_param("limit", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(fixture, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let result = client
        .search_cql("type=page", 999, None)
        .await
        .expect("capped limit search should succeed");

    assert_eq!(result.size, 0);
}

#[tokio::test]
async fn test_get_page_returns_full_page() {
    let server = MockServer::start().await;
    let fixture = include_str!("fixtures/page_full.json");

    Mock::given(method("GET"))
        .and(path("/rest/api/content/123456"))
        .and(header("Authorization", "Bearer test-pat-token"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(fixture, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let page = client
        .get_page("123456", None)
        .await
        .expect("get_page should succeed");

    assert_eq!(page.id, "123456");
    assert_eq!(page.title, "Getting Started with pmflow");
    let body = page.body.expect("body should be present");
    assert!(body.storage.is_some());
    assert!(body.view.is_some());
}

#[tokio::test]
async fn test_get_page_not_found() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/api/content/999999"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let err = client
        .get_page("999999", None)
        .await
        .expect_err("should return error for 404");

    assert!(matches!(err, ConfluenceError::PageNotFound { .. }));
}

#[tokio::test]
async fn test_list_spaces_single_page() {
    let server = MockServer::start().await;
    let fixture = include_str!("fixtures/spaces_page1.json");

    Mock::given(method("GET"))
        .and(path("/rest/api/space"))
        .and(header("Authorization", "Bearer test-pat-token"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(fixture, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let spaces = client
        .list_spaces()
        .await
        .expect("list_spaces should succeed");

    assert_eq!(spaces.len(), 2);
    assert_eq!(spaces[0].key, "PMFLOW");
    assert_eq!(spaces[1].key, "ARCH");
}

#[tokio::test]
async fn test_get_page_by_title_found() {
    let server = MockServer::start().await;
    let search_fixture = include_str!("fixtures/cql_search_result.json");
    let page_fixture = include_str!("fixtures/page_full.json");

    Mock::given(method("GET"))
        .and(path("/rest/api/content/search"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(search_fixture, "application/json"))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/api/content/123456"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(page_fixture, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let page = client
        .get_page_by_title("PMFLOW", "Getting Started with pmflow")
        .await
        .expect("get_page_by_title should succeed");

    assert!(page.is_some());
    assert_eq!(page.unwrap().id, "123456");
}

#[tokio::test]
async fn test_get_page_by_title_not_found() {
    let server = MockServer::start().await;
    let empty_fixture = include_str!("fixtures/cql_empty.json");

    Mock::given(method("GET"))
        .and(path("/rest/api/content/search"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(empty_fixture, "application/json"))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let page = client
        .get_page_by_title("PMFLOW", "Nonexistent Page")
        .await
        .expect("get_page_by_title should succeed with None");

    assert!(page.is_none());
}

#[tokio::test]
async fn test_search_cql_api_error() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/api/content/search"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let client = make_client(&server.uri());
    let err = client
        .search_cql("type=page", 10, None)
        .await
        .expect_err("should return error for 401");

    assert!(matches!(err, ConfluenceError::Api { status: 401, .. }));
}
