use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use insta::assert_snapshot;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use tempfile::TempDir;

use pmflow_common::config::{Config, PluginsConfig};
use pmflow_tui::app::{AppState, Msg, View};
use pmflow_tui::keymap::Action;
use pmflow_tui::plugin_integration::PluginIntegration;
use pmflow_tui::state::plugins_state::{PluginStatus, PluginsState};
use pmflow_tui::toast::{ToastLevel, ToastQueue};

const VALID_PLUGIN: &str = r#"
pmflow.register_chat_command {
    name = "/hello",
    description = "say hello",
    handler = function(args, ctx) return "hi" end,
}
"#;

const ANOTHER_VALID_PLUGIN: &str = r#"
pmflow.register_alert_rule {
    id = "rule-1",
    display_name = "Rule One",
    description = "first rule",
    evaluate = function(ctx) return {} end,
}
"#;

const BROKEN_PLUGIN: &str = r#"
this is not valid lua at all !@#$
"#;

fn isolated_config(plugin_dir: &Path) -> Config {
    Config {
        plugins: PluginsConfig {
            paths: vec![plugin_dir.to_path_buf()],
        },
        ..Config::default()
    }
}

#[test]
fn boot_with_zero_plugins_yields_empty_state() {
    let tmp = TempDir::new().unwrap();
    let plugin_dir = tmp.path().join("plugins-empty");
    fs::create_dir_all(&plugin_dir).unwrap();
    let cfg = isolated_config(&plugin_dir);

    let mut toasts = ToastQueue::default();
    let integration = PluginIntegration::boot(&cfg, &mut toasts);

    assert_eq!(integration.rows().len(), 0);
}

#[test]
fn boot_with_one_valid_plugin_loads_it() {
    let tmp = TempDir::new().unwrap();
    let plugin_dir = tmp.path().join("plugins-one");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(plugin_dir.join("hello.lua"), VALID_PLUGIN).unwrap();

    let cfg = isolated_config(&plugin_dir);
    let mut toasts = ToastQueue::default();
    let integration = PluginIntegration::boot(&cfg, &mut toasts);

    let rows = integration.rows();
    assert_eq!(rows.len(), 1);
    match &rows[0].status {
        PluginStatus::Loaded { contribs, .. } => {
            assert_eq!(contribs.commands, 1);
        }
        other => panic!("expected Loaded, got {other:?}"),
    }
}

#[test]
fn boot_with_many_plugins_loads_each() {
    let tmp = TempDir::new().unwrap();
    let plugin_dir = tmp.path().join("plugins-many");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(plugin_dir.join("a.lua"), VALID_PLUGIN).unwrap();
    fs::write(plugin_dir.join("b.lua"), ANOTHER_VALID_PLUGIN).unwrap();

    let cfg = isolated_config(&plugin_dir);
    let mut toasts = ToastQueue::default();
    let integration = PluginIntegration::boot(&cfg, &mut toasts);

    let rows = integration.rows();
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|r| matches!(r.status, PluginStatus::Loaded { .. })));
}

#[test]
fn boot_with_broken_plugin_records_error_and_toasts() {
    let tmp = TempDir::new().unwrap();
    let plugin_dir = tmp.path().join("plugins-broken");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(plugin_dir.join("broken.lua"), BROKEN_PLUGIN).unwrap();

    let cfg = isolated_config(&plugin_dir);
    let mut toasts = ToastQueue::default();
    let integration = PluginIntegration::boot(&cfg, &mut toasts);

    let rows = integration.rows();
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0].status, PluginStatus::Error { .. }));

    let has_error_toast = toasts.iter().any(|t| t.level == ToastLevel::Error);
    assert!(has_error_toast, "expected an error toast on broken boot");
}

#[test]
fn hot_reload_picks_up_modified_file() {
    let tmp = TempDir::new().unwrap();
    let plugin_dir = tmp.path().join("plugins-reload");
    fs::create_dir_all(&plugin_dir).unwrap();
    let plugin_path = plugin_dir.join("p.lua");
    fs::write(&plugin_path, VALID_PLUGIN).unwrap();

    let cfg = isolated_config(&plugin_dir);
    let mut toasts = ToastQueue::default();
    let mut integration = PluginIntegration::boot(&cfg, &mut toasts);
    assert_eq!(integration.rows().len(), 1);
    let toast_count_before = toasts.len();

    fs::write(&plugin_path, ANOTHER_VALID_PLUGIN).unwrap();
    std::thread::sleep(Duration::from_millis(900));
    integration.poll_events(&mut toasts);

    let rows = integration.rows();
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0].status, PluginStatus::Loaded { .. }));
    assert!(toasts.len() > toast_count_before, "expected a reload toast");
}

#[test]
fn deleted_plugin_marks_unloaded() {
    let tmp = TempDir::new().unwrap();
    let plugin_dir = tmp.path().join("plugins-del");
    fs::create_dir_all(&plugin_dir).unwrap();
    let plugin_path = plugin_dir.join("p.lua");
    fs::write(&plugin_path, VALID_PLUGIN).unwrap();

    let cfg = isolated_config(&plugin_dir);
    let mut toasts = ToastQueue::default();
    let mut integration = PluginIntegration::boot(&cfg, &mut toasts);
    assert_eq!(integration.rows().len(), 1);

    fs::remove_file(&plugin_path).unwrap();
    std::thread::sleep(Duration::from_millis(900));
    integration.poll_events(&mut toasts);

    let rows = integration.rows();
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0].status, PluginStatus::Unloaded { .. }));
}

#[test]
fn toast_auto_dismisses_after_ttl() {
    let mut q = ToastQueue::new(5, Duration::from_millis(50));
    q.push(ToastLevel::Info, "transient");
    assert_eq!(q.len(), 1);
    std::thread::sleep(Duration::from_millis(120));
    q.tick();
    assert_eq!(q.len(), 0);
}

#[test]
fn status_pane_renders_all_states() {
    use pmflow_tui::state::plugins_state::{Contribs, PluginRow};

    let mut state = PluginsState::new();
    state.set_rows(vec![
        PluginRow {
            name: "loaded.lua".into(),
            path: PathBuf::from("/x/loaded.lua"),
            status: PluginStatus::Loaded {
                version: "1.0.0".into(),
                contribs: Contribs {
                    commands: 1,
                    widgets: 2,
                    alert_rules: 3,
                    hooks: 4,
                },
            },
        },
        PluginRow {
            name: "error.lua".into(),
            path: PathBuf::from("/x/error.lua"),
            status: PluginStatus::Error {
                message: "syntax error".into(),
            },
        },
        PluginRow {
            name: "unloaded.lua".into(),
            path: PathBuf::from("/x/unloaded.lua"),
            status: PluginStatus::Unloaded { version: None },
        },
        PluginRow {
            name: "disabled.lua".into(),
            path: PathBuf::from("/x/disabled.lua"),
            status: PluginStatus::Disabled {
                version: Some("0.9.0".into()),
            },
        },
    ]);

    let mut term: Terminal<TestBackend> = Terminal::new(TestBackend::new(100, 12)).unwrap();
    term.draw(|f| {
        let area = f.area();
        pmflow_tui::views::plugins::render(f, area, &mut state);
    })
    .unwrap();

    let buf = term.backend().buffer().clone();
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    assert_snapshot!("plugins_status_pane_all_states", out);
}

#[test]
fn slash_plugins_command_opens_pane() {
    let mut app = AppState::new();
    app.current_view = View::Chat;
    app.chat_state.input.insert_str("/plugins");

    app.update(Msg::Action(Action::ChatSubmit));

    assert_eq!(app.current_view, View::Plugins);
}

#[test]
fn debounce_collapses_rapid_writes() {
    let tmp = TempDir::new().unwrap();
    let plugin_dir = tmp.path().join("plugins-debounce");
    fs::create_dir_all(&plugin_dir).unwrap();
    let plugin_path = plugin_dir.join("p.lua");
    fs::write(&plugin_path, VALID_PLUGIN).unwrap();

    let cfg = isolated_config(&plugin_dir);
    let mut toasts = ToastQueue::default();
    let mut integration = PluginIntegration::boot(&cfg, &mut toasts);
    let toast_count_before = toasts.len();

    for _ in 0..5 {
        fs::write(&plugin_path, ANOTHER_VALID_PLUGIN).unwrap();
        std::thread::sleep(Duration::from_millis(40));
    }
    std::thread::sleep(Duration::from_millis(900));
    integration.poll_events(&mut toasts);

    let new_toasts = toasts.len() - toast_count_before;
    assert!(
        new_toasts <= 2,
        "expected ≤2 reload toasts after debounce, got {new_toasts}"
    );
}
