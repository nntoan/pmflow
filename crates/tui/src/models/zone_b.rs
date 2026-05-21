use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use pmflow_cache::dao::prs::{get_pr, list_pr_links_by_ticket};
use pmflow_domain::{IssueStatus, IssueType, Priority, Sprint};
use pmflow_orchestrator::ProjectOrchestrator;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct BugCount {
    pub blocker: u32,
    pub critical: u32,
    pub major: u32,
    pub minor: u32,
    pub trivial: u32,
    pub unprioritized: u32,
    pub blocker_delta: i32,
    pub critical_delta: i32,
    pub major_delta: i32,
    pub minor_delta: i32,
    pub trivial_delta: i32,
    pub unprioritized_delta: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReopenedCount {
    pub count: u32,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EscapedDefects {
    pub has_data: bool,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrReviewLatency {
    pub configured: bool,
    pub has_data: bool,
    pub median_hours: f64,
    pub p90_hours: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildSignals {
    pub configured: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZoneBModel {
    pub b1: BugCount,
    pub b2: ReopenedCount,
    pub b3: EscapedDefects,
    pub b4: PrReviewLatency,
    pub b5: BuildSignals,
}

pub async fn build_zone_b_model(
    orch: &ProjectOrchestrator,
    _sprint: &Sprint,
    now: DateTime<Utc>,
) -> Result<ZoneBModel> {
    let issues = orch.list_active_sprint_issues().await?;

    let mut blocker = 0;
    let mut critical = 0;
    let mut major = 0;
    let mut minor = 0;
    let mut trivial = 0;
    let mut unprioritized = 0;

    let pool = orch.cache().pool();
    let mut latencies = Vec::new();
    let cutoff = now - Duration::days(14);
    let mut processed_prs = HashSet::new();

    for issue in &issues {
        // B1: bugs count
        if issue.issue_type == IssueType::Bug
            && issue.status != IssueStatus::Done
            && issue.status != IssueStatus::Closed
        {
            match issue.priority {
                Some(Priority::Blocker) => blocker += 1,
                Some(Priority::Critical) => critical += 1,
                Some(Priority::Major) => major += 1,
                Some(Priority::Minor) => minor += 1,
                Some(Priority::Trivial) => trivial += 1,
                _ => unprioritized += 1,
            }
        }

        // B4: latencies from linked PRs
        if let Ok(links) = list_pr_links_by_ticket(pool, issue.key.as_str()).await {
            for link in links {
                if processed_prs.contains(&link.pr_id) {
                    continue;
                }
                processed_prs.insert(link.pr_id.clone());

                if let Ok(Some(pr_row)) = get_pr(pool, &link.pr_id).await {
                    if let Some(created_at) = pr_row.created_at {
                        if created_at >= cutoff {
                            let mut first_review: Option<DateTime<Utc>> = None;
                            if let Some(participants) = pr_row
                                .raw_json
                                .get("participants")
                                .and_then(|p| p.as_array())
                            {
                                for p in participants {
                                    if let Some(role) = p.get("role").and_then(|r| r.as_str()) {
                                        if role == "REVIEWER" {
                                            if let Some(date_str) =
                                                p.get("participated_on").and_then(|d| d.as_str())
                                            {
                                                if let Ok(dt) = date_str.parse::<DateTime<Utc>>() {
                                                    match first_review {
                                                        Some(current) if dt < current => {
                                                            first_review = Some(dt)
                                                        }
                                                        None => first_review = Some(dt),
                                                        _ => {}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(fr) = first_review {
                                let diff = fr.signed_duration_since(created_at).num_minutes()
                                    as f64
                                    / 60.0;
                                if diff >= 0.0 {
                                    latencies.push(diff);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let b1 = BugCount {
        blocker,
        critical,
        major,
        minor,
        trivial,
        unprioritized,
        blocker_delta: 0,
        critical_delta: 0,
        major_delta: 0,
        minor_delta: 0,
        trivial_delta: 0,
        unprioritized_delta: 0,
    };

    let b2 = ReopenedCount {
        count: 0,
        keys: vec![],
    };

    let b3 = EscapedDefects {
        has_data: false,
        count: 0,
    };

    let b4 = if !orch.has_bitbucket() {
        PrReviewLatency {
            configured: false,
            has_data: false,
            median_hours: 0.0,
            p90_hours: 0.0,
        }
    } else if latencies.is_empty() {
        PrReviewLatency {
            configured: true,
            has_data: false,
            median_hours: 0.0,
            p90_hours: 0.0,
        }
    } else {
        latencies.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mid = latencies.len() / 2;
        let median = if latencies.len() % 2 == 0 && mid > 0 {
            (latencies[mid - 1] + latencies[mid]) / 2.0
        } else {
            latencies[mid]
        };
        let p90_idx = ((latencies.len() as f64) * 0.9).floor() as usize;
        let p90 = latencies[p90_idx.min(latencies.len().saturating_sub(1))];

        PrReviewLatency {
            configured: true,
            has_data: true,
            median_hours: median,
            p90_hours: p90,
        }
    };

    let b5 = BuildSignals { configured: false };

    Ok(ZoneBModel { b1, b2, b3, b4, b5 })
}
