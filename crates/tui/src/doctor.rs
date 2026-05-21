//! Doctor diagnostics — 7-check health table.
//!
//! NOTE: This module runs before TUI initialisation; stdout/stderr output is intentional.

use std::path::PathBuf;
use std::sync::Arc;

use pmflow_common::secrets::{ExposeSecret, SecretStore, Service};

use crate::sync_probe::block_on_isolated;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail(String),
}

impl CheckStatus {
    pub fn is_ok(&self) -> bool {
        matches!(self, CheckStatus::Ok)
    }
}

#[derive(Debug, Clone)]
pub struct CheckResult {
    pub name: &'static str,
    pub status: CheckStatus,
    pub message: Option<String>,
}

impl CheckResult {
    fn new(name: &'static str, status: CheckStatus) -> Self {
        Self {
            name,
            status,
            message: None,
        }
    }

    fn with_message(name: &'static str, status: CheckStatus, message: impl Into<String>) -> Self {
        Self {
            name,
            status,
            message: Some(message.into()),
        }
    }
}

pub trait DoctorProbes: Send + Sync {
    fn probe_jira(&self, base_url: &str, username: &str, password: &str) -> CheckStatus;
    fn probe_confluence(&self, base_url: &str, token: &str) -> CheckStatus;
    fn probe_bitbucket(&self, base_url: &str, username: &str, app_password: &str) -> CheckStatus;
}

pub struct RealDoctorProbes;

impl DoctorProbes for RealDoctorProbes {
    fn probe_jira(&self, base_url: &str, username: &str, password: &str) -> CheckStatus {
        let url = format!("{}/rest/api/2/myself", base_url.trim_end_matches('/'));
        let creds = crate::setup::encode_basic(username, password);
        // INVARIANT: doctor runs under `#[tokio::main]`; building a tokio
        // runtime on the current thread would panic ("Cannot start a runtime
        // from within a runtime"). `block_on_isolated` drives the future on a
        // dedicated OS thread to escape the outer reactor.
        block_on_isolated(move || {
            Box::new(Box::pin(async move {
                let client = pmflow_common::http::ReadOnlyHttpClient::new();
                let mut headers = reqwest::header::HeaderMap::new();
                if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Basic {creds}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, v);
                }
                match client.get(&url, headers).await {
                    Ok(resp) if resp.status().is_success() => CheckStatus::Ok,
                    Ok(resp) => CheckStatus::Fail(format!("HTTP {}", resp.status())),
                    Err(e) => CheckStatus::Fail(e.to_string()),
                }
            }))
        })
    }

    fn probe_confluence(&self, base_url: &str, token: &str) -> CheckStatus {
        let url = format!("{}/rest/api/space?limit=1", base_url.trim_end_matches('/'));
        let token = token.to_string();
        // See `probe_jira` for nested-runtime rationale.
        block_on_isolated(move || {
            Box::new(Box::pin(async move {
                let client = pmflow_common::http::ReadOnlyHttpClient::new();
                let mut headers = reqwest::header::HeaderMap::new();
                if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, v);
                }
                match client.get(&url, headers).await {
                    Ok(resp) if resp.status().is_success() => CheckStatus::Ok,
                    Ok(resp) => CheckStatus::Fail(format!("HTTP {}", resp.status())),
                    Err(e) => CheckStatus::Fail(e.to_string()),
                }
            }))
        })
    }

    fn probe_bitbucket(&self, base_url: &str, username: &str, app_password: &str) -> CheckStatus {
        let url = format!("{}/2.0/user", base_url.trim_end_matches('/'));
        let creds = crate::setup::encode_basic(username, app_password);
        // See `probe_jira` for nested-runtime rationale.
        block_on_isolated(move || {
            Box::new(Box::pin(async move {
                let client = pmflow_common::http::ReadOnlyHttpClient::new();
                let mut headers = reqwest::header::HeaderMap::new();
                if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Basic {creds}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, v);
                }
                match client.get(&url, headers).await {
                    Ok(resp) if resp.status().is_success() => CheckStatus::Ok,
                    Ok(resp) => CheckStatus::Fail(format!("HTTP {}", resp.status())),
                    Err(e) => CheckStatus::Fail(e.to_string()),
                }
            }))
        })
    }
}

pub fn run_doctor(
    home_dir: PathBuf,
    secret_store: Arc<dyn SecretStore>,
    probes: &dyn DoctorProbes,
) -> Vec<CheckResult> {
    let mut results = Vec::with_capacity(7);

    let local_yaml_path = home_dir.join(".config").join("pmflow").join("local.yaml");
    let loaded_config = std::fs::read_to_string(&local_yaml_path)
        .ok()
        .and_then(|content| pmflow_common::config::load_config_from_str(&content).ok());
    let config_parse_status = if local_yaml_path.exists() {
        match std::fs::read_to_string(&local_yaml_path) {
            Ok(content) => match pmflow_common::config::load_config_from_str(&content) {
                Ok(_) => CheckStatus::Ok,
                Err(e) => CheckStatus::Fail(format!("parse error: {e}")),
            },
            Err(e) => CheckStatus::Fail(format!("read error: {e}")),
        }
    } else {
        CheckStatus::Fail("local.yaml not found".to_string())
    };
    results.push(CheckResult::new("config parses", config_parse_status));

    results.push(CheckResult::new(
        "keyring jira",
        if secret_store.exists(&Service::Jira) {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail("no keyring entry for pmflow.jira".to_string())
        },
    ));

    results.push(CheckResult::new(
        "keyring confluence",
        if secret_store.exists(&Service::Confluence) {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail("no keyring entry for pmflow.confluence".to_string())
        },
    ));

    let bitbucket_config_present = loaded_config
        .as_ref()
        .and_then(|config| config.bitbucket.as_ref())
        .is_some();
    let bitbucket_creds_present = secret_store.exists(&Service::Bitbucket);

    results.push(bitbucket_keyring_result(
        bitbucket_config_present,
        bitbucket_creds_present,
    ));

    let (jira_reach, conf_reach, bb_reach) = if let Ok(content) =
        std::fs::read_to_string(&local_yaml_path)
    {
        if let Ok(cfg) = pmflow_common::config::load_config_from_str(&content) {
            let jira_cred = secret_store.get(&Service::Jira);
            let conf_cred = secret_store.get(&Service::Confluence);
            let bb_cred = secret_store.get(&Service::Bitbucket);

            let jira_status = match jira_cred {
                Ok(c) => {
                    probes.probe_jira(&cfg.jira.base_url, &c.username, c.secret().expose_secret())
                }
                Err(e) => CheckStatus::Fail(format!("no credential: {e}")),
            };

            let conf_status = match conf_cred {
                Ok(c) => {
                    probes.probe_confluence(&cfg.confluence.base_url, c.secret().expose_secret())
                }
                Err(e) => CheckStatus::Fail(format!("no credential: {e}")),
            };

            let bb_status = bitbucket_reachable_status(&cfg.bitbucket, bb_cred.ok(), probes);

            (jira_status, conf_status, bb_status)
        } else {
            let msg = "config not parseable".to_string();
            (
                CheckStatus::Fail(msg.clone()),
                CheckStatus::Fail(msg.clone()),
                CheckResult::new("BitBucket reachable", CheckStatus::Fail(msg)),
            )
        }
    } else {
        let msg = "local.yaml missing".to_string();
        (
            CheckStatus::Fail(msg.clone()),
            CheckStatus::Fail(msg.clone()),
            CheckResult::new("BitBucket reachable", CheckStatus::Fail(msg)),
        )
    };

    results.push(CheckResult::new("JIRA reachable", jira_reach));
    results.push(CheckResult::new("Confluence reachable", conf_reach));
    results.push(bb_reach);

    results
}

fn bitbucket_keyring_result(config_present: bool, creds_present: bool) -> CheckResult {
    match (config_present, creds_present) {
        (false, false) => CheckResult::with_message(
            "keyring bitbucket",
            CheckStatus::Ok,
            "Bitbucket integration disabled — no config section. Run `pmflow setup bitbucket` to enable.",
        ),
        (false, true) => CheckResult::with_message(
            "keyring bitbucket",
            CheckStatus::Warn,
            "Bitbucket credentials found in keyring but no config section. Remove via `pmflow setup bitbucket --clear` or add config.",
        ),
        (true, false) => CheckResult::with_message(
            "keyring bitbucket",
            CheckStatus::Fail(
                "Bitbucket configured but credentials missing from keyring. Run `pmflow setup bitbucket`.".to_string(),
            ),
            "Bitbucket configured but credentials missing from keyring. Run `pmflow setup bitbucket`.",
        ),
        (true, true) => CheckResult::new("keyring bitbucket", CheckStatus::Ok),
    }
}

fn bitbucket_reachable_status(
    bitbucket: &Option<pmflow_common::config::BitbucketConfig>,
    credential: Option<pmflow_common::secrets::Credential>,
    probes: &dyn DoctorProbes,
) -> CheckResult {
    match (bitbucket, credential) {
        (None, None) => CheckResult::with_message(
            "BitBucket reachable",
            CheckStatus::Ok,
            "Bitbucket integration disabled — no config section. Run `pmflow setup bitbucket` to enable.",
        ),
        (None, Some(_)) => CheckResult::with_message(
            "BitBucket reachable",
            CheckStatus::Warn,
            "Bitbucket credentials found in keyring but no config section. Remove via `pmflow setup bitbucket --clear` or add config.",
        ),
        (Some(_), None) => CheckResult::with_message(
            "BitBucket reachable",
            CheckStatus::Fail(
                "Bitbucket configured but credentials missing from keyring. Run `pmflow setup bitbucket`.".to_string(),
            ),
            "Bitbucket configured but credentials missing from keyring. Run `pmflow setup bitbucket`.",
        ),
        (Some(bitbucket), Some(credential)) => {
            match probes.probe_bitbucket(
                &bitbucket.base_url,
                &credential.username,
                credential.secret().expose_secret(),
            ) {
                CheckStatus::Ok => CheckResult::with_message(
                    "BitBucket reachable",
                    CheckStatus::Ok,
                    "Bitbucket reachable (probe OK).",
                ),
                CheckStatus::Warn => CheckResult::with_message(
                    "BitBucket reachable",
                    CheckStatus::Warn,
                    "Bitbucket configured but probe returned a warning. Check network/credentials.",
                ),
                CheckStatus::Fail(reason) => {
                    let message = format!(
                        "Bitbucket configured but probe failed: {reason}. Check network/credentials."
                    );
                    CheckResult::with_message(
                        "BitBucket reachable",
                        CheckStatus::Fail(message.clone()),
                        message,
                    )
                }
            }
        }
    }
}

pub fn print_doctor_table(results: &[CheckResult]) {
    println!("{:<25} Status", "Check");
    println!("{}", "─".repeat(45));
    for r in results {
        let (icon, status_detail) = match &r.status {
            CheckStatus::Ok => ("✓ OK  ".to_string(), String::new()),
            CheckStatus::Warn => ("⚠ WARN".to_string(), String::new()),
            CheckStatus::Fail(msg) => ("✗ FAIL".to_string(), format!(" — {msg}")),
        };
        let message_detail = r
            .message
            .as_ref()
            .filter(|message| !status_detail.contains(message.as_str()))
            .map(|message| format!(" — {message}"))
            .unwrap_or_default();
        println!("{:<25} {}{}{}", r.name, icon, status_detail, message_detail);
    }
}

pub fn run_doctor_interactive(home_dir: PathBuf) -> anyhow::Result<bool> {
    let store = Arc::new(pmflow_common::secrets::KeyringStore::new());
    let probes = RealDoctorProbes;
    let results = run_doctor(home_dir, store, &probes);
    print_doctor_table(&results);
    let all_ok = results.iter().all(|r| r.status.is_ok());
    Ok(all_ok)
}
