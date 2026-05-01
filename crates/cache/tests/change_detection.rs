use pmflow_cache::change::{ChangeDetector, ChangeKind, JsonHash};
use serde_json::json;

#[test]
fn change_detector_detects_added() {
    let prev = JsonHash::new(vec![("A".to_string(), json!({"v": 1}))]);
    let now = JsonHash::new(vec![
        ("A".to_string(), json!({"v": 1})),
        ("B".to_string(), json!({"v": 2})),
    ]);

    let prev_snap = prev.current();
    let now_snap = now.current();
    let changes = JsonHash::changed_since(&prev_snap, &now_snap);

    assert!(changes.contains(&ChangeKind::Added("B".to_string())));
    assert!(!changes.contains(&ChangeKind::Added("A".to_string())));
}

#[test]
fn change_detector_detects_removed() {
    let prev = JsonHash::new(vec![
        ("A".to_string(), json!({"v": 1})),
        ("B".to_string(), json!({"v": 2})),
    ]);
    let now = JsonHash::new(vec![("A".to_string(), json!({"v": 1}))]);

    let prev_snap = prev.current();
    let now_snap = now.current();
    let changes = JsonHash::changed_since(&prev_snap, &now_snap);

    assert!(changes.contains(&ChangeKind::Removed("B".to_string())));
}

#[test]
fn change_detector_detects_updated() {
    let prev = JsonHash::new(vec![("A".to_string(), json!({"v": 1}))]);
    let now = JsonHash::new(vec![("A".to_string(), json!({"v": 2}))]);

    let prev_snap = prev.current();
    let now_snap = now.current();
    let changes = JsonHash::changed_since(&prev_snap, &now_snap);

    assert!(changes.contains(&ChangeKind::Updated("A".to_string())));
}

#[test]
fn change_detector_no_changes_when_equal() {
    let rows = vec![
        ("A".to_string(), json!({"v": 1})),
        ("B".to_string(), json!({"v": 2})),
    ];
    let detector = JsonHash::new(rows);
    let snap1 = detector.current();
    let snap2 = detector.current();

    let changes = JsonHash::changed_since(&snap1, &snap2);
    assert!(changes.is_empty());
}

#[test]
fn snapshot_equality() {
    let rows = vec![("X".to_string(), json!(42))];
    let d1 = JsonHash::new(rows.clone());
    let d2 = JsonHash::new(rows);
    assert_eq!(d1.current(), d2.current());
}
