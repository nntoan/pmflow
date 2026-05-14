use crate::models::zone_c::ZoneCModel;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{BarChart, Block, Borders, Cell, Paragraph, Row, Sparkline, Table},
    Frame,
};

pub fn render_zone_c(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7), // C1: Cycle Time (has barchart)
            Constraint::Length(4), // C2: Throughput (has sparkline)
            Constraint::Length(5), // C3: WIP counts
            Constraint::Min(6),    // C4: Aging WIP
        ])
        .split(area);

    render_c1_cycle_time(f, layout[0], model);
    render_c2_throughput(f, layout[1], model);
    render_c3_wip(f, layout[2], model);
    render_c4_aging_wip(f, layout[3], model);
}

fn render_c1_cycle_time(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let block = Block::default()
        .title("C1: Cycle Time")
        .borders(Borders::ALL);
    if !model.c1.has_data {
        f.render_widget(Paragraph::new("Insufficient data").block(block), area);
        return;
    }

    let c1 = &model.c1;
    let (delta_glyph, delta_color) = if c1.delta_median > 0.0 {
        ("▲", Color::Red)
    } else if c1.delta_median < 0.0 {
        ("▼", Color::Green)
    } else {
        ("=", Color::Gray)
    };

    let summary = Line::from(vec![
        Span::raw(format!(
            "Median: {:.1}d | P90: {:.1}d | vs 30d: ",
            c1.median_days, c1.p90_days
        )),
        Span::styled(
            format!("{} {:.1}d", delta_glyph, c1.delta_median.abs()),
            Style::default().fg(delta_color),
        ),
    ]);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(2)])
        .margin(1)
        .split(area);

    let mut data: Vec<(&str, u64)> = Vec::new();
    let labels = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
    for (i, &count) in c1.histogram.iter().enumerate() {
        if i < labels.len() {
            data.push((labels[i], count as u64));
        }
    }

    let barchart = BarChart::default()
        .data(&data)
        .bar_width(3)
        .bar_gap(1)
        .bar_style(Style::default().fg(Color::Blue))
        .value_style(Style::default().bg(Color::Blue).fg(Color::White));

    f.render_widget(
        Block::default()
            .title("C1: Cycle Time")
            .borders(Borders::ALL),
        area,
    );
    f.render_widget(summary, layout[0]);
    f.render_widget(barchart, layout[1]);
}

fn render_c2_throughput(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let block = Block::default()
        .title("C2: Throughput Trend")
        .borders(Borders::ALL);
    if !model.c2.has_data {
        f.render_widget(Paragraph::new("Insufficient data").block(block), area);
        return;
    }

    let c2 = &model.c2;
    let (delta_glyph, delta_color) = if (c2.current_week as f64) > c2.avg_week {
        ("▲", Color::Green)
    } else if (c2.current_week as f64) < c2.avg_week {
        ("▼", Color::Red)
    } else {
        ("=", Color::Gray)
    };

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .margin(1)
        .split(area);

    let summary = Line::from(vec![
        Span::raw(format!(
            "Current: {} | Avg: {:.1} ",
            c2.current_week, c2.avg_week
        )),
        Span::styled(delta_glyph, Style::default().fg(delta_color)),
    ]);

    let data: Vec<u64> = c2.weekly_counts.iter().map(|&v| v as u64).collect();
    let max_val = data.iter().copied().max().unwrap_or(1);

    let sparkline = Sparkline::default()
        .data(&data)
        .max(max_val)
        .style(Style::default().fg(Color::Cyan));

    f.render_widget(
        Block::default()
            .title("C2: Throughput Trend")
            .borders(Borders::ALL),
        area,
    );
    f.render_widget(summary, layout[0]);
    f.render_widget(sparkline, layout[1]);
}

fn render_c3_wip(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let block = Block::default().title("C3: WIP").borders(Borders::ALL);
    if !model.c3.has_data {
        f.render_widget(Paragraph::new("Insufficient data").block(block), area);
        return;
    }

    let c3 = &model.c3;
    let limit_str = c3
        .limit
        .map_or_else(String::new, |limit| format!("/{limit}"));
    let (total_style, total_glyph) = match c3.limit {
        Some(limit) if c3.total > limit => (
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            " ▲",
        ),
        Some(limit) if c3.total == limit => (Style::default().fg(Color::Yellow), " ="),
        Some(_) => (Style::default().fg(Color::Green), ""),
        None => (Style::default(), ""),
    };
    let status_counts = c3
        .counts
        .iter()
        .map(|(status, count)| format!("{status}: {count}"))
        .collect::<Vec<_>>()
        .join(", ");
    let content = Line::from(vec![
        Span::raw("WIP: "),
        Span::styled(
            format!("{}{}{}", c3.total, limit_str, total_glyph),
            total_style,
        ),
        Span::raw(" | "),
        Span::raw(status_counts),
    ]);

    f.render_widget(Paragraph::new(content).block(block), area);
}

fn render_c4_aging_wip(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let block = Block::default()
        .title("C4: Aging WIP")
        .borders(Borders::ALL);
    if !model.c4.has_data {
        f.render_widget(Paragraph::new("Insufficient data").block(block), area);
        return;
    }

    let c4 = &model.c4;

    let header_cells = ["Key", "Status", "Days", "Assignee"]
        .iter()
        .map(|h| Cell::from(*h).style(Style::default().fg(Color::Yellow)));
    let header = Row::new(header_cells).height(1).bottom_margin(0);

    let rows: Vec<Row> = c4
        .entries
        .iter()
        .map(|entry| {
            let style = if entry.days > c4.stuck_threshold_days {
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            Row::new(vec![
                Cell::from(entry.key.clone()),
                Cell::from(entry.status.clone()),
                Cell::from(entry.days.to_string()),
                Cell::from(entry.assignee.clone().unwrap_or_else(|| "-".into())),
            ])
            .style(style)
        })
        .collect();

    let widths = [
        Constraint::Percentage(20),
        Constraint::Percentage(35),
        Constraint::Percentage(15),
        Constraint::Percentage(30),
    ];

    let table = Table::new(rows, widths).header(header).block(block);
    if c4.more_count > 0 {
        let layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(area);
        f.render_widget(table, layout[0]);
        f.render_widget(
            Paragraph::new(format!("+{} more", c4.more_count))
                .style(Style::default().fg(Color::Gray)),
            layout[1],
        );
    } else {
        f.render_widget(table, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::zone_c::{AgingEntry, AgingWip, CycleTime, Throughput, Wip};
    use ratatui::{backend::TestBackend, Terminal};

    fn model() -> ZoneCModel {
        ZoneCModel {
            c1: CycleTime {
                has_data: true,
                median_days: 3.2,
                p90_days: 7.5,
                delta_median: -0.5,
                histogram: vec![5, 10, 8, 3, 2, 1, 0, 1, 0, 0],
            },
            c2: Throughput {
                has_data: true,
                current_week: 12,
                avg_week: 10.5,
                weekly_counts: vec![10, 11, 10, 12],
            },
            c3: Wip {
                has_data: true,
                counts: vec![("In Progress".into(), 2), ("In Review".into(), 1)],
                total: 3,
                limit: Some(5),
            },
            c4: AgingWip {
                has_data: true,
                entries: vec![AgingEntry {
                    key: "ABC-1".into(),
                    status: "In Progress".into(),
                    days: 3,
                    assignee: Some("Alice".into()),
                }],
                more_count: 0,
                stuck_threshold_days: 7,
            },
        }
    }

    fn render_to_terminal(model: &ZoneCModel) -> Terminal<TestBackend> {
        let backend = TestBackend::new(80, 22);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| render_zone_c(f, Rect::new(0, 0, 80, 22), model))
            .unwrap();
        terminal
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let mut s = String::new();
        let buffer = terminal.backend().buffer();
        for y in 0..22 {
            for x in 0..80 {
                s.push_str(buffer.cell((x, y)).unwrap().symbol());
            }
            s.push('\n');
        }
        s
    }

    fn row_contains(buffer: &ratatui::buffer::Buffer, y: u16, needle: &str) -> bool {
        let mut row = String::new();
        for x in 0..buffer.area.width {
            row.push_str(buffer.cell((x, y)).unwrap().symbol());
        }
        row.contains(needle)
    }

    #[test]
    fn zone_c_widget_renders_c1_through_c4() {
        let terminal = render_to_terminal(&model());
        let s = buffer_text(&terminal);

        assert!(s.contains("C1: Cycle Time"));
        assert!(s.contains("C2: Throughput"));
        assert!(s.contains("C3: WIP"));
        assert!(s.contains("C4: Aging WIP"));
        assert!(!s.contains("C5"));
        assert!(!s.contains("Engagement"));
    }

    #[test]
    fn zone_c_aging_highlights_stuck_tickets() {
        let mut m = model();
        m.c4 = AgingWip {
            has_data: true,
            entries: vec![
                AgingEntry {
                    key: "ABC-1".into(),
                    status: "In Review".into(),
                    days: 14,
                    assignee: Some("Alice".into()),
                },
                AgingEntry {
                    key: "ABC-2".into(),
                    status: "In Progress".into(),
                    days: 2,
                    assignee: Some("Bob".into()),
                },
            ],
            more_count: 0,
            stuck_threshold_days: 7,
        };
        let terminal = render_to_terminal(&m);
        let buffer = terminal.backend().buffer();

        let mut stuck_has_highlight = false;
        let mut fresh_has_highlight = false;
        for y in 0..buffer.area.height {
            if row_contains(buffer, y, "ABC-1") {
                for x in 0..buffer.area.width {
                    let cell = buffer.cell((x, y)).unwrap();
                    if cell.fg == Color::Red && cell.modifier.contains(Modifier::BOLD) {
                        stuck_has_highlight = true;
                    }
                }
            }
            if row_contains(buffer, y, "ABC-2") {
                for x in 0..buffer.area.width {
                    let cell = buffer.cell((x, y)).unwrap();
                    if cell.fg == Color::Red && cell.modifier.contains(Modifier::BOLD) {
                        fresh_has_highlight = true;
                    }
                }
            }
        }

        assert!(stuck_has_highlight);
        assert!(!fresh_has_highlight);
    }
}
