use chrono::Utc;
use pmflow_cache::{
    dao::{
        alerts::AlertStateRow,
        chat::{ChatMessageRow, ChatRole},
        custom_fields::CustomFieldRow,
        issues::IssueRow,
        notifications,
        pages::ConfluencePageRow,
        prs::{PrJiraLinkRow, PrLinkSource, PullRequestRow},
        sprints::{SprintMembershipRow, SprintRow},
        worklogs::{WorklogRow, WorklogSource},
    },
    Cache,
};
use serde_json::json;
use tempfile::NamedTempFile;

async fn open_test_cache() -> (Cache, NamedTempFile) {
    let file = NamedTempFile::new().expect("tempfile");
    let cache = Cache::open(file.path()).await.expect("open cache");
    (cache, file)
}

#[tokio::test]
async fn migration_applies_on_fresh_db() {
    let (cache, _file) = open_test_cache().await;
    let row: (String,) = sqlx::query_as("SELECT v FROM schema_meta WHERE k = 'schema_version'")
        .fetch_one(cache.pool())
        .await
        .expect("schema_meta row");
    assert_eq!(row.0, "1");
}

#[tokio::test]
async fn migration_idempotent_on_existing_db() {
    let file = NamedTempFile::new().expect("tempfile");
    let path = file.path().to_path_buf();

    let cache1 = Cache::open(&path).await.expect("first open");
    drop(cache1);

    let cache2 = Cache::open(&path).await.expect("second open");
    let row: (String,) = sqlx::query_as("SELECT v FROM schema_meta WHERE k = 'schema_version'")
        .fetch_one(cache2.pool())
        .await
        .expect("schema_meta row");
    assert_eq!(row.0, "1");
}

#[tokio::test]
async fn issue_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let issue = IssueRow {
        key: "PROJ-1".to_string(),
        project_key: "PROJ".to_string(),
        summary: Some("Test issue".to_string()),
        status: Some("In Progress".to_string()),
        assignee: Some("alice".to_string()),
        sprint_id: Some(42),
        story_points: Some(3.0),
        original_estimate_hours: Some(8.0),
        time_spent_hours: Some(2.5),
        severity: Some("medium".to_string()),
        issue_type: Some("Story".to_string()),
        created_at: Some(Utc::now()),
        updated_at: Some(Utc::now()),
        raw_json: json!({"key": "PROJ-1", "fields": {}}),
        fetched_at: Utc::now(),
    };

    pmflow_cache::dao::issues::upsert_issue(pool, &issue)
        .await
        .expect("upsert");

    let fetched = pmflow_cache::dao::issues::get_issue(pool, "PROJ-1")
        .await
        .expect("get")
        .expect("exists");

    assert_eq!(fetched.key, "PROJ-1");
    assert_eq!(fetched.project_key, "PROJ");
    assert_eq!(fetched.summary.as_deref(), Some("Test issue"));
    assert_eq!(fetched.sprint_id, Some(42));
}

#[tokio::test]
async fn issue_update_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let mut issue = IssueRow {
        key: "PROJ-2".to_string(),
        project_key: "PROJ".to_string(),
        summary: Some("Original".to_string()),
        status: Some("Open".to_string()),
        assignee: None,
        sprint_id: None,
        story_points: None,
        original_estimate_hours: None,
        time_spent_hours: None,
        severity: None,
        issue_type: None,
        created_at: None,
        updated_at: None,
        raw_json: json!({}),
        fetched_at: Utc::now(),
    };

    pmflow_cache::dao::issues::upsert_issue(pool, &issue)
        .await
        .expect("first upsert");

    issue.summary = Some("Updated".to_string());
    issue.status = Some("Done".to_string());
    pmflow_cache::dao::issues::upsert_issue(pool, &issue)
        .await
        .expect("second upsert");

    let fetched = pmflow_cache::dao::issues::get_issue(pool, "PROJ-2")
        .await
        .expect("get")
        .expect("exists");

    assert_eq!(fetched.summary.as_deref(), Some("Updated"));
    assert_eq!(fetched.status.as_deref(), Some("Done"));
}

#[tokio::test]
async fn sprint_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let sprint = SprintRow {
        id: 1,
        board_id: 10,
        project_key: "PROJ".to_string(),
        name: Some("Sprint 1".to_string()),
        state: Some("active".to_string()),
        start_date: Some(Utc::now()),
        end_date: None,
        complete_date: None,
        fetched_at: Utc::now(),
    };

    pmflow_cache::dao::sprints::upsert_sprint(pool, &sprint)
        .await
        .expect("upsert");

    let fetched = pmflow_cache::dao::sprints::get_sprint(pool, 1)
        .await
        .expect("get")
        .expect("exists");

    assert_eq!(fetched.id, 1);
    assert_eq!(fetched.project_key, "PROJ");
    assert_eq!(fetched.name.as_deref(), Some("Sprint 1"));
}

#[tokio::test]
async fn worklog_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let worklog = WorklogRow {
        id: 100,
        issue_key: "PROJ-1".to_string(),
        author: Some("bob".to_string()),
        started: Some(Utc::now()),
        time_spent_hours: Some(4.0),
        source: WorklogSource::Tempo,
        fetched_at: Utc::now(),
    };

    pmflow_cache::dao::worklogs::upsert_worklog(pool, &worklog)
        .await
        .expect("upsert");

    let rows = pmflow_cache::dao::worklogs::list_worklogs_by_issue(pool, "PROJ-1")
        .await
        .expect("list");

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, 100);
    assert_eq!(rows[0].source, WorklogSource::Tempo);
    assert_eq!(rows[0].time_spent_hours, Some(4.0));
}

#[tokio::test]
async fn pr_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let pr = PullRequestRow {
        id: "PR-42".to_string(),
        repo: "myorg/myrepo".to_string(),
        title: Some("Fix bug".to_string()),
        state: Some("open".to_string()),
        author: Some("carol".to_string()),
        source_branch: Some("fix/bug-123".to_string()),
        target_branch: Some("main".to_string()),
        created_at: Some(Utc::now()),
        updated_at: Some(Utc::now()),
        raw_json: json!({"id": "PR-42"}),
        fetched_at: Utc::now(),
    };

    pmflow_cache::dao::prs::upsert_pr(pool, &pr)
        .await
        .expect("upsert");

    let fetched = pmflow_cache::dao::prs::get_pr(pool, "PR-42")
        .await
        .expect("get")
        .expect("exists");

    assert_eq!(fetched.id, "PR-42");
    assert_eq!(fetched.repo, "myorg/myrepo");
    assert_eq!(fetched.state.as_deref(), Some("open"));
}

#[tokio::test]
async fn pr_jira_link_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let link = PrJiraLinkRow {
        pr_id: "PR-42".to_string(),
        ticket_key: "PROJ-1".to_string(),
        source: PrLinkSource::Branch,
        confidence: 0.95,
    };

    pmflow_cache::dao::prs::upsert_pr_jira_link(pool, &link)
        .await
        .expect("upsert");

    let links = pmflow_cache::dao::prs::list_pr_links_by_ticket(pool, "PROJ-1")
        .await
        .expect("list");

    assert_eq!(links.len(), 1);
    assert_eq!(links[0].pr_id, "PR-42");
    assert_eq!(links[0].source, PrLinkSource::Branch);
}

#[tokio::test]
async fn chat_message_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let msg = ChatMessageRow {
        id: None,
        session_id: "sess-1".to_string(),
        role: ChatRole::User,
        content: "Hello".to_string(),
        tokens: Some(5),
        ts: Utc::now(),
    };

    let id = pmflow_cache::dao::chat::insert_chat_message(pool, &msg)
        .await
        .expect("insert");
    assert!(id > 0);

    let msgs = pmflow_cache::dao::chat::list_chat_messages(pool, "sess-1")
        .await
        .expect("list");

    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].content, "Hello");
    assert_eq!(msgs[0].role, ChatRole::User);
}

#[tokio::test]
async fn notification_log_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    notifications::record_notification(pool, "rule-1", "PROJ-1", "teams", "hash123")
        .await
        .expect("record");

    let last = notifications::last_notification(pool, "rule-1", "PROJ-1")
        .await
        .expect("last")
        .expect("exists");

    assert!(last <= Utc::now());
}

#[tokio::test]
async fn notification_index_used() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let rows: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT fired_at FROM notification_log WHERE rule_id = 'r' AND ticket_key = 't' ORDER BY fired_at DESC",
    )
    .fetch_all(pool)
    .await
    .expect("explain");

    let uses_index = rows
        .iter()
        .any(|row| row.3.to_uppercase().contains("IDX_NOTIF_RECENT"));
    assert!(
        uses_index,
        "Expected idx_notif_recent to be used, got: {:?}",
        rows.iter().map(|r| &r.3).collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn alert_state_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let state = AlertStateRow {
        rule_id: "rule-1".to_string(),
        ticket_key: "PROJ-1".to_string(),
        snooze_until: None,
        ack_at: Some(Utc::now()),
    };

    pmflow_cache::dao::alerts::upsert_alert_state(pool, &state)
        .await
        .expect("upsert");

    let fetched = pmflow_cache::dao::alerts::get_alert_state(pool, "rule-1", "PROJ-1")
        .await
        .expect("get")
        .expect("exists");

    assert_eq!(fetched.rule_id, "rule-1");
    assert!(fetched.ack_at.is_some());
}

#[tokio::test]
async fn custom_field_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let field = CustomFieldRow {
        project_key: "PROJ".to_string(),
        logical_name: "story_points".to_string(),
        jira_field_id: "customfield_10016".to_string(),
        fetched_at: Utc::now(),
    };

    pmflow_cache::dao::custom_fields::upsert_custom_field(pool, &field)
        .await
        .expect("upsert");

    let fetched = pmflow_cache::dao::custom_fields::get_custom_field(pool, "PROJ", "story_points")
        .await
        .expect("get")
        .expect("exists");

    assert_eq!(fetched.jira_field_id, "customfield_10016");
}

#[tokio::test]
async fn confluence_page_body_truncation_rejected() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let big_body = "x".repeat(1024 * 1024 + 1);
    let page = ConfluencePageRow {
        id: "page-1".to_string(),
        space_key: Some("SPACE".to_string()),
        title: Some("Big page".to_string()),
        body_storage: Some(big_body),
        version: Some(1),
        updated_at: None,
        fetched_at: Utc::now(),
    };

    let result = pmflow_cache::dao::pages::upsert_page(pool, &page).await;
    assert!(result.is_err(), "Expected error for oversized page body");
}

#[tokio::test]
async fn issue_delete_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let issue = IssueRow {
        key: "PROJ-99".to_string(),
        project_key: "PROJ".to_string(),
        summary: None,
        status: None,
        assignee: None,
        sprint_id: None,
        story_points: None,
        original_estimate_hours: None,
        time_spent_hours: None,
        severity: None,
        issue_type: None,
        created_at: None,
        updated_at: None,
        raw_json: json!({}),
        fetched_at: Utc::now(),
    };

    pmflow_cache::dao::issues::upsert_issue(pool, &issue)
        .await
        .expect("upsert");

    pmflow_cache::dao::issues::delete_issue(pool, "PROJ-99")
        .await
        .expect("delete");

    let fetched = pmflow_cache::dao::issues::get_issue(pool, "PROJ-99")
        .await
        .expect("get");

    assert!(fetched.is_none());
}

#[tokio::test]
async fn sprint_membership_roundtrip() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let sprint = SprintRow {
        id: 5,
        board_id: 1,
        project_key: "PROJ".to_string(),
        name: Some("Sprint 5".to_string()),
        state: Some("active".to_string()),
        start_date: None,
        end_date: None,
        complete_date: None,
        fetched_at: Utc::now(),
    };
    pmflow_cache::dao::sprints::upsert_sprint(pool, &sprint)
        .await
        .expect("upsert sprint");

    let membership = SprintMembershipRow {
        sprint_id: 5,
        issue_key: "PROJ-10".to_string(),
        added_at: Utc::now(),
        removed_at: None,
    };

    pmflow_cache::dao::sprints::record_sprint_membership(pool, &membership)
        .await
        .expect("record membership");

    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sprint_membership_history WHERE sprint_id = 5 AND issue_key = 'PROJ-10'",
    )
    .fetch_one(pool)
    .await
    .expect("count");

    assert_eq!(count, 1);
}

#[tokio::test]
async fn retention_cleanup_removes_old_issues() {
    let (cache, _file) = open_test_cache().await;
    let pool = cache.pool();

    let old_time = chrono::DateTime::parse_from_rfc3339("2020-01-01T00:00:00Z")
        .expect("parse")
        .with_timezone(&chrono::Utc);

    let issue = IssueRow {
        key: "OLD-1".to_string(),
        project_key: "OLD".to_string(),
        summary: None,
        status: None,
        assignee: None,
        sprint_id: None,
        story_points: None,
        original_estimate_hours: None,
        time_spent_hours: None,
        severity: None,
        issue_type: None,
        created_at: None,
        updated_at: None,
        raw_json: json!({}),
        fetched_at: old_time,
    };

    pmflow_cache::dao::issues::upsert_issue(pool, &issue)
        .await
        .expect("upsert");

    let cutoff = chrono::DateTime::parse_from_rfc3339("2021-01-01T00:00:00Z")
        .expect("parse")
        .with_timezone(&chrono::Utc);

    let deleted = pmflow_cache::dao::issues::delete_issues_older_than(pool, &cutoff)
        .await
        .expect("cleanup");

    assert_eq!(deleted, 1);

    let fetched = pmflow_cache::dao::issues::get_issue(pool, "OLD-1")
        .await
        .expect("get");
    assert!(fetched.is_none());
}
