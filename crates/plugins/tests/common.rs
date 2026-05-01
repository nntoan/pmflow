#![allow(dead_code)]

use std::path::Path;

use chrono::TimeZone;
use pmflow_domain::{Issue, IssueStatus, IssueType, Timestamp};
use pmflow_plugins::{PluginHost, PluginPaths};
use tempfile::TempDir;

pub fn utc(y: i32, mo: u32, d: u32) -> Timestamp {
    chrono::Utc.with_ymd_and_hms(y, mo, d, 0, 0, 0).unwrap()
}

pub fn sample_issue() -> Issue {
    Issue {
        key: "PROJ-123".parse().unwrap(),
        project_key: "PROJ".to_owned(),
        summary: "Fix the thing".to_owned(),
        status: IssueStatus::InProgress,
        issue_type: IssueType::Bug,
        priority: None,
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

pub fn plugin_dir() -> TempDir {
    tempfile::tempdir().unwrap()
}

pub fn write_plugin(dir: &TempDir, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, body).unwrap();
    path
}

pub fn host_for_dir(dir: &Path) -> PluginHost {
    let mut host = PluginHost::empty();
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        if entry.path().extension().and_then(|ext| ext.to_str()) == Some("lua") {
            host.reload_file(&entry.path()).unwrap();
        }
    }
    host
}

pub fn discover_host_for_dir(dir: &Path) -> PluginHost {
    PluginHost::discover(PluginPaths {
        paths: vec![dir.to_path_buf()],
    })
    .unwrap()
}
