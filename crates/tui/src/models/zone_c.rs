use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use pmflow_cache::dao::issues::list_issues_by_project;
use pmflow_common::config::FlowConfig;
use pmflow_domain::Sprint;
use pmflow_orchestrator::ProjectOrchestrator;
use std::collections::HashMap;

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
pub struct Wip {
    pub has_data: bool,
    pub counts: Vec<(String, u32)>,
    pub total: u32,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgingEntry {
    pub key: String,
    pub status: String,
    pub days: u32,
    pub assignee: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgingWip {
    pub has_data: bool,
    pub entries: Vec<AgingEntry>,
    pub more_count: u32,
    pub stuck_threshold_days: u32,
}

impl AgingWip {
    /// Sorts entries by days desc, truncates to top 5, sets more_count to overflow.
    pub fn from_entries(mut entries: Vec<AgingEntry>, stuck_threshold_days: u32) -> Self {
        entries.sort_by(|a, b| b.days.cmp(&a.days).then_with(|| a.key.cmp(&b.key)));
        let total = entries.len();
        let more_count = total.saturating_sub(5) as u32;
        entries.truncate(5);
        Self {
            has_data: !entries.is_empty(),
            entries,
            more_count,
            stuck_threshold_days,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZoneCModel {
    pub c1: CycleTime,
    pub c2: Throughput,
    pub c3: Wip,
    pub c4: AgingWip,
}

pub async fn build_zone_c_model(
    orch: &ProjectOrchestrator,
    _sprint: &Sprint,
    now: DateTime<Utc>,
    flow_cfg: &FlowConfig,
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

    // C3/C4: WIP status counts + aging entries
    let mut wip_status_counts: HashMap<String, u32> = HashMap::new();
    let mut aging_entries = Vec::new();

    for row in &issues_rows {
        let is_done = row.status.as_deref().is_some_and(|status| {
            status.eq_ignore_ascii_case("Done") || status.eq_ignore_ascii_case("Closed")
        });
        let is_wip = row.status.as_deref().is_some_and(|status| {
            flow_cfg
                .in_progress_statuses
                .iter()
                .any(|s| s.eq_ignore_ascii_case(status))
        });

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
            let status = row.status.clone().unwrap_or_default();
            *wip_status_counts.entry(status.clone()).or_insert(0) += 1;

            if let Some(updated) = row.updated_at {
                let days = (now - updated).num_days().max(0) as u32;
                aging_entries.push(AgingEntry {
                    key: row.key.clone(),
                    status,
                    days,
                    assignee: row.assignee.clone(),
                });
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

    let mut counts: Vec<(String, u32)> = wip_status_counts.into_iter().collect();
    counts.sort_by(|a, b| a.0.cmp(&b.0));
    let total = counts.iter().map(|(_, count)| *count).sum();
    let c3 = Wip {
        has_data: total > 0,
        counts,
        total,
        limit: flow_cfg.wip_limit,
    };

    let c4 = AgingWip::from_entries(aging_entries, flow_cfg.stuck_threshold_days);

    Ok(ZoneCModel { c1, c2, c3, c4 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow_config() -> FlowConfig {
        FlowConfig::default()
    }

    fn aging_entry(key: &str, days: u32) -> AgingEntry {
        AgingEntry {
            key: key.to_string(),
            status: "In Progress".to_string(),
            days,
            assignee: None,
        }
    }

    #[test]
    fn zone_c_model_has_no_c5() {
        let m = ZoneCModel {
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
                stuck_threshold_days: flow_config().stuck_threshold_days,
            },
        };

        let _ = (m.c1, m.c2, m.c3.clone(), m.c4.clone());
        assert!(matches!(m.c3, Wip { .. }));
        assert!(matches!(m.c4, AgingWip { .. }));
    }

    #[test]
    fn aging_wip_sorts_by_age_desc() {
        let result = AgingWip::from_entries(
            vec![
                aging_entry("PRJ-3", 3),
                aging_entry("PRJ-14", 14),
                aging_entry("PRJ-1", 1),
                aging_entry("PRJ-9", 9),
            ],
            flow_config().stuck_threshold_days,
        );

        let days: Vec<u32> = result.entries.iter().map(|entry| entry.days).collect();
        assert_eq!(days, vec![14, 9, 3, 1]);
        assert_eq!(result.more_count, 0);
        assert!(result.has_data);
    }

    #[test]
    fn aging_wip_truncates_to_top_5_with_more_count() {
        let entries = (1..=8)
            .map(|days| aging_entry(&format!("PRJ-{days}"), days))
            .collect();
        let result = AgingWip::from_entries(entries, flow_config().stuck_threshold_days);

        assert_eq!(result.entries.len(), 5);
        assert_eq!(result.entries[0].days, 8);
        assert_eq!(result.entries[4].days, 4);
        assert_eq!(result.more_count, 3);
        assert_eq!(
            result.stuck_threshold_days,
            flow_config().stuck_threshold_days
        );
    }
}
