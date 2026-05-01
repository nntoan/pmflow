use insta::assert_snapshot;
use pmflow_tui::models::zone_a::*;
use pmflow_tui::widgets::zone_a::render_zone_a;
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

fn test_render(model: Option<&ZoneAModel>) -> String {
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| {
            render_zone_a(f, Rect::new(0, 0, 80, 24), model);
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

fn base_model() -> ZoneAModel {
    ZoneAModel {
        a1: SprintProgress {
            name: "Sprint 8".to_string(),
            day_current: 5,
            day_total: 10,
            countdown_days: 5,
            completed_tickets: 12,
            total_tickets: 15,
            completed_points: 24.0,
            total_points: 30.0,
            pct_complete: 0.8,
            pace: Pace::OnPace,
        },
        a2: CommitmentDelivery {
            committed_tickets: 15,
            delivered_tickets: 12,
            spillover_tickets: 3,
            spillover_hours: 14.0,
        },
        a3: SpilloverRisk {
            risky_tickets: vec![
                RiskyTicket {
                    key: "APP-1".into(),
                    assignee: "Alice".into(),
                    remaining_hours: 8.0,
                    status: "In Progress".into(),
                },
                RiskyTicket {
                    key: "APP-2".into(),
                    assignee: "Bob".into(),
                    remaining_hours: 6.0,
                    status: "To Do".into(),
                },
                RiskyTicket {
                    key: "APP-3".into(),
                    assignee: "Charlie".into(),
                    remaining_hours: 10.0,
                    status: "In Progress".into(),
                },
            ],
        },
        a4: EstimateBurn {
            daily_burn: vec![100.0, 90.0, 80.0, 70.0, 60.0, 55.0],
            ideal_burn: vec![100.0, 90.0, 80.0, 70.0, 60.0, 50.0],
            current_gap_hours: 5.0,
        },
    }
}

#[test]
fn zone_a_full() {
    let model = base_model();
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_a_empty() {
    assert_snapshot!(test_render(None));
}

#[test]
fn zone_a_ahead() {
    let mut model = base_model();
    model.a1.pace = Pace::Ahead;
    model.a1.pct_complete = 0.9;
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_a_behind() {
    let mut model = base_model();
    model.a1.pace = Pace::Behind;
    model.a1.pct_complete = 0.4;
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_a_delivered_less_committed() {
    let model = base_model();
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_a_delivered_equals_committed() {
    let mut model = base_model();
    model.a2.committed_tickets = 15;
    model.a2.delivered_tickets = 15;
    model.a2.spillover_tickets = 0;
    model.a2.spillover_hours = 0.0;
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_a_no_spillover_risk() {
    let mut model = base_model();
    model.a3.risky_tickets.clear();
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_a_many_spillover_risks() {
    let mut model = base_model();
    model.a3.risky_tickets = vec![
        RiskyTicket {
            key: "APP-1".into(),
            assignee: "Alice".into(),
            remaining_hours: 8.0,
            status: "In Progress".into(),
        },
        RiskyTicket {
            key: "APP-2".into(),
            assignee: "Bob".into(),
            remaining_hours: 6.0,
            status: "To Do".into(),
        },
        RiskyTicket {
            key: "APP-3".into(),
            assignee: "Charlie".into(),
            remaining_hours: 10.0,
            status: "In Progress".into(),
        },
        RiskyTicket {
            key: "APP-4".into(),
            assignee: "Dave".into(),
            remaining_hours: 4.0,
            status: "To Do".into(),
        },
        RiskyTicket {
            key: "APP-5".into(),
            assignee: "Eve".into(),
            remaining_hours: 2.0,
            status: "In Progress".into(),
        },
        RiskyTicket {
            key: "APP-6".into(),
            assignee: "Frank".into(),
            remaining_hours: 1.0,
            status: "To Do".into(),
        },
        RiskyTicket {
            key: "APP-7".into(),
            assignee: "Grace".into(),
            remaining_hours: 1.0,
            status: "To Do".into(),
        },
    ];
    assert_snapshot!(test_render(Some(&model)));
}

#[test]
fn zone_a_perfect_pace() {
    let mut model = base_model();
    model.a4.daily_burn = vec![100.0, 90.0, 80.0, 70.0, 60.0, 50.0];
    model.a4.current_gap_hours = 0.0;
    assert_snapshot!(test_render(Some(&model)));
}
