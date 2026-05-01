use insta::assert_snapshot;
use pmflow_tui::models::dashboard::{DashboardModel, PluginWidget};
use pmflow_tui::models::zone_a::*;
use pmflow_tui::models::zone_b::*;
use pmflow_tui::models::zone_c::*;
use pmflow_tui::plugins::contributions::RenderSpec;
use pmflow_tui::views::dashboard::render;
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

fn test_render(model: &DashboardModel, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| {
            render(f, Rect::new(0, 0, width, height), model);
        })
        .unwrap();

    let mut s = String::new();
    let buffer = terminal.backend().buffer();
    for y in 0..height {
        for x in 0..width {
            s.push_str(buffer.cell((x, y)).unwrap().symbol());
        }
        s.push('\n');
    }
    s
}

fn base_zone_a() -> ZoneAModel {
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
            risky_tickets: vec![RiskyTicket {
                key: "APP-1".into(),
                assignee: "Alice".into(),
                remaining_hours: 8.0,
                status: "In Progress".into(),
            }],
        },
        a4: EstimateBurn {
            daily_burn: vec![100.0, 90.0, 80.0, 70.0, 60.0, 55.0],
            ideal_burn: vec![100.0, 90.0, 80.0, 70.0, 60.0, 50.0],
            current_gap_hours: 5.0,
        },
    }
}

fn base_zone_b() -> ZoneBModel {
    ZoneBModel {
        b1: BugCount {
            blocker: 1,
            critical: 2,
            major: 5,
            minor: 10,
            trivial: 3,
            unprioritized: 0,
            blocker_delta: 0,
            critical_delta: -1,
            major_delta: 2,
            minor_delta: 0,
            trivial_delta: 1,
            unprioritized_delta: 0,
        },
        b2: ReopenedCount {
            count: 3,
            keys: vec!["APP-1".into(), "APP-2".into(), "APP-3".into()],
        },
        b3: EscapedDefects {
            has_data: true,
            count: 2,
        },
        b4: PrReviewLatency {
            has_data: true,
            median_hours: 4.5,
            p90_hours: 12.0,
        },
        b5: BuildSignals { configured: true },
    }
}

fn base_zone_c() -> ZoneCModel {
    ZoneCModel {
        c1: CycleTime {
            has_data: true,
            median_days: 3.5,
            p90_days: 8.2,
            delta_median: -0.5,
            histogram: vec![10, 20, 15, 5, 2, 0, 0, 0, 0, 0],
        },
        c2: Throughput {
            has_data: true,
            current_week: 42,
            avg_week: 38.5,
            weekly_counts: vec![35, 40, 38, 42],
        },
        c3: WipAging {
            has_data: true,
            active_count: 24,
            limit: Some(30),
            buckets: vec![
                ("<3d".into(), 10),
                ("3-7d".into(), 8),
                ("7-14d".into(), 4),
                ("14d+".into(), 2),
            ],
            stale_count: 3,
        },
        c4: ReviewLoad {
            has_data: true,
            top_reviewers: vec![("alice".to_string(), 5), ("bob".to_string(), 4)],
        },
        c5: EngagementSignals {
            has_data: true,
            recent_activity: 8,
            active_participants: 6,
        },
    }
}

fn base_dashboard() -> DashboardModel {
    DashboardModel {
        version: "0.1.0".into(),
        project_name: "PRJ".into(),
        project_current: 1,
        project_total: 5,
        sprint_name: "Sprint 8".into(),
        sprint_day_current: 5,
        sprint_day_total: 10,
        projects: vec!["PRJ".into(), "FOO".into(), "BAR".into()],
        active_project_idx: 0,
        zone_a: Some(base_zone_a()),
        zone_b: Some(base_zone_b()),
        zone_c: Some(base_zone_c()),
        plugin_widgets: vec![],
        last_sync: "2m ago".into(),
        active_alerts: 1,
    }
}

#[test]
fn dashboard_layout_full() {
    let model = base_dashboard();
    let output = test_render(&model, 200, 60);
    println!("{}", output);
    assert_snapshot!(output);
}

#[test]
fn dashboard_layout_narrow() {
    let model = base_dashboard();
    let output = test_render(&model, 100, 40);
    println!("{}", output);
    assert_snapshot!(output);
}

#[test]
fn dashboard_layout_tiny() {
    let model = base_dashboard();
    assert_snapshot!(test_render(&model, 70, 30));
}

#[test]
fn dashboard_layout_with_plugins() {
    let mut model = base_dashboard();
    model.plugin_widgets = vec![
        PluginWidget {
            id: "plugin_1".into(),
            title: "Plugin 1".into(),
            spec: RenderSpec::Text("Hello Plugin".into()),
        },
        PluginWidget {
            id: "plugin_2".into(),
            title: "Plugin 2".into(),
            spec: RenderSpec::Gauge {
                label: "CPU".into(),
                percent: 75,
            },
        },
    ];
    let output = test_render(&model, 200, 60);
    println!("{}", output);
    assert_snapshot!(output);
}

#[test]
fn dashboard_layout_without_plugin_zone() {
    let model = base_dashboard();
    assert_snapshot!(test_render(&model, 160, 50));
}

#[test]
fn dashboard_layout_project_tab_cycling() {
    let mut model = base_dashboard();
    model.active_project_idx = 2;
    model.project_current = 3;
    model.project_name = "BAR".into();
    let output = test_render(&model, 200, 60);
    println!("{}", output);
    assert_snapshot!(output);
}
