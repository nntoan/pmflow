//! Mouse hit-test integration tests (T28).
//!
//! Constructs `crossterm::event::MouseEvent` values directly — no
//! terminal init, no ratatui rendering — and asserts that the
//! `MouseDispatcher` + `AppState` hit-region machinery resolves them
//! to the right `Action` / `pending_open_url` outcomes.

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use pmflow_tui::app::{AppState, Msg};
use pmflow_tui::keymap::Action;
use pmflow_tui::mouse::{HitRegion, HitTarget, MouseDispatcher, MouseOutcome, ZoneId};
use ratatui::layout::Rect;

fn click(col: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: col,
        row,
        modifiers: KeyModifiers::empty(),
    }
}

fn scroll(kind: MouseEventKind, col: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column: col,
        row,
        modifiers: KeyModifiers::empty(),
    }
}

#[test]
fn mouse_click_tab_switches_project() {
    let regions = vec![
        HitRegion::new(Rect::new(0, 1, 10, 1), HitTarget::Tab(0)),
        HitRegion::new(Rect::new(10, 1, 10, 1), HitTarget::Tab(1)),
        HitRegion::new(Rect::new(20, 1, 10, 1), HitTarget::Tab(2)),
    ];
    let out = MouseDispatcher::new().dispatch(click(15, 1), &regions);
    assert_eq!(out, Some(MouseOutcome::Action(Action::SelectProject(1))));
}

#[test]
fn mouse_tab_click_routes_to_clicked_tab_not_focused() {
    let regions = vec![
        HitRegion::new(Rect::new(0, 1, 10, 1), HitTarget::Tab(0)),
        HitRegion::new(Rect::new(10, 1, 10, 1), HitTarget::Tab(1)),
    ];

    let mut focused = 0;
    let mut received = None;
    let out = MouseDispatcher::new().dispatch(click(15, 1), &regions);

    assert_eq!(focused, 0, "precondition: tab 0 starts focused");
    assert_eq!(out, Some(MouseOutcome::Action(Action::SelectProject(1))));
    if let Some(MouseOutcome::Action(Action::SelectProject(idx))) = out {
        focused = idx;
        received = Some(idx);
    }
    assert_eq!(focused, 1);
    assert_eq!(received, Some(1));
}

#[test]
fn mouse_tab_click_updates_appstate_active_project() {
    let mut app = AppState::new();
    app.dashboard.projects = vec!["PRJ".into(), "OPS".into(), "ENG".into()];
    app.register_hit_region(Rect::new(0, 1, 10, 1), HitTarget::Tab(0));
    app.register_hit_region(Rect::new(10, 1, 10, 1), HitTarget::Tab(1));

    let msg = app.handle_terminal_event(crossterm::event::Event::Mouse(click(15, 1)));
    assert_eq!(msg, Some(Msg::Action(Action::SelectProject(1))));
    if let Some(msg) = msg {
        app.update(msg);
    }

    assert_eq!(app.dashboard.active_project_idx, 1);
}

#[test]
fn mouse_click_zone_focuses_zone() {
    let regions = vec![
        HitRegion::new(Rect::new(0, 0, 30, 20), HitTarget::Zone(ZoneId::A)),
        HitRegion::new(Rect::new(30, 0, 30, 20), HitTarget::Zone(ZoneId::B)),
        HitRegion::new(Rect::new(60, 0, 30, 20), HitTarget::Zone(ZoneId::C)),
    ];
    let out = MouseDispatcher::new().dispatch(click(45, 5), &regions);
    assert_eq!(out, Some(MouseOutcome::Action(Action::FocusNext)));
}

#[test]
fn mouse_scroll_wheel_up() {
    let regions = vec![HitRegion::new(
        Rect::new(0, 0, 80, 24),
        HitTarget::ChatScrollback,
    )];
    let out = MouseDispatcher::new().dispatch(scroll(MouseEventKind::ScrollUp, 10, 10), &regions);
    assert_eq!(out, Some(MouseOutcome::Action(Action::ScrollUp)));
}

#[test]
fn mouse_scroll_wheel_down() {
    let regions = vec![HitRegion::new(
        Rect::new(0, 0, 80, 24),
        HitTarget::ChatScrollback,
    )];
    let out = MouseDispatcher::new().dispatch(scroll(MouseEventKind::ScrollDown, 10, 10), &regions);
    assert_eq!(out, Some(MouseOutcome::Action(Action::ScrollDown)));
}

#[test]
fn mouse_click_chat_link_emits_open_url() {
    let url = "https://example.com/issue/42".to_string();
    let regions = vec![
        HitRegion::new(Rect::new(0, 0, 80, 20), HitTarget::ChatScrollback),
        HitRegion::new(Rect::new(5, 5, 25, 1), HitTarget::ChatLink(url.clone())),
    ];
    let out = MouseDispatcher::new().dispatch(click(10, 5), &regions);
    assert_eq!(out, Some(MouseOutcome::OpenUrl(url)));
}

#[test]
fn mouse_click_outside_any_region_is_noop() {
    let regions = vec![HitRegion::new(Rect::new(0, 0, 10, 10), HitTarget::Tab(0))];
    let out = MouseDispatcher::new().dispatch(click(50, 50), &regions);
    assert!(
        out.is_none(),
        "expected None outside any region, got {:?}",
        out
    );
}

#[test]
fn hit_regions_cleared_between_renders() {
    let mut app = AppState::new();
    app.register_hit_region(Rect::new(0, 0, 10, 1), HitTarget::Tab(0));
    app.register_hit_region(Rect::new(10, 0, 10, 1), HitTarget::Tab(1));
    assert_eq!(app.hit_regions.len(), 2);

    app.begin_frame();
    assert!(app.hit_regions.is_empty());

    app.register_hit_region(Rect::new(0, 0, 5, 1), HitTarget::Tab(0));
    assert_eq!(app.hit_regions.len(), 1);
}

#[test]
fn multi_region_priority_last_registered_wins() {
    let url = "https://example.com".to_string();
    let regions = vec![
        HitRegion::new(Rect::new(0, 0, 80, 20), HitTarget::ChatScrollback),
        HitRegion::new(Rect::new(10, 5, 20, 1), HitTarget::ChatLink(url.clone())),
    ];
    let on_link = MouseDispatcher::new().dispatch(click(15, 5), &regions);
    assert_eq!(on_link, Some(MouseOutcome::OpenUrl(url)));

    let off_link = MouseDispatcher::new().dispatch(click(40, 10), &regions);
    assert_eq!(off_link, Some(MouseOutcome::Action(Action::ScrollDown)));
}

#[test]
fn shift_drag_preserved_for_terminal_text_select() {
    let regions = vec![HitRegion::new(Rect::new(0, 0, 10, 10), HitTarget::Tab(0))];
    let mut e = click(1, 1);
    e.modifiers = KeyModifiers::SHIFT;
    assert_eq!(MouseDispatcher::new().dispatch(e, &regions), None);
}

#[test]
fn appstate_routes_chat_link_click_to_pending_open_url() {
    let mut app = AppState::new();
    let url = "https://example.com/x".to_string();
    app.register_hit_region(Rect::new(0, 0, 50, 1), HitTarget::ChatLink(url.clone()));

    let msg = app.handle_terminal_event(crossterm::event::Event::Mouse(click(10, 0)));
    assert!(msg.is_none(), "OpenUrl outcomes do not produce a Msg");
    assert_eq!(app.take_pending_open_url(), Some(url));
    assert_eq!(app.take_pending_open_url(), None, "drained on take");
}

#[test]
fn appstate_routes_alert_row_click_to_drill_action() {
    let mut app = AppState::new();
    app.register_hit_region(Rect::new(0, 3, 80, 1), HitTarget::AlertRow(2));
    let msg = app.handle_terminal_event(crossterm::event::Event::Mouse(click(5, 3)));
    assert_eq!(msg, Some(Msg::Action(Action::Drill)));
}
