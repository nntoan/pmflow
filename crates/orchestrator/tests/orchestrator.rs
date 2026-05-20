use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use pmflow_cache::dao::issues::IssueRow;
use pmflow_cache::dao::sprints::SprintRow;
use pmflow_cache::Cache;
use pmflow_common::config::JiraConfig;
use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::{Credential, SecretString};
use pmflow_confluence_client::ConfluenceClient;
use pmflow_domain::{Project, ProjectKey, Sprint, SprintState};
use pmflow_jira_client::{Board, JiraClient};
use pmflow_orchestrator::{CommitmentReport, OrchestratorError, ProjectOrchestrator, SprintScope};
use serde_json::json;
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Harness {
    _tmp: TempDir,
    jira: MockServer,
    bb: MockServer,
    conf: MockServer,
    cache: Arc<Cache>,
    orchestrator: ProjectOrchestrator,
}

async fn harness(scope: SprintScope) -> Harness {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cache = Arc::new(
        Cache::open(tmp.path().join("pmflow.sqlite"))
            .await
            .expect("cache"),
    );
    let jira = MockServer::start().await;
    let bb = MockServer::start().await;
    let conf = MockServer::start().await;
    let project = project();
    let jira_client = Arc::new(JiraClient::new(
        url::Url::parse(&jira.uri()).expect("jira url"),
        Credential::new("user".to_string(), "pass".to_string()),
    ));
    let bb_client = Arc::new(pmflow_bitbucket_client::BitbucketClient::new_with_base_url(
        ReadOnlyHttpClient::new(),
        "workspace".to_string(),
        Credential::new("user".to_string(), "pass".to_string()),
        format!("{}/2.0", bb.uri()),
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
        project,
        jira_client,
        Some(bb_client),
        conf_client,
        Arc::clone(&cache),
        7,
        scope,
        JiraConfig::default(),
    );
    Harness {
        _tmp: tmp,
        jira,
        bb,
        conf,
        cache,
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

async fn mount_sprints(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board/7/sprint"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sprints_json()))
        .mount(server)
        .await;
}

async fn mount_issue_search_and_details(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/api/2/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "startAt": 0,
            "maxResults": 50,
            "total": 2,
            "issues": [issue_json("PROJ-1", "Done", 8.0, 8 * 3600, true, "2025-01-02T09:00:00.000Z"), issue_json("PROJ-2", "To Do", 5.0, 4 * 3600, true, "2025-01-02T09:00:00.000Z")]
        })))
        .mount(server)
        .await;
    mount_issue_detail(
        server,
        "PROJ-1",
        "Done",
        8.0,
        8 * 3600,
        true,
        "2025-01-02T09:00:00.000Z",
    )
    .await;
    mount_issue_detail(
        server,
        "PROJ-2",
        "To Do",
        5.0,
        4 * 3600,
        true,
        "2025-01-02T09:00:00.000Z",
    )
    .await;
}

async fn mount_issue_detail(
    server: &MockServer,
    key: &str,
    status: &str,
    points: f64,
    estimate_seconds: i64,
    committed_at_start: bool,
    sprint_change_time: &str,
) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/api/2/issue/{key}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(issue_json(
            key,
            status,
            points,
            estimate_seconds,
            committed_at_start,
            sprint_change_time,
        )))
        .mount(server)
        .await;
}

async fn mount_tempo(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/tempo-timesheets/4/worklogs"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"results": [{
                "tempoWorklogId": 501,
                "issue": {"key": "PROJ-1"},
                "author": {"displayName": "Alice", "name": "alice"},
                "startDate": "2025-01-03",
                "timeSpentSeconds": 3600,
                "description": "tempo"
            }]})),
        )
        .mount(server)
        .await;
}

async fn mount_tempo_404_and_jira_worklogs(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/tempo-timesheets/4/worklogs"))
        .respond_with(ResponseTemplate::new(404))
        .mount(server)
        .await;
    for key in ["PROJ-1", "PROJ-2", "PROJ-3"] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/api/2/issue/{key}/worklog")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "startAt": 0,
                "maxResults": 50,
                "total": 1,
                "worklogs": [{
                    "id": if key == "PROJ-1" { "701" } else if key == "PROJ-2" { "702" } else { "703" },
                    "issueId": "10001",
                    "author": {"displayName": "Bob", "name": "bob"},
                    "started": "2025-01-03T09:00:00.000Z",
                    "timeSpentSeconds": 1800,
                    "comment": "jira"
                }]
            })))
            .mount(server)
            .await;
    }
}

async fn mount_prs(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/2.0/repositories/workspace/repo-one/pullrequests"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"values": [{
            "id": 42,
            "title": "feat PROJ-1 add login",
            "state": "OPEN",
            "description": null,
            "author": {"display_name": "Carol", "account_id": null, "nickname": null},
            "source": {"branch": {"name": "feature/PROJ-1-login"}, "repository": {"full_name": "workspace/repo-one"}, "commit": {"hash": "abc"}},
            "destination": {"branch": {"name": "main"}, "repository": {"full_name": "workspace/repo-one"}, "commit": {"hash": "def"}},
            "created_on": "2025-01-02T10:00:00Z",
            "updated_on": "2025-01-03T10:00:00Z",
            "reviewers": [],
            "participants": [],
            "links": {"self": {"href": "http://example/pr/42"}}
        }]})))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/2.0/repositories/workspace/repo-one/commits"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"values": [{
            "hash": "abc123",
            "message": "PROJ-2 smart commit",
            "author": {"raw": "D <d@example.test>", "user": null},
            "date": "2025-01-03T10:00:00Z",
            "parents": []
        }]})))
        .mount(server)
        .await;
}

async fn mount_pages(server: &MockServer, status: u16) {
    Mock::given(method("GET"))
        .and(path("/rest/api/content/search"))
        .respond_with(if status == 200 {
            ResponseTemplate::new(200).set_body_json(json!({
                "results": [{"id": "123", "title": "Plan", "type": "page", "space": {"key": "PM", "name": "PM"}, "version": {"number": 1, "by": null, "when": "2025-01-03T00:00:00Z"}, "body": null}],
                "start": 0,
                "limit": 50,
                "size": 1
            }))
        } else {
            ResponseTemplate::new(status)
        })
        .mount(server)
        .await;
    if status == 200 {
        Mock::given(method("GET"))
            .and(path("/rest/api/content/123"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "123",
                "title": "Plan",
                "type": "page",
                "space": {"key": "PM", "name": "PM"},
                "version": {"number": 1, "by": null, "when": "2025-01-03T00:00:00Z"},
                "body": {"storage": {"value": "<p>body</p>", "representation": "storage"}, "view": {"value": "body", "representation": "view"}}
            })))
            .mount(server)
            .await;
    }
}

async fn seed_active_sprint(cache: &Cache) {
    pmflow_cache::dao::sprints::upsert_sprint(
        cache.pool(),
        &sprint_row(42, "active", "Active", "2025-01-02T00:00:00Z", None),
    )
    .await
    .expect("seed sprint");
}

async fn seed_issue(
    cache: &Cache,
    key: &str,
    status: &str,
    points: f64,
    committed: bool,
    change_time: &str,
) {
    let dto = issue_json(
        key,
        status,
        points,
        (points as i64) * 3600,
        committed,
        change_time,
    );
    let issue = IssueRow {
        key: key.to_string(),
        project_key: "PROJ".to_string(),
        summary: Some(format!("{key} summary")),
        status: Some(status.to_string()),
        assignee: None,
        sprint_id: Some(42),
        story_points: Some(points),
        original_estimate_hours: Some(points),
        time_spent_hours: Some(0.0),
        severity: Some("Major".to_string()),
        issue_type: Some("Story".to_string()),
        created_at: Some(ts("2025-01-01T00:00:00Z")),
        updated_at: Some(if status == "Done" {
            ts("2025-01-09T00:00:00Z")
        } else {
            ts("2025-01-04T00:00:00Z")
        }),
        raw_json: dto,
        fetched_at: Utc::now(),
    };
    pmflow_cache::dao::issues::upsert_issue(cache.pool(), &issue)
        .await
        .expect("seed issue");
}

#[tokio::test(flavor = "multi_thread")]
async fn full_refresh() {
    let h = harness(SprintScope::All).await;
    mount_sprints(&h.jira).await;
    mount_issue_search_and_details(&h.jira).await;
    mount_tempo(&h.jira).await;
    mount_prs(&h.bb).await;
    mount_pages(&h.conf, 200).await;

    let sprints = h.orchestrator.refresh_sprints().await.expect("sprints");
    assert_eq!(sprints.len(), 3);
    assert_eq!(
        h.orchestrator
            .refresh_issues_for_active_sprint()
            .await
            .expect("issues"),
        2
    );
    assert_eq!(
        h.orchestrator
            .refresh_worklogs(date(2025, 1, 1))
            .await
            .expect("worklogs"),
        1
    );
    assert_eq!(
        h.orchestrator
            .refresh_pull_requests(&["repo-one".to_string()])
            .await
            .expect("prs"),
        1
    );
    assert_eq!(
        h.orchestrator
            .refresh_confluence_pages("type=page")
            .await
            .expect("pages"),
        1
    );

    assert!(
        pmflow_cache::dao::issues::get_issue(h.cache.pool(), "PROJ-1")
            .await
            .expect("issue")
            .is_some()
    );
    assert_eq!(
        pmflow_cache::dao::worklogs::list_worklogs_by_issue(h.cache.pool(), "PROJ-1")
            .await
            .expect("worklogs")[0]
            .source
            .as_str(),
        "tempo"
    );
    assert!(
        pmflow_cache::dao::prs::get_pr(h.cache.pool(), "repo-one#42")
            .await
            .expect("pr")
            .is_some()
    );
    assert_eq!(
        pmflow_cache::dao::prs::list_pr_links_by_ticket(h.cache.pool(), "PROJ-1")
            .await
            .expect("links")
            .len(),
        1
    );
    assert!(pmflow_cache::dao::pages::get_page(h.cache.pool(), "123")
        .await
        .expect("page")
        .is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn tempo_fallback() {
    let h = harness(SprintScope::All).await;
    seed_active_sprint(&h.cache).await;
    seed_issue(
        &h.cache,
        "PROJ-1",
        "To Do",
        3.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    mount_tempo_404_and_jira_worklogs(&h.jira).await;
    assert_eq!(
        h.orchestrator
            .refresh_worklogs(date(2025, 1, 1))
            .await
            .expect("fallback"),
        1
    );
    let rows = pmflow_cache::dao::worklogs::list_worklogs_by_issue(h.cache.pool(), "PROJ-1")
        .await
        .expect("rows");
    assert_eq!(rows[0].source.as_str(), "jira");
}

#[tokio::test(flavor = "multi_thread")]
async fn multi_board() {
    let h = harness(SprintScope::All).await;
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "maxResults": 50,
            "startAt": 0,
            "total": 2,
            "isLast": true,
            "values": [{"id": 7, "name": "A", "type": "scrum"}, {"id": 8, "name": "B", "type": "scrum"}]
        })))
        .mount(&h.jira)
        .await;
    let (jira, bb, conf) = h.orchestrator.clients();
    let Some(bb) = bb else {
        panic!("bitbucket client")
    };
    let err = ProjectOrchestrator::from_config(
        project(),
        Arc::clone(jira),
        Some(Arc::clone(bb)),
        Arc::clone(conf),
        Arc::clone(&h.cache),
        None,
        SprintScope::All,
        JiraConfig::default(),
    )
    .await
    .expect_err("needs board");
    match err {
        OrchestratorError::NeedBoardSelection { project, options } => {
            assert_eq!(project, "PROJ");
            assert_eq!(
                options,
                vec![
                    Board {
                        id: 7,
                        name: "A".to_string(),
                        board_type: "scrum".to_string()
                    },
                    Board {
                        id: 8,
                        name: "B".to_string(),
                        board_type: "scrum".to_string()
                    }
                ]
            );
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn commitment_delivery_active() {
    let h = harness(SprintScope::All).await;
    seed_active_sprint(&h.cache).await;
    seed_issue(
        &h.cache,
        "PROJ-1",
        "Done",
        5.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    seed_issue(
        &h.cache,
        "PROJ-2",
        "To Do",
        3.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    let report = h
        .orchestrator
        .commitment_vs_delivery(&active_sprint())
        .await
        .expect("report");
    assert_eq!(report.committed_count, 2);
    assert_eq!(report.delivered_count, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn commitment_delivery_closed() {
    let h = harness(SprintScope::All).await;
    seed_issue(
        &h.cache,
        "PROJ-1",
        "Done",
        5.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    seed_issue(
        &h.cache,
        "PROJ-2",
        "Done",
        7.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    seed_issue(
        &h.cache,
        "PROJ-3",
        "To Do",
        3.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    let report = h
        .orchestrator
        .commitment_vs_delivery(&closed_sprint())
        .await
        .expect("report");
    insta::assert_yaml_snapshot!(snapshot_report(&report), @r###"
committed: 15
delivered: 12
spillover: 3
"###);
}

#[tokio::test(flavor = "multi_thread")]
async fn sprint_scope_active_plus_last_n() {
    let h = harness(SprintScope::ActivePlusLastN(2)).await;
    let sprints = h.orchestrator.resolved_sprints(&scope_sprints());
    assert_eq!(
        sprints.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![42, 41, 40]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn sprint_scope_quarter_window() {
    let h = harness(SprintScope::QuarterWindow(
        date(2025, 1, 1),
        date(2025, 3, 31),
    ))
    .await;
    let sprints = h.orchestrator.resolved_sprints(&scope_sprints());
    assert_eq!(
        sprints.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![40, 41, 42]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_pull_requests_writes_links() {
    let h = harness(SprintScope::All).await;
    mount_prs(&h.bb).await;
    assert_eq!(
        h.orchestrator
            .refresh_pull_requests(&["repo-one".to_string()])
            .await
            .expect("prs"),
        1
    );
    assert_eq!(
        pmflow_cache::dao::prs::list_pr_links_by_ticket(h.cache.pool(), "PROJ-1")
            .await
            .expect("links")
            .len(),
        1
    );
    assert_eq!(
        pmflow_cache::dao::prs::list_pr_links_by_ticket(h.cache.pool(), "PROJ-2")
            .await
            .expect("links")
            .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_active_sprint_issues_no_http() {
    let h = harness(SprintScope::All).await;
    seed_active_sprint(&h.cache).await;
    seed_issue(
        &h.cache,
        "PROJ-1",
        "To Do",
        3.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    let issues = h
        .orchestrator
        .list_active_sprint_issues()
        .await
        .expect("issues");
    assert_eq!(issues.len(), 1);
    assert_eq!(h.jira.received_requests().await.expect("requests").len(), 0);
    assert_eq!(h.bb.received_requests().await.expect("requests").len(), 0);
    assert_eq!(h.conf.received_requests().await.expect("requests").len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn partial_failure_logged() {
    let h = harness(SprintScope::All).await;
    mount_sprints(&h.jira).await;
    mount_issue_search_and_details(&h.jira).await;
    mount_tempo(&h.jira).await;
    mount_prs(&h.bb).await;
    mount_pages(&h.conf, 500).await;
    let err = h
        .orchestrator
        .refresh_all(&["repo-one".to_string()], "type=page", date(2025, 1, 1))
        .await
        .expect_err("partial");
    match err {
        OrchestratorError::PartialRefresh {
            failed,
            total,
            errors,
        } => {
            assert_eq!(failed, 1);
            assert_eq!(total, 5);
            assert!(errors[0].contains("Confluence API error 500"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(
        pmflow_cache::dao::issues::get_issue(h.cache.pool(), "PROJ-1")
            .await
            .expect("issue")
            .is_some()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn commitment_at_start_uses_changelog() {
    let h = harness(SprintScope::All).await;
    seed_issue(
        &h.cache,
        "PROJ-1",
        "Done",
        8.0,
        true,
        "2025-01-02T00:00:00Z",
    )
    .await;
    seed_issue(
        &h.cache,
        "PROJ-2",
        "Done",
        5.0,
        false,
        "2025-01-05T00:00:00Z",
    )
    .await;
    let report = h
        .orchestrator
        .commitment_vs_delivery(&closed_sprint())
        .await
        .expect("report");
    assert_eq!(report.committed_count, 1);
    assert_eq!(report.committed_points, 8.0);
    assert_eq!(report.delivered_count, 2);
}

fn sprints_json() -> serde_json::Value {
    json!({
        "maxResults": 50,
        "startAt": 0,
        "isLast": true,
        "values": [
            {"id": 40, "name": "Closed 1", "state": "closed", "startDate": "2025-01-01T00:00:00.000Z", "endDate": "2025-01-14T00:00:00.000Z", "completeDate": "2025-01-14T12:00:00.000Z", "originBoardId": 7},
            {"id": 41, "name": "Closed 2", "state": "closed", "startDate": "2025-02-01T00:00:00.000Z", "endDate": "2025-02-14T00:00:00.000Z", "completeDate": "2025-02-14T12:00:00.000Z", "originBoardId": 7},
            {"id": 42, "name": "Active", "state": "active", "startDate": "2025-03-01T00:00:00.000Z", "endDate": "2025-03-14T00:00:00.000Z", "completeDate": null, "originBoardId": 7}
        ]
    })
}

fn issue_json(
    key: &str,
    status: &str,
    points: f64,
    estimate_seconds: i64,
    committed_at_start: bool,
    sprint_change_time: &str,
) -> serde_json::Value {
    let changelog_time = if committed_at_start {
        sprint_change_time
    } else {
        "2025-01-05T00:00:00.000Z"
    };
    json!({
        "id": key.trim_start_matches("PROJ-").to_string(),
        "key": key,
        "fields": {
            "summary": format!("{key} summary"),
            "project": {"key": "PROJ"},
            "status": {"name": status},
            "issuetype": {"name": "Story"},
            "priority": {"name": "Major"},
            "resolution": if status == "Done" { json!({"name": "Done"}) } else { serde_json::Value::Null },
            "assignee": null,
            "reporter": null,
            "labels": [],
            "created": "2025-01-01T00:00:00.000Z",
            "updated": if status == "Done" { "2025-01-09T00:00:00.000Z" } else { "2025-01-04T00:00:00.000Z" },
            "timespent": 0,
            "timeoriginalestimate": estimate_seconds,
            "customfield_10016": points,
            "customfield_10020": [{"id": 42}]
        },
        "changelog": {"histories": [{"created": changelog_time, "items": [{"field": "Sprint", "from": null, "fromString": null, "to": "42", "toString": "com.atlassian.greenhopper.service.sprint.Sprint@x[id=42]"}]}]}
    })
}

fn sprint_row(id: i64, state: &str, name: &str, start: &str, complete: Option<&str>) -> SprintRow {
    SprintRow {
        id,
        board_id: 7,
        project_key: "PROJ".to_string(),
        name: Some(name.to_string()),
        state: Some(state.to_string()),
        start_date: Some(ts(start)),
        end_date: Some(ts("2025-01-10T00:00:00Z")),
        complete_date: complete.map(ts),
        fetched_at: Utc::now(),
    }
}

fn active_sprint() -> Sprint {
    Sprint {
        id: 42,
        board_id: 7,
        project_key: "PROJ".to_string(),
        name: "Active".to_string(),
        state: SprintState::Active,
        start_date: Some(ts("2025-01-03T00:00:00Z")),
        end_date: Some(ts("2025-01-10T00:00:00Z")),
        complete_date: None,
    }
}

fn closed_sprint() -> Sprint {
    Sprint {
        complete_date: Some(ts("2025-01-10T00:00:00Z")),
        state: SprintState::Closed,
        ..active_sprint()
    }
}

fn scope_sprints() -> Vec<Sprint> {
    vec![
        sprint(
            39,
            SprintState::Closed,
            "2024-12-01T00:00:00Z",
            Some("2024-12-14T00:00:00Z"),
        ),
        sprint(
            40,
            SprintState::Closed,
            "2025-01-01T00:00:00Z",
            Some("2025-01-14T00:00:00Z"),
        ),
        sprint(
            41,
            SprintState::Closed,
            "2025-02-01T00:00:00Z",
            Some("2025-02-14T00:00:00Z"),
        ),
        sprint(42, SprintState::Active, "2025-03-01T00:00:00Z", None),
        sprint(43, SprintState::Future, "2025-04-01T00:00:00Z", None),
    ]
}

fn sprint(id: i64, state: SprintState, start: &str, complete: Option<&str>) -> Sprint {
    Sprint {
        id,
        board_id: 7,
        project_key: "PROJ".to_string(),
        name: format!("Sprint {id}"),
        state,
        start_date: Some(ts(start)),
        end_date: None,
        complete_date: complete.map(ts),
    }
}

fn snapshot_report(report: &CommitmentReport) -> serde_json::Value {
    json!({
        "committed": report.committed_points as i64,
        "delivered": report.delivered_points as i64,
        "spillover": report.spillover_points as i64
    })
}

fn ts(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("timestamp")
        .with_timezone(&Utc)
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("date")
}
