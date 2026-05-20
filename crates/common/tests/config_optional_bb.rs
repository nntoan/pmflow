use pmflow_common::config::Config;

#[test]
fn test_config_loads_without_bitbucket_section() {
    let yaml = r#"
jira:
  base_url: https://example.atlassian.net
  project_key: TEST
confluence:
  base_url: https://example.atlassian.net/wiki
tempo:
  base_url: https://example.atlassian.net
llm:
  provider: ollama
  base_url: http://localhost:11434
  model: llama3
"#;

    let config = pmflow_common::config::load_config_from_str(yaml).expect("config loads");

    assert!(config.bitbucket.is_none());
}

#[test]
fn test_config_roundtrip_preserves_absent_bb() {
    let config = Config {
        bitbucket: None,
        ..Default::default()
    };

    let output = serde_yaml::to_string(&config).expect("serialize config");
    assert!(
        !output.contains("bitbucket:"),
        "absent bitbucket must not serialize a bitbucket key:\n{output}"
    );

    let reparsed: Config = serde_yaml::from_str(&output).expect("deserialize roundtrip");
    assert!(reparsed.bitbucket.is_none());
}

#[test]
fn test_legacy_yaml_with_bb_still_loads_some() {
    let yaml = r#"
jira:
  base_url: https://example.atlassian.net
  project_key: TEST
bitbucket:
  base_url: https://api.bitbucket.org
  workspace: legacy-workspace
confluence:
  base_url: https://example.atlassian.net/wiki
tempo:
  base_url: https://example.atlassian.net
llm:
  provider: ollama
  base_url: http://localhost:11434
  model: llama3
"#;

    let config = pmflow_common::config::load_config_from_str(yaml).expect("legacy config loads");
    let bitbucket = config
        .bitbucket
        .as_ref()
        .expect("legacy bitbucket block deserializes to Some");

    assert_eq!(bitbucket.base_url, "https://api.bitbucket.org");
    assert_eq!(bitbucket.workspace, "legacy-workspace");

    let output = serde_yaml::to_string(&config).expect("serialize legacy config");
    let reparsed: Config = serde_yaml::from_str(&output).expect("deserialize legacy roundtrip");
    assert!(reparsed.bitbucket.is_some());
}
