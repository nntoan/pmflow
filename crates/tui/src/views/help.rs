use crate::state::help_state::HelpState;
use ratatui::{
    layout::Margin,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

fn render_markdown(text: &str) -> Text<'static> {
    let mut lines = Vec::new();
    let mut in_code_block = false;

    for raw_line in text.lines() {
        if raw_line.starts_with("```") {
            in_code_block = !in_code_block;
            let lang = raw_line.trim_start_matches("```").trim();
            let style = Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::ITALIC);
            lines.push(Line::from(vec![Span::styled(
                if in_code_block {
                    format!("╭─ code ({})", lang)
                } else {
                    "╰─".to_string()
                },
                style,
            )]));
            continue;
        }

        if in_code_block {
            lines.push(Line::from(vec![Span::styled(
                raw_line.to_string(),
                Style::default().fg(Color::Cyan),
            )]));
            continue;
        }

        let mut spans = Vec::new();
        let mut current_text = String::new();
        let mut is_bold = false;
        let mut is_code = false;

        let chars: Vec<char> = raw_line.chars().collect();
        let mut i = 0;

        while i < chars.len() {
            if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
                if !current_text.is_empty() {
                    let mut style = Style::default();
                    if is_code {
                        style = style.fg(Color::Cyan);
                    }
                    if is_bold {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    spans.push(Span::styled(current_text.clone(), style));
                    current_text.clear();
                }
                is_bold = !is_bold;
                i += 2;
                continue;
            } else if chars[i] == '`' {
                if !current_text.is_empty() {
                    let mut style = Style::default();
                    if is_code {
                        style = style.fg(Color::Cyan);
                    }
                    if is_bold {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    spans.push(Span::styled(current_text.clone(), style));
                    current_text.clear();
                }
                is_code = !is_code;
                i += 1;
                continue;
            } else {
                current_text.push(chars[i]);
                i += 1;
            }
        }

        if !current_text.is_empty() {
            let mut style = Style::default();
            if is_code {
                style = style.fg(Color::Cyan);
            }
            if is_bold {
                style = style.add_modifier(Modifier::BOLD);
            }
            spans.push(Span::styled(current_text, style));
        }

        if spans.is_empty() {
            lines.push(Line::from(""));
        } else {
            lines.push(Line::from(spans));
        }
    }

    Text::from(lines)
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
