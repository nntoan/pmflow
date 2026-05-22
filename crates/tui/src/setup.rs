//! Setup wizard state machine and HTTP probe trait.
//!
//! NOTE: This module runs before TUI initialisation; stdout/stderr output is intentional.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use url::Url;

use pmflow_common::secrets::{
    Credential, ExposeSecret, SecretStore, SecretStoreError, SecretString, Service,
};

use crate::sync_probe::block_on_isolated;

// ─── Probe trait (mockable) ───────────────────────────────────────────────────

/// Result of probing a single service endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeResult {
    Ok,
    Unreachable(String),
    AuthFailed,
}

/// Abstraction over HTTP probes so tests can inject a mock.
pub trait WizardProbes: Send + Sync {
    fn probe_jira(&self, base_url: &str, username: &str, password: &str) -> ProbeResult;
    fn probe_confluence(&self, base_url: &str, token: &str) -> ProbeResult;
    fn probe_bitbucket(&self, base_url: &str, username: &str, app_password: &str) -> ProbeResult;
    fn probe_tempo(&self, jira_base_url: &str, username: &str, password: &str) -> ProbeResult;
}

/// Production implementation using `ReadOnlyHttpClient`.
pub struct RealProbes;

impl WizardProbes for RealProbes {
    fn probe_jira(&self, base_url: &str, username: &str, password: &str) -> ProbeResult {
        let url = format!("{}/rest/api/2/myself", base_url.trim_end_matches('/'));
        let creds = base64_encode(&format!("{username}:{password}"));
        block_on_isolated(move || {
            Box::new(Box::pin(async move {
                let client = pmflow_common::http::ReadOnlyHttpClient::new();
                let mut headers = reqwest::header::HeaderMap::new();
                if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Basic {creds}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, v);
                }
                match client.get(&url, headers).await {
                    Ok(resp) if resp.status().is_success() => ProbeResult::Ok,
                    Ok(resp) if resp.status() == 401 => ProbeResult::AuthFailed,
                    Ok(resp) => ProbeResult::Unreachable(format!("HTTP {}", resp.status())),
                    Err(e) => ProbeResult::Unreachable(e.to_string()),
                }
            }))
        })
    }

    fn probe_confluence(&self, base_url: &str, token: &str) -> ProbeResult {
        let url = format!("{}/rest/api/space?limit=1", base_url.trim_end_matches('/'));
        let token = token.to_string();
        block_on_isolated(move || {
            Box::new(Box::pin(async move {
                let client = pmflow_common::http::ReadOnlyHttpClient::new();
                let mut headers = reqwest::header::HeaderMap::new();
                if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, v);
                }
                match client.get(&url, headers).await {
                    Ok(resp) if resp.status().is_success() => ProbeResult::Ok,
                    Ok(resp) if resp.status() == 401 => ProbeResult::AuthFailed,
                    Ok(resp) => ProbeResult::Unreachable(format!("HTTP {}", resp.status())),
                    Err(e) => ProbeResult::Unreachable(e.to_string()),
                }
            }))
        })
    }

    fn probe_bitbucket(&self, base_url: &str, username: &str, app_password: &str) -> ProbeResult {
        let url = format!("{}/2.0/user", base_url.trim_end_matches('/'));
        let creds = base64_encode(&format!("{username}:{app_password}"));
        block_on_isolated(move || {
            Box::new(Box::pin(async move {
                let client = pmflow_common::http::ReadOnlyHttpClient::new();
                let mut headers = reqwest::header::HeaderMap::new();
                if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Basic {creds}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, v);
                }
                match client.get(&url, headers).await {
                    Ok(resp) if resp.status().is_success() => ProbeResult::Ok,
                    Ok(resp) if resp.status() == 401 => ProbeResult::AuthFailed,
                    Ok(resp) => ProbeResult::Unreachable(format!("HTTP {}", resp.status())),
                    Err(e) => ProbeResult::Unreachable(e.to_string()),
                }
            }))
        })
    }

    fn probe_tempo(&self, jira_base_url: &str, username: &str, password: &str) -> ProbeResult {
        let url = format!(
            "{}/rest/tempo-timesheets/4/worklogs?from=2025-01-01&to=2025-01-02&limit=1",
            jira_base_url.trim_end_matches('/')
        );
        let creds = base64_encode(&format!("{username}:{password}"));
        block_on_isolated(move || {
            Box::new(Box::pin(async move {
                let client = pmflow_common::http::ReadOnlyHttpClient::new();
                let mut headers = reqwest::header::HeaderMap::new();
                if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Basic {creds}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, v);
                }
                match client.get(&url, headers).await {
                    Ok(resp) if resp.status() == 404 => ProbeResult::Unreachable("404".to_string()),
                    Ok(resp) if resp.status().is_success() => ProbeResult::Ok,
                    Ok(resp) => ProbeResult::Unreachable(format!("HTTP {}", resp.status())),
                    Err(e) => ProbeResult::Unreachable(e.to_string()),
                }
            }))
        })
    }
}

pub fn encode_basic(username: &str, password: &str) -> String {
    base64_encode(&format!("{username}:{password}"))
}

fn base64_encode(s: &str) -> String {
    use std::fmt::Write as _;
    let bytes = s.as_bytes();
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 {
            chunk[1] as usize
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            chunk[2] as usize
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.write_char(alphabet[(n >> 18) & 0x3f] as char).ok();
        out.write_char(alphabet[(n >> 12) & 0x3f] as char).ok();
        if chunk.len() > 1 {
            out.write_char(alphabet[(n >> 6) & 0x3f] as char).ok();
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.write_char(alphabet[n & 0x3f] as char).ok();
        } else {
            out.push('=');
        }
    }
    out
}

// ─── LLM provider ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LlmProvider {
    Ollama,
    OpenAi,
    Anthropic,
}

impl std::fmt::Display for LlmProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LlmProvider::Ollama => write!(f, "ollama"),
            LlmProvider::OpenAi => write!(f, "openai"),
            LlmProvider::Anthropic => write!(f, "anthropic"),
        }
    }
}

// ─── Wizard output (written to local.yaml) ───────────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
pub struct LocalConfig {
    pub jira: JiraLocalConfig,
    pub confluence: ConfluenceLocalConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitbucket: Option<BitbucketLocalConfig>,
    pub llm: LlmLocalConfig,
    pub tempo: TempoLocalConfig,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JiraLocalConfig {
    pub base_url: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ConfluenceLocalConfig {
    pub base_url: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BitbucketLocalConfig {
    pub base_url: String,
    pub workspace: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LlmLocalConfig {
    pub provider: String,
    pub base_url: String,
    pub model: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TempoLocalConfig {
    pub available: bool,
}

// ─── Wizard runner ────────────────────────────────────────────────────────────

pub struct WizardInput {
    pub jira_base_url: String,
    pub jira_username: String,
    pub jira_password: String,
    pub confluence_base_url: String,
    pub confluence_token: String,
    pub configure_bitbucket: bool,
    pub bitbucket_base_url: String,
    pub bitbucket_workspace: String,
    pub bitbucket_username: String,
    pub bitbucket_app_password: String,
    pub llm_provider: LlmProvider,
    pub llm_base_url: String,
    pub llm_model: String,
    pub llm_api_key: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum WizardError {
    #[error("JIRA unreachable at {url}: {reason}")]
    JiraUnreachable { url: String, reason: String },
    #[error("Confluence unreachable at {url}: {reason}")]
    ConfluenceUnreachable { url: String, reason: String },
    #[error("BitBucket unreachable at {url}: {reason}")]
    BitbucketUnreachable { url: String, reason: String },
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub fn validate_url(raw: &str) -> Result<String, WizardError> {
    let input = raw.trim();
    let parsed = Url::parse(input).map_err(|_| WizardError::InvalidUrl(raw.to_string()))?;
    if parsed.scheme() != "https" {
        return Err(WizardError::InvalidUrl(format!(
            "{raw}: only https:// URLs are accepted"
        )));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(WizardError::InvalidUrl(format!(
            "{raw}: credentials must not be embedded in the URL"
        )));
    }
    Ok(parsed.to_string())
}

pub fn run_wizard(
    input: WizardInput,
    probes: &dyn WizardProbes,
    secret_store: Arc<dyn SecretStore>,
    home_dir: PathBuf,
) -> Result<LocalConfig, WizardError> {
    let jira_url = validate_url(&input.jira_base_url)?;

    match probes.probe_jira(&jira_url, &input.jira_username, &input.jira_password) {
        ProbeResult::Ok => {}
        ProbeResult::Unreachable(reason) => {
            return Err(WizardError::JiraUnreachable {
                url: jira_url.clone(),
                reason,
            });
        }
        ProbeResult::AuthFailed => {
            return Err(WizardError::JiraUnreachable {
                url: jira_url.clone(),
                reason: "authentication failed".to_string(),
            });
        }
    }

    secret_store
        .set(
            &Service::Jira,
            Credential::new(input.jira_username.clone(), input.jira_password.clone()),
        )
        .context("storing JIRA credential")?;

    let conf_url = validate_url(&input.confluence_base_url)?;

    match probes.probe_confluence(&conf_url, &input.confluence_token) {
        ProbeResult::Ok => {}
        ProbeResult::Unreachable(reason) => {
            return Err(WizardError::ConfluenceUnreachable {
                url: conf_url.clone(),
                reason,
            });
        }
        ProbeResult::AuthFailed => {
            return Err(WizardError::ConfluenceUnreachable {
                url: conf_url.clone(),
                reason: "authentication failed".to_string(),
            });
        }
    }

    secret_store
        .set(
            &Service::Confluence,
            Credential::new("pat".to_string(), input.confluence_token.clone()),
        )
        .context("storing Confluence credential")?;

    let bitbucket = if input.configure_bitbucket {
        let bb_url = validate_url(&input.bitbucket_base_url)?;

        match probes.probe_bitbucket(
            &bb_url,
            &input.bitbucket_username,
            &input.bitbucket_app_password,
        ) {
            ProbeResult::Ok => {}
            ProbeResult::Unreachable(reason) => {
                return Err(WizardError::BitbucketUnreachable {
                    url: bb_url.clone(),
                    reason,
                });
            }
            ProbeResult::AuthFailed => {
                return Err(WizardError::BitbucketUnreachable {
                    url: bb_url.clone(),
                    reason: "authentication failed".to_string(),
                });
            }
        }

        secret_store
            .set(
                &Service::Bitbucket,
                Credential::new(
                    input.bitbucket_username.clone(),
                    input.bitbucket_app_password.clone(),
                ),
            )
            .context("storing BitBucket credential")?;

        Some(BitbucketLocalConfig {
            base_url: bb_url,
            workspace: input.bitbucket_workspace.clone(),
        })
    } else {
        None
    };

    let tempo_available = matches!(
        probes.probe_tempo(&jira_url, &input.jira_username, &input.jira_password),
        ProbeResult::Ok
    );

    let local_cfg = LocalConfig {
        jira: JiraLocalConfig { base_url: jira_url },
        confluence: ConfluenceLocalConfig { base_url: conf_url },
        bitbucket,
        llm: LlmLocalConfig {
            provider: input.llm_provider.to_string(),
            base_url: input.llm_base_url.clone(),
            model: input.llm_model.clone(),
        },
        tempo: TempoLocalConfig {
            available: tempo_available,
        },
    };

    let config_dir = home_dir.join(".config").join("pmflow");
    std::fs::create_dir_all(&config_dir)
        .with_context(|| format!("creating config dir {}", config_dir.display()))?;

    let local_yaml_path = config_dir.join("local.yaml");
    let yaml_str = serde_yaml::to_string(&local_cfg).context("serializing local config to YAML")?;
    std::fs::write(&local_yaml_path, &yaml_str)
        .with_context(|| format!("writing {}", local_yaml_path.display()))?;

    if let Some(api_key) = &input.llm_api_key {
        secret_store
            .set(
                &Service::Llm(input.llm_provider.to_string()),
                Credential::new("api_key".to_string(), api_key.clone()),
            )
            .map_err(|e| WizardError::Other(anyhow::anyhow!("failed to persist LLM api key: {e}")))?;
    }

    Ok(local_cfg)
}

// ─── Wave 4: `pmflow setup bitbucket [--clear]` ──────────────────────────────

pub struct BitbucketSetupInput {
    pub base_url: String,
    pub workspace: String,
    pub username: String,
    // SecretString prevents accidental leakage via Debug/Display; expose only at
    // the probe HTTP-auth boundary and when constructing the keyring Credential.
    pub app_password: SecretString,
}

pub enum BitbucketSetupAction {
    Add(BitbucketSetupInput),
    Clear,
}

/// Pure orchestration for `pmflow setup bitbucket [--clear]`.
///
/// Add: probe → on Ok store keyring → merge `bitbucket:` block into existing
/// `local.yaml` preserving all other top-level keys.
/// Clear: remove `bitbucket:` block from `local.yaml` (idempotent) and delete
/// the keyring entry if present.
pub fn run_setup_bitbucket(
    home_dir: PathBuf,
    action: BitbucketSetupAction,
    probes: &dyn WizardProbes,
    secret_store: Arc<dyn SecretStore>,
) -> Result<()> {
    let local_yaml_path = home_dir
        .join(".config")
        .join("pmflow")
        .join("local.yaml");

    match action {
        BitbucketSetupAction::Add(input) => {
            let bb_url = validate_url(&input.base_url)
                .map_err(|e| anyhow::anyhow!("invalid bitbucket base_url: {e}"))?;

            match probes.probe_bitbucket(&bb_url, &input.username, input.app_password.expose_secret()) {
                ProbeResult::Ok => {}
                ProbeResult::AuthFailed => {
                    return Err(anyhow::anyhow!(
                        "BitBucket authentication failed at {bb_url}"
                    ));
                }
                ProbeResult::Unreachable(reason) => {
                    return Err(anyhow::anyhow!(
                        "BitBucket unreachable at {bb_url}: {reason}"
                    ));
                }
            }

            secret_store
                .set(
                    &Service::Bitbucket,
                    Credential::new(
                        input.username.clone(),
                        input.app_password.expose_secret().to_string(),
                    ),
                )
                .context("storing BitBucket credential")?;

            merge_bitbucket_into_yaml(&local_yaml_path, Some((&bb_url, &input.workspace)))?;
        }
        BitbucketSetupAction::Clear => {
            match secret_store.delete(&Service::Bitbucket) {
                Ok(()) | Err(SecretStoreError::NotFound) => {}
                Err(e) => {
                    return Err(anyhow::anyhow!("failed to clear Bitbucket credential: {e}"));
                }
            }
            merge_bitbucket_into_yaml(&local_yaml_path, None)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_url;

    #[test]
    fn validate_url_rejects_http() {
        let err = validate_url("http://example.com").expect_err("http must be rejected");

        assert!(err.to_string().contains("only https:// URLs are accepted"));
    }

    #[test]
    fn validate_url_rejects_userinfo() {
        let err = validate_url("https://user:pass@example.com").expect_err("userinfo must be rejected");

        assert!(
            err.to_string()
                .contains("credentials must not be embedded in the URL")
        );
    }

    #[test]
    fn validate_url_accepts_https() {
        assert_eq!(
            validate_url("https://example.com/path").expect("https URL should be valid"),
            "https://example.com/path"
        );
    }
}

/// Merge or remove the `bitbucket:` block in `local.yaml` without touching
/// other top-level sections. `Some(...)` writes/overwrites; `None` removes.
fn merge_bitbucket_into_yaml(
    path: &std::path::Path,
    bb: Option<(&str, &str)>,
) -> Result<()> {
    use serde_yaml::{Mapping, Value};

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating config dir {}", parent.display()))?;
    }

    let mut root: Value = if path.exists() {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("reading {}", path.display()))?;
        if raw.trim().is_empty() {
            Value::Mapping(Mapping::new())
        } else {
            serde_yaml::from_str(&raw).with_context(|| format!("parsing {}", path.display()))?
        }
    } else {
        Value::Mapping(Mapping::new())
    };

    let map = root
        .as_mapping_mut()
        .ok_or_else(|| anyhow::anyhow!("local.yaml root is not a mapping"))?;
    let key = Value::String("bitbucket".to_string());

    match bb {
        Some((base_url, workspace)) => {
            let mut block = Mapping::new();
            block.insert(
                Value::String("base_url".to_string()),
                Value::String(base_url.to_string()),
            );
            block.insert(
                Value::String("workspace".to_string()),
                Value::String(workspace.to_string()),
            );
            map.insert(key, Value::Mapping(block));
        }
        None => {
            map.remove(&key);
        }
    }

    let out = serde_yaml::to_string(&root).context("serializing local.yaml")?;
    std::fs::write(path, out).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

pub fn run_setup_bitbucket_interactive(home_dir: PathBuf, clear: bool) -> Result<()> {
    use dialoguer::{theme::ColorfulTheme, Input};

    let store: Arc<dyn SecretStore> = Arc::new(pmflow_common::secrets::KeyringStore::new());

    if clear {
        println!("Clearing BitBucket configuration…");
        run_setup_bitbucket(home_dir, BitbucketSetupAction::Clear, &RealProbes, store)?;
        println!("✓ BitBucket configuration cleared.");
        return Ok(());
    }

    let theme = ColorfulTheme::default();
    println!("pmflow — add BitBucket to existing configuration");

    let base_url: String = loop {
        let raw: String = Input::with_theme(&theme)
            .with_prompt("BitBucket base URL (e.g. https://api.bitbucket.org)")
            .interact_text()?;
        match validate_url(&raw) {
            Ok(u) => break u,
            Err(e) => eprintln!("  ✗ {e}"),
        }
    };

    let workspace: String = Input::with_theme(&theme)
        .with_prompt("BitBucket workspace slug")
        .interact_text()?;

    let username: String = Input::with_theme(&theme)
        .with_prompt("BitBucket username")
        .interact_text()?;

    let app_password = rpassword::prompt_password("BitBucket App Password: ")
        .context("reading BB app password")?;

    println!("  → Testing BitBucket connection…");

    run_setup_bitbucket(
        home_dir,
        BitbucketSetupAction::Add(BitbucketSetupInput {
            base_url,
            workspace,
            username,
            app_password: SecretString::from(app_password),
        }),
        &RealProbes,
        store,
    )?;

    println!("✓ BitBucket configured.");
    Ok(())
}

pub fn run_setup_interactive(home_dir: PathBuf) -> Result<()> {
    use dialoguer::{theme::ColorfulTheme, Input, Select};
    use std::io::IsTerminal;

    if !std::io::stdin().is_terminal() {
        return Err(anyhow::anyhow!(
            "pmflow setup requires an interactive terminal (TTY). \
             For automated provisioning use pmflow setup --config <file>."
        ));
    }

    println!("pmflow setup wizard — credentials → keyring, config → ~/.config/pmflow/local.yaml");
    println!();

    let theme = ColorfulTheme::default();

    let jira_base_url: String = loop {
        let raw: String = Input::with_theme(&theme)
            .with_prompt("JIRA base URL (e.g. https://company.atlassian.net)")
            .interact_text()?;
        match validate_url(&raw) {
            Ok(u) => break u,
            Err(e) => eprintln!("  ✗ {e}"),
        }
    };

    let jira_username: String = Input::with_theme(&theme)
        .with_prompt("JIRA username / email")
        .interact_text()?;

    let jira_password = rpassword::prompt_password("JIRA password / API token: ")
        .context("reading JIRA password")?;

    println!("  → Testing JIRA connection…");
    let probes = RealProbes;
    match probes.probe_jira(&jira_base_url, &jira_username, &jira_password) {
        ProbeResult::Ok => println!("  ✓ JIRA reachable"),
        ProbeResult::AuthFailed => {
            eprintln!("  ✗ JIRA authentication failed");
            return Err(anyhow::anyhow!("JIRA authentication failed"));
        }
        ProbeResult::Unreachable(r) => {
            eprintln!("  ✗ Could not reach JIRA at {jira_base_url}: {r}");
            return Err(anyhow::anyhow!("Could not reach JIRA at {jira_base_url}"));
        }
    }

    let confluence_base_url: String = loop {
        let raw: String = Input::with_theme(&theme)
            .with_prompt("Confluence base URL")
            .interact_text()?;
        match validate_url(&raw) {
            Ok(u) => break u,
            Err(e) => eprintln!("  ✗ {e}"),
        }
    };

    let confluence_token =
        rpassword::prompt_password("Confluence PAT: ").context("reading Confluence token")?;

    println!("  → Testing Confluence connection…");
    match probes.probe_confluence(&confluence_base_url, &confluence_token) {
        ProbeResult::Ok => println!("  ✓ Confluence reachable"),
        ProbeResult::AuthFailed => {
            eprintln!("  ✗ Confluence authentication failed");
            return Err(anyhow::anyhow!("Confluence authentication failed"));
        }
        ProbeResult::Unreachable(r) => {
            eprintln!("  ✗ Could not reach Confluence at {confluence_base_url}: {r}");
            return Err(anyhow::anyhow!(
                "Could not reach Confluence at {confluence_base_url}"
            ));
        }
    }

    println!(
        "Note: the setup wizard rewrites local.yaml and YAML comments are not preserved."
    );
    let configure_bitbucket = Select::with_theme(&theme)
        .with_prompt("Configure BitBucket now?")
        .items(&["Yes", "Skip — add later"])
        .default(0)
        .interact()?
        == 0;

    let (
        configure_bitbucket,
        bitbucket_base_url,
        bitbucket_workspace,
        bitbucket_username,
        bitbucket_app_password,
    ) = if configure_bitbucket {
        loop {
            let bitbucket_base_url: String = loop {
                let raw: String = Input::with_theme(&theme)
                    .with_prompt("BitBucket base URL (e.g. https://api.bitbucket.org)")
                    .interact_text()?;
                match validate_url(&raw) {
                    Ok(u) => break u,
                    Err(e) => eprintln!("  ✗ {e}"),
                }
            };

            let bitbucket_workspace: String = Input::with_theme(&theme)
                .with_prompt("BitBucket workspace slug")
                .interact_text()?;

            let bitbucket_username: String = Input::with_theme(&theme)
                .with_prompt("BitBucket username")
                .interact_text()?;

            let bitbucket_app_password = rpassword::prompt_password("BitBucket App Password: ")
                .context("reading BB app password")?;

            println!("  → Testing BitBucket connection…");
            match probes.probe_bitbucket(
                &bitbucket_base_url,
                &bitbucket_username,
                &bitbucket_app_password,
            ) {
                ProbeResult::Ok => {
                    println!("  ✓ BitBucket reachable");
                    break (
                        true,
                        bitbucket_base_url,
                        bitbucket_workspace,
                        bitbucket_username,
                        bitbucket_app_password,
                    );
                }
                ProbeResult::AuthFailed => eprintln!("  ✗ BitBucket authentication failed"),
                ProbeResult::Unreachable(r) => {
                    eprintln!("  ✗ Could not reach BitBucket at {bitbucket_base_url}: {r}");
                }
            }

            match Select::with_theme(&theme)
                .with_prompt("BitBucket probe failed. What now?")
                .items(&["Skip", "Retry", "Abort"])
                .default(0)
                .interact()?
            {
                0 => break (false, String::new(), String::new(), String::new(), String::new()),
                1 => continue,
                _ => return Err(anyhow::anyhow!("BitBucket setup aborted")),
            }
        }
    } else {
        (false, String::new(), String::new(), String::new(), String::new())
    };

    let providers = &["Ollama", "OpenAI", "Anthropic"];
    let provider_idx = Select::with_theme(&theme)
        .with_prompt("LLM provider")
        .items(providers)
        .default(0)
        .interact()?;

    let llm_provider = match provider_idx {
        0 => LlmProvider::Ollama,
        1 => LlmProvider::OpenAi,
        _ => LlmProvider::Anthropic,
    };

    let llm_base_url: String = Input::with_theme(&theme)
        .with_prompt("LLM base URL")
        .with_initial_text(match llm_provider {
            LlmProvider::Ollama => "http://localhost:11434",
            LlmProvider::OpenAi => "https://api.openai.com",
            LlmProvider::Anthropic => "https://api.anthropic.com",
        })
        .interact_text()?;

    let llm_model: String = Input::with_theme(&theme)
        .with_prompt("LLM model name")
        .interact_text()?;

    let llm_api_key = match llm_provider {
        LlmProvider::Ollama => None,
        _ => Some(rpassword::prompt_password("LLM API key: ").context("reading LLM API key")?),
    };

    println!("  → Probing Tempo…");
    let tempo_available = matches!(
        probes.probe_tempo(&jira_base_url, &jira_username, &jira_password),
        ProbeResult::Ok
    );
    if tempo_available {
        println!("  ✓ Tempo available");
    } else {
        println!("  ℹ Tempo not available (will set tempo.available: false)");
    }

    let store = Arc::new(pmflow_common::secrets::KeyringStore::new());

    let input = WizardInput {
        jira_base_url,
        jira_username,
        jira_password,
        confluence_base_url,
        confluence_token,
        configure_bitbucket,
        bitbucket_base_url,
        bitbucket_workspace,
        bitbucket_username,
        bitbucket_app_password,
        llm_provider,
        llm_base_url,
        llm_model,
        llm_api_key,
    };

    run_wizard(input, &RealProbes, store, home_dir)?;

    println!();
    println!("✓ Wizard complete. Running pmflow doctor…");
    println!();

    Ok(())
}
