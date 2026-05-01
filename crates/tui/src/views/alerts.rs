use crate::mouse::{HitRegion, HitTarget};
use crate::state::alerts_state::{AlertsMode, AlertsState, SortMode};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
    Frame,
};

pub const FILTER_CHIPS: &[&str] = &[
    "all",
    "stuck",
    "blocked",
    "stale-pr",
    "blowout",
    "scope-creep",
];

pub fn render(
    f: &mut Frame,
    area: Rect,
    state: &mut AlertsState,
    hit_regions: &mut Vec<HitRegion>,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Stats
            Constraint::Length(1), // Filters
            Constraint::Length(1), // Sort
            Constraint::Min(5),    // List
            Constraint::Length(1), // Detail/Hotkeys
        ])
        .split(area);

    let active_count = state
        .items
        .iter()
        .filter(|i| i.status == pmflow_alerts::state::AlertStatus::Active)
        .count();
    let snoozed_count = state
        .items
        .iter()
        .filter(|i| i.status == pmflow_alerts::state::AlertStatus::Snoozed)
        .count();
    let acked_count = state
        .items
        .iter()
        .filter(|i| i.status == pmflow_alerts::state::AlertStatus::Acked)
        .count();

    // 1. Stats line
    let stats_text = Line::from(vec![
        Span::styled(
            format!(" {} active ", active_count),
            Style::default().fg(Color::Red),
        ),
        Span::raw("│"),
        Span::styled(
            format!(" {} snoozed ", snoozed_count),
            Style::default().fg(Color::Yellow),
        ),
        Span::raw("│"),
        Span::styled(
            format!(" {} acked (24h) ", acked_count),
            Style::default().fg(Color::Green),
        ),
    ]);
    f.render_widget(Paragraph::new(stats_text), chunks[0]);

    // 2. Filters
    let mut filter_spans = vec![Span::raw("Filter: ")];

    let mut current_x = chunks[1].x + 8; // "Filter: " is 8 chars

    for (i, chip) in FILTER_CHIPS.iter().enumerate() {
        let is_selected = if *chip == "all" {
            state.filter_set.is_empty()
        } else {
            state.filter_set.contains(*chip)
        };

        let style = if is_selected {
            Style::default().fg(Color::Black).bg(Color::White)
        } else {
            Style::default().fg(Color::Gray)
        };

        let text = format!("[{}] ", chip);
        let width = text.chars().count() as u16;

        filter_spans.push(Span::styled(text, style));

        hit_regions.push(HitRegion::new(
            Rect::new(current_x, chunks[1].y, width, 1),
            HitTarget::FilterChip(i as u8),
        ));

        current_x += width;
    }
    f.render_widget(Paragraph::new(Line::from(filter_spans)), chunks[1]);

    // 3. Sort
    let sort_spans = vec![
        Span::raw("Sort:   "),
        Span::styled(
            if state.sort_mode == SortMode::Age {
                "[age ▼] "
            } else {
                "[age] "
            },
            if state.sort_mode == SortMode::Age {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            },
        ),
        Span::styled(
            if state.sort_mode == SortMode::Severity {
                "[severity ▼] "
            } else {
                "[severity] "
            },
            if state.sort_mode == SortMode::Severity {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            },
        ),
        Span::styled(
            if state.sort_mode == SortMode::Project {
                "[project ▼] "
            } else {
                "[project] "
            },
            if state.sort_mode == SortMode::Project {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            },
        ),
    ];
    f.render_widget(Paragraph::new(Line::from(sort_spans)), chunks[2]);

    // 4. List
    let visible = state.visible_items();
    if visible.is_empty() {
        let empty_text = if let Some(last) = state.last_sync {
            format!(
                "No alerts. All projects healthy as of {}.",
                last.format("%Y-%m-%d %H:%M")
            )
        } else {
            "No alerts. All projects healthy as of right now.".to_string()
        };
        f.render_widget(
            Paragraph::new(empty_text).style(Style::default().fg(Color::Gray)),
            chunks[3],
        );
    } else {
        let items: Vec<ListItem> = visible
            .iter()
            .map(|item| {
                let (icon, color) = match item.status {
                    pmflow_alerts::state::AlertStatus::Active => ("●", Color::Red),
                    pmflow_alerts::state::AlertStatus::Snoozed => ("◐", Color::Yellow),
                    pmflow_alerts::state::AlertStatus::Acked => ("✓", Color::Green),
                    pmflow_alerts::state::AlertStatus::Resolved => ("✓", Color::DarkGray),
                };

                let mut age_str = format!("{}h", item.age_hours);
                if item.status == pmflow_alerts::state::AlertStatus::Snoozed {
                    age_str = "snoozed".to_string(); // Mock for snoozed
                } else if item.status == pmflow_alerts::state::AlertStatus::Acked {
                    age_str = "acked".to_string();
                }

                let text = Line::from(vec![
                    Span::styled(format!("{} ", icon), Style::default().fg(color)),
                    Span::styled(
                        format!("{:<12} ", format!("[{}]", item.rule_id)),
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::styled(
                        format!("{:<10} ", item.project),
                        Style::default().fg(Color::Magenta),
                    ),
                    Span::styled(
                        format!("{:<8} ", item.assignee),
                        Style::default().fg(Color::Gray),
                    ),
                    Span::styled(
                        format!("{:<6} ", age_str),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::raw(item.title.clone()),
                ]);
                ListItem::new(text)
            })
            .collect();

        let list = List::new(items)
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
            .highlight_symbol("");

        f.render_stateful_widget(list, chunks[3], &mut state.list_state);

        // Add hit regions for visible rows roughly
        let max_visible = chunks[3].height as usize;
        let offset = state
            .list_state
            .selected()
            .unwrap_or(0)
            .saturating_sub(max_visible / 2);
        for i in 0..max_visible.min(visible.len()) {
            hit_regions.push(HitRegion::new(
                Rect::new(chunks[3].x, chunks[3].y + i as u16, chunks[3].width, 1),
                HitTarget::AlertRow(offset + i),
            ));
        }
    }

    // 5. Hotkeys
    let mut hotkeys = vec![Span::raw("Selected: none")];
    if let Some(sel) = state.get_selected() {
        hotkeys = vec![
            Span::raw(format!("Selected: {} │ ", sel.ticket_key)),
            Span::raw("s snooze │ "),
            Span::raw("a ack │ "),
            Span::raw("Enter open in browser │ "),
            Span::raw("/ filter"),
        ];
    }
    f.render_widget(Paragraph::new(Line::from(hotkeys)), chunks[4]);

    // Render Modals
    if state.mode == AlertsMode::SnoozeModal {
        let modal_area = centered_rect(50, 4, area);
        f.render_widget(Clear, modal_area);

        let block = Block::default()
            .title(format!(
                " Snooze {} ",
                state
                    .get_selected()
                    .map(|i| i.ticket_key.clone())
                    .unwrap_or_default()
            ))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Yellow));

        let inner_area = block.inner(modal_area);
        f.render_widget(block, modal_area);

        let text = vec![
            Line::from("Duration: [30m] [2h] [1d] [3d]"),
            Line::from(vec![
                Span::raw("Custom: "),
                Span::raw(state.snooze_input.value()),
                Span::styled("█", Style::default().add_modifier(Modifier::RAPID_BLINK)),
            ]),
            Line::from("[Enter] confirm  [Esc] cancel"),
        ];

        f.render_widget(Paragraph::new(text), inner_area);
    } else if state.mode == AlertsMode::AckModal {
        let modal_area = centered_rect(40, 3, area);
        f.render_widget(Clear, modal_area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Green));

        let inner_area = block.inner(modal_area);
        f.render_widget(block, modal_area);

        let text = Line::from(vec![Span::raw(format!(
            "Acknowledge {}? [y/N]",
            state
                .get_selected()
                .map(|i| i.ticket_key.clone())
                .unwrap_or_default()
        ))]);

        f.render_widget(Paragraph::new(text), inner_area);
    }
}

fn centered_rect(percent_x: u16, lines_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(r.height.saturating_sub(lines_y) / 2),
            Constraint::Length(lines_y),
            Constraint::Min(0),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
