use std::collections::HashMap;

use anyhow::Result;
use pmflow_cache::dao::{alerts, issues, pages, prs, sprints};
use pmflow_cache::Cache;
use pmflow_orchestrator::ProjectOrchestrator;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::router::{Filter, Intent, QueryPlan, SprintRef};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ExecutionResult {
    pub rows: Vec<HashMap<String, Value>>,
    pub summary_facts: HashMap<String, Value>,
}

impl ExecutionResult {
    fn with_rows(rows: Vec<HashMap<String, Value>>) -> Self {
        let mut summary_facts = HashMap::new();
        summary_facts.insert("row_count".to_owned(), json!(rows.len()));
        Self {
            rows,
            summary_facts,
        }
    }
}

pub async fn execute(
    plan: &QueryPlan,
    orch: &ProjectOrchestrator,
    cache: &Cache,
) -> Result<ExecutionResult> {
    match plan.intent {
        Intent::TicketStatus => ticket_status(plan, orch, cache).await,
        Intent::SprintHealth => sprint_health(plan, orch, cache).await,
        Intent::AssigneeWorkload => assignee_workload(plan, orch, cache).await,
        Intent::BugReport => bug_report(plan, orch, cache).await,
        Intent::PrReview => pr_review(plan, orch, cache).await,
        Intent::ConfluenceSearch => confluence_search(plan, cache).await,
        Intent::AlertHistory => alert_history(plan, cache).await,
        Intent::Help => Ok(help_result()),
    }
}

async fn ticket_status(
    plan: &QueryPlan,
    orch: &ProjectOrchestrator,
    cache: &Cache,
) -> Result<ExecutionResult> {
    if let Some(ticket_key) = ticket_key(plan) {
        let rows = match issues::get_issue(cache.pool(), &ticket_key).await? {
            Some(issue) => vec![issue_row(issue)],
            None => Vec::new(),
        };
        return Ok(ExecutionResult::with_rows(rows));
    }

    let project = plan
        .project
        .as_deref()
        .unwrap_or(orch.project().key.as_str());
    let mut rows = issues::list_issues_by_project(cache.pool(), project)
        .await?
        .into_iter()
        .filter(|issue| matches_filters(issue, plan))
        .map(issue_row)
        .collect::<Vec<_>>();
    apply_limit(&mut rows, plan.limit);
    Ok(ExecutionResult::with_rows(rows))
}

async fn sprint_health(
    plan: &QueryPlan,
    orch: &ProjectOrchestrator,
    cache: &Cache,
) -> Result<ExecutionResult> {
    let project = plan
        .project
        .as_deref()
        .unwrap_or(orch.project().key.as_str());
    let sprints = sprints::list_sprints_by_project(cache.pool(), project).await?;
    let selected = select_sprints(&sprints, plan.sprint.as_ref());
    let mut rows = Vec::new();
    for sprint in selected {
        let issues = issues::list_issues_by_sprint(cache.pool(), sprint.id).await?;
        let done = issues
            .iter()
            .filter(|issue| matches!(issue.status.as_deref(), Some("Done" | "Closed")))
            .count();
        let total_points: f64 = issues.iter().filter_map(|issue| issue.story_points).sum();
        let done_points: f64 = issues
            .iter()
            .filter(|issue| matches!(issue.status.as_deref(), Some("Done" | "Closed")))
            .filter_map(|issue| issue.story_points)
            .sum();
        rows.push(map([
            ("sprint_id", json!(sprint.id)),
            ("name", json!(sprint.name)),
            ("state", json!(sprint.state)),
            ("issue_count", json!(issues.len())),
            ("done_count", json!(done)),
            ("total_points", json!(total_points)),
            ("done_points", json!(done_points)),
        ]));
    }
    Ok(ExecutionResult::with_rows(rows))
}

async fn assignee_workload(
    plan: &QueryPlan,
    orch: &ProjectOrchestrator,
    cache: &Cache,
) -> Result<ExecutionResult> {
    let project = plan
        .project
        .as_deref()
        .unwrap_or(orch.project().key.as_str());
    let mut grouped: HashMap<String, (usize, f64)> = HashMap::new();
    for issue in issues::list_issues_by_project(cache.pool(), project).await? {
        if !matches_filters(&issue, plan) {
            continue;
        }
        let assignee = issue.assignee.unwrap_or_else(|| "Unassigned".to_owned());
        let entry = grouped.entry(assignee).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += issue.story_points.unwrap_or(0.0);
    }
    let mut rows = grouped
        .into_iter()
        .map(|(assignee, (issue_count, story_points))| {
            map([
                ("assignee", json!(assignee)),
                ("issue_count", json!(issue_count)),
                ("story_points", json!(story_points)),
            ])
        })
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| a["assignee"].as_str().cmp(&b["assignee"].as_str()));
    apply_limit(&mut rows, plan.limit);
    Ok(ExecutionResult::with_rows(rows))
}

async fn bug_report(
    plan: &QueryPlan,
    orch: &ProjectOrchestrator,
    cache: &Cache,
) -> Result<ExecutionResult> {
    let project = plan
        .project
        .as_deref()
        .unwrap_or(orch.project().key.as_str());
    let mut rows = issues::list_issues_by_project(cache.pool(), project)
        .await?
        .into_iter()
        .filter(|issue| issue.issue_type.as_deref() == Some("Bug"))
        .filter(|issue| matches_filters(issue, plan))
        .map(issue_row)
        .collect::<Vec<_>>();
    apply_limit(&mut rows, plan.limit);
    Ok(ExecutionResult::with_rows(rows))
}

async fn pr_review(
    plan: &QueryPlan,
    orch: &ProjectOrchestrator,
    cache: &Cache,
) -> Result<ExecutionResult> {
    if !orch.has_bitbucket() {
        return Ok(ExecutionResult::with_rows(vec![map([(
            "message",
            json!("Bitbucket not configured"),
        )])]));
    }

    if let Some(ticket_key) = ticket_key(plan) {
        let links = prs::list_pr_links_by_ticket(cache.pool(), &ticket_key).await?;
        let mut rows = Vec::new();
        for link in links {
            if let Some(pr) = prs::get_pr(cache.pool(), &link.pr_id).await? {
                rows.push(map([
                    ("pr_id", json!(pr.id)),
                    ("ticket_key", json!(ticket_key)),
                    ("repo", json!(pr.repo)),
                    ("title", json!(pr.title)),
                    ("state", json!(pr.state)),
                    ("author", json!(pr.author)),
                    ("confidence", json!(link.confidence)),
                ]));
            }
        }
        return Ok(ExecutionResult::with_rows(rows));
    }

    Ok(ExecutionResult::with_rows(Vec::new()))
}

async fn confluence_search(plan: &QueryPlan, cache: &Cache) -> Result<ExecutionResult> {
    let space = plan.project.as_deref().unwrap_or("");
    let mut rows = if space.is_empty() {
        Vec::new()
    } else {
        pages::list_pages_by_space(cache.pool(), space)
            .await?
            .into_iter()
            .map(|page| {
                map([
                    ("id", json!(page.id)),
                    ("space_key", json!(page.space_key)),
                    ("title", json!(page.title)),
                    ("version", json!(page.version)),
                    (
                        "updated_at",
                        json!(page.updated_at.map(|dt| dt.to_rfc3339())),
                    ),
                ])
            })
            .collect()
    };
    apply_limit(&mut rows, plan.limit);
    Ok(ExecutionResult::with_rows(rows))
}

async fn alert_history(plan: &QueryPlan, cache: &Cache) -> Result<ExecutionResult> {
    let Some(ticket_key) = ticket_key(plan) else {
        return Ok(ExecutionResult::with_rows(Vec::new()));
    };
    let mut rows = Vec::new();
    for filter in &plan.filters {
        if let Filter::Component(rule_id) = filter {
            if let Some(alert) = alerts::get_alert_state(cache.pool(), rule_id, &ticket_key).await?
            {
                rows.push(map([
                    ("rule_id", json!(alert.rule_id)),
                    ("ticket_key", json!(alert.ticket_key)),
                    (
                        "snooze_until",
                        json!(alert.snooze_until.map(|dt| dt.to_rfc3339())),
                    ),
                    ("ack_at", json!(alert.ack_at.map(|dt| dt.to_rfc3339()))),
                ]));
            }
        }
    }
    Ok(ExecutionResult::with_rows(rows))
}

fn help_result() -> ExecutionResult {
    ExecutionResult::with_rows(vec![map([
        ("command", json!("/help")),
        (
            "description",
            json!("Show pmflow chat commands and query examples"),
        ),
    ])])
}

fn issue_row(issue: issues::IssueRow) -> HashMap<String, Value> {
    map([
        ("key", json!(issue.key)),
        ("project_key", json!(issue.project_key)),
        ("summary", json!(issue.summary)),
        ("status", json!(issue.status)),
        ("assignee", json!(issue.assignee)),
        ("sprint_id", json!(issue.sprint_id)),
        ("story_points", json!(issue.story_points)),
        ("severity", json!(issue.severity)),
        ("issue_type", json!(issue.issue_type)),
    ])
}

fn matches_filters(issue: &issues::IssueRow, plan: &QueryPlan) -> bool {
    plan.filters.iter().all(|filter| match filter {
        Filter::Status(statuses) => issue
            .status
            .as_ref()
            .map(|status| statuses.iter().any(|expected| expected == status))
            .unwrap_or(false),
        Filter::Assignee(assignee) => issue.assignee.as_deref() == Some(assignee.as_str()),
        Filter::Priority(priorities) => issue
            .severity
            .as_ref()
            .map(|severity| priorities.iter().any(|expected| expected == severity))
            .unwrap_or(false),
        Filter::TicketKey(key) => issue.key == *key,
        Filter::Component(component) => issue
            .raw_json
            .get("fields")
            .and_then(|fields| fields.get("components"))
            .map(|components| components.to_string().contains(component))
            .unwrap_or(false),
    })
}

fn ticket_key(plan: &QueryPlan) -> Option<String> {
    plan.filters.iter().find_map(|filter| match filter {
        Filter::TicketKey(key) => Some(key.clone()),
        _ => None,
    })
}

fn select_sprints(
    rows: &[sprints::SprintRow],
    sprint_ref: Option<&SprintRef>,
) -> Vec<sprints::SprintRow> {
    match sprint_ref {
        Some(SprintRef::Active) | None => rows
            .iter()
            .filter(|row| row.state.as_deref() == Some("active"))
            .cloned()
            .collect(),
        Some(SprintRef::ByName(name)) => rows
            .iter()
            .filter(|row| row.name.as_deref() == Some(name.as_str()))
            .cloned()
            .collect(),
        Some(SprintRef::ByNumber(id)) => rows
            .iter()
            .filter(|row| row.id == i64::from(*id))
            .cloned()
            .collect(),
        Some(SprintRef::Last(count)) => {
            let mut closed = rows
                .iter()
                .filter(|row| row.state.as_deref() == Some("closed"))
                .cloned()
                .collect::<Vec<_>>();
            closed.sort_by_key(|row| row.complete_date.or(row.end_date).or(row.start_date));
            closed.reverse();
            closed.truncate(*count as usize);
            closed
        }
    }
}

fn apply_limit(rows: &mut Vec<HashMap<String, Value>>, limit: Option<usize>) {
    if let Some(limit) = limit {
        rows.truncate(limit);
    }
}

fn map<const N: usize>(items: [(&str, Value); N]) -> HashMap<String, Value> {
    items
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}
