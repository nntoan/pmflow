use std::sync::Arc;

use pmflow_common::secrets::{Credential, MockSecretStore, SecretStore, Service};
use pmflow_tui::doctor::{run_doctor, CheckStatus, DoctorProbes};
use tempfile::TempDir;

struct FakeDoctorProbes {
    bitbucket: CheckStatus,
}

impl FakeDoctorProbes {
    fn bitbucket_ok() -> Self {
        Self {
            bitbucket: CheckStatus::Ok,
        }
    }

    fn bitbucket_fail(reason: &str) -> Self {
        Self {
            bitbucket: CheckStatus::Fail(reason.to_string()),
        }
    }
}

impl DoctorProbes for FakeDoctorProbes {
    fn probe_jira(&self, _base_url: &str, _username: &str, _password: &str) -> CheckStatus {
        CheckStatus::Ok
    }

    fn probe_confluence(&self, _base_url: &str, _token: &str) -> CheckStatus {
        CheckStatus::Ok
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

fn write_config(tmp: &TempDir, bitbucket_present: bool) {
    let config_dir = tmp.path().join(".config/pmflow");
    std::fs::create_dir_all(&config_dir).unwrap();

    let bitbucket = if bitbucket_present {
        r#"
bitbucket:
  base_url: "http://bb.example.com"
  workspace: "myws"
"#
    } else {
        ""
    };

    let yaml = format!(
        r#"
jira:
  base_url: "http://jira.example.com"
confluence:
  base_url: "http://conf.example.com"
{bitbucket}"#
    );
    std::fs::write(config_dir.join("local.yaml"), yaml).unwrap();
}

fn seed_required_non_bitbucket_credentials(store: &MockSecretStore) {
    store
        .set(
            &Service::Jira,
            Credential::new("jira-user".to_string(), "jira-pass".to_string()),
        )
        .unwrap();
    store
        .set(
            &Service::Confluence,
            Credential::new("conf-user".to_string(), "conf-token".to_string()),
        )
        .unwrap();
}

fn seed_bitbucket_credentials(store: &MockSecretStore) {
    store
        .set(
            &Service::Bitbucket,
            Credential::new("bb-user".to_string(), "bb-pass".to_string()),
        )
        .unwrap();
}

fn bitbucket_result(results: &[pmflow_tui::doctor::CheckResult]) -> &CheckStatus {
    &results
        .iter()
        .find(|result| result.name == "BitBucket reachable")
        .expect("BitBucket reachable check exists")
        .status
}

#[test]
fn bitbucket_disabled_when_config_and_keyring_absent() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    seed_required_non_bitbucket_credentials(&store);
    write_config(&tmp, false);

    let results = run_doctor(tmp.path().to_path_buf(), store, &FakeDoctorProbes::bitbucket_ok());

    assert_eq!(bitbucket_result(&results), &CheckStatus::Ok);
    assert_eq!(
        results
            .iter()
            .find(|result| result.name == "BitBucket reachable")
            .unwrap()
            .message
            .as_deref(),
        Some("Bitbucket integration disabled — no config section. Run `pmflow setup bitbucket` to enable.")
    );
}

#[test]
fn bitbucket_warns_on_orphan_keyring_credentials_without_config() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    seed_required_non_bitbucket_credentials(&store);
    seed_bitbucket_credentials(&store);
    write_config(&tmp, false);

    let results = run_doctor(tmp.path().to_path_buf(), store, &FakeDoctorProbes::bitbucket_ok());

    assert_eq!(bitbucket_result(&results), &CheckStatus::Warn);
    assert_eq!(
        results
            .iter()
            .find(|result| result.name == "BitBucket reachable")
            .unwrap()
            .message
            .as_deref(),
        Some("Bitbucket credentials found in keyring but no config section. Remove via `pmflow setup bitbucket --clear` or add config.")
    );
}

#[test]
fn bitbucket_errors_when_configured_but_keyring_credentials_missing() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    seed_required_non_bitbucket_credentials(&store);
    write_config(&tmp, true);

    let results = run_doctor(tmp.path().to_path_buf(), store, &FakeDoctorProbes::bitbucket_ok());

    assert_eq!(
        bitbucket_result(&results),
        &CheckStatus::Fail(
            "Bitbucket configured but credentials missing from keyring. Run `pmflow setup bitbucket`."
                .to_string()
        )
    );
}

#[test]
fn bitbucket_errors_when_configured_credentials_present_but_probe_fails() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    seed_required_non_bitbucket_credentials(&store);
    seed_bitbucket_credentials(&store);
    write_config(&tmp, true);

    let results = run_doctor(
        tmp.path().to_path_buf(),
        store,
        &FakeDoctorProbes::bitbucket_fail("HTTP 401"),
    );

    assert_eq!(
        bitbucket_result(&results),
        &CheckStatus::Fail(
            "Bitbucket configured but probe failed: HTTP 401. Check network/credentials."
                .to_string()
        )
    );
}

#[test]
fn bitbucket_ok_when_configured_credentials_present_and_probe_succeeds() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    seed_required_non_bitbucket_credentials(&store);
    seed_bitbucket_credentials(&store);
    write_config(&tmp, true);

    let results = run_doctor(tmp.path().to_path_buf(), store, &FakeDoctorProbes::bitbucket_ok());

    assert_eq!(bitbucket_result(&results), &CheckStatus::Ok);
    assert_eq!(
        results
            .iter()
            .find(|result| result.name == "BitBucket reachable")
            .unwrap()
            .message
            .as_deref(),
        Some("Bitbucket reachable (probe OK).")
    );
}
