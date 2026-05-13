use std::str::FromStr;

use anyhow::{Context, Result};
use chrono::{TimeZone, Utc};
use pmflow_domain::{Issue, IssueKey, IssueStatus, IssueType, Sprint, SprintState};
use pmflow_e2e::MockJiraServer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn mock_jira_server_responds_to_search() -> Result<()> {
    let issue = Issue {
        key: IssueKey::from_str("PRJ-1234")?,
        project_key: "PRJ".to_owned(),
        summary: "Ship dashboard".to_owned(),
        status: IssueStatus::Done,
        issue_type: IssueType::Story,
        priority: None,
        resolution: None,
        assignee: Some("Alice".to_owned()),
        reporter: None,
        sprint_id: Some(101),
        story_points: Some(5.0),
        original_estimate_hours: Some(8.0),
        time_spent_hours: Some(8.0),
        labels: vec!["e2e".to_owned()],
        created_at: Utc
            .with_ymd_and_hms(2026, 4, 1, 0, 0, 0)
            .single()
            .context("valid issue created_at fixture timestamp")?,
        updated_at: Utc
            .with_ymd_and_hms(2026, 4, 15, 0, 0, 0)
            .single()
            .context("valid issue updated_at fixture timestamp")?,
    };
    let sprint = Sprint {
        id: 101,
        board_id: 7,
        project_key: "PRJ".to_owned(),
        name: "Sprint 34".to_owned(),
        state: SprintState::Active,
        start_date: Some(
            Utc.with_ymd_and_hms(2026, 4, 1, 0, 0, 0)
                .single()
                .context("valid sprint start fixture timestamp")?,
        ),
        end_date: Some(
            Utc.with_ymd_and_hms(2026, 4, 15, 0, 0, 0)
                .single()
                .context("valid sprint end fixture timestamp")?,
        ),
        complete_date: None,
    };

    let server = MockJiraServer::start_with_fixtures(&[issue], &[sprint]).await?;
    let response = http_get(&server.base_url(), "/rest/api/3/search").await?;

    assert!(
        response.starts_with("HTTP/1.1 200 OK"),
        "expected successful response, got: {response}"
    );
    let (_, response_body) = response
        .split_once("\r\n\r\n")
        .context("HTTP response contains body separator")?;
    let body: serde_json::Value = serde_json::from_str(response_body)?;
    assert_eq!(body["total"], 1);
    assert_eq!(body["issues"][0]["key"], "PRJ-1234");
    assert_eq!(body["issues"][0]["fields"]["summary"], "Ship dashboard");

    Ok(())
}

async fn http_get(base_url: &str, path: &str) -> Result<String> {
    let host_port = base_url
        .strip_prefix("http://")
        .context("wiremock base URL uses HTTP")?;
    let mut stream = tokio::net::TcpStream::connect(host_port).await?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;

    let mut response = String::new();
    stream.read_to_string(&mut response).await?;
    Ok(response)
}
