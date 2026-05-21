use insta::assert_snapshot;
use pmflow_tui::models::zone_b::*;
use pmflow_tui::widgets::zone_b::render_zone_b;
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

fn test_render(model: Option<&ZoneBModel>) -> String {
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| {
            render_zone_b(f, Rect::new(0, 0, 80, 24), model);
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

fn base_model() -> ZoneBModel {
    ZoneBModel {
        b1: BugCount {
            blocker: 1,
            critical: 2,
            major: 5,
            minor: 10,
            trivial: 3,
            unprioritized: 0,
            blocker_delta: 0,
            critical_delta: 1,
            major_delta: -2,
            minor_delta: 0,
            trivial_delta: 0,
            unprioritized_delta: 0,
        },
        b2: ReopenedCount {
            count: 2,
            keys: vec!["APP-123".to_string(), "APP-456".to_string()],
        },
        b3: EscapedDefects {
            has_data: true,
            count: 1,
        },
        b4: PrReviewLatency {
            configured: true,
            has_data: true,
            median_hours: 4.5,
            p90_hours: 12.0,
        },
        b5: BuildSignals { configured: false },
    }
}

#[test]
fn zone_b_full() {
    let model = base_model();
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_b_empty() {
    assert_snapshot!(test_render(None));
}

#[test]
fn zone_b_no_bugs() {
    let mut model = base_model();
    model.b1 = BugCount {
        blocker: 0,
        critical: 0,
        major: 0,
        minor: 0,
        trivial: 0,
        unprioritized: 0,
        blocker_delta: 0,
        critical_delta: 0,
        major_delta: 0,
        minor_delta: 0,
        trivial_delta: 0,
        unprioritized_delta: 0,
    };
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_b_b3_insufficient() {
    let mut model = base_model();
    model.b3.has_data = false;
    model.b3.count = 0;
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_b_b4_no_data() {
    let mut model = base_model();
    model.b4.configured = true;
    model.b4.has_data = false;
    model.b4.median_hours = 0.0;
    model.b4.p90_hours = 0.0;
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_b_b5_placeholder() {
    let model = base_model();
    assert_snapshot!(test_render(Some(&model)));
}
