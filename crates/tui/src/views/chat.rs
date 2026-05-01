use crate::keymap::ReverseSearch;
use crate::state::chat_state::{ChatMode, ChatRole, ChatState};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};

/// Minimal markdown to Ratatui Text conversion.
/// Supports simple bold, lists, and code blocks for T29.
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

        // Minimal inline styling (bold **text**, inline `code`)
        // A complete parser would use regex or a real parser, but we'll do simple state machine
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

pub fn render(
    f: &mut Frame,
    area: Rect,
    state: &mut ChatState,
    reverse_search: Option<&ReverseSearch>,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Header
            Constraint::Min(10),   // History
            Constraint::Length(3), // Input
        ])
        .split(area);

    // 1. Render Header
    let header_text = vec![Line::from(vec![
        Span::styled(
            " Chat ",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("─ Project: PRJ │ Depth: "),
        Span::styled(format!("{}", state.depth), Style::default().fg(Color::Cyan)),
        Span::raw(format!(" │ Provider: {} ", state.provider_name)),
        Span::raw(format!("│ Token estimate: {} ", state.token_estimate)),
    ])];
    let header = Paragraph::new(header_text).block(Block::default().borders(Borders::NONE));
    f.render_widget(header, chunks[0]);

    // 2. Render History
    let mut history_lines = Vec::new();

    for msg in &state.messages {
        let role_color = match msg.role {
            ChatRole::User => Color::Green,
            ChatRole::Assistant => Color::Cyan,
            ChatRole::System => Color::DarkGray,
        };
        let role_str = match msg.role {
            ChatRole::User => "you:",
            ChatRole::Assistant => "pmflow:",
            ChatRole::System => "system:",
        };

        let time_str = msg.timestamp.format("[%H:%M]").to_string();

        // Header line
        history_lines.push(Line::from(vec![Span::styled(
            format!("{} {}", time_str, role_str),
            Style::default().fg(role_color).add_modifier(Modifier::BOLD),
        )]));

        // Content lines
        let mut md_text = if msg.content.is_empty() && msg.is_streaming {
            Text::from(vec![Line::from("...")])
        } else {
            render_markdown(&msg.content)
        };

        if msg.is_error {
            md_text.lines.push(Line::from(vec![Span::styled(
                " [error]",
                Style::default().fg(Color::Red),
            )]));
        } else if msg.is_cancelled {
            md_text.lines.push(Line::from(vec![Span::styled(
                " [cancelled]",
                Style::default().fg(Color::DarkGray),
            )]));
        } else if msg.is_streaming {
            if let Some(last) = md_text.lines.last_mut() {
                last.spans.push(Span::styled(
                    " █",
                    Style::default().add_modifier(Modifier::RAPID_BLINK),
                ));
            } else {
                md_text.lines.push(Line::from(vec![Span::styled(
                    " █",
                    Style::default().add_modifier(Modifier::RAPID_BLINK),
                )]));
            }
        }

        for line in md_text.lines {
            // Indent message content
            let mut indented_spans = vec![Span::raw("  ")];
            indented_spans.extend(line.spans);
            history_lines.push(Line::from(indented_spans));
        }

        // Blank line between messages
        history_lines.push(Line::from(""));
    }

    // Remove last blank line if any
    if !history_lines.is_empty() {
        history_lines.pop();
    }

    let total_lines = history_lines.len() as u16;
    let viewport_height = chunks[1].height.saturating_sub(2); // borders

    // Calculate max scroll
    state.max_scroll = total_lines.saturating_sub(viewport_height);

    // Ensure scroll is within bounds
    if state.scroll > state.max_scroll {
        state.scroll = state.max_scroll;
    }

    let history_block = Block::default().borders(Borders::ALL).title(" History ");
    let history_para = Paragraph::new(history_lines)
        .block(history_block)
        .wrap(Wrap { trim: false })
        .scroll((state.scroll, 0));

    f.render_widget(history_para, chunks[1]);

    // 3. Input pane
    let input_block =
        Block::default()
            .borders(Borders::ALL)
            .title(if state.mode == ChatMode::SlashCommand {
                " Command "
            } else {
                " Message "
            });

    state.input.set_block(input_block);

    if state.mode == ChatMode::SlashCommand {
        state.input.set_cursor_line_style(Style::default());
        state.input.set_cursor_style(
            Style::default()
                .add_modifier(Modifier::REVERSED)
                .fg(Color::Yellow),
        );
    } else {
        state.input.set_cursor_line_style(Style::default());
        state
            .input
            .set_cursor_style(Style::default().add_modifier(Modifier::REVERSED));
    }

    f.render_widget(state.input.widget(), chunks[2]);

    // 4. Reverse search overlay
    if let Some(rs) = reverse_search {
        let overlay_area = Rect {
            x: chunks[2].x,
            y: chunks[2].y.saturating_sub(1),
            width: chunks[2].width,
            height: 1,
        };
        f.render_widget(Clear, overlay_area);

        let matches = rs.matches();
        let match_count = matches.len();
        let query_str = format!("(reverse-i-search)`{}': ", rs.query);
        let match_str = rs.current().unwrap_or("");

        let rs_line = Line::from(vec![
            Span::styled(query_str, Style::default().fg(Color::Yellow)),
            Span::raw(match_str),
            Span::styled(
                format!(" [Ctrl-R: {}]", match_count),
                Style::default().fg(Color::DarkGray),
            ),
        ]);

        f.render_widget(Paragraph::new(rs_line), overlay_area);
    }

    // 5. Cost confirm modal
    if state.show_cost_confirm {
        let modal_area = centered_rect(60, 20, area);
        f.render_widget(Clear, modal_area);
        let modal = Block::default()
            .title(" Confirm LLM Cost ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Red));

        let text = vec![
            Line::from(""),
            Line::from(Span::styled(
                format!(
                    "Confirm cloud LLM call (~$0.03 estimated, {} tokens) [y/N]",
                    state.token_estimate
                ),
                Style::default().add_modifier(Modifier::BOLD),
            ))
            .alignment(Alignment::Center),
        ];

        f.render_widget(Paragraph::new(text).block(modal), modal_area);
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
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
