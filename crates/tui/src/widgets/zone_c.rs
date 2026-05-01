use crate::models::zone_c::ZoneCModel;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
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
            Constraint::Length(6), // C3: Wip Aging
            Constraint::Length(6), // C4: Review Load
            Constraint::Length(3), // C5: Engagement
        ])
        .split(area);

    render_c1_cycle_time(f, layout[0], model);
    render_c2_throughput(f, layout[1], model);
    render_c3_wip_aging(f, layout[2], model);
    render_c4_review_load(f, layout[3], model);
    render_c5_engagement(f, layout[4], model);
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

fn render_c3_wip_aging(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let block = Block::default()
        .title("C3: WIP & Aging")
        .borders(Borders::ALL);
    if !model.c3.has_data {
        f.render_widget(Paragraph::new("Insufficient data").block(block), area);
        return;
    }

    let c3 = &model.c3;
    let mut limit_str = String::new();
    let mut color = Color::White;
    let mut glyph = "=";

    if let Some(limit) = c3.limit {
        limit_str = format!("/{}", limit);
        if c3.active_count > limit {
            color = Color::Red;
            glyph = "▲";
        } else if c3.active_count == limit {
            color = Color::Yellow;
            glyph = "=";
        } else {
            color = Color::Green;
            glyph = "▼";
        }
    }

    let title_line = Line::from(vec![
        Span::raw(format!("WIP: {}{} ", c3.active_count, limit_str)),
        Span::styled(glyph, Style::default().fg(color)),
        Span::raw(format!(" | Stale (>14d): {}", c3.stale_count)),
    ]);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(2)])
        .margin(1)
        .split(area);

    let mut data: Vec<(&str, u64)> = Vec::new();
    for (label, count) in &c3.buckets {
        data.push((label.as_str(), *count as u64));
    }

    let barchart = BarChart::default()
        .data(&data)
        .bar_width(6)
        .bar_gap(2)
        .bar_style(Style::default().fg(Color::Magenta))
        .value_style(Style::default().bg(Color::Magenta).fg(Color::White));

    f.render_widget(
        Block::default()
            .title("C3: WIP & Aging")
            .borders(Borders::ALL),
        area,
    );
    f.render_widget(title_line, layout[0]);
    f.render_widget(barchart, layout[1]);
}

fn render_c4_review_load(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let block = Block::default()
        .title("C4: Review Load")
        .borders(Borders::ALL);
    if !model.c4.has_data {
        f.render_widget(Paragraph::new("Insufficient data").block(block), area);
        return;
    }

    let c4 = &model.c4;

    let header_cells = ["Reviewer", "Open PRs"]
        .iter()
        .map(|h| Cell::from(*h).style(Style::default().fg(Color::Yellow)));
    let header = Row::new(header_cells).height(1).bottom_margin(0);

    let rows: Vec<Row> = c4
        .top_reviewers
        .iter()
        .map(|(name, count)| {
            Row::new(vec![
                Cell::from(name.clone()),
                Cell::from(count.to_string()),
            ])
        })
        .collect();

    let widths = [Constraint::Percentage(70), Constraint::Percentage(30)];

    let table = Table::new(rows, widths).header(header).block(block);

    f.render_widget(table, area);
}

fn render_c5_engagement(f: &mut Frame, area: Rect, model: &ZoneCModel) {
    let block = Block::default()
        .title("C5: Engagement")
        .borders(Borders::ALL);
    if !model.c5.has_data {
        f.render_widget(Paragraph::new("Insufficient data").block(block), area);
        return;
    }

    let c5 = &model.c5;
    let content = format!(
        "Active Participants (7d): {} | Recent Activity: {}",
        c5.active_participants, c5.recent_activity
    );

    let paragraph = Paragraph::new(content).block(block);
    f.render_widget(paragraph, area);
}
