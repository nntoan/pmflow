use pmflow_plugins::{
    HookEventKind, LuaData, PluggedChatCommand, PluggedHook, PluggedWidget, WidgetRenderSpec,
};
use ratatui::{
    layout::{Constraint, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Gauge, Paragraph, Row, Sparkline, Table},
    Frame,
};
use std::collections::HashMap;

pub struct ContributionsRegistry {
    pub widgets: HashMap<String, PluggedWidget>,
    pub commands: HashMap<String, PluggedChatCommand>,
    pub hooks: HashMap<HookEventKind, Vec<PluggedHook>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RenderSpec {
    Text(String),
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Sparkline(Vec<u64>),
    Gauge {
        label: String,
        percent: u8,
    },
    KeyValue(Vec<(String, String)>),
}

pub fn from_lua_table(spec: &WidgetRenderSpec) -> Result<RenderSpec, String> {
    match spec.kind.as_str() {
        "Text" => {
            if let LuaData::String(s) = &spec.data {
                Ok(RenderSpec::Text(s.clone()))
            } else {
                Err("Text data must be a string".to_string())
            }
        }
        "Table" => {
            if let LuaData::Object(obj) = &spec.data {
                let mut headers = Vec::new();
                if let Some(LuaData::Array(h)) = obj.get("headers") {
                    for v in h {
                        if let LuaData::String(s) = v {
                            headers.push(s.clone());
                        } else {
                            return Err("Table headers must be strings".to_string());
                        }
                    }
                } else {
                    return Err("Table requires 'headers' array".to_string());
                }

                let mut rows = Vec::new();
                if let Some(LuaData::Array(r)) = obj.get("rows") {
                    for row_val in r {
                        if let LuaData::Array(r_cells) = row_val {
                            let mut cells = Vec::new();
                            for cell in r_cells {
                                if let LuaData::String(s) = cell {
                                    cells.push(s.clone());
                                } else {
                                    return Err("Table cells must be strings".to_string());
                                }
                            }
                            rows.push(cells);
                        } else {
                            return Err("Table rows must be arrays".to_string());
                        }
                    }
                } else {
                    return Err("Table requires 'rows' array".to_string());
                }

                Ok(RenderSpec::Table { headers, rows })
            } else {
                Err("Table data must be an object".to_string())
            }
        }
        "Sparkline" => {
            if let LuaData::Array(arr) = &spec.data {
                let mut data = Vec::new();
                for v in arr {
                    match v {
                        LuaData::Integer(i) => data.push(*i as u64),
                        LuaData::Number(n) => data.push(*n as u64),
                        _ => return Err("Sparkline data must be numbers".to_string()),
                    }
                }
                Ok(RenderSpec::Sparkline(data))
            } else {
                Err("Sparkline data must be an array".to_string())
            }
        }
        "Gauge" => {
            if let LuaData::Object(obj) = &spec.data {
                let label = if let Some(LuaData::String(s)) = obj.get("label") {
                    s.clone()
                } else {
                    return Err("Gauge requires 'label' string".to_string());
                };

                let percent = if let Some(LuaData::Integer(i)) = obj.get("percent") {
                    *i as u8
                } else if let Some(LuaData::Number(n)) = obj.get("percent") {
                    *n as u8
                } else {
                    return Err("Gauge requires 'percent' number".to_string());
                };

                Ok(RenderSpec::Gauge { label, percent })
            } else {
                Err("Gauge data must be an object".to_string())
            }
        }
        "KeyValue" => {
            if let LuaData::Array(arr) = &spec.data {
                let mut pairs = Vec::new();
                for pair_val in arr {
                    if let LuaData::Array(p) = pair_val {
                        if p.len() == 2 {
                            if let (LuaData::String(k), LuaData::String(v)) = (&p[0], &p[1]) {
                                pairs.push((k.clone(), v.clone()));
                            } else {
                                return Err("KeyValue pair items must be strings".to_string());
                            }
                        } else {
                            return Err("KeyValue pairs must be 2-element arrays".to_string());
                        }
                    } else {
                        return Err("KeyValue data must be an array of arrays".to_string());
                    }
                }
                Ok(RenderSpec::KeyValue(pairs))
            } else {
                Err("KeyValue data must be an array".to_string())
            }
        }
        other => Err(format!("unknown kind: {other}")),
    }
}

pub fn render_spec(f: &mut Frame, area: Rect, spec: &RenderSpec, title: &str) {
    let block = Block::default().borders(Borders::ALL).title(title);
    match spec {
        RenderSpec::Text(text) => {
            f.render_widget(Paragraph::new(text.as_str()).block(block), area);
        }
        RenderSpec::Table { headers, rows } => {
            let header_cells = headers.iter().map(|h| Cell::from(h.as_str()));
            let header =
                ratatui::widgets::Row::new(header_cells).style(Style::default().fg(Color::Cyan));
            let row_items = rows.iter().map(|r| {
                let cells = r.iter().map(|c| Cell::from(c.as_str()));
                Row::new(cells)
            });
            let widths: Vec<Constraint> = headers
                .iter()
                .map(|_| Constraint::Percentage(100 / headers.len() as u16))
                .collect();
            f.render_widget(
                Table::new(row_items, widths).header(header).block(block),
                area,
            );
        }
        RenderSpec::Sparkline(data) => {
            f.render_widget(
                Sparkline::default()
                    .data(data)
                    .block(block)
                    .style(Style::default().fg(Color::Green)),
                area,
            );
        }
        RenderSpec::Gauge { label, percent } => {
            f.render_widget(
                Gauge::default()
                    .block(block)
                    .label(label.as_str())
                    .percent(u16::from(*percent))
                    .gauge_style(Style::default().fg(Color::Yellow)),
                area,
            );
        }
        RenderSpec::KeyValue(pairs) => {
            let mut text = Vec::new();
            for (k, v) in pairs {
                text.push(Line::from(vec![
                    Span::styled(format!("{k}: "), Style::default().fg(Color::Blue)),
                    Span::raw(v),
                ]));
            }
            f.render_widget(Paragraph::new(text).block(block), area);
        }
    }
}

pub fn render_plugin_error(f: &mut Frame, area: Rect, plugin_id: &str, err: &str) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!("Plugin Error: {}", plugin_id))
        .border_style(Style::default().fg(Color::Red));

    let text = format!("Plugin returned invalid render-spec: {err}");
    f.render_widget(
        Paragraph::new(text)
            .block(block)
            .style(Style::default().fg(Color::Red)),
        area,
    );
}
