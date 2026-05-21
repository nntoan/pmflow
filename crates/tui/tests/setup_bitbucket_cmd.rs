//! Wave 4: `pmflow setup bitbucket` subcommand — pure function tests.
//!
//! Exercises `run_setup_bitbucket()`, the pure orchestration entry point invoked
//! by the `pmflow setup bitbucket [--clear]` CLI. The interactive wrapper that
//! reads stdin is not tested here; instead we pass `BitbucketSetupAction`
//! directly so probes and the secret store are mockable.

use std::sync::Arc;

use pmflow_common::secrets::{Credential, MockSecretStore, SecretString, SecretStore, Service};
use pmflow_tui::setup::{
    run_setup_bitbucket, BitbucketSetupAction, BitbucketSetupInput, ProbeResult, WizardProbes,
};
use tempfile::TempDir;

// ─── Probe doubles ────────────────────────────────────────────────────────────

struct OkProbes;
impl WizardProbes for OkProbes {
    fn probe_jira(&self, _: &str, _: &str, _: &str) -> ProbeResult {
        ProbeResult::Ok
    }
    fn probe_confluence(&self, _: &str, _: &str) -> ProbeResult {
        ProbeResult::Ok
    }
    fn probe_bitbucket(&self, _: &str, _: &str, _: &str) -> ProbeResult {
        ProbeResult::Ok
    }
    fn probe_tempo(&self, _: &str, _: &str, _: &str) -> ProbeResult {
        ProbeResult::Ok
    }
}

struct AuthFailProbes;
impl WizardProbes for AuthFailProbes {
    fn probe_jira(&self, _: &str, _: &str, _: &str) -> ProbeResult {
        ProbeResult::Ok
    }
    fn probe_confluence(&self, _: &str, _: &str) -> ProbeResult {
        ProbeResult::Ok
    }
    fn probe_bitbucket(&self, _: &str, _: &str, _: &str) -> ProbeResult {
        ProbeResult::AuthFailed
    }
    fn probe_tempo(&self, _: &str, _: &str, _: &str) -> ProbeResult {
        ProbeResult::Ok
    }
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

/// Seed a `local.yaml` lacking the `bitbucket:` block but with other sections.
/// We assert that Add merges in `bitbucket:` while preserving these sections.
fn seed_yaml_without_bitbucket(home: &std::path::Path) {
    let dir = home.join(".config").join("pmflow");
    std::fs::create_dir_all(&dir).unwrap();
    let yaml = "\
jira:
  base_url: https://jira.example.com
confluence:
  base_url: https://conf.example.com
llm:
  provider: ollama
  base_url: http://localhost:11434
  model: llama3
tempo:
  available: false
";
    std::fs::write(dir.join("local.yaml"), yaml).unwrap();
}

/// Seed a `local.yaml` with a pre-existing `bitbucket:` block (for clear test).
fn seed_yaml_with_bitbucket(home: &std::path::Path) {
    let dir = home.join(".config").join("pmflow");
    std::fs::create_dir_all(&dir).unwrap();
    let yaml = "\
jira:
  base_url: https://jira.example.com
confluence:
  base_url: https://conf.example.com
bitbucket:
  base_url: https://api.bitbucket.org
  workspace: oldspace
llm:
  provider: ollama
  base_url: http://localhost:11434
  model: llama3
tempo:
  available: false
";
    std::fs::write(dir.join("local.yaml"), yaml).unwrap();
}

fn read_yaml(home: &std::path::Path) -> serde_yaml::Value {
    let s = std::fs::read_to_string(home.join(".config/pmflow/local.yaml")).unwrap();
    serde_yaml::from_str(&s).unwrap()
}

// ─── Add branch ───────────────────────────────────────────────────────────────

#[test]
fn add_merges_bitbucket_block_and_stores_keyring() {
    let tmp = TempDir::new().unwrap();
    seed_yaml_without_bitbucket(tmp.path());

    let store: Arc<dyn SecretStore> = Arc::new(MockSecretStore::new());
    let probes = OkProbes;

    run_setup_bitbucket(
        tmp.path().to_path_buf(),
        BitbucketSetupAction::Add(BitbucketSetupInput {
            base_url: "https://api.bitbucket.org".to_string(),
            workspace: "myws".to_string(),
            username: "bbuser".to_string(),
            app_password: SecretString::from("bbpass".to_string()),
        }),
        &probes,
        store.clone(),
    )
    .unwrap();

    // bitbucket: block present
    let yaml = read_yaml(tmp.path());
    let bb = yaml.get("bitbucket").expect("bitbucket: must be merged in");
    // URL is normalised through `url::Url`, which appends a trailing slash on bare hosts.
    let stored_url = bb.get("base_url").and_then(|v| v.as_str()).unwrap();
    assert!(
        stored_url.starts_with("https://api.bitbucket.org"),
        "expected normalised base_url, got {stored_url}"
    );
    assert_eq!(bb.get("workspace").and_then(|v| v.as_str()), Some("myws"));

    // Other top-level sections preserved
    assert!(yaml.get("jira").is_some(), "jira section preserved");
    assert!(yaml.get("confluence").is_some(), "confluence preserved");
    assert!(yaml.get("llm").is_some(), "llm preserved");
    assert!(yaml.get("tempo").is_some(), "tempo preserved");

    // Keyring populated
    assert!(store.exists(&Service::Bitbucket));
    let cred = store.get(&Service::Bitbucket).unwrap();
    assert_eq!(cred.username, "bbuser");
}

#[test]
fn add_with_auth_failure_does_not_write_yaml_or_keyring() {
    let tmp = TempDir::new().unwrap();
    seed_yaml_without_bitbucket(tmp.path());

    let store: Arc<dyn SecretStore> = Arc::new(MockSecretStore::new());
    let probes = AuthFailProbes;

    let err = run_setup_bitbucket(
        tmp.path().to_path_buf(),
        BitbucketSetupAction::Add(BitbucketSetupInput {
            base_url: "https://api.bitbucket.org".to_string(),
            workspace: "myws".to_string(),
            username: "bbuser".to_string(),
            app_password: SecretString::from("wrong".to_string()),
        }),
        &probes,
        store.clone(),
    )
    .unwrap_err();

    let msg = format!("{err}");
    assert!(
        msg.to_lowercase().contains("auth") || msg.to_lowercase().contains("bitbucket"),
        "expected auth/bitbucket error, got: {msg}"
    );

    // YAML untouched: no bitbucket block
    let yaml = read_yaml(tmp.path());
    assert!(yaml.get("bitbucket").is_none(), "no bitbucket on failure");

    // Keyring untouched
    assert!(!store.exists(&Service::Bitbucket));
}

// ─── Clear branch ─────────────────────────────────────────────────────────────

#[test]
fn clear_removes_bitbucket_block_and_keyring() {
    let tmp = TempDir::new().unwrap();
    seed_yaml_with_bitbucket(tmp.path());

    let store: Arc<dyn SecretStore> = Arc::new(MockSecretStore::new());
    store
        .set(
            &Service::Bitbucket,
            Credential::new("bbuser".to_string(), "bbpass".to_string()),
        )
        .unwrap();

    run_setup_bitbucket(
        tmp.path().to_path_buf(),
        BitbucketSetupAction::Clear,
        &OkProbes,
        store.clone(),
    )
    .unwrap();

    let yaml = read_yaml(tmp.path());
    assert!(yaml.get("bitbucket").is_none(), "bitbucket block removed");
    // Siblings preserved
    assert!(yaml.get("jira").is_some());
    assert!(yaml.get("confluence").is_some());
    assert!(yaml.get("llm").is_some());
    assert!(yaml.get("tempo").is_some());

    // Keyring cleared
    assert!(!store.exists(&Service::Bitbucket));
}

#[test]
fn clear_is_idempotent_when_block_absent() {
    let tmp = TempDir::new().unwrap();
    seed_yaml_without_bitbucket(tmp.path());

    let store: Arc<dyn SecretStore> = Arc::new(MockSecretStore::new());
    // No keyring seeded.

    // Must not error when nothing to clear.
    run_setup_bitbucket(
        tmp.path().to_path_buf(),
        BitbucketSetupAction::Clear,
        &OkProbes,
        store.clone(),
    )
    .unwrap();

    let yaml = read_yaml(tmp.path());
    assert!(yaml.get("bitbucket").is_none());
    assert!(yaml.get("jira").is_some());
    assert!(!store.exists(&Service::Bitbucket));
}
