use std::sync::Arc;

use pmflow_common::secrets::{MockSecretStore, SecretStore, Service};
use pmflow_tui::doctor::{run_doctor, CheckStatus, DoctorProbes};
use tempfile::TempDir;

struct MockDoctorProbes {
    jira: CheckStatus,
    confluence: CheckStatus,
    bitbucket: CheckStatus,
}

impl MockDoctorProbes {
    fn all_ok() -> Self {
        Self {
            jira: CheckStatus::Ok,
            confluence: CheckStatus::Ok,
            bitbucket: CheckStatus::Ok,
        }
    }

    fn jira_fail(reason: &str) -> Self {
        Self {
            jira: CheckStatus::Fail(reason.to_string()),
            confluence: CheckStatus::Ok,
            bitbucket: CheckStatus::Ok,
        }
    }
}

impl DoctorProbes for MockDoctorProbes {
    fn probe_jira(&self, _base_url: &str, _username: &str, _password: &str) -> CheckStatus {
        self.jira.clone()
    }

    fn probe_confluence(&self, _base_url: &str, _token: &str) -> CheckStatus {
        self.confluence.clone()
    }

    fn probe_bitbucket(
        &self,
        _base_url: &str,
        _username: &str,
        _app_password: &str,
    ) -> CheckStatus {
        self.bitbucket.clone()
    }
}

fn write_minimal_config(tmp: &TempDir, store: &MockSecretStore) {
    let config_dir = tmp.path().join(".config/pmflow");
    std::fs::create_dir_all(&config_dir).unwrap();
    let yaml = r#"
jira:
  base_url: "http://jira.example.com"
confluence:
  base_url: "http://conf.example.com"
bitbucket:
  base_url: "http://bb.example.com"
  workspace: "myws"
"#;
    std::fs::write(config_dir.join("local.yaml"), yaml).unwrap();

    store
        .set(
            &Service::Jira,
            pmflow_common::secrets::Credential::new("user".to_string(), "pass".to_string()),
        )
        .unwrap();
    store
        .set(
            &Service::Confluence,
            pmflow_common::secrets::Credential::new("pat".to_string(), "token".to_string()),
        )
        .unwrap();
    store
        .set(
            &Service::Bitbucket,
            pmflow_common::secrets::Credential::new("bbuser".to_string(), "bbpass".to_string()),
        )
        .unwrap();
}

#[test]
fn doctor_reports_all_seven_checks() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    write_minimal_config(&tmp, &store);

    let probes = MockDoctorProbes::all_ok();
    let results = run_doctor(tmp.path().to_path_buf(), store, &probes);

    assert_eq!(results.len(), 7, "doctor must report exactly 7 checks");

    let names: Vec<&str> = results.iter().map(|r| r.name).collect();
    assert!(names.contains(&"config parses"), "missing 'config parses'");
    assert!(names.contains(&"keyring jira"), "missing 'keyring jira'");
    assert!(
        names.contains(&"keyring confluence"),
        "missing 'keyring confluence'"
    );
    assert!(
        names.contains(&"keyring bitbucket"),
        "missing 'keyring bitbucket'"
    );
    assert!(
        names.contains(&"JIRA reachable"),
        "missing 'JIRA reachable'"
    );
    assert!(
        names.contains(&"Confluence reachable"),
        "missing 'Confluence reachable'"
    );
    assert!(
        names.contains(&"BitBucket reachable"),
        "missing 'BitBucket reachable'"
    );
}

#[test]
fn doctor_all_green_when_everything_ok() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    write_minimal_config(&tmp, &store);

    let probes = MockDoctorProbes::all_ok();
    let results = run_doctor(tmp.path().to_path_buf(), store, &probes);

    for r in &results {
        assert!(
            r.status.is_ok(),
            "check '{}' should be OK but got: {:?}",
            r.name,
            r.status
        );
    }
}

#[test]
fn doctor_fails_when_jira_unreachable() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    write_minimal_config(&tmp, &store);

    let probes = MockDoctorProbes::jira_fail("connection refused");
    let results = run_doctor(tmp.path().to_path_buf(), store, &probes);

    let jira_check = results.iter().find(|r| r.name == "JIRA reachable").unwrap();
    assert!(
        !jira_check.status.is_ok(),
        "JIRA reachable should be FAIL when probe fails"
    );

    let all_ok = results.iter().all(|r| r.status.is_ok());
    assert!(!all_ok, "not all checks should be OK when JIRA fails");
}

#[test]
fn doctor_fails_when_no_config() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());

    let probes = MockDoctorProbes::all_ok();
    let results = run_doctor(tmp.path().to_path_buf(), store, &probes);

    let config_check = results.iter().find(|r| r.name == "config parses").unwrap();
    assert!(
        !config_check.status.is_ok(),
        "config parses should FAIL when local.yaml missing"
    );
}

#[test]
fn doctor_fails_when_keyring_missing() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());

    let config_dir = tmp.path().join(".config/pmflow");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(
        config_dir.join("local.yaml"),
        "jira:\n  base_url: http://jira.example.com\n",
    )
    .unwrap();

    let probes = MockDoctorProbes::all_ok();
    let results = run_doctor(tmp.path().to_path_buf(), store, &probes);

    let jira_key = results.iter().find(|r| r.name == "keyring jira").unwrap();
    assert!(
        !jira_key.status.is_ok(),
        "keyring jira should FAIL when no entry stored"
    );
}
