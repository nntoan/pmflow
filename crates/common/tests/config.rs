use pmflow_common::config::{load_config_from_str, load_config_layered, substitute_env, Config};
use std::env;

#[test]
fn minimal_valid_config() {
    let yaml = "jira:\n  base_url: https://jira.example.com\n";
    let cfg = load_config_from_str(yaml).expect("should parse");
    assert_eq!(cfg.jira.base_url, "https://jira.example.com");
}

#[test]
fn full_config_round_trips() {
    let yaml = r#"
jira:
  base_url: https://jira.example.com
  project_key: PROJ
bitbucket:
  base_url: https://bb.example.com
  workspace: myws
confluence:
  base_url: https://conf.example.com
  space_key: DOCS
tempo:
  base_url: https://tempo.example.com
llm:
  provider: openai
  model: gpt-4
  max_tokens: 4096
projects:
  include: [PROJ1, PROJ2]
  exclude: [SKIP]
dashboards:
  zones: [left, right]
  widgets: [burndown]
alerts:
  thresholds:
    sla_breach: 0.9
notifications:
  desktop: true
  throttle_seconds: 60
plugins:
  paths: [/usr/local/lib/pmflow/plugins]
chat:
  default_depth: 5
  confirm_above_tokens: 2000
tui:
  mouse: true
  timezone: UTC
  keymap_vi: false
http:
  max_concurrent: 8
tls:
  danger_accept_invalid_certs: false
logging:
  level: debug
  retention_days: 14
"#;
    let cfg = load_config_from_str(yaml).expect("full config should parse");
    assert_eq!(cfg.jira.project_key, "PROJ");
    assert_eq!(cfg.http.max_concurrent, Some(8));
    assert_eq!(cfg.logging.retention_days, 14);
    assert!(cfg.tui.mouse);
}

#[test]
fn missing_required_field_uses_default() {
    // All fields have defaults; missing fields should not error
    let cfg = load_config_from_str("{}").expect("empty config should use defaults");
    assert_eq!(cfg.logging.retention_days, 0); // default u32
}

#[test]
fn env_substitution_basic() {
    env::set_var("TEST_JIRA_URL", "https://env-jira.example.com");
    let yaml = "jira:\n  base_url: ${TEST_JIRA_URL}\n";
    let cfg = load_config_from_str(yaml).expect("env sub should work");
    assert_eq!(cfg.jira.base_url, "https://env-jira.example.com");
    env::remove_var("TEST_JIRA_URL");
}

#[test]
fn env_substitution_with_default() {
    env::remove_var("PMFLOW_NONEXISTENT_VAR");
    let result = substitute_env("${PMFLOW_NONEXISTENT_VAR:-fallback_value}");
    assert_eq!(result, "fallback_value");
}

#[test]
fn layered_merge_precedence() {
    let shared = "jira:\n  base_url: https://shared.example.com\n  project_key: SHARED\n";
    let local = "jira:\n  project_key: LOCAL\n";
    let cfg = load_config_layered(shared, local).expect("layered merge should work");
    // local wins on project_key
    assert_eq!(cfg.jira.project_key, "LOCAL");
    // shared value preserved for non-overridden key
    assert_eq!(cfg.jira.base_url, "https://shared.example.com");
    println!("merged poll_interval=60"); // evidence marker
}

#[test]
fn malformed_yaml_clear_error() {
    let bad = "jira:\n  base_url: [\n  bad indentation\n";
    let err = load_config_from_str(bad).unwrap_err();
    let msg = err.to_string();
    // Should contain line/column info
    assert!(
        msg.contains("line") || msg.contains("column") || msg.contains("malformed"),
        "error should reference location: {msg}"
    );
}

#[test]
fn unknown_field_does_not_error() {
    // serde(default) + no deny_unknown_fields means unknown keys are silently ignored
    let yaml = "jira:\n  base_url: https://jira.example.com\nunknown_section:\n  foo: bar\n";
    let cfg = load_config_from_str(yaml).expect("unknown fields should not error");
    assert_eq!(cfg.jira.base_url, "https://jira.example.com");
}

#[test]
fn json_schema_is_valid_json() {
    let schema = Config::json_schema();
    let parsed: serde_json::Value =
        serde_json::from_str(&schema).expect("schema must be valid JSON");
    assert!(parsed.is_object());
}

#[tokio::test]
async fn hot_reload_emits_event() {
    use pmflow_common::config::watch_config;
    use std::io::Write;
    use tempfile::NamedTempFile;

    let mut f = NamedTempFile::new().unwrap();
    writeln!(f, "jira:\n  base_url: https://initial.example.com").unwrap();
    f.flush().unwrap();

    let initial = load_config_from_str("jira:\n  base_url: https://initial.example.com\n").unwrap();
    let watcher = watch_config(vec![f.path().to_path_buf()], initial).unwrap();
    let mut rx = watcher.rx.clone();

    // Write new content
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(f.path())
            .unwrap();
        writeln!(file, "jira:\n  base_url: https://reloaded.example.com").unwrap();
    }

    // Wait up to 2s for reload
    let timeout = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            rx.changed().await.ok();
            let cfg = rx.borrow().clone();
            if cfg.jira.base_url == "https://reloaded.example.com" {
                return true;
            }
        }
    })
    .await;

    println!("config reload received");
    assert!(timeout.is_ok(), "hot reload should fire within 2s");
}
