use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use pmflow_cache::dao::issues::list_issues_by_project;
use pmflow_cache::dao::prs::{get_pr, list_pr_links_by_ticket};
use pmflow_domain::Sprint;
use pmflow_orchestrator::ProjectOrchestrator;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct CycleTime {
    pub has_data: bool,
    pub median_days: f64,
    pub p90_days: f64,
    pub delta_median: f64,
    pub histogram: Vec<u32>, // 10 buckets
}

#[derive(Debug, Clone, PartialEq)]
pub struct Throughput {
    pub has_data: bool,
    pub current_week: u32,
    pub avg_week: f64,
    pub weekly_counts: Vec<u32>, // Sparkline data (4 weeks)
}

#[derive(Debug, Clone, PartialEq)]
pub struct WipAging {
    pub has_data: bool,
    pub active_count: u32,
    pub limit: Option<u32>,
    pub buckets: Vec<(String, u32)>, // "<3d", "3-7d", "7-14d", "14d+"
    pub stale_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReviewLoad {
    pub has_data: bool,
    pub top_reviewers: Vec<(String, u32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngagementSignals {
    pub has_data: bool,
    pub recent_activity: u32,
    pub active_participants: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZoneCModel {
    pub c1: CycleTime,
    pub c2: Throughput,
    pub c3: WipAging,
    pub c4: ReviewLoad,
    pub c5: EngagementSignals,
}

pub async fn build_zone_c_model(
    orch: &ProjectOrchestrator,
    _sprint: &Sprint,
    now: DateTime<Utc>,
) -> Result<ZoneCModel> {
    let pool = orch.cache().pool();
    let project_key = &orch.project().key;
    let issues_rows = list_issues_by_project(pool, project_key.as_str()).await?;

    // C1: Cycle Time (last 30d vs previous 30d)
    let thirty_days_ago = now - Duration::days(30);
    let sixty_days_ago = now - Duration::days(60);

    let mut recent_cycle_times = Vec::new();
    let mut prev_cycle_times = Vec::new();

    // C2: Throughput (last 4 weeks)
    let mut weekly_counts = vec![0; 4];

    // C3: Wip Aging
    let mut active_count = 0;
    let mut stale_count = 0;
    let mut wip_buckets = [0, 0, 0, 0]; // <3d, 3-7d, 7-14d, 14d+

    for row in &issues_rows {
        // Safe check for status
        let is_done =
            row.status.as_deref() == Some("Done") || row.status.as_deref() == Some("Closed");
        let is_wip = row.status.as_deref() == Some("In Progress")
            || row.status.as_deref() == Some("In Review")
            || row.status.as_deref() == Some("In Test");

        if is_done {
            if let (Some(created), Some(updated)) = (row.created_at, row.updated_at) {
                let cycle_days = (updated - created).num_minutes() as f64 / 1440.0;
                if updated >= thirty_days_ago {
                    recent_cycle_times.push(cycle_days);

                    let days_ago = (now - updated).num_days();
                    let week_idx = (days_ago / 7) as usize;
                    if week_idx < 4 {
                        weekly_counts[3 - week_idx] += 1;
                    }
                } else if updated >= sixty_days_ago {
                    prev_cycle_times.push(cycle_days);
                }
            }
        } else if is_wip {
            active_count += 1;
            if let Some(updated) = row.updated_at {
                let days_in_status = (now - updated).num_days();
                if days_in_status > 14 {
                    stale_count += 1;
                }

                if days_in_status < 3 {
                    wip_buckets[0] += 1;
                } else if days_in_status < 7 {
                    wip_buckets[1] += 1;
                } else if days_in_status < 14 {
                    wip_buckets[2] += 1;
                } else {
                    wip_buckets[3] += 1;
                }
            }
        }
    }

    let (c1_median, c1_p90, c1_histogram) = if recent_cycle_times.is_empty() {
        (0.0, 0.0, vec![])
    } else {
        recent_cycle_times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mid = recent_cycle_times.len() / 2;
        let median = recent_cycle_times[mid];
        let p90_idx = (recent_cycle_times.len() as f64 * 0.9) as usize;
        let p90 = recent_cycle_times[p90_idx.min(recent_cycle_times.len().saturating_sub(1))];

        let min = recent_cycle_times.first().copied().unwrap_or(0.0);
        let max = recent_cycle_times.last().copied().unwrap_or(0.0);
        let mut hist = vec![0; 10];
        if max > min {
            let step = (max - min) / 10.0;
            for &val in &recent_cycle_times {
                let mut bucket = ((val - min) / step) as usize;
                if bucket >= 10 {
                    bucket = 9;
                }
                hist[bucket] += 1;
            }
        } else {
            hist[0] = recent_cycle_times.len() as u32;
        }

        (median, p90, hist)
    };

    let prev_median = if prev_cycle_times.is_empty() {
        0.0
    } else {
        prev_cycle_times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        prev_cycle_times[prev_cycle_times.len() / 2]
    };

    let c1 = CycleTime {
        has_data: !recent_cycle_times.is_empty(),
        median_days: c1_median,
        p90_days: c1_p90,
        delta_median: c1_median - prev_median,
        histogram: c1_histogram,
    };

    let current_week = weekly_counts[3];
    let avg_week = (weekly_counts[0] + weekly_counts[1] + weekly_counts[2]) as f64 / 3.0;
    let c2 = Throughput {
        has_data: weekly_counts.iter().any(|&c| c > 0),
        current_week,
        avg_week,
        weekly_counts,
    };

    let c3 = WipAging {
        has_data: active_count > 0,
        active_count,
        limit: Some(5),
        buckets: vec![
            ("<3d".to_string(), wip_buckets[0]),
            ("3-7d".to_string(), wip_buckets[1]),
            ("7-14d".to_string(), wip_buckets[2]),
            ("14d+".to_string(), wip_buckets[3]),
        ],
        stale_count,
    };

    let mut reviewer_counts: HashMap<String, u32> = HashMap::new();
    let mut recent_activity = 0;
    let mut participants = HashSet::new();
    let mut pr_cache = HashSet::new();
    let one_week_ago = now - Duration::days(7);

    for row in &issues_rows {
        if let Ok(links) = list_pr_links_by_ticket(pool, &row.key).await {
            for link in links {
                if pr_cache.insert(link.pr_id.clone()) {
                    if let Ok(Some(pr_row)) = get_pr(pool, &link.pr_id).await {
                        let state = pr_row.state.as_deref().unwrap_or("").to_uppercase();
                        let is_open = state == "OPEN";

                        if let Some(parts) = pr_row
                            .raw_json
                            .get("participants")
                            .and_then(|p| p.as_array())
                        {
                            for p in parts {
                                let role = p.get("role").and_then(|r| r.as_str());
                                let name = p
                                    .get("user")
                                    .and_then(|u| u.get("display_name"))
                                    .and_then(|n| n.as_str());

                                if is_open && role == Some("REVIEWER") {
                                    if let Some(name) = name {
                                        *reviewer_counts.entry(name.to_string()).or_insert(0) += 1;
                                    }
                                }

                                if let Some(date_str) =
                                    p.get("participated_on").and_then(|d| d.as_str())
                                {
                                    if let Ok(dt) = date_str.parse::<DateTime<Utc>>() {
                                        if dt >= one_week_ago {
                                            recent_activity += 1;
                                            if let Some(name) = name {
                                                participants.insert(name.to_string());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut top_reviewers: Vec<(String, u32)> = reviewer_counts.into_iter().collect();
    top_reviewers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_reviewers.truncate(5);

    let c4 = ReviewLoad {
        has_data: !top_reviewers.is_empty(),
        top_reviewers,
    };

    let c5 = EngagementSignals {
        has_data: recent_activity > 0 || !participants.is_empty(),
        recent_activity,
        active_participants: participants.len() as u32,
    };

    Ok(ZoneCModel { c1, c2, c3, c4, c5 })
}
