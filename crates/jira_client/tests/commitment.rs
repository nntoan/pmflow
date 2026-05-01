use pmflow_domain::{IssueKey, Sprint, SprintState};
use pmflow_jira_client::compute_committed_at_start;
use pmflow_jira_client::dto::{
    ChangelogDto, ChangelogHistoryDto, ChangelogItemDto, IssueFieldsDto, JiraIssueDto,
};

fn dt(s: &str) -> chrono::DateTime<chrono::Utc> {
    s.parse().expect("datetime")
}

fn sprint() -> Sprint {
    Sprint {
        id: 42,
        board_id: 7,
        project_key: "PROJ".to_string(),
        name: "Sprint 42".to_string(),
        state: SprintState::Active,
        start_date: Some(dt("2025-01-01T09:00:00Z")),
        end_date: None,
        complete_date: None,
    }
}

fn change(at: &str, from: Option<&str>, to: Option<&str>) -> ChangelogHistoryDto {
    ChangelogHistoryDto {
        created: dt(at),
        items: vec![ChangelogItemDto {
            field: "Sprint".to_string(),
            from: from.map(ToOwned::to_owned),
            from_string: from.map(ToOwned::to_owned),
            to: to.map(ToOwned::to_owned),
            to_string: to.map(ToOwned::to_owned),
        }],
    }
}

fn issue(key: &str, histories: Vec<ChangelogHistoryDto>) -> JiraIssueDto {
    serde_json::from_value(serde_json::json!({
        "id": "1",
        "key": key,
        "fields": {
            "summary": "x",
            "project": { "key": "PROJ" },
            "status": { "name": "To Do" },
            "issuetype": { "name": "Story" },
            "priority": null,
            "resolution": null,
            "assignee": null,
            "reporter": null,
            "labels": [],
            "created": "2024-12-01T00:00:00Z",
            "updated": "2025-01-01T00:00:00Z"
        },
        "changelog": { "histories": histories }
    }))
    .expect("issue")
}

fn keys(issues: &[JiraIssueDto]) -> Vec<String> {
    let mut keys = compute_committed_at_start(&sprint(), issues)
        .into_iter()
        .map(|k: IssueKey| k.to_string())
        .collect::<Vec<_>>();
    keys.sort();
    keys
}

#[test]
fn commitment_at_start_included_from_sprint_start() {
    let committed = keys(&[issue(
        "PROJ-1",
        vec![change("2024-12-31T09:00:00Z", None, Some("42"))],
    )]);
    assert_eq!(committed, vec!["PROJ-1"]);
}

#[test]
fn commitment_at_start_added_day_two_is_not_committed() {
    let committed = keys(&[issue(
        "PROJ-2",
        vec![change("2025-01-02T09:00:00Z", None, Some("42"))],
    )]);
    assert!(committed.is_empty());
}

#[test]
fn commitment_at_start_added_day_two_then_removed_is_not_committed() {
    let committed = keys(&[issue(
        "PROJ-3",
        vec![
            change("2025-01-02T09:00:00Z", None, Some("42")),
            change("2025-01-03T09:00:00Z", Some("42"), None),
        ],
    )]);
    assert!(committed.is_empty());
}

#[test]
fn commitment_at_start_removed_before_start_is_not_committed() {
    let committed = keys(&[issue(
        "PROJ-4",
        vec![
            change("2024-12-30T09:00:00Z", None, Some("42")),
            change("2024-12-31T09:00:00Z", Some("42"), None),
        ],
    )]);
    assert!(committed.is_empty());
}

#[test]
fn commitment_at_start_never_in_sprint_is_not_committed() {
    let committed = keys(&[issue(
        "PROJ-5",
        vec![change("2024-12-31T09:00:00Z", None, Some("99"))],
    )]);
    assert!(committed.is_empty());
}

#[test]
fn commitment_at_start_multiple_sprints_only_specific_sprint_counts() {
    let committed = keys(&[issue(
        "PROJ-6",
        vec![
            change("2024-12-20T09:00:00Z", None, Some("13")),
            change("2024-12-31T09:00:00Z", Some("13"), Some("13, 42")),
        ],
    )]);
    assert_eq!(committed, vec!["PROJ-6"]);
}

#[test]
fn commitment_at_start_without_changelog_is_not_committed() {
    let mut no_changelog = issue("PROJ-7", vec![]);
    no_changelog.changelog = None;
    assert!(keys(&[no_changelog]).is_empty());
}

#[test]
fn issue_fields_type_is_constructible_for_changelog_fixture() {
    let dto: JiraIssueDto =
        serde_json::from_str(include_str!("fixtures/issue.json")).expect("fixture");
    let _: IssueFieldsDto = dto.fields;
    let _: ChangelogDto = dto.changelog.expect("changelog");
}
