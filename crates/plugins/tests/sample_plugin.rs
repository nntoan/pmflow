mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use pmflow_plugins::{AlertRuleContext, ChatCommandContext, PluginHost, PluginPaths, WidgetZone};

#[tokio::test]
async fn sample_plugin_loads() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = manifest_dir.parent().unwrap().parent().unwrap();
    let sample = repo.join("examples/plugins/sample_alert.lua");
    let weekend_stuck = repo.join("examples/plugins/weekend-stuck.lua");
    let ticket_aging_widget = repo.join("examples/plugins/ticket-aging-widget.lua");
    let slack_bridge_stub = repo.join("examples/plugins/slack-bridge-stub.lua");
    let standup_bot = repo.join("examples/plugins/standup-bot.lua");
    let dir = common::plugin_dir();
    std::fs::copy(sample, dir.path().join("sample_alert.lua")).unwrap();
    std::fs::copy(weekend_stuck, dir.path().join("weekend-stuck.lua")).unwrap();
    std::fs::copy(
        ticket_aging_widget,
        dir.path().join("ticket-aging-widget.lua"),
    )
    .unwrap();
    std::fs::copy(slack_bridge_stub, dir.path().join("slack-bridge-stub.lua")).unwrap();
    std::fs::copy(standup_bot, dir.path().join("standup-bot.lua")).unwrap();
    let host = PluginHost::discover(PluginPaths {
        paths: vec![dir.path().to_path_buf()],
    })
    .unwrap();
    assert_eq!(host.alert_rules().len(), 2);
    assert_eq!(host.chat_commands().len(), 2);
    assert_eq!(host.widgets(WidgetZone::Custom).len(), 2);
    assert_eq!(host.plugin_count(), 5);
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
    let weekend_alerts = host
        .evaluate_alert_rule(
            "weekend_stuck",
            AlertRuleContext {
                issues: vec![common::sample_issue()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(weekend_alerts.len() <= 1);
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

    let mut config = BTreeMap::new();
    config.insert(
        "flow.in_progress_statuses".to_owned(),
        "In Progress,Code Review".to_owned(),
    );
    let standup = host
        .run_chat_command(
            "/standup",
            vec![],
            ChatCommandContext {
                issues: vec![common::sample_issue()],
                config,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(
        standup.starts_with("# Standup"),
        "header missing: {standup}"
    );
    assert!(
        standup.contains("## alice"),
        "assignee section missing: {standup}"
    );
    assert!(standup.contains("PROJ-123"), "issue key missing: {standup}");
}
