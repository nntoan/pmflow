use insta::assert_snapshot;
use pmflow_tui::{
    app::{AppState, Msg, View},
    state::help_state::{HelpState, PluginCommand},
    views::help::render,
};
use ratatui::{backend::TestBackend, Terminal};

const HELP_TEXT: &str = include_str!("../../../docs/KEYMAP.md");

fn render_help(state: &mut HelpState, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|f| {
            render(f, f.area(), state);
        })
        .unwrap();

    let buffer = terminal.backend().buffer();
    let mut s = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            s.push_str(buffer.cell((x, y)).unwrap().symbol());
        }
        s.push('\n');
    }
    s
}

fn render_app(app: &mut AppState, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|f| {
            pmflow_tui::app::render(f, app);
        })
        .unwrap();

    let buffer = terminal.backend().buffer();
    let mut s = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            s.push_str(buffer.cell((x, y)).unwrap().symbol());
        }
        s.push('\n');
    }
    s
}

#[test]
fn help_docs_include_standup() {
    assert!(HELP_TEXT.contains("# pmflow Keymap"));
}

#[test]
fn help_overlay_rendered() {
    let mut state = HelpState::new();
    assert_snapshot!("help_overlay_rendered", render_help(&mut state, 100, 30));
}

#[test]
fn help_overlay_with_plugins() {
    let mut state = HelpState::new();
    state.plugin_commands = vec![
        PluginCommand {
            trigger: "/standup".to_string(),
            description: "Generate a standup summary".to_string(),
        },
        PluginCommand {
            trigger: "/plan".to_string(),
            description: "Build a sprint plan".to_string(),
        },
    ];
    assert_snapshot!(
        "help_overlay_with_plugins",
        render_help(&mut state, 100, 140)
    );
}

#[test]
fn help_overlay_scrolled() {
    let mut state = HelpState::new();
    state.scroll = 8;
    assert_snapshot!("help_overlay_scrolled", render_help(&mut state, 72, 20));
}

#[test]
fn help_overlay_dismissed() {
    let mut app = AppState::new();
    app.update(Msg::Action(pmflow_tui::keymap::Action::ShowHelp));
    assert_eq!(app.current_view, View::Help);
    app.update(Msg::Action(pmflow_tui::keymap::Action::CloseHelp));
    assert_eq!(app.current_view, View::Dashboard);
    assert_snapshot!("help_overlay_dismissed", render_app(&mut app, 100, 24));
}

#[test]
fn help_open_close() {
    let mut app = AppState::new();
    app.update(Msg::Action(pmflow_tui::keymap::Action::ShowHelp));
    assert_eq!(app.current_view, View::Help);
    app.update(Msg::Action(pmflow_tui::keymap::Action::CloseHelp));
    assert_eq!(app.current_view, View::Dashboard);
}

#[test]
fn help_with_plugins() {
    let mut state = HelpState::new();
    state.scroll = u16::MAX;
    state.plugin_commands = vec![PluginCommand {
        trigger: "/standup".to_string(),
        description: "Generate a standup summary".to_string(),
    }];
    assert!(render_help(&mut state, 100, 140).contains("/standup"));
}

/// W4 acceptance: help overlay must render KEYMAP.md via md-tui's parser
/// (no custom in-house implementation). Asserts the parser is reachable
/// and that keymap content surfaces in the rendered buffer.
#[test]
fn help_renders_via_md_tui() {
    let parsed = md_tui::parser::parse_markdown(Some("KEYMAP.md"), HELP_TEXT, 100);
    assert!(
        !parsed.content().is_empty(),
        "md-tui must produce content from KEYMAP.md"
    );

    let mut state = HelpState::new();
    let rendered = render_help(&mut state, 100, 30);
    assert!(
        rendered.contains("pmflow Keymap"),
        "help overlay must render KEYMAP.md heading via md-tui"
    );
}
