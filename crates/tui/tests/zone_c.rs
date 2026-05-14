use insta::assert_snapshot;
use pmflow_tui::models::zone_c::*;
use pmflow_tui::widgets::zone_c::render_zone_c;
use ratatui::{
    backend::TestBackend,
    layout::Rect,
    style::{Color, Modifier},
    Terminal,
};

fn test_render(model: &ZoneCModel) -> String {
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| {
            render_zone_c(f, Rect::new(0, 0, 80, 24), model);
        })
        .unwrap();

    let mut s = String::new();
    let buffer = terminal.backend().buffer();
    for y in 0..24 {
        for x in 0..80 {
            s.push_str(buffer.cell((x, y)).unwrap().symbol());
        }
        s.push('\n');
    }
    s
}

fn test_render_with_styles(model: &ZoneCModel) -> String {
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| {
            render_zone_c(f, Rect::new(0, 0, 80, 24), model);
        })
        .unwrap();

    let mut s = String::new();
    let buffer = terminal.backend().buffer();
    for y in 0..24 {
        for x in 0..80 {
            let cell = buffer.cell((x, y)).unwrap();
            s.push_str(cell.symbol());
            if cell.fg != Color::Reset
                || cell.bg != Color::Reset
                || cell.modifier != Modifier::empty()
            {
                s.push_str(&format!("<{:?}>", cell.style()));
            }
        }
        s.push('\n');
    }
    s
}

fn empty_model() -> ZoneCModel {
    ZoneCModel {
        c1: CycleTime {
            has_data: false,
            median_days: 0.0,
            p90_days: 0.0,
            delta_median: 0.0,
            histogram: vec![],
        },
        c2: Throughput {
            has_data: false,
            current_week: 0,
            avg_week: 0.0,
            weekly_counts: vec![],
        },
        c3: Wip {
            has_data: false,
            counts: vec![],
            total: 0,
            limit: None,
        },
        c4: AgingWip {
            has_data: false,
            entries: vec![],
            more_count: 0,
            stuck_threshold_days: 7,
        },
    }
}

fn base_model() -> ZoneCModel {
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
            counts: vec![
                ("In Progress".to_string(), 2),
                ("In Review".to_string(), 1),
                ("In Test".to_string(), 1),
            ],
            total: 4,
            limit: Some(5),
        },
        c4: AgingWip {
            has_data: true,
            entries: vec![
                AgingEntry {
                    key: "PRJ-1".into(),
                    status: "In Review".into(),
                    days: 5,
                    assignee: Some("Alice".into()),
                },
                AgingEntry {
                    key: "PRJ-2".into(),
                    status: "In Progress".into(),
                    days: 3,
                    assignee: Some("Bob".into()),
                },
                AgingEntry {
                    key: "PRJ-3".into(),
                    status: "In Test".into(),
                    days: 1,
                    assignee: None,
                },
            ],
            more_count: 0,
            stuck_threshold_days: 7,
        },
    }
}

#[test]
fn test_zone_c_full() {
    let s = test_render(&base_model());
    assert_snapshot!("zone_c_full", s);
}

#[test]
fn test_zone_c_empty() {
    let s = test_render(&empty_model());
    assert_snapshot!("zone_c_empty", s);
}

#[test]
fn test_zone_c_c1_no_completions() {
    let mut m = base_model();
    m.c1 = empty_model().c1;
    let s = test_render(&m);
    assert_snapshot!("zone_c_c1_no_completions", s);
}

#[test]
fn test_zone_c_c2_zero_throughput() {
    let mut m = base_model();
    m.c2 = empty_model().c2;
    let s = test_render(&m);
    assert_snapshot!("zone_c_c2_zero_throughput", s);
}

#[test]
fn test_zone_c_c2_trend_descending() {
    let mut m = base_model();
    m.c2.current_week = 5;
    m.c2.avg_week = 15.0;
    m.c2.weekly_counts = vec![15, 15, 15, 5];
    let s = test_render(&m);
    assert_snapshot!("zone_c_c2_trend_descending", s);
}

#[test]
fn test_zone_c_c2_trend_ascending() {
    let mut m = base_model();
    m.c2.current_week = 8;
    m.c2.avg_week = 2.0;
    m.c2.weekly_counts = vec![1, 2, 3, 4, 5, 6, 7, 8];
    let s = test_render(&m);
    assert_snapshot!("zone_c_c2_trend_ascending", s);
}

#[test]
fn test_zone_c_c3_wip_under_limit() {
    let mut m = base_model();
    m.c3 = Wip {
        has_data: true,
        counts: vec![("In Progress".into(), 1), ("Code Review".into(), 1)],
        total: 2,
        limit: Some(5),
    };
    let s = test_render_with_styles(&m);
    assert_snapshot!("zone_c_c3_wip_under_limit", s);
}

#[test]
fn test_zone_c_c3_wip_at_limit() {
    let mut m = base_model();
    m.c3 = Wip {
        has_data: true,
        counts: vec![("In Progress".into(), 2), ("Code Review".into(), 3)],
        total: 5,
        limit: Some(5),
    };
    let s = test_render_with_styles(&m);
    assert_snapshot!("zone_c_c3_wip_at_limit", s);
}

#[test]
fn test_zone_c_c3_wip_over_limit() {
    let mut m = base_model();
    m.c3 = Wip {
        has_data: true,
        counts: vec![("In Progress".into(), 4), ("Code Review".into(), 3)],
        total: 7,
        limit: Some(5),
    };
    let s = test_render_with_styles(&m);
    assert_snapshot!("zone_c_c3_wip_over_limit", s);
}

#[test]
fn test_zone_c_c4_empty_wip() {
    let mut m = base_model();
    m.c4 = AgingWip {
        has_data: false,
        entries: vec![],
        more_count: 0,
        stuck_threshold_days: 7,
    };
    let s = test_render(&m);
    assert_snapshot!("zone_c_c4_empty_wip", s);
}

#[test]
fn test_zone_c_c4_aging_highlights_stuck() {
    let mut m = base_model();
    m.c4 = AgingWip {
        has_data: true,
        entries: vec![
            AgingEntry {
                key: "PRJ-101".into(),
                status: "In Review".into(),
                days: 14,
                assignee: Some("Alice".into()),
            },
            AgingEntry {
                key: "PRJ-102".into(),
                status: "In Progress".into(),
                days: 3,
                assignee: Some("Bob".into()),
            },
        ],
        more_count: 0,
        stuck_threshold_days: 7,
    };
    let s = test_render(&m);
    assert_snapshot!("zone_c_c4_aging_highlights_stuck", s);
}
