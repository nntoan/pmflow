use std::sync::Arc;

use chrono::Utc;
use pmflow_alerts::state::{parse_duration, AlertStateManager, AlertStateReader, AlertStatus};
use pmflow_cache::Cache;
use tempfile::NamedTempFile;

async fn make_manager() -> (AlertStateManager, NamedTempFile) {
    let tmp = NamedTempFile::new().unwrap();
    let cache = Cache::open(tmp.path()).await.unwrap();
    let manager = AlertStateManager::new(Arc::new(cache));
    (manager, tmp)
}

#[tokio::test]
async fn test_snooze_sets_correct_expiry() {
    let (mgr, _tmp) = make_manager().await;
    let duration = chrono::Duration::hours(2);
    let before = Utc::now();
    mgr.snooze("rule-1", "PROJ-1", duration, "alice")
        .await
        .unwrap();
    let now = Utc::now();

    let result = mgr
        .is_snoozed_or_acked("rule-1", "PROJ-1", now)
        .await
        .unwrap();
    assert!(result, "should be snoozed");

    let rows = mgr.list_active().await.unwrap();
    let row = rows
        .iter()
        .find(|r| r.rule_id == "rule-1" && r.ticket_key == "PROJ-1")
        .unwrap();
    let until = row.snooze_until.unwrap();
    assert!(until > before + chrono::Duration::hours(1));
    assert!(until < before + chrono::Duration::hours(3));
}

#[tokio::test]
async fn test_snooze_expires_at_boundary() {
    let (mgr, _tmp) = make_manager().await;
    mgr.snooze("rule-2", "PROJ-2", chrono::Duration::hours(1), "bob")
        .await
        .unwrap();

    let past = Utc::now() + chrono::Duration::hours(2);
    let result = mgr
        .is_snoozed_or_acked("rule-2", "PROJ-2", past)
        .await
        .unwrap();
    assert!(!result, "snooze should have expired");
}

#[tokio::test]
async fn test_ack_persists_across_cycles() {
    let (mgr, _tmp) = make_manager().await;
    mgr.ack("rule-3", "PROJ-3", "carol").await.unwrap();

    let now1 = Utc::now();
    let now2 = Utc::now() + chrono::Duration::hours(24);
    let now3 = Utc::now() + chrono::Duration::days(7);

    assert!(mgr
        .is_snoozed_or_acked("rule-3", "PROJ-3", now1)
        .await
        .unwrap());
    assert!(mgr
        .is_snoozed_or_acked("rule-3", "PROJ-3", now2)
        .await
        .unwrap());
    assert!(mgr
        .is_snoozed_or_acked("rule-3", "PROJ-3", now3)
        .await
        .unwrap());
}

#[tokio::test]
async fn test_ack_auto_resolves_on_status_change() {
    let (mgr, _tmp) = make_manager().await;
    mgr.ack("rule-4", "PROJ-4", "dave").await.unwrap();

    let now = Utc::now();
    assert!(mgr
        .is_snoozed_or_acked("rule-4", "PROJ-4", now)
        .await
        .unwrap());

    mgr.resolve("rule-4", "PROJ-4").await.unwrap();

    let rows = mgr.list_active().await.unwrap();
    let found = rows
        .iter()
        .any(|r| r.rule_id == "rule-4" && r.ticket_key == "PROJ-4");
    assert!(!found, "resolved row should not appear in list_active");
}

#[tokio::test]
async fn test_record_fired_upserts_payload_hash() {
    let (mgr, _tmp) = make_manager().await;
    mgr.record_fired("rule-5", "PROJ-5", "hash-v1")
        .await
        .unwrap();

    let rows = mgr.list_active().await.unwrap();
    let row = rows.iter().find(|r| r.rule_id == "rule-5").unwrap();
    assert_eq!(row.payload_hash.as_deref(), Some("hash-v1"));

    mgr.record_fired("rule-5", "PROJ-5", "hash-v2")
        .await
        .unwrap();
    let rows = mgr.list_active().await.unwrap();
    let row = rows.iter().find(|r| r.rule_id == "rule-5").unwrap();
    assert_eq!(row.payload_hash.as_deref(), Some("hash-v2"));
}

#[tokio::test]
async fn test_list_active_filters_resolved_out() {
    let (mgr, _tmp) = make_manager().await;
    mgr.record_fired("rule-6a", "PROJ-6", "hash-a")
        .await
        .unwrap();
    mgr.record_fired("rule-6b", "PROJ-6", "hash-b")
        .await
        .unwrap();
    mgr.resolve("rule-6b", "PROJ-6").await.unwrap();

    let rows = mgr.list_active().await.unwrap();
    assert!(rows.iter().any(|r| r.rule_id == "rule-6a"));
    assert!(!rows.iter().any(|r| r.rule_id == "rule-6b"));
}

#[tokio::test]
async fn test_housekeeping_resolves_cleared_conditions() {
    let (mgr, _tmp) = make_manager().await;
    mgr.ack("rule-7", "PROJ-7", "eve").await.unwrap();

    let now = Utc::now();
    assert!(mgr
        .is_snoozed_or_acked("rule-7", "PROJ-7", now)
        .await
        .unwrap());

    mgr.resolve("rule-7", "PROJ-7").await.unwrap();

    let now2 = Utc::now();
    let result = mgr
        .is_snoozed_or_acked("rule-7", "PROJ-7", now2)
        .await
        .unwrap();
    assert!(!result, "resolved state should not be snoozed_or_acked");
}

#[tokio::test]
async fn test_parse_duration_30m() {
    let d = parse_duration("30m").unwrap();
    assert_eq!(d, chrono::Duration::minutes(30));
}

#[tokio::test]
async fn test_parse_duration_2h() {
    let d = parse_duration("2h").unwrap();
    assert_eq!(d, chrono::Duration::hours(2));
}

#[tokio::test]
async fn test_parse_duration_1d() {
    let d = parse_duration("1d").unwrap();
    assert_eq!(d, chrono::Duration::days(1));
}

#[tokio::test]
async fn test_parse_duration_3d() {
    let d = parse_duration("3d").unwrap();
    assert_eq!(d, chrono::Duration::days(3));
}

#[tokio::test]
async fn test_parse_duration_rejects_year() {
    assert!(parse_duration("1y").is_err());
}

#[tokio::test]
async fn test_parse_duration_rejects_abc() {
    assert!(parse_duration("abc").is_err());
}

#[tokio::test]
async fn test_parse_duration_rejects_empty() {
    assert!(parse_duration("").is_err());
}

#[tokio::test]
async fn test_concurrent_snooze_and_ack_same_row() {
    let (mgr, _tmp) = make_manager().await;
    let mgr = Arc::new(mgr);

    let mgr1 = mgr.clone();
    let mgr2 = mgr.clone();

    let h1 = tokio::spawn(async move {
        mgr1.snooze("rule-8", "PROJ-8", chrono::Duration::hours(1), "frank")
            .await
            .unwrap();
    });
    let h2 = tokio::spawn(async move {
        mgr2.ack("rule-8", "PROJ-8", "grace").await.unwrap();
    });

    h1.await.unwrap();
    h2.await.unwrap();

    let now = Utc::now();
    let result = mgr
        .is_snoozed_or_acked("rule-8", "PROJ-8", now)
        .await
        .unwrap();
    assert!(
        result,
        "after concurrent snooze+ack, row should be snoozed or acked"
    );
}

#[tokio::test]
async fn test_alert_state_reader_trait_delegation() {
    let (mgr, _tmp) = make_manager().await;
    let mgr: Arc<dyn AlertStateReader> = Arc::new(mgr);

    mgr.is_snoozed_or_acked("rule-9", "PROJ-9", Utc::now())
        .await
        .unwrap();
}

#[tokio::test]
async fn test_no_entry_returns_false() {
    let (mgr, _tmp) = make_manager().await;
    let result = mgr
        .is_snoozed_or_acked("nonexistent", "PROJ-X", Utc::now())
        .await
        .unwrap();
    assert!(!result);
}
