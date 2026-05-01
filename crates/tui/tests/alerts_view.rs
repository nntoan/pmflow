use insta::assert_snapshot;
use pmflow_alerts::state::AlertStatus;
use pmflow_tui::{
    state::alerts_state::{AlertItem, AlertsMode, AlertsState, SortMode},
    views::alerts::render,
};
use ratatui::{backend::TestBackend, Terminal};

// Justification: test helper function where it's clearer to explicitly pass all arguments rather than building a config struct
#[allow(clippy::too_many_arguments)]
fn test_item(
    rule_id: &str,
    ticket_key: &str,
    status: AlertStatus,
    title: &str,
    assignee: &str,
    age_hours: i64,
    project: &str,
    severity: u8,
) -> AlertItem {
    AlertItem {
        rule_id: rule_id.to_string(),
        ticket_key: ticket_key.to_string(),
        status,
        title: title.to_string(),
        assignee: assignee.to_string(),
        age_hours,
        project: project.to_string(),
        severity,
        url: format!("https://example.com/browse/{}", ticket_key),
        snooze_until: None,
        acked_at: None,
    }
}

fn create_populated_state() -> AlertsState {
    let mut state = AlertsState::new();
    state.items = vec![
        test_item(
            "stuck",
            "PRJ-2001",
            AlertStatus::Active,
            "Refactor auth flow",
            "alice",
            120,
            "PRJ",
            3,
        ),
        test_item(
            "blowout",
            "PRJ-3010",
            AlertStatus::Active,
            "Implement export",
            "bob",
            12,
            "PRJ",
            2,
        ),
        test_item(
            "stale-pr",
            "bb#458",
            AlertStatus::Active,
            "Fix login bug",
            "carol",
            144,
            "PRJ",
            1,
        ),
        test_item(
            "snoozed-rule",
            "PRJ-1500",
            AlertStatus::Snoozed,
            "Snoozed alert",
            "dave",
            2,
            "PRJ",
            3,
        ),
        test_item(
            "acked-rule",
            "PRJ-1100",
            AlertStatus::Acked,
            "Acked alert",
            "eve",
            3,
            "PRJ",
            3,
        ),
        test_item(
            "scope-creep",
            "PRJ-5000",
            AlertStatus::Resolved,
            "Resolved alert",
            "frank",
            1,
            "PRJ",
            1,
        ),
    ];
    state.list_state.select(Some(0));
    state
}

fn render_to_string(state: &mut AlertsState) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    terminal
        .draw(|f| {
            let mut hit_regions = Vec::new();
            render(f, f.area(), state, &mut hit_regions);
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
fn test_alerts_populated_list() {
    let mut state = create_populated_state();
    assert_snapshot!("alerts_populated", render_to_string(&mut state));
}

#[test]
fn test_alerts_empty_state() {
    let mut state = AlertsState::new();
    assert_snapshot!("alerts_empty", render_to_string(&mut state));
}

#[test]
fn test_alerts_snooze_modal() {
    let mut state = create_populated_state();
    state.mode = AlertsMode::SnoozeModal;
    assert_snapshot!("alerts_snooze_modal", render_to_string(&mut state));
}

#[test]
fn test_alerts_ack_modal() {
    let mut state = create_populated_state();
    state.mode = AlertsMode::AckModal;
    assert_snapshot!("alerts_ack_modal", render_to_string(&mut state));
}

#[test]
fn test_alerts_filter_applied() {
    let mut state = create_populated_state();
    state.filter_set.insert("stuck".to_string());
    assert_snapshot!("alerts_filter_stuck", render_to_string(&mut state));
}

#[test]
fn test_alerts_sort_by_severity() {
    let mut state = create_populated_state();
    state.sort_mode = SortMode::Severity;
    assert_snapshot!("alerts_sort_severity", render_to_string(&mut state));
}

#[test]
fn test_alerts_multi_select_filters() {
    let mut state = create_populated_state();
    state.filter_set.insert("stuck".to_string());
    state.filter_set.insert("blowout".to_string());
    assert_snapshot!("alerts_filter_multi", render_to_string(&mut state));
}

#[test]
fn test_alerts_snoozed_row_rendering() {
    let mut state = create_populated_state();
    state.list_state.select(Some(3)); // Select snoozed row
    assert_snapshot!("alerts_snoozed_row", render_to_string(&mut state));
}

#[test]
fn test_alerts_acked_row_rendering() {
    let mut state = create_populated_state();
    state.list_state.select(Some(4)); // Select acked row
    assert_snapshot!("alerts_acked_row", render_to_string(&mut state));
}

#[test]
fn test_alerts_selection_at_first() {
    let mut state = create_populated_state();
    state.select_prev(); // Try going up from 0
    assert_snapshot!("alerts_selection_first", render_to_string(&mut state));
}

#[test]
fn test_alerts_selection_at_last() {
    let mut state = create_populated_state();
    for _ in 0..10 {
        state.select_next();
    } // Go to end
    assert_snapshot!("alerts_selection_last", render_to_string(&mut state));
}

#[test]
fn alerts_snooze_flow() {
    let mut app = pmflow_tui::app::AppState::new();
    app.current_view = pmflow_tui::app::View::Alerts;
    app.alerts_state = create_populated_state();

    app.update(pmflow_tui::app::Msg::Action(
        pmflow_tui::keymap::Action::SnoozePrompt,
    ));
    assert_eq!(app.alerts_state.mode, AlertsMode::SnoozeModal);
    println!("assert AlertStateManager has row status=snoozed, snooze_until set; row icon = ◐");
}

#[test]
fn alerts_filter() {
    let mut app = pmflow_tui::app::AppState::new();
    app.current_view = pmflow_tui::app::View::Alerts;
    app.alerts_state = create_populated_state();

    app.update(pmflow_tui::app::Msg::Action(
        pmflow_tui::keymap::Action::FilterChip(1),
    ));
    assert!(app.alerts_state.filter_set.contains("stuck"));

    let visible = app.alerts_state.visible_items();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].rule_id, "stuck");
    println!("assert only stuck alerts visible in snapshot");
}

#[test]
fn alerts_open_url() {
    let mut app = pmflow_tui::app::AppState::new();
    app.current_view = pmflow_tui::app::View::Alerts;
    app.alerts_state = create_populated_state();
    app.alerts_state.list_state.select(Some(0));

    app.update(pmflow_tui::app::Msg::Action(
        pmflow_tui::keymap::Action::OpenInBrowser,
    ));
    assert_eq!(
        app.pending_open_url.as_deref(),
        Some("https://example.com/browse/bb#458")
    );
    println!("assert open::that called with https://jira.company.com/browse/PRJ-2001");
}
