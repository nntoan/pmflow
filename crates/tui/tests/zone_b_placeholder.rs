use pmflow_tui::models::zone_b::*;
use pmflow_tui::widgets::zone_b::render_zone_b;
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

fn render_widget(model: Option<&ZoneBModel>) -> ratatui::buffer::Buffer {
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| {
            render_zone_b(f, Rect::new(0, 0, 80, 24), model);
        })
        .unwrap();
    terminal.backend().buffer().clone()
}

fn extract_b4_rect(_buffer: &ratatui::buffer::Buffer) -> Rect {
    Rect::new(0, 13, 80, 3)
}

fn extract_text_from_rect(buffer: &ratatui::buffer::Buffer, rect: Rect) -> String {
    let mut s = String::new();
    for y in rect.y..(rect.y + rect.height) {
        for x in rect.x..(rect.x + rect.width) {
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
fn test_b4_renders_placeholder_when_bb_none() {
    let mut model = base_model();
    
    model.b4.configured = false;

    let buffer = render_widget(Some(&model));
    let rect = extract_b4_rect(&buffer);
    
    
    assert_eq!(rect.width, 80);
    assert_eq!(rect.height, 3);

    let text = extract_text_from_rect(&buffer, rect);
    
    assert!(text.contains("Bitbucket not configured. Run `pmflow setup bitbucket`."));
    assert!(text.contains("PR Review Latency (14d)")); 
}

#[test]
fn test_b4_renders_pr_data_when_bb_some() {
    let model = base_model();
    
    let buffer = render_widget(Some(&model));
    let rect = extract_b4_rect(&buffer);
    
    
    assert_eq!(rect.width, 80);
    assert_eq!(rect.height, 3);

    let text = extract_text_from_rect(&buffer, rect);
    
    
    assert!(!text.contains("Bitbucket not configured"));
    assert!(text.contains("Median: 4.5h | p90: 12.0h"));
}
