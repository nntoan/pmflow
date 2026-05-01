mod common;

use std::path::PathBuf;

use pmflow_plugins::{AlertRuleContext, ChatCommandContext, PluginHost, PluginPaths, WidgetZone};

#[tokio::test]
async fn sample_plugin_loads() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = manifest_dir.parent().unwrap().parent().unwrap();
    let sample = repo.join("examples/plugins/sample_alert.lua");
    let dir = common::plugin_dir();
    std::fs::copy(sample, dir.path().join("sample_alert.lua")).unwrap();
    let host = PluginHost::discover(PluginPaths {
        paths: vec![dir.path().to_path_buf()],
    })
    .unwrap();
    assert_eq!(host.alert_rules().len(), 1);
    assert_eq!(host.chat_commands().len(), 1);
    assert_eq!(host.widgets(WidgetZone::Custom).len(), 1);
    let alerts = host
        .evaluate_alert_rule(
            "sample_stale_ticket",
            AlertRuleContext {
                issues: vec![common::sample_issue()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(alerts.len(), 1);
    let chat = host
        .run_chat_command(
            "/sample",
            vec!["ok".to_owned()],
            ChatCommandContext {
                issues: vec![common::sample_issue()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(chat, "sample:1:ok");
}
