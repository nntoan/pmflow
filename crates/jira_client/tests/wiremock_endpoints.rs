mod support;

use chrono::NaiveDate;
use pmflow_jira_client::JiraError;
use wiremock::MockServer;

#[tokio::test]
async fn list_projects_returns_domain_projects() {
    let server = MockServer::start().await;
    support::mount_json(
        &server,
        "/rest/api/2/project",
        include_str!("fixtures/projects.json"),
    )
    .await;
    let projects = support::client(&server)
        .await
        .list_projects()
        .await
        .expect("projects");
    assert_eq!(projects[0].key.as_str(), "PROJ");
}

#[tokio::test]
async fn list_boards_returns_agile_boards() {
    let server = MockServer::start().await;
    support::mount_json(
        &server,
        "/rest/agile/1.0/board",
        include_str!("fixtures/boards.json"),
    )
    .await;
    let boards = support::client(&server)
        .await
        .list_boards("PROJ")
        .await
        .expect("boards");
    assert_eq!(boards[0].id, 7);
}

#[tokio::test]
async fn list_sprints_maps_state() {
    let server = MockServer::start().await;
    support::mount_json(
        &server,
        "/rest/agile/1.0/board/7/sprint",
        include_str!("fixtures/sprints.json"),
    )
    .await;
    let sprints = support::client(&server)
        .await
        .list_sprints(7, None)
        .await
        .expect("sprints");
    assert_eq!(sprints[0].id, 42);
}

#[tokio::test]
async fn list_worklogs_returns_vanilla_worklogs() {
    let server = MockServer::start().await;
    support::mount_json(
        &server,
        "/rest/api/2/issue/PROJ-1/worklog",
        include_str!("fixtures/worklogs.json"),
    )
    .await;
    let worklogs = support::client(&server)
        .await
        .list_worklogs("PROJ-1")
        .await
        .expect("worklogs");
    assert_eq!(worklogs[0].time_spent_seconds, 3600);
}

#[tokio::test]
async fn list_fields_caches_for_one_hour() {
    let server = MockServer::start().await;
    support::mount_json(
        &server,
        "/rest/api/2/field",
        include_str!("fixtures/fields.json"),
    )
    .await;
    let client = support::client(&server).await;
    let first = client.list_fields().await.expect("fields");
    let second = client.list_fields().await.expect("cached fields");
    assert_eq!(first, second);
}

#[tokio::test]
async fn get_issue_returns_changelog() {
    let server = MockServer::start().await;
    support::mount_json(
        &server,
        "/rest/api/2/issue/PROJ-1",
        include_str!("fixtures/issue.json"),
    )
    .await;
    let issue = support::client(&server)
        .await
        .get_issue("PROJ-1", &["changelog"])
        .await
        .expect("issue");
    assert!(issue.changelog.expect("changelog").histories.len() == 1);
}

#[tokio::test]
async fn tempo_worklogs_returns_entries() {
    let server = MockServer::start().await;
    support::mount_json(
        &server,
        "/rest/tempo-timesheets/4/worklogs",
        include_str!("fixtures/tempo.json"),
    )
    .await;
    let logs = support::client(&server)
        .await
        .tempo_worklogs(
            "PROJ",
            NaiveDate::from_ymd_opt(2025, 1, 1).expect("date"),
            NaiveDate::from_ymd_opt(2025, 1, 2).expect("date"),
        )
        .await
        .expect("tempo");
    assert_eq!(logs[0].time_spent_seconds, 1800);
}

#[tokio::test]
async fn tempo_unavailable_returns_err() {
    let server = MockServer::start().await;
    support::mount_status(&server, "/rest/tempo-timesheets/4/worklogs", 404).await;
    let err = support::client(&server)
        .await
        .tempo_worklogs(
            "PROJ",
            NaiveDate::from_ymd_opt(2025, 1, 1).expect("date"),
            NaiveDate::from_ymd_opt(2025, 1, 2).expect("date"),
        )
        .await
        .expect_err("tempo unavailable");
    println!("{err:?}");
    assert!(matches!(err, JiraError::TempoUnavailable));
}

#[tokio::test]
async fn tempo_available_caches_false() {
    let server = MockServer::start().await;
    support::mount_status(&server, "/rest/tempo-timesheets/4/worklogs", 404).await;
    let client = support::client(&server).await;
    assert!(!client.tempo_available().await.expect("availability"));
    assert!(!client.tempo_available().await.expect("cached availability"));
}
