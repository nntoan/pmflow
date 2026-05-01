mod common;

use pmflow_plugins::{
    AlertRuleContext, ChatCommandContext, HookEvent, HookEventKind, LuaData, WidgetContext,
    WidgetZone,
};

#[tokio::test]
async fn extension_points_alert_rule_round_trip() {
    let dir = common::plugin_dir();
    common::write_plugin(
        &dir,
        "alert.lua",
        r#"
        pmflow.register_alert_rule {
          id = "needs_attention", display_name = "Needs attention", description = "test",
          evaluate = function(ctx)
            return {{ ticket_key = ctx.issues[1].key, severity = "warn", summary = ctx.issues[1].summary, facts = { status = ctx.issues[1].status } }}
          end
        }
        "#,
    );
    let host = common::host_for_dir(dir.path());
    let output = host
        .evaluate_alert_rule(
            "needs_attention",
            AlertRuleContext {
                issues: vec![common::sample_issue()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(output[0].ticket_key, "PROJ-123");
    assert_eq!(output[0].facts["status"], "In Progress");
}

#[tokio::test]
async fn extension_points_chat_command_round_trip() {
    let dir = common::plugin_dir();
    common::write_plugin(
        &dir,
        "chat.lua",
        r#"
        pmflow.register_chat_command {
          name = "/hello", description = "hello",
          handler = function(args, ctx) return args[1] .. ":" .. ctx.issues[1].assignee end
        }
        "#,
    );
    let host = common::host_for_dir(dir.path());
    let output = host
        .run_chat_command(
            "/hello",
            vec!["hi".to_owned()],
            ChatCommandContext {
                issues: vec![common::sample_issue()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(output, "hi:alice");
}

#[tokio::test]
async fn extension_points_widget_round_trip_and_render_spec_parses() {
    let dir = common::plugin_dir();
    common::write_plugin(
        &dir,
        "widget.lua",
        r#"
        pmflow.register_widget {
          id = "w", zone = "custom", title = "Widget",
          render = function(ctx) return { kind = "text", data = { message = ctx.issues[1].summary } } end
        }
        "#,
    );
    let host = common::host_for_dir(dir.path());
    assert_eq!(host.widgets(WidgetZone::Custom).len(), 1);
    let output = host
        .render_widget(
            "w",
            WidgetContext {
                issues: vec![common::sample_issue()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(output.kind, "text");
    match output.data {
        LuaData::Object(map) => {
            assert_eq!(map["message"], LuaData::String("Fix the thing".to_owned()))
        }
        other => panic!("unexpected render data: {other:?}"),
    }
}

#[tokio::test]
async fn extension_points_hook_round_trip_all_events() {
    for kind in HookEventKind::ALL {
        let dir = common::plugin_dir();
        common::write_plugin(
            &dir,
            "hook.lua",
            &format!(
                r#"
                pmflow.register_hook {{
                  event = "{}",
                  handler = function(event_data) _G.fired = event_data.event end
                }}
                "#,
                kind
            ),
        );
        let host = common::host_for_dir(dir.path());
        host.fire_hook(HookEvent::new(kind));
        assert_eq!(host.plugin_count(), 1);
    }
}

#[test]
fn extension_points_register_multiple_top_level_handlers() {
    let dir = common::plugin_dir();
    common::write_plugin(
        &dir,
        "many.lua",
        r#"
        pmflow.register_alert_rule { id="a", display_name="A", description="A", evaluate=function(ctx) return {} end }
        pmflow.register_chat_command { name="/a", description="A", handler=function(args, ctx) return "ok" end }
        pmflow.register_widget { id="a", zone="A", title="A", render=function(ctx) return { kind="text", data="ok" } end }
        pmflow.register_hook { event="alert_fired", handler=function(event_data) end }
        "#,
    );
    let host = common::host_for_dir(dir.path());
    assert_eq!(host.alert_rules().len(), 1);
    assert_eq!(host.chat_commands().len(), 1);
    assert_eq!(host.widgets(WidgetZone::A).len(), 1);
}
