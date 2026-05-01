//! Keymap behavioral tests — exhaustive per-view bindings, vim+arrow
//! equivalence, Ctrl-R reverse-search, slash-command mode, snooze flow,
//! and the q-in-chat exclusion.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pmflow_tui::app::View;
use pmflow_tui::keymap::{is_slash_command_start, Action, Keymap, ReverseSearch};

fn k(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::empty())
}
fn kc(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}
fn ks(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::SHIFT)
}

#[test]
fn keymap_global_bindings_dashboard() {
    let km = Keymap::new();
    let v = View::Dashboard;

    assert_eq!(km.resolve(v, k(KeyCode::Char('q'))), Some(Action::Quit));
    assert_eq!(km.resolve(v, kc(KeyCode::Char('c'))), Some(Action::Quit));
    assert_eq!(km.resolve(v, k(KeyCode::Char('?'))), Some(Action::Help));
    assert_eq!(km.resolve(v, k(KeyCode::Tab)), Some(Action::NextProject));
    assert_eq!(
        km.resolve(v, k(KeyCode::BackTab)),
        Some(Action::PrevProject)
    );
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('1'))),
        Some(Action::SwitchView(View::Dashboard))
    );
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('2'))),
        Some(Action::SwitchView(View::Chat))
    );
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('3'))),
        Some(Action::SwitchView(View::Alerts))
    );
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('4'))),
        Some(Action::SwitchView(View::Help))
    );
}

#[test]
fn keymap_manual_refresh_lower_and_upper() {
    let km = Keymap::new();
    assert_eq!(
        km.resolve(View::Dashboard, k(KeyCode::Char('r'))),
        Some(Action::ManualRefresh { all: false })
    );
    assert_eq!(
        km.resolve(View::Dashboard, k(KeyCode::Char('R'))),
        Some(Action::ManualRefresh { all: true })
    );
    assert_eq!(
        km.resolve(View::Dashboard, ks(KeyCode::Char('R'))),
        Some(Action::ManualRefresh { all: true })
    );
}

#[test]
fn keymap_vim_arrow_equiv_dashboard() {
    let km = Keymap::new();
    let v = View::Dashboard;
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('j'))),
        Some(Action::ScrollDown)
    );
    assert_eq!(km.resolve(v, k(KeyCode::Down)), Some(Action::ScrollDown));
    assert_eq!(km.resolve(v, k(KeyCode::Char('k'))), Some(Action::ScrollUp));
    assert_eq!(km.resolve(v, k(KeyCode::Up)), Some(Action::ScrollUp));
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('h'))),
        Some(Action::FocusPrev)
    );
    assert_eq!(km.resolve(v, k(KeyCode::Left)), Some(Action::FocusPrev));
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('l'))),
        Some(Action::FocusNext)
    );
    assert_eq!(km.resolve(v, k(KeyCode::Right)), Some(Action::FocusNext));
    assert_eq!(km.resolve(v, k(KeyCode::Enter)), Some(Action::Drill));
}

#[test]
fn keymap_vim_arrow_equiv_alerts() {
    let km = Keymap::new();
    let v = View::Alerts;
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('j'))),
        Some(Action::ScrollDown)
    );
    assert_eq!(km.resolve(v, k(KeyCode::Down)), Some(Action::ScrollDown));
    assert_eq!(km.resolve(v, k(KeyCode::Char('k'))), Some(Action::ScrollUp));
    assert_eq!(km.resolve(v, k(KeyCode::Up)), Some(Action::ScrollUp));
}

#[test]
fn keymap_alerts_actions() {
    let km = Keymap::new();
    let v = View::Alerts;
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('s'))),
        Some(Action::SnoozePrompt)
    );
    assert_eq!(km.resolve(v, k(KeyCode::Char('a'))), Some(Action::Ack));
    assert_eq!(
        km.resolve(v, k(KeyCode::Enter)),
        Some(Action::OpenInBrowser)
    );
}

#[test]
fn keymap_q_in_chat() {
    let km = Keymap::new();
    let res = km.resolve(View::Chat, k(KeyCode::Char('q')));
    assert_eq!(res, Some(Action::ChatInput('q')));
    assert_ne!(res, Some(Action::Quit));
}

#[test]
fn keymap_chat_ctrl_c_still_quits() {
    let km = Keymap::new();
    assert_eq!(
        km.resolve(View::Chat, kc(KeyCode::Char('c'))),
        Some(Action::Quit)
    );
}

#[test]
fn keymap_chat_submit_and_newline() {
    let km = Keymap::new();
    assert_eq!(
        km.resolve(View::Chat, k(KeyCode::Enter)),
        Some(Action::ChatSubmit)
    );
    assert_eq!(
        km.resolve(View::Chat, ks(KeyCode::Enter)),
        Some(Action::ChatNewline)
    );
}

#[test]
fn keymap_chat_history_cycle() {
    let km = Keymap::new();
    assert_eq!(
        km.resolve(View::Chat, k(KeyCode::Up)),
        Some(Action::ChatHistoryUp)
    );
    assert_eq!(
        km.resolve(View::Chat, k(KeyCode::Down)),
        Some(Action::ChatHistoryDown)
    );
}

#[test]
fn keymap_chat_reverse_search_and_esc() {
    let km = Keymap::new();
    assert_eq!(
        km.resolve(View::Chat, kc(KeyCode::Char('r'))),
        Some(Action::ChatReverseSearch)
    );
    assert_eq!(
        km.resolve(View::Chat, k(KeyCode::Esc)),
        Some(Action::ChatEsc)
    );
}

#[test]
fn keymap_chat_typing_produces_input() {
    let km = Keymap::new();
    for ch in ['a', '/', '1', '?', 'Z'] {
        let evt = if ch.is_ascii_uppercase() {
            ks(KeyCode::Char(ch))
        } else {
            k(KeyCode::Char(ch))
        };
        assert_eq!(
            km.resolve(View::Chat, evt),
            Some(Action::ChatInput(ch)),
            "char {ch}"
        );
    }
}

#[test]
fn keymap_slash_command_mode_only_at_buffer_start() {
    assert!(is_slash_command_start("", '/'));
    assert!(!is_slash_command_start("hello", '/'));
    assert!(!is_slash_command_start("", 'a'));
}

#[test]
fn keymap_reverse_search_fixture_match() {
    let history = vec![
        "hello there".to_string(),
        "What is going on with PRJ-1234 last sprint".to_string(),
        "weather check".to_string(),
    ];
    let mut rs = ReverseSearch::new(history);
    for c in "spri".chars() {
        rs.push(c);
    }
    assert_eq!(
        rs.current(),
        Some("What is going on with PRJ-1234 last sprint")
    );
}

#[test]
fn keymap_reverse_search_cycles_older_then_newer() {
    let history = vec![
        "alpha sprint planning".to_string(),
        "beta sprint review".to_string(),
        "gamma sprint retro".to_string(),
    ];
    let mut rs = ReverseSearch::new(history);
    for c in "sprint".chars() {
        rs.push(c);
    }
    assert_eq!(rs.current(), Some("gamma sprint retro"));
    rs.older();
    assert_eq!(rs.current(), Some("beta sprint review"));
    rs.older();
    assert_eq!(rs.current(), Some("alpha sprint planning"));
    rs.older();
    assert_eq!(rs.current(), Some("alpha sprint planning"));
    rs.newer();
    assert_eq!(rs.current(), Some("beta sprint review"));
}

#[test]
fn keymap_reverse_search_empty_query_no_matches() {
    let rs = ReverseSearch::new(vec!["foo".into(), "bar".into()]);
    assert!(rs.matches().is_empty());
    assert_eq!(rs.current(), None);
}

#[test]
fn keymap_snooze_flow_emits_prompt() {
    let km = Keymap::new();
    let action = km.resolve(View::Alerts, k(KeyCode::Char('s')));
    assert_eq!(action, Some(Action::SnoozePrompt));
}

#[test]
fn keymap_help_view_consumes_only_global() {
    let km = Keymap::new();
    let v = View::Help;
    assert_eq!(km.resolve(v, k(KeyCode::Char('q'))), Some(Action::Quit));
    assert_eq!(
        km.resolve(v, k(KeyCode::Char('1'))),
        Some(Action::SwitchView(View::Dashboard))
    );
    assert_eq!(km.resolve(v, k(KeyCode::Char('j'))), None);
}
