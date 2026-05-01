use crate::models::dashboard::DashboardModel;
use crate::plugins::contributions::render_spec;
use crate::widgets::zone_a::render_zone_a;
use crate::widgets::zone_b::render_zone_b;
use crate::widgets::zone_c::render_zone_c;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Tabs},
    Frame,
};
use std::cmp;

pub fn render(f: &mut Frame, area: Rect, model: &DashboardModel) {
    let width = area.width;

    if width < 80 {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(20),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(area);

        f.render_widget(Paragraph::new(render_header(model)), chunks[0]);
        render_zone_a(f, chunks[1], model.zone_a.as_ref());
        f.render_widget(
            Paragraph::new(Span::styled(
                "Warning: Terminal too narrow",
                Style::default().fg(Color::Yellow),
            )),
            chunks[2],
        );
        f.render_widget(Paragraph::new(render_footer(model)), chunks[3]);
        return;
    }

    let plugin_zone_height = if model.plugin_widgets.is_empty() {
        0
    } else {
        cmp::min(8, (model.plugin_widgets.len() as u16) * 4)
    };

    if width >= 120 {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(20),
                Constraint::Length(plugin_zone_height),
                Constraint::Length(1),
            ])
            .split(area);

        f.render_widget(Paragraph::new(render_header(model)), chunks[0]);
        render_tabs(f, chunks[1], model);

        let horizontal_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(40),
                Constraint::Percentage(30),
                Constraint::Percentage(30),
            ])
            .split(chunks[2]);

        render_zone_a(f, horizontal_chunks[0], model.zone_a.as_ref());
        render_zone_b(f, horizontal_chunks[1], model.zone_b.as_ref());
        if let Some(ref c) = model.zone_c {
            render_zone_c(f, horizontal_chunks[2], c);
        } else {
            let block = ratatui::widgets::Block::default()
                .borders(ratatui::widgets::Borders::ALL)
                .title("Flow & Engagement");
            f.render_widget(
                Paragraph::new(Line::from(Span::raw("Insufficient data"))).block(block),
                horizontal_chunks[2],
            );
        }

        if plugin_zone_height > 0 {
            render_plugins(f, chunks[3], model);
        }

        f.render_widget(Paragraph::new(render_footer(model)), chunks[4]);
    } else {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(15),
                Constraint::Min(15),
                Constraint::Min(15),
                Constraint::Length(plugin_zone_height),
                Constraint::Length(1),
            ])
            .split(area);

        f.render_widget(Paragraph::new(render_header(model)), chunks[0]);
        render_tabs(f, chunks[1], model);

        render_zone_a(f, chunks[2], model.zone_a.as_ref());
        render_zone_b(f, chunks[3], model.zone_b.as_ref());
        if let Some(ref c) = model.zone_c {
            render_zone_c(f, chunks[4], c);
        } else {
            let block = ratatui::widgets::Block::default()
                .borders(ratatui::widgets::Borders::ALL)
                .title("Flow & Engagement");
            f.render_widget(
                Paragraph::new(Line::from(Span::raw("Insufficient data"))).block(block),
                chunks[4],
            );
        }

        if plugin_zone_height > 0 {
            render_plugins(f, chunks[5], model);
        }

        f.render_widget(Paragraph::new(render_footer(model)), chunks[6]);
    }
}

fn render_header<'a>(model: &'a DashboardModel) -> Line<'a> {
    Line::from(vec![
        Span::raw(format!("pmflow v{} \u{2502} ", model.version)),
        Span::raw(format!(
            "Project: {} ({}/{}) \u{2502} ",
            model.project_name, model.project_current, model.project_total
        )),
        Span::raw(format!("Sprint: {} \u{2502} ", model.sprint_name)),
        Span::raw(format!(
            "Day {}/{}",
            model.sprint_day_current, model.sprint_day_total
        )),
    ])
}

fn render_tabs(f: &mut Frame, area: Rect, model: &DashboardModel) {
    let titles: Vec<Line> = model
        .projects
        .iter()
        .map(|p| Line::from(p.as_str()))
        .collect();
    let tabs = Tabs::new(titles)
        .select(model.active_project_idx)
        .highlight_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        );
    f.render_widget(tabs, area);
}

fn render_plugins(f: &mut Frame, area: Rect, model: &DashboardModel) {
    let widget_count = model.plugin_widgets.len();
    if widget_count == 0 {
        return;
    }

    let pct = 100 / (widget_count as u16);
    let constraints: Vec<Constraint> = (0..widget_count)
        .map(|_| Constraint::Percentage(pct))
        .collect();

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(constraints)
        .split(area);

    for (i, widget) in model.plugin_widgets.iter().enumerate() {
        render_spec(f, chunks[i], &widget.spec, &widget.title);
    }
}

fn render_footer<'a>(model: &'a DashboardModel) -> Line<'a> {
    Line::from(vec![
        Span::raw(format!("Last sync: {} \u{2502} ", model.last_sync)),
        Span::raw(format!("Active alerts: {} \u{2502} ", model.active_alerts)),
        Span::raw("q quit \u{2502} ? help \u{2502} tab proj"),
    ])
}
