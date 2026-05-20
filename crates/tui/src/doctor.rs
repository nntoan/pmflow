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
    results.push(CheckResult {
        name: "config parses",
        status: config_parse_status,
    });

    results.push(CheckResult {
        name: "keyring jira",
        status: if secret_store.exists(&Service::Jira) {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail("no keyring entry for pmflow.jira".to_string())
        },
    });

    results.push(CheckResult {
        name: "keyring confluence",
        status: if secret_store.exists(&Service::Confluence) {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail("no keyring entry for pmflow.confluence".to_string())
        },
    });

    results.push(CheckResult {
        name: "keyring bitbucket",
        status: if secret_store.exists(&Service::Bitbucket) {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail("no keyring entry for pmflow.bitbucket".to_string())
        },
    });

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

            let bb_status = match (&cfg.bitbucket, bb_cred) {
                (Some(bitbucket), Ok(c)) => probes.probe_bitbucket(
                    &bitbucket.base_url,
                    &c.username,
                    c.secret().expose_secret(),
                ),
                (None, _) => CheckStatus::Ok,
                (_, Err(e)) => CheckStatus::Fail(format!("no credential: {e}")),
            };

            (jira_status, conf_status, bb_status)
        } else {
            let msg = "config not parseable".to_string();
            (
                CheckStatus::Fail(msg.clone()),
                CheckStatus::Fail(msg.clone()),
                CheckStatus::Fail(msg),
            )
        }
    } else {
        let msg = "local.yaml missing".to_string();
        (
            CheckStatus::Fail(msg.clone()),
            CheckStatus::Fail(msg.clone()),
            CheckStatus::Fail(msg),
        )
    };

    results.push(CheckResult {
        name: "JIRA reachable",
        status: jira_reach,
    });
    results.push(CheckResult {
        name: "Confluence reachable",
        status: conf_reach,
    });
    results.push(CheckResult {
        name: "BitBucket reachable",
        status: bb_reach,
    });

    results
}

pub fn print_doctor_table(results: &[CheckResult]) {
    println!("{:<25} Status", "Check");
    println!("{}", "─".repeat(45));
    for r in results {
        let (icon, detail) = match &r.status {
            CheckStatus::Ok => ("✓ OK  ".to_string(), String::new()),
            CheckStatus::Fail(msg) => ("✗ FAIL".to_string(), format!(" — {msg}")),
        };
        println!("{:<25} {}{}", r.name, icon, detail);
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
