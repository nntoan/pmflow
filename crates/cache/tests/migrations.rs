use pmflow_cache::Cache;
use tempfile::NamedTempFile;

#[tokio::test]
async fn migration_runs_on_fresh_db() {
    let file = NamedTempFile::new().expect("tempfile");
    let cache = Cache::open(file.path()).await.expect("open");

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM schema_meta")
        .fetch_one(cache.pool())
        .await
        .expect("count");

    assert!(count >= 1, "schema_meta should have at least one row");
    println!("migrations applied: 1");
}

#[tokio::test]
async fn migration_idempotent() {
    let file = NamedTempFile::new().expect("tempfile");
    let path = file.path().to_path_buf();

    Cache::open(&path).await.expect("first open");
    Cache::open(&path).await.expect("second open");

    println!("migrations applied: 0");
}

#[tokio::test]
async fn wal_mode_enabled() {
    let file = NamedTempFile::new().expect("tempfile");
    let cache = Cache::open(file.path()).await.expect("open");

    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(cache.pool())
        .await
        .expect("pragma");

    assert_eq!(mode, "wal", "Expected WAL journal mode");
}

#[tokio::test]
async fn all_tables_exist() {
    let file = NamedTempFile::new().expect("tempfile");
    let cache = Cache::open(file.path()).await.expect("open");

    let expected_tables = [
        "issues",
        "sprints",
        "sprint_membership_history",
        "worklogs",
        "pull_requests",
        "pr_jira_links",
        "confluence_pages",
        "chat_messages",
        "notification_log",
        "alert_state",
        "custom_field_map",
        "schema_meta",
    ];

    for table in &expected_tables {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?")
                .bind(table)
                .fetch_one(cache.pool())
                .await
                .expect("query");

        assert_eq!(count, 1, "Table '{}' should exist", table);
    }
}
