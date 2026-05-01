mod support;

use futures::TryStreamExt;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn issue_json(n: usize) -> serde_json::Value {
    serde_json::json!({
        "id": n.to_string(),
        "key": format!("PROJ-{n}"),
        "fields": {
            "summary": format!("Issue {n}"),
            "project": { "key": "PROJ" },
            "status": { "name": "To Do" },
            "issuetype": { "name": "Task" },
            "priority": null,
            "resolution": null,
            "assignee": null,
            "reporter": null,
            "labels": [],
            "created": "2025-01-01T09:00:00.000Z",
            "updated": "2025-01-01T09:00:00.000Z"
        }
    })
}

#[tokio::test]
async fn search_paginates() {
    let server = MockServer::start().await;
    let page1 = serde_json::json!({"startAt":0,"maxResults":50,"total":75,"issues":(1..=50).map(issue_json).collect::<Vec<_>>()});
    let page2 = serde_json::json!({"startAt":50,"maxResults":50,"total":75,"issues":(51..=75).map(issue_json).collect::<Vec<_>>()});

    Mock::given(method("GET"))
        .and(path("/rest/api/2/search"))
        .and(query_param("startAt", "0"))
        .and(query_param("maxResults", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page1))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/api/2/search"))
        .and(query_param("startAt", "50"))
        .and(query_param("maxResults", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page2))
        .expect(1)
        .mount(&server)
        .await;

    let client = support::client(&server).await;
    let issues = client
        .search("project=PROJ", &["summary"], &[])
        .try_collect::<Vec<_>>()
        .await
        .expect("search ok");
    println!(
        "2 HTTP calls, total {} issues collected (50+25)",
        issues.len()
    );
    assert_eq!(issues.len(), 75);
}

#[tokio::test]
async fn sprint_issues_paginates() {
    let server = MockServer::start().await;
    let page = serde_json::json!({"startAt":0,"maxResults":50,"total":1,"issues":[issue_json(1)]});
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/sprint/42/issue"))
        .and(query_param("maxResults", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page))
        .mount(&server)
        .await;
    let client = support::client(&server).await;
    let issues = client
        .list_sprint_issues(42, &["summary"])
        .try_collect::<Vec<_>>()
        .await
        .expect("sprint issues ok");
    assert_eq!(issues.len(), 1);
}
