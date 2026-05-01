use anyhow::Result;
use chrono::{DateTime, Utc};
use pmflow_domain::{IssueStatus, Sprint};
use pmflow_orchestrator::ProjectOrchestrator;

#[derive(Debug, Clone, PartialEq)]
pub enum Pace {
    Ahead,
    OnPace,
    Behind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SprintProgress {
    pub name: String,
    pub day_current: u32,
    pub day_total: u32,
    pub countdown_days: i32,
    pub completed_tickets: u32,
    pub total_tickets: u32,
    pub completed_points: f64,
    pub total_points: f64,
    pub pct_complete: f64,
    pub pace: Pace,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommitmentDelivery {
    pub committed_tickets: u32,
    pub delivered_tickets: u32,
    pub spillover_tickets: u32,
    pub spillover_hours: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RiskyTicket {
    pub key: String,
    pub assignee: String,
    pub remaining_hours: f64,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpilloverRisk {
    pub risky_tickets: Vec<RiskyTicket>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EstimateBurn {
    pub daily_burn: Vec<f64>,
    pub ideal_burn: Vec<f64>,
    pub current_gap_hours: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZoneAModel {
    pub a1: SprintProgress,
    pub a2: CommitmentDelivery,
    pub a3: SpilloverRisk,
    pub a4: EstimateBurn,
}

pub async fn build_zone_a_model(
    orch: &ProjectOrchestrator,
    sprint: &Sprint,
    now: DateTime<Utc>,
) -> Result<ZoneAModel> {
    let issues = orch.list_active_sprint_issues().await?;
    let commit_report = orch.commitment_vs_delivery(sprint).await?;

    let start = sprint.start_date.unwrap_or(now);
    let end = sprint.end_date.unwrap_or(now);
    let total_days = end.signed_duration_since(start).num_days().max(1) as u32;
    let current_day = now.signed_duration_since(start).num_days().max(0) as u32;
    let day_current = current_day.clamp(0, total_days);
    let countdown_days = end.signed_duration_since(now).num_days() as i32;

    let mut completed_tickets = 0;
    let total_tickets = issues.len() as u32;
    let mut completed_points = 0.0;
    let mut total_points = 0.0;

    let mut risky_tickets = Vec::new();

    let ideal_velocity = if total_days > 0 {
        commit_report.committed_estimate_hours / (total_days as f64)
    } else {
        0.0
    };
    let avg_daily_burn = if day_current > 0 {
        commit_report.delivered_estimate_hours / (day_current as f64)
    } else {
        0.0
    };
    let days_left = total_days.saturating_sub(day_current) as f64;

    for issue in &issues {
        let pts = issue.story_points.unwrap_or(0.0);
        let orig_h = issue.original_estimate_hours.unwrap_or(0.0);
        let spent_h = issue.time_spent_hours.unwrap_or(0.0);
        let remaining_h = (orig_h - spent_h).max(0.0);

        total_points += pts;

        if issue.status == IssueStatus::Done || issue.status == IssueStatus::Closed {
            completed_tickets += 1;
            completed_points += pts;
        } else if remaining_h > days_left * avg_daily_burn && remaining_h > 0.0 {
            risky_tickets.push(RiskyTicket {
                key: issue.key.to_string(),
                assignee: issue
                    .assignee
                    .clone()
                    .unwrap_or_else(|| "Unassigned".to_string()),
                remaining_hours: remaining_h,
                status: issue.status.to_string(),
            });
        }
    }

    risky_tickets.sort_by(|a, b| {
        b.remaining_hours
            .partial_cmp(&a.remaining_hours)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let pct_complete = if total_tickets > 0 {
        (completed_tickets as f64) / (total_tickets as f64)
    } else {
        0.0
    };

    let expected_pct = if total_days > 0 {
        (day_current as f64) / (total_days as f64)
    } else {
        1.0
    };

    let pace = if pct_complete > expected_pct + 0.05 {
        Pace::Ahead
    } else if pct_complete < expected_pct - 0.05 {
        Pace::Behind
    } else {
        Pace::OnPace
    };

    let mut daily_burn = vec![0.0; total_days as usize + 1];
    let mut ideal_burn = vec![0.0; total_days as usize + 1];
    let total_est = commit_report.committed_estimate_hours;
    for i in 0..=total_days {
        ideal_burn[i as usize] = (total_est - ideal_velocity * (i as f64)).max(0.0);
    }

    daily_burn[0] = total_est;
    let mut current_burn = total_est;
    for i in 1..=day_current {
        current_burn = (current_burn - avg_daily_burn).max(0.0);
        daily_burn[i as usize] = current_burn;
    }

    let current_gap_hours = if day_current <= total_days {
        daily_burn[day_current as usize] - ideal_burn[day_current as usize]
    } else {
        0.0
    };

    Ok(ZoneAModel {
        a1: SprintProgress {
            name: sprint.name.clone(),
            day_current,
            day_total: total_days,
            countdown_days,
            completed_tickets,
            total_tickets,
            completed_points,
            total_points,
            pct_complete,
            pace,
        },
        a2: CommitmentDelivery {
            committed_tickets: commit_report.committed_count as u32,
            delivered_tickets: commit_report.delivered_count as u32,
            spillover_tickets: commit_report.spillover_count as u32,
            spillover_hours: commit_report.spillover_hours,
        },
        a3: SpilloverRisk { risky_tickets },
        a4: EstimateBurn {
            daily_burn,
            ideal_burn,
            current_gap_hours,
        },
    })
}
