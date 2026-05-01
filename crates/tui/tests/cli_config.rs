use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_config_init_writes_file() {
    let dir = tempdir().unwrap();
    let config_path = dir.path().join("pmflow.yaml");

    let mut cmd = Command::cargo_bin("pmflow").unwrap();
    cmd.arg("config")
        .arg("init")
        .arg("--path")
        .arg(&config_path)
        .assert()
        .success();

    assert!(config_path.exists());
    let content = fs::read_to_string(&config_path).unwrap();
    assert!(content.contains("jira:"));
}

#[test]
fn test_config_init_refuses_overwrite_without_force() {
    let dir = tempdir().unwrap();
    let config_path = dir.path().join("pmflow.yaml");
    fs::write(&config_path, "existing content").unwrap();

    let mut cmd = Command::cargo_bin("pmflow").unwrap();
    cmd.arg("config")
        .arg("init")
        .arg("--path")
        .arg(&config_path)
        .assert()
        .failure()
        .stderr(predicate::str::contains("File exists"));
}

#[test]
fn test_config_validate_passes_on_good_fixture() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/good.yaml");
    let mut cmd = Command::cargo_bin("pmflow").unwrap();
    cmd.arg("config")
        .arg("validate")
        .arg("--path")
        .arg(&fixture)
        .assert()
        .success()
        .stdout(predicate::str::contains("Config is valid"));
}

#[test]
fn test_config_validate_fails_on_bad_fixture() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bad.yaml");
    let mut cmd = Command::cargo_bin("pmflow").unwrap();
    cmd.arg("config")
        .arg("validate")
        .arg("--path")
        .arg(&fixture)
        .assert()
        .failure();
}

#[test]
fn test_config_schema_export_contains_properties() {
    let mut cmd = Command::cargo_bin("pmflow").unwrap();
    let assert = cmd.arg("config").arg("schema").assert().success();

    let output = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    // Validate JSON
    let json: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert!(json.get("$schema").is_some());
    assert!(json.get("properties").is_some());
}

#[test]
fn test_config_show_effective_merges_defaults_and_redacts_secrets() {
    let dir = tempdir().unwrap();
    let config_path = dir.path().join("pmflow.yaml");

    fs::write(
        &config_path,
        "jira:\n  base_url: \"https://test.atlassian.net\"\n  api_token: \"secret123\"\n",
    )
    .unwrap();

    let mut cmd = Command::cargo_bin("pmflow").unwrap();
    let assert = cmd
        .arg("config")
        .arg("show")
        .arg("--effective")
        .env("PMFLOW_SHARED_CONFIG", &config_path)
        .assert()
        .success();

    let output = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(output.contains("base_url: https://test.atlassian.net"));
    assert!(
        output.contains("api_token: '***'")
            || output.contains("api_token: \"***\"")
            || output.contains("api_token: ***")
    );
    assert!(!output.contains("secret123"));

    // Check if defaults are present
    assert!(output.contains("logging:"));
    assert!(output.contains("level: info"));
}
