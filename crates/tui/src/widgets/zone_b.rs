use crate::models::zone_b::ZoneBModel;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

pub fn render_zone_b(f: &mut Frame, area: Rect, model: Option<&ZoneBModel>) {
    let Some(model) = model else {
        let no_data = Line::from(vec![Span::raw("No data available")]);
        let block = Block::default()
            .borders(Borders::ALL)
            .title("Defect & Quality Signals");
        f.render_widget(Paragraph::new(no_data).block(block), area);
        return;
    };

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7), // B1 Open bugs table
            Constraint::Length(3), // B2 Reopened tickets
            Constraint::Length(3), // B3 Escaped defects
            Constraint::Length(3), // B4 PR latency
            Constraint::Length(3), // B5 Build failures
        ])
        .split(area);

    render_b1_bugs(f, layout[0], model);
    render_b2_reopened(f, layout[1], model);
    render_b3_escaped(f, layout[2], model);
    render_b4_pr_latency(f, layout[3], model);
    render_b5_build_failures(f, layout[4], model);
}

fn render_b1_bugs(f: &mut Frame, area: Rect, model: &ZoneBModel) {
    let block = Block::default().title("Open Bugs by Severity");

    let rows = vec![
        Row::new(vec![
            Cell::from("Blocker").style(Style::default().fg(Color::Red)),
            Cell::from(model.b1.blocker.to_string()),
            delta_cell(model.b1.blocker_delta),
        ]),
        Row::new(vec![
            Cell::from("Critical").style(Style::default().fg(Color::LightRed)),
            Cell::from(model.b1.critical.to_string()),
            delta_cell(model.b1.critical_delta),
        ]),
        Row::new(vec![
            Cell::from("Major").style(Style::default().fg(Color::Yellow)),
            Cell::from(model.b1.major.to_string()),
            delta_cell(model.b1.major_delta),
        ]),
        Row::new(vec![
            Cell::from("Minor").style(Style::default().fg(Color::Blue)),
            Cell::from(model.b1.minor.to_string()),
            delta_cell(model.b1.minor_delta),
        ]),
        Row::new(vec![
            Cell::from("Trivial").style(Style::default().fg(Color::DarkGray)),
            Cell::from(model.b1.trivial.to_string()),
            delta_cell(model.b1.trivial_delta),
        ]),
    ];

    let widths = [
        Constraint::Percentage(40),
        Constraint::Percentage(30),
        Constraint::Percentage(30),
    ];

    let table = Table::new(rows, widths)
        .header(Row::new(vec!["Severity", "Count", "7d Delta"]).style(Style::default().bold()))
        .block(block);

    f.render_widget(table, area);
}

fn delta_cell(delta: i32) -> Cell<'static> {
    if delta > 0 {
        Cell::from(format!("▲ +{}", delta)).style(Style::default().fg(Color::Red))
    } else if delta < 0 {
        Cell::from(format!("▼ {}", delta)).style(Style::default().fg(Color::Green))
    } else {
        Cell::from("= 0").style(Style::default().fg(Color::DarkGray))
    }
}

fn render_b2_reopened(f: &mut Frame, area: Rect, model: &ZoneBModel) {
    let block = Block::default().title("Reopened Tickets");

    let text = if model.b2.count == 0 {
        "0 reopened tickets".to_string()
    } else {
        format!(
            "Reopened: {} ({})",
            model.b2.count,
            model.b2.keys.join(", ")
        )
    };

    let p = Paragraph::new(text).block(block);
    f.render_widget(p, area);
}

fn render_b3_escaped(f: &mut Frame, area: Rect, model: &ZoneBModel) {
    let block = Block::default().title("Escaped Defects");

    let text = if !model.b3.has_data {
        "Insufficient data".to_string()
    } else {
        format!("{} escaped defects detected", model.b3.count)
    };

    let p = Paragraph::new(text).block(block);
    f.render_widget(p, area);
}

fn render_b4_pr_latency(f: &mut Frame, area: Rect, model: &ZoneBModel) {
    let block = Block::default().title("PR Review Latency (14d)");

    if !model.b4.configured {
        let text = "Bitbucket not configured. Run `pmflow setup bitbucket`.";
        let p = Paragraph::new(text)
            .block(block)
            .alignment(ratatui::layout::Alignment::Center);
        f.render_widget(p, area);
        return;
    }

    let text = if !model.b4.has_data {
        "No data".to_string()
    } else {
        format!(
            "Median: {:.1}h | p90: {:.1}h",
            model.b4.median_hours, model.b4.p90_hours
        )
    };

    let p = Paragraph::new(text).block(block);
    f.render_widget(p, area);
}

fn render_b5_build_failures(f: &mut Frame, area: Rect, _model: &ZoneBModel) {
    let block = Block::default().title("Build Failures");
    let p = Paragraph::new("CI integration not configured (V2)").block(block);
    f.render_widget(p, area);
}
