use chrono::TimeZone;
use pmflow_domain::*;

fn utc(y: i32, mo: u32, d: u32) -> Timestamp {
    chrono::Utc.with_ymd_and_hms(y, mo, d, 0, 0, 0).unwrap()
}

fn sample_issue() -> Issue {
    Issue {
        key: "PROJ-123".parse().unwrap(),
        project_key: "PROJ".to_owned(),
        summary: "Fix the thing".to_owned(),
        status: IssueStatus::InProgress,
        issue_type: IssueType::Bug,
        priority: Some(Priority::Major),
        resolution: None,
        assignee: Some("alice".to_owned()),
        reporter: Some("bob".to_owned()),
        sprint_id: Some(42),
        story_points: Some(3.0),
        original_estimate_hours: Some(8.0),
        time_spent_hours: Some(2.5),
        labels: vec!["backend".to_owned()],
        created_at: utc(2024, 1, 10),
        updated_at: utc(2024, 1, 15),
    }
}

fn sample_sprint() -> Sprint {
    Sprint {
        id: 1,
        board_id: 10,
        project_key: "PROJ".to_owned(),
        name: "Sprint 1".to_owned(),
        state: SprintState::Active,
        start_date: Some(utc(2024, 1, 1)),
        end_date: Some(utc(2024, 1, 14)),
        complete_date: None,
    }
}

fn sample_project() -> Project {
    Project {
        key: "PROJ".parse().unwrap(),
        name: "My Project".to_owned(),
        board_ids: vec![10, 11],
        meta: Some(ProjectMeta {
            description: Some("A project".to_owned()),
            lead: Some("alice".to_owned()),
            url: None,
            avatar_url: None,
        }),
    }
}

fn sample_defect() -> Defect {
    Defect {
        key: "PROJ-456".parse().unwrap(),
        project_key: "PROJ".to_owned(),
        summary: "Crash on login".to_owned(),
        status: IssueStatus::ToDo,
        severity: DefectSeverity::Critical,
        assignee: None,
        reporter: Some("qa".to_owned()),
        sprint_id: None,
        created_at: utc(2024, 2, 1),
        updated_at: utc(2024, 2, 2),
    }
}

fn sample_pr() -> PullRequest {
    PullRequest {
        id: 99,
        repo: "org/repo".to_owned(),
        title: "Add feature X".to_owned(),
        state: PrState::Open,
        author: "alice".to_owned(),
        source: BranchRef {
            repo: "org/repo".to_owned(),
            branch: "feature/x".to_owned(),
            commit_hash: Some("abc123".to_owned()),
        },
        target: BranchRef {
            repo: "org/repo".to_owned(),
            branch: "main".to_owned(),
            commit_hash: None,
        },
        linked_tickets: vec!["PROJ-123".to_owned()],
        reviews: vec![],
        created_at: utc(2024, 3, 1),
        updated_at: utc(2024, 3, 2),
        last_activity_at: utc(2024, 3, 2),
    }
}

fn sample_page() -> Page {
    Page {
        id: PageId::new("123456").unwrap(),
        space_key: SpaceKey::new("ENG").unwrap(),
        title: "Architecture Overview".to_owned(),
        body_storage: "<p>content</p>".to_owned(),
        body_view: Some("<p>content</p>".to_owned()),
        version: 3,
        author: Some("alice".to_owned()),
        updated_at: utc(2024, 4, 1),
    }
}

fn sample_alert() -> Alert {
    Alert {
        rule_id: RuleId::new("sprint-health-001"),
        ticket_key: Some("PROJ-789".to_owned()),
        severity: AlertSeverity::Warn,
        category: AlertCategory::SprintHealth,
        state: AlertState::Active,
        summary: "Sprint velocity dropped 30%".to_owned(),
        fired_at: utc(2024, 5, 1),
        project_key: "PROJ".to_owned(),
        payload: serde_json::json!({"velocity": 20, "threshold": 30}),
    }
}

#[test]
fn issue_roundtrip() {
    let issue = sample_issue();
    let json = serde_json::to_string(&issue).unwrap();
    let back: Issue = serde_json::from_str(&json).unwrap();
    assert_eq!(issue, back);
}

#[test]
fn issue_snapshot() {
    let issue = sample_issue();
    insta::assert_json_snapshot!(issue);
}

#[test]
fn sprint_roundtrip() {
    let sprint = sample_sprint();
    let json = serde_json::to_string(&sprint).unwrap();
    let back: Sprint = serde_json::from_str(&json).unwrap();
    assert_eq!(sprint, back);
}

#[test]
fn sprint_snapshot() {
    insta::assert_json_snapshot!(sample_sprint());
}

#[test]
fn project_roundtrip() {
    let project = sample_project();
    let json = serde_json::to_string(&project).unwrap();
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(project, back);
}

#[test]
fn project_snapshot() {
    insta::assert_json_snapshot!(sample_project());
}

#[test]
fn defect_roundtrip() {
    let defect = sample_defect();
    let json = serde_json::to_string(&defect).unwrap();
    let back: Defect = serde_json::from_str(&json).unwrap();
    assert_eq!(defect, back);
}

#[test]
fn defect_snapshot() {
    insta::assert_json_snapshot!(sample_defect());
}

#[test]
fn pr_roundtrip() {
    let pr = sample_pr();
    let json = serde_json::to_string(&pr).unwrap();
    let back: PullRequest = serde_json::from_str(&json).unwrap();
    assert_eq!(pr, back);
}

#[test]
fn pr_snapshot() {
    insta::assert_json_snapshot!(sample_pr());
}

#[test]
fn page_roundtrip() {
    let page = sample_page();
    let json = serde_json::to_string(&page).unwrap();
    let back: Page = serde_json::from_str(&json).unwrap();
    assert_eq!(page, back);
}

#[test]
fn page_snapshot() {
    insta::assert_json_snapshot!(sample_page());
}

#[test]
fn alert_roundtrip() {
    let alert = sample_alert();
    let json = serde_json::to_string(&alert).unwrap();
    let back: Alert = serde_json::from_str(&json).unwrap();
    assert_eq!(alert, back);
}

#[test]
fn alert_snapshot() {
    insta::assert_json_snapshot!(sample_alert());
}

#[test]
fn issue_key_parse_valid() {
    let key: IssueKey = "PROJ-123".parse().unwrap();
    assert_eq!(key.to_string(), "PROJ-123");
}

#[test]
fn issue_key_parse_invalid() {
    let err = "proj-123".parse::<IssueKey>().unwrap_err();
    assert!(matches!(err, DomainError::InvalidIssueKey(_)));
}

#[test]
fn project_key_parse_valid() {
    let key: ProjectKey = "MYPROJ".parse().unwrap();
    assert_eq!(key.to_string(), "MYPROJ");
}

#[test]
fn project_key_parse_invalid() {
    let err = "".parse::<ProjectKey>().unwrap_err();
    assert!(matches!(err, DomainError::InvalidProjectKey(_)));
}

#[test]
fn sprint_report_roundtrip() {
    let report = SprintReport {
        sprint_id: 1,
        committed_points: 30.0,
        delivered_points: 25.0,
        added_mid_sprint: 5.0,
        removed_mid_sprint: 2.0,
    };
    let json = serde_json::to_string(&report).unwrap();
    let back: SprintReport = serde_json::from_str(&json).unwrap();
    assert_eq!(report, back);
}

#[test]
fn defect_severity_ordering() {
    assert!(DefectSeverity::Blocker < DefectSeverity::Critical);
    assert!(DefectSeverity::Critical < DefectSeverity::Major);
    assert!(DefectSeverity::Major < DefectSeverity::Minor);
    assert!(DefectSeverity::Minor < DefectSeverity::Trivial);
}

#[test]
fn priority_ordering() {
    assert!(Priority::Blocker < Priority::Critical);
    assert!(Priority::Critical < Priority::Major);
}

#[test]
fn page_id_empty_invalid() {
    let err = PageId::new("").unwrap_err();
    assert!(matches!(err, DomainError::InvalidPageId(_)));
}

#[test]
fn space_key_empty_invalid() {
    let err = SpaceKey::new("").unwrap_err();
    assert!(matches!(err, DomainError::InvalidSpaceKey(_)));
}
