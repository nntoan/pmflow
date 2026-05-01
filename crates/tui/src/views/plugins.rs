use crate::state::plugins_state::{PluginStatus, PluginsState};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame,
};

pub fn render(f: &mut Frame, area: Rect, state: &mut PluginsState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(area);

    let header = Paragraph::new(Line::from(vec![Span::styled(
        " Plugins ",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    )]))
    .block(Block::default().borders(Borders::BOTTOM));
    f.render_widget(header, chunks[0]);

    let visible = state.visible_rows();
    let items: Vec<ListItem> = visible
        .iter()
        .map(|row| {
            let (icon, icon_style, status_text) = match &row.status {
                PluginStatus::Loaded { version, contribs } => (
                    "✓",
                    Style::default().fg(Color::Green),
                    format!(
                        "v{:<6} loaded   {} contribs ({} cmd, {} widgets, {} rules, {} hooks)",
                        version,
                        contribs.total(),
                        contribs.commands,
                        contribs.widgets,
                        contribs.alert_rules,
                        contribs.hooks
                    ),
                ),
                PluginStatus::Error { message } => (
                    "✗",
                    Style::default().fg(Color::Red),
                    format!("-      error    {}", message),
                ),
                PluginStatus::Unloaded { version } => (
                    "◯",
                    Style::default().fg(Color::DarkGray),
                    format!(
                        "{:<7} unloaded",
                        version.clone().unwrap_or_else(|| "-".to_string())
                    ),
                ),
                PluginStatus::Disabled { version } => (
                    "◯",
                    Style::default().fg(Color::DarkGray),
                    format!(
                        "{:<7} disabled",
                        version.clone().unwrap_or_else(|| "-".to_string())
                    ),
                ),
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{} ", icon), icon_style),
                Span::styled(
                    format!("{:<22}", row.name),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::raw(status_text),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Loaded Plugins "),
        )
        .highlight_style(Style::default().bg(Color::DarkGray));
    f.render_stateful_widget(list, chunks[1], &mut state.list_state);

    let footer = Paragraph::new(Line::from(vec![Span::raw(
        "r reload selected │ d disable │ e enable │ Enter view source │ / filter",
    )]))
    .style(Style::default().fg(Color::DarkGray))
    .block(Block::default().borders(Borders::TOP));
    f.render_widget(footer, chunks[2]);
}
