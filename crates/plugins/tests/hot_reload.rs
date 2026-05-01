mod common;

use pmflow_plugins::{PluginHost, PluginPaths};

#[test]
fn hot_reload_picks_up_file_edit() {
    let dir = common::plugin_dir();
    let path = common::write_plugin(
        &dir,
        "reload.lua",
        r#"
        pmflow.register_alert_rule { id="before", display_name="Before", description="Before", evaluate=function(ctx) return {} end }
        "#,
    );
    let mut host = PluginHost::discover(PluginPaths {
        paths: vec![dir.path().to_path_buf()],
    })
    .unwrap();
    assert_eq!(host.alert_rules()[0].id, "before");
    std::fs::write(
        &path,
        r#"
        pmflow.register_alert_rule { id="after", display_name="After", description="After", evaluate=function(ctx) return {} end }
        "#,
    )
    .unwrap();
    host.reload_file(&path).unwrap();
    assert!(host.alert_rules().iter().any(|rule| rule.id == "after"));
}

#[test]
fn hot_reload_resets_disabled_error_counter() {
    let dir = common::plugin_dir();
    let path = common::write_plugin(
        &dir,
        "recover.lua",
        r#"
        pmflow.register_alert_rule { id="bad", display_name="Bad", description="Bad", evaluate=function(ctx) error("bad") end }
        "#,
    );
    let mut host = common::host_for_dir(dir.path());
    let plugin_id = host.alert_rules()[0].plugin_id.clone();
    host.plugin(&plugin_id).unwrap().consecutive_errors.set(3);
    host.plugin(&plugin_id).unwrap().disabled.set(true);
    std::fs::write(
        &path,
        r#"
        pmflow.register_alert_rule { id="good", display_name="Good", description="Good", evaluate=function(ctx) return {} end }
        "#,
    )
    .unwrap();
    let plugin = host.reload_file(&path).unwrap();
    assert!(!plugin.disabled.get());
    assert_eq!(plugin.consecutive_errors.get(), 0);
    assert_eq!(host.alert_rules()[0].id, "good");
}
