//! Layered YAML configuration loader with hot-reload support.
//!
//! Load order (later wins):
//!   1. `--config` CLI path  OR  `$PMFLOW_SHARED_CONFIG`  OR  `./pmflow.yaml`  OR  `~/.config/pmflow/pmflow.yaml`
//!   2. `~/.config/pmflow/local.yaml` (deep-merged on top)
//!
//! Env-substitution: `${VAR}` and `${VAR:-default}` in any string value.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use figment::providers::{Format, Yaml};
use figment::Figment;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use schemars::{r#gen::SchemaGenerator, JsonSchema};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tracing::warn;

use crate::secrets::SecretString;

// ─── Sub-configs ─────────────────────────────────────────────────────────────

fn default_story_points_field() -> String {
    "customfield_10016".to_string()
}

fn default_sprint_field() -> String {
    "customfield_10020".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct JiraConfig {
    pub base_url: String,
    pub project_key: String,
    #[serde(
        serialize_with = "serialize_optional_secret_string",
        deserialize_with = "deserialize_optional_secret_string"
    )]
    #[schemars(schema_with = "optional_secret_string_schema")]
    pub api_token: Option<SecretString>,
    /// Jira custom-field id holding story-point estimates (e.g. `customfield_10016`).
    #[serde(default = "default_story_points_field")]
    pub story_points_field: String,
    /// Jira custom-field id holding sprint membership (e.g. `customfield_10020`).
    #[serde(default = "default_sprint_field")]
    pub sprint_field: String,
}

impl Default for JiraConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            project_key: String::new(),
            api_token: None,
            story_points_field: default_story_points_field(),
            sprint_field: default_sprint_field(),
        }
    }
}

fn deserialize_optional_secret_string<'de, D>(
    deserializer: D,
) -> Result<Option<SecretString>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(|token| token.map(SecretString::from))
}

fn serialize_optional_secret_string<S>(
    token: &Option<SecretString>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    // Always redact when serializing Config. Plaintext tokens MUST stay inside
    // the SecretString and only leave it via `expose_secret()` at the API
    // boundary (HTTP client auth headers, keyring stores). Serializing the raw
    // value here would leak credentials through any `serde_json::to_string` /
    // `serde_yaml::to_string` of `Config` (e.g. `pmflow config dump`).
    if token.is_some() {
        serializer.serialize_some("***")
    } else {
        serializer.serialize_none()
    }
}

fn optional_secret_string_schema(generator: &mut SchemaGenerator) -> schemars::schema::Schema {
    <Option<String> as JsonSchema>::json_schema(generator)
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct BitbucketConfig {
    pub base_url: String,
    pub workspace: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct ConfluenceConfig {
    pub base_url: String,
    pub space_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct TempoConfig {
    pub base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct LlmConfig {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub max_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct ProjectsConfig {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub overrides: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct DashboardsConfig {
    pub zones: Vec<String>,
    pub widgets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct FlowConfig {
    pub in_progress_statuses: Vec<String>,
    pub wip_limit: Option<u32>,
    pub stuck_threshold_days: u32,
}

impl Default for FlowConfig {
    fn default() -> Self {
        Self {
            in_progress_statuses: vec![
                "In Progress".to_string(),
                "Code Review".to_string(),
                "In Test".to_string(),
            ],
            wip_limit: Some(5),
            stuck_threshold_days: 7,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct AlertsConfig {
    pub thresholds: HashMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct NotificationsConfig {
    pub desktop: bool,
    pub teams_webhook_url: Option<String>,
    pub webhook_url: Option<String>,
    pub throttle_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct PluginsConfig {
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct ChatConfig {
    pub default_depth: u32,
    pub confirm_above_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct TuiConfig {
    pub mouse: bool,
    pub timezone: String,
    pub keymap_vi: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct HttpConfig {
    pub max_concurrent: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct TlsConfig {
    pub danger_accept_invalid_certs: bool,
    pub ca_bundle_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct LoggingConfig {
    pub level: String,
    pub retention_days: u32,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".to_string(),
            retention_days: 7,
        }
    }
}

// ─── Root Config ─────────────────────────────────────────────────────────────

/// Root application configuration.
///
/// No credential fields (username/password/token) — those live in the OS keyring (T3).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct Config {
    pub jira: JiraConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitbucket: Option<BitbucketConfig>,
    pub confluence: ConfluenceConfig,
    pub tempo: TempoConfig,
    pub llm: LlmConfig,
    pub projects: ProjectsConfig,
    pub dashboards: DashboardsConfig,
    pub flow: FlowConfig,
    pub alerts: AlertsConfig,
    pub notifications: NotificationsConfig,
    pub plugins: PluginsConfig,
    pub chat: ChatConfig,
    pub tui: TuiConfig,
    pub http: HttpConfig,
    pub tls: TlsConfig,
    pub logging: LoggingConfig,
}

impl Config {
    /// Return a JSON Schema string for the full config.
    pub fn json_schema() -> String {
        let schema = schemars::schema_for!(Config);
        serde_json::to_string_pretty(&schema).expect("schema serialization is infallible")
    }
}

// ─── Env substitution ────────────────────────────────────────────────────────

/// Replace `${VAR}` and `${VAR:-default}` in a string.
pub fn substitute_env(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.peek() == Some(&'{') {
            chars.next(); // consume '{'
            let mut var_expr = String::new();
            for ch in chars.by_ref() {
                if ch == '}' {
                    break;
                }
                var_expr.push(ch);
            }
            // Parse VAR:-default
            if let Some(idx) = var_expr.find(":-") {
                let var_name = &var_expr[..idx];
                let default_val = &var_expr[idx + 2..];
                let val = std::env::var(var_name).unwrap_or_else(|_| default_val.to_string());
                result.push_str(&val);
            } else {
                let val = std::env::var(&var_expr).unwrap_or_default();
                result.push_str(&val);
            }
        } else {
            result.push(c);
        }
    }
    result
}

/// Walk a `serde_yaml::Value` and apply env substitution to all string leaves.
fn substitute_env_in_value(val: serde_yaml::Value) -> serde_yaml::Value {
    match val {
        serde_yaml::Value::String(s) => serde_yaml::Value::String(substitute_env(&s)),
        serde_yaml::Value::Mapping(m) => {
            let new_map = m
                .into_iter()
                .map(|(k, v)| (k, substitute_env_in_value(v)))
                .collect();
            serde_yaml::Value::Mapping(new_map)
        }
        serde_yaml::Value::Sequence(seq) => {
            serde_yaml::Value::Sequence(seq.into_iter().map(substitute_env_in_value).collect())
        }
        other => other,
    }
}

// ─── Loader ──────────────────────────────────────────────────────────────────

/// Resolve the shared config path.
fn resolve_shared_path(cli_path: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = cli_path {
        return Some(p);
    }
    if let Ok(p) = std::env::var("PMFLOW_SHARED_CONFIG") {
        return Some(PathBuf::from(p));
    }
    let local = PathBuf::from("pmflow.yaml");
    if local.exists() {
        return Some(local);
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".config/pmflow/pmflow.yaml");
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// Load and deep-merge config from shared + local YAML files.
pub fn load_config(cli_path: Option<PathBuf>) -> Result<Config> {
    let shared = resolve_shared_path(cli_path);
    let local = dirs::home_dir().map(|h| h.join(".config/pmflow/local.yaml"));

    let mut figment = Figment::new();

    if let Some(ref p) = shared {
        if p.exists() {
            figment = figment.merge(Yaml::file(p));
        }
    }
    if let Some(ref p) = local {
        if p.exists() {
            figment = figment.merge(Yaml::file(p));
        }
    }

    // Extract as raw Value first for env substitution
    let raw: serde_yaml::Value = figment
        .extract()
        .unwrap_or(serde_yaml::Value::Mapping(Default::default()));
    let substituted = substitute_env_in_value(raw);
    let cfg: Config = serde_yaml::from_value(substituted)
        .context("failed to deserialize config after env substitution")?;
    Ok(cfg)
}

/// Load config from explicit YAML bytes (for testing / wizard).
pub fn load_config_from_str(yaml: &str) -> Result<Config> {
    let raw: serde_yaml::Value = serde_yaml::from_str(yaml).context("malformed YAML")?;
    let substituted = substitute_env_in_value(raw);
    let cfg: Config =
        serde_yaml::from_value(substituted).context("failed to deserialize config")?;
    Ok(cfg)
}

/// Strictly validate a config file: parses YAML, applies env substitution,
/// and rejects any unknown fields. Used by `pmflow config validate`.
pub fn validate_config_strict(cli_path: Option<PathBuf>) -> Result<Config> {
    let shared = resolve_shared_path(cli_path);
    let path = shared.context("no config file found")?;
    if !path.exists() {
        anyhow::bail!("config file not found: {}", path.display());
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let raw: serde_yaml::Value = serde_yaml::from_str(&text)
        .with_context(|| format!("malformed YAML in {}", path.display()))?;
    let substituted = substitute_env_in_value(raw);
    let json_val: serde_json::Value = serde_json::to_value(&substituted)
        .context("failed to convert YAML to JSON for strict validation")?;

    let mut unknown: Vec<String> = Vec::new();
    let _: Config = serde_ignored::deserialize(json_val.clone(), |path| {
        unknown.push(path.to_string());
    })
    .with_context(|| format!("failed to deserialize {}", path.display()))?;

    if !unknown.is_empty() {
        anyhow::bail!(
            "unknown field(s) in {}: {}",
            path.display(),
            unknown.join(", ")
        );
    }

    let cfg: Config = serde_json::from_value(json_val)
        .context("failed to deserialize config after strict check")?;
    Ok(cfg)
}

/// Load config from two YAML strings (shared + local), merging local on top.
pub fn load_config_layered(shared_yaml: &str, local_yaml: &str) -> Result<Config> {
    let shared_val: serde_yaml::Value =
        serde_yaml::from_str(shared_yaml).context("malformed shared YAML")?;
    let local_val: serde_yaml::Value =
        serde_yaml::from_str(local_yaml).context("malformed local YAML")?;

    let merged = deep_merge(shared_val, local_val);
    let substituted = substitute_env_in_value(merged);
    let cfg: Config =
        serde_yaml::from_value(substituted).context("failed to deserialize merged config")?;
    Ok(cfg)
}

/// Deep-merge two `serde_yaml::Value`s; `b` wins on conflicts.
fn deep_merge(a: serde_yaml::Value, b: serde_yaml::Value) -> serde_yaml::Value {
    match (a, b) {
        (serde_yaml::Value::Mapping(mut ma), serde_yaml::Value::Mapping(mb)) => {
            for (k, vb) in mb {
                let entry = ma.remove(&k);
                let merged = match entry {
                    Some(va) => deep_merge(va, vb),
                    None => vb,
                };
                ma.insert(k, merged);
            }
            serde_yaml::Value::Mapping(ma)
        }
        (_, b) => b,
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    #[test]
    fn api_token_debug_does_not_leak_secret() {
        let cfg = Config {
            jira: JiraConfig {
                base_url: "https://example.atlassian.net".into(),
                project_key: "OPS".into(),
                api_token: Some(SecretString::from("super-secret-token-xyz".to_string())),
                ..Default::default()
            },
            ..Default::default()
        };

        let dbg = format!("{:?}", cfg);

        assert!(!dbg.contains("super-secret-token-xyz"));
        assert!(dbg.contains("<redacted>") || dbg.contains("Some"));
    }

    #[test]
    fn config_serialization_redacts_api_token() {
        let cfg = Config {
            jira: JiraConfig {
                base_url: "https://example.atlassian.net".into(),
                project_key: "OPS".into(),
                api_token: Some(SecretString::from("super-secret-token-xyz".to_string())),
                ..Default::default()
            },
            ..Default::default()
        };

        let json = serde_json::to_string(&cfg).expect("serialize Config to JSON");
        assert!(
            !json.contains("super-secret-token-xyz"),
            "JSON serialization leaked plaintext api_token: {json}"
        );
        assert!(
            json.contains("\"***\""),
            "JSON serialization should mask api_token with \"***\": {json}"
        );

        let yaml = serde_yaml::to_string(&cfg).expect("serialize Config to YAML");
        assert!(
            !yaml.contains("super-secret-token-xyz"),
            "YAML serialization leaked plaintext api_token: {yaml}"
        );
        assert!(
            yaml.contains("***"),
            "YAML serialization should mask api_token with ***: {yaml}"
        );
    }
}

// ─── Hot-reload watcher ──────────────────────────────────────────────────────

/// A handle to the config watcher. Drop to stop watching.
pub struct ConfigWatcher {
    _watcher: RecommendedWatcher,
    pub rx: watch::Receiver<Config>,
}

/// Spawn a file watcher for `paths`; debounce 500ms; send new `Config` on change.
pub fn watch_config(paths: Vec<PathBuf>, initial: Config) -> Result<ConfigWatcher> {
    let (tx, rx) = watch::channel(initial);
    let paths_clone = paths.clone();

    let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
        match res {
            Ok(_event) => {
                // Debounce: sleep 500ms then reload
                std::thread::sleep(Duration::from_millis(500));
                let mut figment = Figment::new();
                for p in &paths_clone {
                    if p.exists() {
                        figment = figment.merge(Yaml::file(p));
                    }
                }
                let raw: serde_yaml::Value = figment
                    .extract()
                    .unwrap_or(serde_yaml::Value::Mapping(Default::default()));
                let substituted = substitute_env_in_value(raw);
                match serde_yaml::from_value::<Config>(substituted) {
                    Ok(cfg) => {
                        let _ = tx.send(cfg);
                    }
                    Err(e) => {
                        warn!("config reload failed: {e}");
                    }
                }
            }
            Err(e) => warn!("watcher error: {e}"),
        }
    })?;

    for p in &paths {
        if p.exists() {
            watcher.watch(p, RecursiveMode::NonRecursive)?;
        } else if let Some(parent) = p.parent() {
            if parent.exists() {
                watcher.watch(parent, RecursiveMode::NonRecursive)?;
            }
        }
    }

    Ok(ConfigWatcher {
        _watcher: watcher,
        rx,
    })
}
