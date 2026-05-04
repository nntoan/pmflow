use crate::state::help_state::HelpState;
use md_tui::parser::parse_markdown;
use ratatui::{
    layout::Margin,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

fn render_markdown(text: &str) -> Text<'static> {
    Text::from(
        parse_markdown(Some("KEYMAP.md"), text, u16::MAX)
            .content()
            .into_iter()
            .map(Line::from)
            .collect::<Vec<_>>(),
    )
}

fn append_section(lines: &mut Vec<Line<'static>>, title: &str, body: Vec<Line<'static>>) {
    if !lines.is_empty() {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(vec![Span::styled(
        title.to_string(),
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    )]));
    lines.extend(body);
}

pub fn render(f: &mut Frame, area: Rect, state: &mut HelpState) {
    f.render_widget(Clear, area);
    let inner = area.inner(Margin {
        horizontal: 1,
        vertical: 0,
    });

    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut content = render_markdown(include_str!("../../../../docs/KEYMAP.md")).lines;
    lines.append(&mut content);

    if !state.plugin_commands.is_empty() {
        let plugin_lines = state
            .plugin_commands
            .iter()
            .map(|cmd| {
                Line::from(vec![
                    Span::styled(
                        format!("  {:<18}", cmd.trigger),
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(cmd.description.clone()),
                ])
            })
            .collect();
        append_section(&mut lines, "Plugins:", plugin_lines);
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![Span::styled(
        "Press any key to close",
        Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::ITALIC),
    )]));

    let total_lines = lines.len() as u16;
    let viewport_height = inner.height.saturating_sub(2);
    state.max_scroll = total_lines.saturating_sub(viewport_height);
    if state.scroll > state.max_scroll {
        state.scroll = state.max_scroll;
    }

    let block = Block::default().borders(Borders::ALL).title(Span::styled(
        " pmflow Help ",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    ));
    let para = Paragraph::new(lines).block(block).scroll((state.scroll, 0));
    f.render_widget(para, area);
}
