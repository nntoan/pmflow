use insta::assert_snapshot;
use pmflow_tui::models::zone_c::*;
use pmflow_tui::widgets::zone_c::render_zone_c;
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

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
        c3: WipAging {
            has_data: false,
            active_count: 0,
            limit: None,
            buckets: vec![],
            stale_count: 0,
        },
        c4: ReviewLoad {
            has_data: false,
            top_reviewers: vec![],
        },
        c5: EngagementSignals {
            has_data: false,
            recent_activity: 0,
            active_participants: 0,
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
        c3: WipAging {
            has_data: true,
            active_count: 4,
            limit: Some(5),
            buckets: vec![
                ("<3d".to_string(), 2),
                ("3-7d".to_string(), 1),
                ("7-14d".to_string(), 1),
                ("14d+".to_string(), 0),
            ],
            stale_count: 0,
        },
        c4: ReviewLoad {
            has_data: true,
            top_reviewers: vec![
                ("Alice".to_string(), 3),
                ("Bob".to_string(), 2),
                ("Charlie".to_string(), 1),
            ],
        },
        c5: EngagementSignals {
            has_data: true,
            recent_activity: 45,
            active_participants: 8,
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
fn test_zone_c_c3_wip_over() {
    let mut m = base_model();
    m.c3.active_count = 7;
    m.c3.limit = Some(5);
    m.c3.stale_count = 2;
    m.c3.buckets[3].1 = 2; // 14d+ has 2
    let s = test_render(&m);
    assert_snapshot!("zone_c_wip_over", s);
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
fn test_zone_c_c5_fallback() {
    let mut m = base_model();
    m.c5 = empty_model().c5;
    let s = test_render(&m);
    assert_snapshot!("zone_c_c5_fallback", s);
}
