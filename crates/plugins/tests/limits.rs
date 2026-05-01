mod common;

use mlua::Lua;
use pmflow_plugins::{sandbox::install_sandbox, AlertRuleContext, PluginError};

#[test]
fn limits_memory_allocation_past_8mib_errors() {
    let lua = Lua::new();
    install_sandbox(&lua).unwrap();
    let result = lua
        .load("local t = {}; for i = 1, 2000000 do t[i] = string.rep('x', 32) end")
        .exec();
    assert!(result.is_err());
}

#[tokio::test]
async fn limits_busy_loop_alert_rule_times_out() {
    let dir = common::plugin_dir();
    common::write_plugin(
        &dir,
        "busy.lua",
        r#"
        pmflow.register_alert_rule {
          id = "busy", display_name = "Busy", description = "loop",
          evaluate = function(ctx) while true do end end
        }
        "#,
    );
    let host = common::host_for_dir(dir.path());
    let result = host
        .evaluate_alert_rule("busy", AlertRuleContext::default())
        .await;
    assert!(matches!(
        result,
        Err(PluginError::InvalidRegistration { .. })
    ));
    let plugin = host.alert_rules()[0].plugin_id.clone();
    assert!(host.plugin(&plugin).unwrap().consecutive_errors.get() >= 1);
}

#[tokio::test]
async fn limits_disable_after_three_errors() {
    let dir = common::plugin_dir();
    common::write_plugin(
        &dir,
        "bad.lua",
        r#"
        pmflow.register_chat_command {
          name = "/bad", description = "bad",
          handler = function(args, ctx) error("boom") end
        }
        "#,
    );
    let host = common::host_for_dir(dir.path());
    for _ in 0..3 {
        let _ = host
            .run_chat_command("/bad", vec![], Default::default())
            .await;
    }
    assert!(host.chat_commands().is_empty());
}
