use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use pmflow_common::secrets::{MockSecretStore, SecretStore, Service};
use pmflow_tui::setup::{run_wizard, LlmProvider, ProbeResult, WizardInput, WizardProbes};
use tempfile::TempDir;

#[derive(Default)]
struct CountingProbes {
    bitbucket_calls: AtomicUsize,
}

impl WizardProbes for CountingProbes {
    fn probe_jira(&self, _base_url: &str, _username: &str, _password: &str) -> ProbeResult {
        ProbeResult::Ok
    }

    fn probe_confluence(&self, _base_url: &str, _token: &str) -> ProbeResult {
        ProbeResult::Ok
    }

    fn probe_bitbucket(
        &self,
        _base_url: &str,
        _username: &str,
        _app_password: &str,
    ) -> ProbeResult {
        self.bitbucket_calls.fetch_add(1, Ordering::SeqCst);
        ProbeResult::Ok
    }

    fn probe_tempo(&self, _jira_base_url: &str, _username: &str, _password: &str) -> ProbeResult {
        ProbeResult::Ok
    }
}

#[test]
fn test_wizard_skip_prompt_yields_none_config() {
    let tmp = TempDir::new().unwrap();
    let store = Arc::new(MockSecretStore::new());
    let probes = CountingProbes::default();

    let cfg = run_wizard(
        WizardInput {
            jira_base_url: "http://localhost:8080".to_string(),
            jira_username: "pmuser".to_string(),
            jira_password: "pmpass".to_string(),
            confluence_base_url: "http://localhost:8081".to_string(),
            confluence_token: "conftoken".to_string(),
            configure_bitbucket: false,
            bitbucket_base_url: "http://localhost:8082".to_string(),
            bitbucket_workspace: "myworkspace".to_string(),
            bitbucket_username: "bbuser".to_string(),
            bitbucket_app_password: "bbpass".to_string(),
            llm_provider: LlmProvider::Ollama,
            llm_base_url: "http://localhost:11434".to_string(),
            llm_model: "llama3".to_string(),
            llm_api_key: None,
        },
        &probes,
        store.clone(),
        tmp.path().to_path_buf(),
    )
    .unwrap();

    assert!(cfg.bitbucket.is_none());
    assert_eq!(probes.bitbucket_calls.load(Ordering::SeqCst), 0);
    assert!(!store.exists(&Service::Bitbucket));

    let content = std::fs::read_to_string(tmp.path().join(".config/pmflow/local.yaml")).unwrap();
    assert!(
        !content.contains("bitbucket:"),
        "skip must not write a bitbucket block:\n{content}"
    );
}
