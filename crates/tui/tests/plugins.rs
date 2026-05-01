use insta::assert_snapshot;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::collections::HashMap;
use std::io::Write;

use pmflow_plugins::{LuaData, PluginHost, WidgetRenderSpec};
use pmflow_tui::plugins::contributions::{
    from_lua_table, render_plugin_error, render_spec, ContributionsRegistry, RenderSpec,
};

fn get_terminal() -> Terminal<TestBackend> {
    Terminal::new(TestBackend::new(80, 20)).unwrap()
}

#[tokio::test]
async fn test_registry_registers_views_commands_tools() {
    let mut registry = ContributionsRegistry {
        widgets: HashMap::new(),
        commands: HashMap::new(),
        hooks: HashMap::new(),
    };

    let mut file = tempfile::Builder::new().suffix(".lua").tempfile().unwrap();
    write!(file, "pmflow.register_widget({{ id = 'test_widget', zone = 'custom', title = 'Test', render = function() return {{ kind = 'Text', data = 'hello' }} end }})").unwrap();
    write!(file, "\npmflow.register_chat_command({{ name = '/test_cmd', description = 'Test Command', handler = function(args, ctx) return 'test ok' end }})").unwrap();

    let mut plugin = PluginHost::load_plugin_file(file.path()).unwrap();

    for widget in plugin.registrations.widgets.drain(..) {
        registry.widgets.insert(widget.id.clone(), widget);
    }
    for command in plugin.registrations.chat_commands.drain(..) {
        registry.commands.insert(command.name.clone(), command);
    }

    assert!(registry.widgets.contains_key("test_widget"));
    assert!(registry.commands.contains_key("/test_cmd"));
    println!("Registry loaded widgets and commands successfully!");
}

#[tokio::test]
async fn test_plugin_view_renders_without_panic() {
    let mut terminal = get_terminal();

    terminal
        .draw(|f| {
            render_spec(f, f.area(), &RenderSpec::Text("Text".into()), "T");
        })
        .unwrap();
    assert_snapshot!("render_spec_text", terminal.backend());

    terminal
        .draw(|f| {
            render_spec(
                f,
                f.area(),
                &RenderSpec::Table {
                    headers: vec!["A".into()],
                    rows: vec![vec!["B".into()]],
                },
                "T",
            );
        })
        .unwrap();
    assert_snapshot!("render_spec_table", terminal.backend());

    terminal
        .draw(|f| {
            render_spec(f, f.area(), &RenderSpec::Sparkline(vec![1]), "S");
        })
        .unwrap();
    assert_snapshot!("render_spec_sparkline", terminal.backend());

    terminal
        .draw(|f| {
            render_spec(
                f,
                f.area(),
                &RenderSpec::Gauge {
                    label: "L".into(),
                    percent: 50,
                },
                "G",
            );
        })
        .unwrap();
    assert_snapshot!("render_spec_gauge", terminal.backend());

    terminal
        .draw(|f| {
            render_spec(
                f,
                f.area(),
                &RenderSpec::KeyValue(vec![("K".into(), "V".into())]),
                "K",
            );
        })
        .unwrap();
    assert_snapshot!("render_spec_keyvalue", terminal.backend());

    println!("Plugin views rendered successfully!");
}

#[tokio::test]
async fn test_plugin_command_dispatches_correctly() {
    let mut file = tempfile::Builder::new().suffix(".lua").tempfile().unwrap();
    write!(file, "pmflow.register_chat_command({{ name = '/test_cmd', description = 'Test', handler = function(args, ctx) return 'Cmd OK' end }})").unwrap();
    let plugin = PluginHost::load_plugin_file(file.path()).unwrap();
    let command = plugin.registrations.chat_commands.first().unwrap();

    let result = command
        .handle(plugin.lua(), vec![], Default::default())
        .await
        .unwrap();
    assert_eq!(result, "Cmd OK");
    println!("Plugin command dispatched correctly!");
}

#[tokio::test]
async fn test_malformed_plugin_manifest_rejected_gracefully() {
    let mut terminal = get_terminal();
    let spec = WidgetRenderSpec {
        kind: "XYZ".to_string(),
        data: LuaData::Nil,
    };
    let result = from_lua_table(&spec);
    assert!(result.is_err());

    terminal
        .draw(|f| {
            render_plugin_error(f, f.area(), "my_plugin", result.unwrap_err().as_str());
        })
        .unwrap();

    let buffer = terminal.backend().buffer();
    let content = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer.cell((x, y)).unwrap().symbol())
                .collect::<String>()
        })
        .collect::<Vec<String>>()
        .join("\n");

    assert!(content.contains("Plugin returned invalid render-spec"));
    assert_snapshot!("render_plugin_error", terminal.backend());
    println!("Malformed plugin manifest rejected gracefully!");
}
