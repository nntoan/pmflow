use crate::models::zone_a::{Pace, ZoneAModel};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Gauge, Row, Sparkline, Table},
    Frame,
};

pub fn render_zone_a(f: &mut Frame, area: Rect, model: Option<&ZoneAModel>) {
    let Some(model) = model else {
        let no_sprint = Line::from(vec![Span::raw("No active sprint for project")]);
        let block = Block::default()
            .borders(Borders::ALL)
            .title("Delivery Health");
        f.render_widget(
            ratatui::widgets::Paragraph::new(no_sprint).block(block),
            area,
        );
        return;
    };

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Length(3),
            Constraint::Min(4),
            Constraint::Length(4),
        ])
        .split(area);

    render_a1_sprint_progress(f, layout[0], model);
    render_a2_commitment_delivery(f, layout[1], model);
    render_a3_spillover_risk(f, layout[2], model);
    render_a4_estimate_burn(f, layout[3], model);
}

fn render_a1_sprint_progress(f: &mut Frame, area: Rect, model: &ZoneAModel) {
    let block = Block::default().title(format!("Sprint Progress - {}", model.a1.name));

    let (color, glyph) = match model.a1.pace {
        Pace::Ahead => (Color::Green, "▲"),
        Pace::OnPace => (Color::Yellow, "="),
        Pace::Behind => (Color::Red, "▼"),
    };

    let label = format!(
        "Day {} of {} | {}/{} tickets ({}%) {}",
        model.a1.day_current,
        model.a1.day_total,
        model.a1.completed_tickets,
        model.a1.total_tickets,
        (model.a1.pct_complete * 100.0).round(),
        glyph
    );

    let gauge = Gauge::default()
        .block(block)
        .gauge_style(Style::default().fg(color))
        .ratio(model.a1.pct_complete.clamp(0.0, 1.0))
        .label(label);

    f.render_widget(gauge, area);
}

fn render_a2_commitment_delivery(f: &mut Frame, area: Rect, model: &ZoneAModel) {
    let block = Block::default().title("Commitment vs Delivery");

    let pct = if model.a2.committed_tickets > 0 {
        (model.a2.delivered_tickets as f64 / model.a2.committed_tickets as f64 * 100.0).round()
    } else {
        0.0
    };

    let spillover_text = if model.a2.spillover_tickets > 0 {
        format!(
            " | Spillover: {} tickets, {:.1}h",
            model.a2.spillover_tickets, model.a2.spillover_hours
        )
    } else {
        String::new()
    };

    let text = format!(
        "committed={} / delivered={} ({}%){}",
        model.a2.committed_tickets, model.a2.delivered_tickets, pct, spillover_text
    );

    let p = ratatui::widgets::Paragraph::new(text).block(block);
    f.render_widget(p, area);
}

fn render_a3_spillover_risk(f: &mut Frame, area: Rect, model: &ZoneAModel) {
    let block = Block::default().title("Spillover Risk");

    if model.a3.risky_tickets.is_empty() {
        let p = ratatui::widgets::Paragraph::new("All on track").block(block);
        f.render_widget(p, area);
        return;
    }

    let display_count = model.a3.risky_tickets.len().min(5);
    let mut rows = Vec::new();

    for rt in model.a3.risky_tickets.iter().take(display_count) {
        rows.push(Row::new(vec![
            rt.key.clone(),
            rt.assignee.clone(),
            format!("{:.1}h", rt.remaining_hours),
            rt.status.clone(),
        ]));
    }

    if model.a3.risky_tickets.len() > 5 {
        rows.push(Row::new(vec![
            Cell::from(format!("+{} more", model.a3.risky_tickets.len() - 5)),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
        ]));
    }

    let widths = [
        Constraint::Percentage(20),
        Constraint::Percentage(30),
        Constraint::Percentage(20),
        Constraint::Percentage(30),
    ];

    let table = Table::new(rows, widths)
        .header(
            Row::new(vec!["KEY", "Assignee", "Remaining", "Status"]).style(Style::default().bold()),
        )
        .block(block);

    f.render_widget(table, area);
}

fn render_a4_estimate_burn(f: &mut Frame, area: Rect, model: &ZoneAModel) {
    let block = Block::default().title("Estimate Burn");

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Length(1)])
        .split(block.inner(area));

    f.render_widget(block, area);

    let max_val = model.a4.daily_burn.iter().fold(0.0, |a: f64, &b| a.max(b)) as u64;

    let data: Vec<u64> = model.a4.daily_burn.iter().map(|&x| x as u64).collect();

    let sparkline = Sparkline::default()
        .data(&data)
        .max(max_val)
        .style(Style::default().fg(Color::LightBlue));

    f.render_widget(sparkline, layout[0]);

    let gap_text = if model.a4.current_gap_hours > 0.0 {
        format!(
            "Underperforming: {:.1}h behind ideal pace",
            model.a4.current_gap_hours
        )
    } else {
        format!(
            "Ahead: {:.1}h ahead of ideal pace",
            -model.a4.current_gap_hours
        )
    };

    let p = ratatui::widgets::Paragraph::new(gap_text);
    f.render_widget(p, layout[1]);
}
