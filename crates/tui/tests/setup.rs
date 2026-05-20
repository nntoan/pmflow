use std::sync::Arc;

use pmflow_common::secrets::{MockSecretStore, SecretStore, Service};
use pmflow_tui::setup::{run_wizard, LlmProvider, ProbeResult, WizardInput, WizardProbes};
use tempfile::TempDir;

struct MockProbes {
    jira: ProbeResult,
    confluence: ProbeResult,
    bitbucket: ProbeResult,
    tempo: ProbeResult,
}

impl MockProbes {
    fn all_ok() -> Self {
        Self {
            jira: ProbeResult::Ok,
            confluence: ProbeResult::Ok,
            bitbucket: ProbeResult::Ok,
            tempo: ProbeResult::Ok,
        }
    }

    fn jira_unreachable(reason: &str) -> Self {
        Self {
            jira: ProbeResult::Unreachable(reason.to_string()),
            confluence: ProbeResult::Ok,
            bitbucket: ProbeResult::Ok,
            tempo: ProbeResult::Ok,
        }
    }
}

impl WizardProbes for MockProbes {
    fn probe_jira(&self, _base_url: &str, _username: &str, _password: &str) -> ProbeResult {
        self.jira.clone()
    }

    fn probe_confluence(&self, _base_url: &str, _token: &str) -> ProbeResult {
        self.confluence.clone()
    }

    fn probe_bitbucket(
        &self,
        _base_url: &str,
        _username: &str,
        _app_password: &str,
    ) -> ProbeResult {
        self.bitbucket.clone()
    }

    fn probe_tempo(&self, _jira_base_url: &str, _username: &str, _password: &str) -> ProbeResult {
        self.tempo.clone()
    }
}

fn make_input() -> WizardInput {
    WizardInput {
        jira_base_url: "http://localhost:8080".to_string(),
        jira_username: "pmuser".to_string(),
        jira_password: "pmpass".to_string(),
        confluence_base_url: "http://localhost:8081".to_string(),
        confluence_token: "conftoken".to_string(),
        configure_bitbucket: true,
        bitbucket_base_url: "http://localhost:8082".to_string(),
        bitbucket_workspace: "myworkspace".to_string(),
        bitbucket_username: "bbuser".to_string(),
        bitbucket_app_password: "bbpass".to_string(),
        llm_provider: LlmProvider::Ollama,
        llm_base_url: "http://localhost:11434".to_string(),
        llm_model: "llama3".to_string(),
        llm_api_key: None,
    }
}

#[test]
fn wizard_happy_path_writes_config_and_keyring() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    let probes = MockProbes::all_ok();

    let result = run_wizard(
        make_input(),
        &probes,
        store.clone(),
        tmp.path().to_path_buf(),
    );
    assert!(result.is_ok(), "wizard should succeed: {:?}", result.err());

    let local_yaml = tmp.path().join(".config/pmflow/local.yaml");
    assert!(local_yaml.exists(), "local.yaml should be written");

    let content = std::fs::read_to_string(&local_yaml).unwrap();
    assert!(
        !content.contains("password") && !content.contains("token") && !content.contains("secret"),
        "local.yaml must not contain credentials, got:\n{content}"
    );

    assert!(
        store.exists(&Service::Jira),
        "jira keyring entry should exist"
    );
    assert!(
        store.exists(&Service::Confluence),
        "confluence keyring entry should exist"
    );
    assert!(
        store.exists(&Service::Bitbucket),
        "bitbucket keyring entry should exist"
    );
}

#[test]
fn wizard_rejects_unreachable_jira() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    let probes = MockProbes::jira_unreachable("connection refused");

    let result = run_wizard(
        make_input(),
        &probes,
        store.clone(),
        tmp.path().to_path_buf(),
    );
    assert!(result.is_err(), "wizard should fail when JIRA unreachable");

    let err = result.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("JIRA unreachable") || msg.contains("Could not reach JIRA"),
        "error should mention JIRA: {msg}"
    );

    assert!(
        !store.exists(&Service::Jira),
        "no keyring entry should be created when JIRA unreachable"
    );
}

#[test]
fn wizard_keyring_entries_have_correct_service_names() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    let probes = MockProbes::all_ok();

    run_wizard(
        make_input(),
        &probes,
        store.clone(),
        tmp.path().to_path_buf(),
    )
    .unwrap();

    let jira_cred = store.get(&Service::Jira).unwrap();
    assert_eq!(jira_cred.username, "pmuser");

    let conf_cred = store.get(&Service::Confluence).unwrap();
    assert_eq!(conf_cred.username, "pat");

    let bb_cred = store.get(&Service::Bitbucket).unwrap();
    assert_eq!(bb_cred.username, "bbuser");
}

#[test]
fn wizard_no_credentials_in_yaml() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    let probes = MockProbes::all_ok();

    run_wizard(
        make_input(),
        &probes,
        store.clone(),
        tmp.path().to_path_buf(),
    )
    .unwrap();

    let content = std::fs::read_to_string(tmp.path().join(".config/pmflow/local.yaml")).unwrap();

    for forbidden in &["pmpass", "conftoken", "bbpass"] {
        assert!(
            !content.contains(forbidden),
            "local.yaml must not contain secret '{forbidden}'"
        );
    }
}

#[test]
fn wizard_invalid_url_returns_error() {
    let result = pmflow_tui::setup::validate_url("not-a-url");
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("not a valid URL") || msg.contains("InvalidUrl") || msg.contains("not-a-url")
    );
}

#[test]
fn wizard_tempo_available_flag_written() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    let probes = MockProbes::all_ok();

    let cfg = run_wizard(make_input(), &probes, store, tmp.path().to_path_buf()).unwrap();
    assert!(
        cfg.tempo.available,
        "tempo should be available when probe returns Ok"
    );

    let content = std::fs::read_to_string(tmp.path().join(".config/pmflow/local.yaml")).unwrap();
    assert!(
        content.contains("available: true"),
        "local.yaml should have tempo.available: true"
    );
}
