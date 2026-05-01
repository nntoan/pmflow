use std::collections::{HashMap, HashSet};

use anyhow::Result;
use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use pmflow_alerts::context::{AlertConfig, AlertContext};
use pmflow_alerts::engine::AlertRule;
use pmflow_alerts::rules::*;
use pmflow_alerts::state::AlertStateReader;
use pmflow_domain::{
    BranchRef, Issue, IssueKey, IssueStatus, IssueType, PrState, Priority, Project, ProjectKey,
    PullRequest, Sprint, SprintState,
};

struct AllowState;

#[async_trait]
impl AlertStateReader for AllowState {
    async fn is_snoozed_or_acked(
        &self,
        _rule_id: &str,
        _ticket_key: &str,
        _now: chrono::DateTime<Utc>,
    ) -> Result<bool> {
        Ok(false)
    }
}

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 5, 1, 12, 0, 0).unwrap()
}

fn issue(key: &str) -> Issue {
    Issue {
        key: key.parse::<IssueKey>().unwrap(),
        project_key: "PROJ".to_owned(),
        summary: format!("Issue {key}"),
        status: IssueStatus::InProgress,
        issue_type: IssueType::Story,
        priority: Some(Priority::Major),
        resolution: None,
        assignee: Some("alice".to_owned()),
        reporter: None,
        sprint_id: Some(1),
        story_points: Some(3.0),
        original_estimate_hours: Some(8.0),
        time_spent_hours: Some(2.0),
        labels: vec![],
        created_at: now() - chrono::Duration::days(5),
        updated_at: now() - chrono::Duration::days(1),
    }
}

fn sprint() -> Sprint {
    Sprint {
        id: 1,
        board_id: 10,
        project_key: "PROJ".to_owned(),
        name: "Sprint 1".to_owned(),
        state: SprintState::Active,
        start_date: Some(now() - chrono::Duration::days(3)),
        end_date: Some(now() + chrono::Duration::hours(12)),
        complete_date: None,
    }
}

fn project() -> Project {
    Project {
        key: "PROJ".parse::<ProjectKey>().unwrap(),
        name: "Project".to_owned(),
        board_ids: vec![10],
        meta: None,
    }
}

fn pr(id: i64, state: PrState, ticket: &str) -> PullRequest {
    PullRequest {
        id,
        repo: "repo".to_owned(),
        title: format!("PR {id}"),
        state,
        author: "dev".to_owned(),
        source: BranchRef {
            repo: "repo".to_owned(),
            branch: "feature".to_owned(),
            commit_hash: None,
        },
        target: BranchRef {
            repo: "repo".to_owned(),
            branch: "main".to_owned(),
            commit_hash: None,
        },
        linked_tickets: vec![ticket.to_owned()],
        reviews: vec![],
        created_at: now() - chrono::Duration::days(8),
        updated_at: now() - chrono::Duration::days(8),
        last_activity_at: now() - chrono::Duration::days(8),
    }
}

struct Fixture {
    ticket: Issue,
    project: Project,
    sprint: Sprint,
    issues: Vec<Issue>,
    prs: Vec<PullRequest>,
    config: AlertConfig,
    state: AllowState,
}

impl Fixture {
    fn new(ticket: Issue) -> Self {
        let sprint = sprint();
        Self {
            issues: vec![ticket.clone()],
            ticket,
            project: project(),
            sprint,
            prs: vec![],
            config: AlertConfig::default(),
            state: AllowState,
        }
    }

    fn ctx(&self) -> AlertContext<'_> {
        AlertContext {
            ticket: &self.ticket,
            state: &self.state,
            now: now(),
            project: Some(&self.project),
            sprint: Some(&self.sprint),
            issues: &self.issues,
            pull_requests: &self.prs,
            config: &self.config,
        }
    }
}

async fn emits(rule: &dyn AlertRule, fixture: &Fixture) -> bool {
    rule.evaluate(&fixture.ctx()).await.unwrap().is_some()
}

#[tokio::test]
async fn rule_scope_creep_positive_and_negative() {
    let mut t = issue("PROJ-1");
    t.created_at = now() - chrono::Duration::days(1);
    let fixture = Fixture::new(t);
    assert!(emits(&ScopeCreepRule, &fixture).await);

    let mut old = issue("PROJ-2");
    old.created_at = now() - chrono::Duration::days(10);
    assert!(!emits(&ScopeCreepRule, &Fixture::new(old)).await);
}

#[tokio::test]
async fn rule_stuck_ticket_positive_and_negative() {
    let mut t = issue("PROJ-3");
    t.updated_at = now() - chrono::Duration::days(5);
    assert!(emits(&StuckTicketRule, &Fixture::new(t)).await);

    let mut done = issue("PROJ-4");
    done.status = IssueStatus::Done;
    done.updated_at = now() - chrono::Duration::days(5);
    assert!(!emits(&StuckTicketRule, &Fixture::new(done)).await);
}

#[tokio::test]
async fn rule_blocked_positive_and_negative() {
    let mut t = issue("PROJ-5");
    t.labels = vec!["blocked".to_owned()];
    assert!(emits(&BlockedRule, &Fixture::new(t)).await);
    assert!(!emits(&BlockedRule, &Fixture::new(issue("PROJ-6"))).await);
}

#[tokio::test]
async fn rule_estimate_blowout_positive_and_negative() {
    let mut t = issue("PROJ-7");
    t.original_estimate_hours = Some(8.0);
    t.time_spent_hours = Some(11.0);
    assert!(emits(&EstimateBlowoutRule, &Fixture::new(t)).await);
    assert!(!emits(&EstimateBlowoutRule, &Fixture::new(issue("PROJ-8"))).await);
}

#[tokio::test]
async fn rule_spillover_risk_positive_and_negative() {
    let mut t = issue("PROJ-9");
    t.original_estimate_hours = Some(20.0);
    t.time_spent_hours = Some(2.0);
    assert!(emits(&SpilloverRiskRule, &Fixture::new(t)).await);

    let mut done = issue("PROJ-10");
    done.status = IssueStatus::Done;
    done.original_estimate_hours = Some(20.0);
    assert!(!emits(&SpilloverRiskRule, &Fixture::new(done)).await);
}

#[tokio::test]
async fn rule_stale_pr_positive_and_negative() {
    let mut fixture = Fixture::new(issue("PROJ-11"));
    fixture.prs = vec![pr(11, PrState::Open, "PROJ-11")];
    assert!(emits(&StalePrRule, &fixture).await);
    assert!(!emits(&StalePrRule, &Fixture::new(issue("PROJ-12"))).await);
}

#[tokio::test]
async fn rule_untriaged_positive_and_negative() {
    let mut t = issue("PROJ-13");
    t.priority = None;
    t.assignee = None;
    assert!(emits(&UntriagedRule, &Fixture::new(t)).await);
    assert!(!emits(&UntriagedRule, &Fixture::new(issue("PROJ-14"))).await);
}

#[tokio::test]
async fn rule_sprint_silent_positive_and_negative() {
    let mut t = issue("PROJ-15");
    t.updated_at = now() - chrono::Duration::days(5);
    assert!(emits(&SprintSilentRule, &Fixture::new(t)).await);
    assert!(!emits(&SprintSilentRule, &Fixture::new(issue("PROJ-16"))).await);
}

#[tokio::test]
async fn rule_closed_not_closed_positive_and_negative() {
    let mut t = issue("PROJ-17");
    t.status = IssueStatus::Done;
    let mut fixture = Fixture::new(t);
    fixture.prs = vec![pr(17, PrState::Open, "PROJ-17")];
    let event = ClosedNotClosedRule
        .evaluate(&fixture.ctx())
        .await
        .unwrap()
        .unwrap();
    assert!(event.facts.extra_facts.contains_key("open_pr_urls"));

    let mut merged = Fixture::new(fixture.ticket.clone());
    merged.prs = vec![pr(18, PrState::Merged, "PROJ-17")];
    assert!(!emits(&ClosedNotClosedRule, &merged).await);
}

#[tokio::test]
async fn rule_done_but_pr_not_merged_positive_and_negative() {
    let mut t = issue("PROJ-19");
    t.status = IssueStatus::Done;
    t.updated_at = now() - chrono::Duration::days(2);
    let mut fixture = Fixture::new(t);
    fixture.prs = vec![pr(19, PrState::Open, "PROJ-19")];
    assert!(emits(&DoneButPrNotMergedRule, &fixture).await);

    let mut merged = Fixture::new(fixture.ticket.clone());
    merged.prs = vec![pr(20, PrState::Merged, "PROJ-19")];
    assert!(!emits(&DoneButPrNotMergedRule, &merged).await);
}

#[tokio::test]
async fn engine_canonical_fixture() {
    let mut emitted = HashSet::new();
    let mut cases = Vec::new();

    let mut active = issue("PROJ-21");
    active.created_at = now() - chrono::Duration::days(1);
    active.updated_at = now() - chrono::Duration::days(8);
    active.labels = vec!["blocked".to_owned()];
    active.priority = None;
    active.assignee = None;
    active.original_estimate_hours = Some(20.0);
    active.time_spent_hours = Some(30.0);
    let mut active_fixture = Fixture::new(active);
    active_fixture.prs = vec![pr(21, PrState::Open, "PROJ-21")];
    cases.push(active_fixture);

    let mut done = issue("PROJ-22");
    done.status = IssueStatus::Done;
    done.created_at = now() - chrono::Duration::days(1);
    done.updated_at = now() - chrono::Duration::days(2);
    let mut done_fixture = Fixture::new(done);
    done_fixture.prs = vec![pr(22, PrState::Open, "PROJ-22")];
    cases.push(done_fixture);

    for fixture in &cases {
        for rule in pmflow_alerts::rules::builtin_rules() {
            if let Some(event) = rule.evaluate(&fixture.ctx()).await.unwrap() {
                emitted.insert(event.rule_id.to_string());
            }
        }
    }
    assert!(
        emitted.len() >= 8,
        "expected at least 8 rules, got {emitted:?}"
    );
}

#[allow(dead_code)]
fn _assert_hashmap_send_sync(_: HashMap<String, serde_json::Value>) {}
