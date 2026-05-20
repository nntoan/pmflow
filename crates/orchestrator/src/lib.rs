use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use futures::{stream, StreamExt, TryStreamExt};
use pmflow_bitbucket_client::{
    default_ticket_regex, link_pr_to_tickets, BbCommit, BbPullRequest, BitbucketClient,
    BitbucketError, PrStateFilter, TicketSource,
};
use pmflow_cache::dao::issues::IssueRow;
use pmflow_cache::dao::pages::ConfluencePageRow;
use pmflow_cache::dao::prs::{PrJiraLinkRow, PrLinkSource, PullRequestRow};
use pmflow_cache::dao::sprints::SprintRow;
use pmflow_cache::dao::worklogs::{WorklogRow, WorklogSource};
use pmflow_cache::Cache;
use pmflow_common::config::JiraConfig;
use pmflow_common::secrets::{Credential, SecretString};
use pmflow_confluence_client::{ConfluenceClient, ConfluenceError, ConfluencePage};
use pmflow_domain::{
    Issue, IssueKey, IssueStatus, IssueType, Priority, Project, Resolution, Sprint, SprintState,
};
use pmflow_jira_client::dto::{JiraIssueDto, TempoWorklogDto, WorklogDto};
use pmflow_jira_client::{compute_committed_at_start, Board, JiraClient, JiraError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{debug, warn};

const ISSUE_FIELDS_BASE: &[&str] = &[
    "summary",
    "project",
    "status",
    "issuetype",
    "priority",
    "resolution",
    "assignee",
    "reporter",
    "labels",
    "created",
    "updated",
    "timespent",
    "timeoriginalestimate",
];

fn issue_fields(cfg: &JiraConfig) -> Vec<&str> {
    let mut fields: Vec<&str> = ISSUE_FIELDS_BASE.to_vec();
    fields.push(cfg.story_points_field.as_str());
    fields.push(cfg.sprint_field.as_str());
    fields
}

const CONCURRENCY: usize = 8;

pub type Result<T> = std::result::Result<T, OrchestratorError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SprintScope {
    ActivePlusLastN(u32),
    QuarterWindow(NaiveDate, NaiveDate),
    All,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommitmentReport {
    pub committed_count: usize,
    pub delivered_count: usize,
    pub committed_points: f64,
    pub delivered_points: f64,
    pub committed_estimate_hours: f64,
    pub delivered_estimate_hours: f64,
    pub spillover_count: usize,
    pub spillover_points: f64,
    pub spillover_hours: f64,
}

#[derive(Error, Debug)]
pub enum OrchestratorError {
    #[error("Multiple boards available for project {project}; specify board_id in config")]
    NeedBoardSelection {
        project: String,
        options: Vec<Board>,
    },
    #[error("partial refresh: {failed} of {total} sub-steps failed")]
    PartialRefresh {
        failed: usize,
        total: usize,
        errors: Vec<String>,
    },
    #[error(transparent)]
    Cache(#[from] pmflow_cache::error::CacheError),
    #[error(transparent)]
    Jira(#[from] JiraError),
    #[error(transparent)]
    Bitbucket(#[from] BitbucketError),
    #[error(transparent)]
    Confluence(#[from] ConfluenceError),
    #[error(transparent)]
    Domain(#[from] pmflow_domain::DomainError),
    #[error("no active sprint cached for project {project}")]
    NoActiveSprint { project: String },
    #[error("invalid cached value: {0}")]
    InvalidCachedValue(String),
}

pub struct ProjectOrchestrator {
    project: Project,
    jira: Arc<JiraClient>,
    bb: Option<Arc<BitbucketClient>>,
    conf: Arc<ConfluenceClient>,
    cache: Arc<Cache>,
    board_id: i64,
    sprint_scope: SprintScope,
    jira_cfg: JiraConfig,
}

impl std::fmt::Debug for ProjectOrchestrator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectOrchestrator")
            .field("project", &self.project)
            .field("board_id", &self.board_id)
            .field("sprint_scope", &self.sprint_scope)
            .finish_non_exhaustive()
    }
}

impl ProjectOrchestrator {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        project: Project,
        jira: Arc<JiraClient>,
        bb: Option<Arc<BitbucketClient>>,
        conf: Arc<ConfluenceClient>,
        cache: Arc<Cache>,
        board_id: i64,
        sprint_scope: SprintScope,
        jira_cfg: JiraConfig,
    ) -> Self {
        Self {
            project,
            jira,
            bb,
            conf,
            cache,
            board_id,
            sprint_scope,
            jira_cfg,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn from_config(
        project: Project,
        jira: Arc<JiraClient>,
        bb: Option<Arc<BitbucketClient>>,
        conf: Arc<ConfluenceClient>,
        cache: Arc<Cache>,
        board_id: Option<i64>,
        sprint_scope: SprintScope,
        jira_cfg: JiraConfig,
    ) -> Result<Self> {
        let key = project.key.as_str().to_string();
        let resolved_board_id = match board_id {
            Some(id) => id,
            None => {
                let boards = jira.list_boards(&key).await?;
                if boards.len() > 1 {
                    return Err(OrchestratorError::NeedBoardSelection {
                        project: key,
                        options: boards,
                    });
                }
                boards
                    .first()
                    .map(|board| board.id)
                    .or_else(|| project.board_ids.first().copied())
                    .ok_or_else(|| OrchestratorError::NeedBoardSelection {
                        project: project.key.as_str().to_string(),
                        options: Vec::new(),
                    })?
            }
        };

        Ok(Self::new(
            project,
            jira,
            bb,
            conf,
            cache,
            resolved_board_id,
            sprint_scope,
            jira_cfg,
        ))
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn board_id(&self) -> i64 {
        self.board_id
    }

    pub fn cache(&self) -> &Arc<Cache> {
        &self.cache
    }

    pub fn clients(
        &self,
    ) -> (
        &Arc<JiraClient>,
        Option<&Arc<BitbucketClient>>,
        &Arc<ConfluenceClient>,
    ) {
        (&self.jira, self.bb.as_ref(), &self.conf)
    }

    pub fn bb_or_skip(&self, op: &str) -> Option<Arc<BitbucketClient>> {
        match self.bb.clone() {
            Some(bb) => Some(bb),
            None => {
                debug!(project = %self.project.key.as_str(), operation = op, "Bitbucket not configured; skipping operation");
                None
            }
        }
    }

    pub fn has_bitbucket(&self) -> bool {
        self.bb.is_some()
    }

    pub fn with_jira_base_url(base_url: url::Url, cred: Credential) -> JiraClient {
        JiraClient::new(base_url, cred)
    }

    pub fn with_bitbucket_base_url(
        workspace: String,
        base_url: String,
        cred: Credential,
    ) -> BitbucketClient {
        BitbucketClient::new_with_base_url(
            pmflow_common::http::ReadOnlyHttpClient::new(),
            workspace,
            cred,
            base_url,
        )
    }

    pub fn with_confluence_base_url(
        base_url: &str,
        token: SecretString,
    ) -> anyhow::Result<ConfluenceClient> {
        ConfluenceClient::new(
            base_url,
            token,
            pmflow_common::http::ReadOnlyHttpClient::new(),
        )
    }

    pub async fn list_boards_for_project(&self) -> Result<Vec<Board>> {
        Ok(self.jira.list_boards(self.project.key.as_str()).await?)
    }

    pub fn resolved_sprints(&self, all: &[Sprint]) -> Vec<Sprint> {
        match self.sprint_scope {
            SprintScope::All => all.to_vec(),
            SprintScope::QuarterWindow(start, end) => all
                .iter()
                .filter(|sprint| {
                    sprint
                        .start_date
                        .map(|dt| {
                            let date = dt.date_naive();
                            date >= start && date <= end
                        })
                        .unwrap_or(false)
                })
                .cloned()
                .collect(),
            SprintScope::ActivePlusLastN(n) => {
                let mut active = all
                    .iter()
                    .filter(|sprint| sprint.state == SprintState::Active)
                    .cloned()
                    .collect::<Vec<_>>();
                let mut closed = all
                    .iter()
                    .filter(|sprint| sprint.state == SprintState::Closed)
                    .cloned()
                    .collect::<Vec<_>>();
                closed.sort_by_key(|sprint| {
                    sprint
                        .complete_date
                        .or(sprint.end_date)
                        .or(sprint.start_date)
                });
                closed.reverse();
                active.extend(closed.into_iter().take(n as usize));
                active
            }
        }
    }

    pub async fn refresh_sprints(&self) -> Result<Vec<Sprint>> {
        let mut sprints = self.jira.list_sprints(self.board_id, None).await?;
        for sprint in &mut sprints {
            sprint
                .project_key
                .clone_from(&self.project.key.as_str().to_string());
            sprint.board_id = self.board_id;
        }
        let resolved = self.resolved_sprints(&sprints);
        for sprint in &resolved {
            pmflow_cache::dao::sprints::upsert_sprint(self.cache.pool(), &sprint_to_row(sprint))
                .await?;
        }
        Ok(resolved)
    }

    pub async fn refresh_issues_for_active_sprint(&self) -> Result<usize> {
        let sprint = self.active_sprint_from_cache().await?;
        let jql = format!(
            "project = {} AND sprint = {} ORDER BY updated DESC",
            self.project.key.as_str(),
            sprint.id
        );
        let dtos = self.fetch_issue_dtos(&jql).await?;
        let mut count = 0;
        for dto in dtos {
            let issue = Issue::try_from(dto.clone())?;
            let issue = Issue {
                sprint_id: issue.sprint_id.or(Some(sprint.id)),
                ..issue
            };
            let row = issue_to_row(
                &issue,
                serde_json::to_value(&dto).map_err(pmflow_cache::error::CacheError::from)?,
            );
            pmflow_cache::dao::issues::upsert_issue(self.cache.pool(), &row).await?;
            record_sprint_memberships(self.cache.pool(), &dto).await?;
            count += 1;
        }
        Ok(count)
    }

    pub async fn refresh_worklogs(&self, since: NaiveDate) -> Result<usize> {
        let today = Utc::now().date_naive();
        match self
            .jira
            .tempo_worklogs(self.project.key.as_str(), since, today)
            .await
        {
            Ok(worklogs) => self.persist_tempo_worklogs(worklogs).await,
            Err(JiraError::TempoUnavailable) => {
                warn!(project = %self.project.key.as_str(), "Tempo unavailable; falling back to Jira issue worklogs");
                self.refresh_jira_issue_worklogs().await
            }
            Err(JiraError::Status { status, body })
                if status == reqwest::StatusCode::NOT_FOUND
                    || status == reqwest::StatusCode::UNAUTHORIZED =>
            {
                warn!(project = %self.project.key.as_str(), status = %status, body = %body, "Tempo rejected request; falling back to Jira issue worklogs");
                self.refresh_jira_issue_worklogs().await
            }
            Err(err) => Err(err.into()),
        }
    }

    pub async fn refresh_pull_requests(&self, repos: &[String]) -> Result<usize> {
        let Some(bb) = self.bb_or_skip("refresh_pull_requests") else {
            return Ok(0);
        };
        let regex = Arc::new(default_ticket_regex());
        let results = stream::iter(repos.iter().cloned())
            .map(|repo| {
                let bb = Arc::clone(&bb);
                let cache = Arc::clone(&self.cache);
                let regex = Arc::clone(&regex);
                async move {
                    let prs = bb
                        .list_pull_requests(&repo, PrStateFilter::All)
                        .try_collect::<Vec<_>>()
                        .await?;
                    let mut persisted = 0;
                    for pr in prs {
                        let commits = bb
                            .list_commits(&repo, pr.created_on)
                            .try_collect::<Vec<_>>()
                            .await?;
                        persist_pull_request(cache.pool(), &repo, &pr, &commits, &regex).await?;
                        persisted += 1;
                    }
                    Ok::<usize, OrchestratorError>(persisted)
                }
            })
            .buffer_unordered(CONCURRENCY)
            .collect::<Vec<_>>()
            .await;

        let mut total = 0;
        for result in results {
            total += result?;
        }
        Ok(total)
    }

    pub async fn refresh_confluence_pages(&self, cql: &str) -> Result<usize> {
        let search = self
            .conf
            .search_cql(
                cql,
                50,
                Some(&["body.storage", "body.view", "version", "space"]),
            )
            .await?;
        let results = stream::iter(search.results.into_iter())
            .map(|summary| {
                let conf = Arc::clone(&self.conf);
                let cache = Arc::clone(&self.cache);
                async move {
                    let page = conf.get_page(&summary.id, None).await?;
                    pmflow_cache::dao::pages::upsert_page(cache.pool(), &page_to_row(&page))
                        .await?;
                    Ok::<usize, OrchestratorError>(1)
                }
            })
            .buffer_unordered(CONCURRENCY)
            .collect::<Vec<_>>()
            .await;

        let mut total = 0;
        for result in results {
            total += result?;
        }
        Ok(total)
    }

    pub async fn refresh_all(
        &self,
        repos: &[String],
        cql: &str,
        worklogs_since: NaiveDate,
    ) -> Result<()> {
        let mut errors = Vec::new();
        let total = 5;

        if let Err(err) = self.refresh_sprints().await {
            warn!(error = %err, "refresh_sprints failed");
            errors.push(err.to_string());
        }
        if let Err(err) = self.refresh_issues_for_active_sprint().await {
            warn!(error = %err, "refresh_issues_for_active_sprint failed");
            errors.push(err.to_string());
        }
        if let Err(err) = self.refresh_worklogs(worklogs_since).await {
            warn!(error = %err, "refresh_worklogs failed");
            errors.push(err.to_string());
        }
        if let Err(err) = self.refresh_pull_requests(repos).await {
            warn!(error = %err, "refresh_pull_requests failed");
            errors.push(err.to_string());
        }
        if let Err(err) = self.refresh_confluence_pages(cql).await {
            warn!(error = %err, "refresh_confluence_pages failed");
            errors.push(err.to_string());
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(OrchestratorError::PartialRefresh {
                failed: errors.len(),
                total,
                errors,
            })
        }
    }

    pub async fn list_active_sprint_issues(&self) -> Result<Vec<Issue>> {
        let sprint = self.active_sprint_from_cache().await?;
        let rows =
            pmflow_cache::dao::issues::list_issues_by_sprint(self.cache.pool(), sprint.id).await?;
        rows.into_iter().map(issue_from_row).collect()
    }

    pub async fn commitment_vs_delivery(&self, sprint: &Sprint) -> Result<CommitmentReport> {
        let rows =
            pmflow_cache::dao::issues::list_issues_by_sprint(self.cache.pool(), sprint.id).await?;
        let issues = rows
            .into_iter()
            .map(issue_from_row)
            .collect::<Result<Vec<_>>>()?;
        let dtos = self.cached_issue_dtos(sprint.id).await?;
        let committed_keys = compute_committed_at_start(sprint, &dtos);
        let delivered_at = sprint.complete_date.unwrap_or_else(Utc::now);
        let delivered_keys = issues
            .iter()
            .filter(|issue| issue.status == IssueStatus::Done && issue.updated_at <= delivered_at)
            .map(|issue| issue.key.clone())
            .collect::<HashSet<_>>();
        let by_key = issues
            .iter()
            .map(|issue| (issue.key.clone(), issue))
            .collect::<HashMap<IssueKey, &Issue>>();

        let committed_count = committed_keys.len();
        let delivered_count = delivered_keys.len();
        let committed_points = sum_metric(&committed_keys, &by_key, |issue| issue.story_points);
        let delivered_points = sum_metric(&delivered_keys, &by_key, |issue| issue.story_points);
        let committed_estimate_hours = sum_metric(&committed_keys, &by_key, |issue| {
            issue.original_estimate_hours
        });
        let delivered_estimate_hours = sum_metric(&delivered_keys, &by_key, |issue| {
            issue.original_estimate_hours
        });
        let spillover = committed_keys
            .difference(&delivered_keys)
            .cloned()
            .collect::<HashSet<_>>();

        Ok(CommitmentReport {
            committed_count,
            delivered_count,
            committed_points,
            delivered_points,
            committed_estimate_hours,
            delivered_estimate_hours,
            spillover_count: spillover.len(),
            spillover_points: sum_metric(&spillover, &by_key, |issue| issue.story_points),
            spillover_hours: sum_metric(&spillover, &by_key, |issue| issue.original_estimate_hours),
        })
    }

    async fn active_sprint_from_cache(&self) -> Result<Sprint> {
        let rows = pmflow_cache::dao::sprints::list_sprints_by_project(
            self.cache.pool(),
            self.project.key.as_str(),
        )
        .await?;
        rows.into_iter()
            .find(|row| row.state.as_deref() == Some("active"))
            .map(sprint_from_row)
            .transpose()?
            .ok_or_else(|| OrchestratorError::NoActiveSprint {
                project: self.project.key.as_str().to_string(),
            })
    }

    async fn fetch_issue_dtos(&self, jql: &str) -> Result<Vec<JiraIssueDto>> {
        let fields = issue_fields(&self.jira_cfg);
        let issues = self
            .jira
            .search(jql, &fields, &["changelog"])
            .try_collect::<Vec<_>>()
            .await?;
        stream::iter(issues.into_iter().map(|issue| issue.key.to_string()))
            .map(|key| {
                let jira = Arc::clone(&self.jira);
                async move {
                    Ok::<JiraIssueDto, OrchestratorError>(
                        jira.get_issue(&key, &["changelog"]).await?,
                    )
                }
            })
            .buffer_unordered(CONCURRENCY)
            .try_collect::<Vec<_>>()
            .await
    }

    async fn cached_issue_dtos(&self, sprint_id: i64) -> Result<Vec<JiraIssueDto>> {
        let rows =
            pmflow_cache::dao::issues::list_issues_by_sprint(self.cache.pool(), sprint_id).await?;
        rows.into_iter()
            .map(|row| {
                serde_json::from_value::<JiraIssueDto>(row.raw_json)
                    .map_err(|err| OrchestratorError::InvalidCachedValue(err.to_string()))
            })
            .collect()
    }

    async fn persist_tempo_worklogs(&self, worklogs: Vec<TempoWorklogDto>) -> Result<usize> {
        let mut count = 0;
        for (idx, worklog) in worklogs.into_iter().enumerate() {
            let Some(issue) = worklog.issue.and_then(|issue| issue.key) else {
                continue;
            };
            let id = worklog
                .tempo_worklog_id
                .unwrap_or(9_000_000_000_i64 + idx as i64);
            let started = worklog
                .start_date
                .and_hms_opt(0, 0, 0)
                .map(|dt| DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc));
            let row = WorklogRow {
                id,
                issue_key: issue,
                author: worklog.author.and_then(display_name),
                started,
                time_spent_hours: Some(seconds_to_hours(worklog.time_spent_seconds)),
                source: WorklogSource::Tempo,
                fetched_at: Utc::now(),
            };
            pmflow_cache::dao::worklogs::upsert_worklog(self.cache.pool(), &row).await?;
            count += 1;
        }
        Ok(count)
    }

    async fn refresh_jira_issue_worklogs(&self) -> Result<usize> {
        let issues = pmflow_cache::dao::issues::list_issues_by_project(
            self.cache.pool(),
            self.project.key.as_str(),
        )
        .await?;
        let results = stream::iter(issues.into_iter().map(|issue| issue.key))
            .map(|key| {
                let jira = Arc::clone(&self.jira);
                let cache = Arc::clone(&self.cache);
                async move {
                    let worklogs = jira.list_worklogs(&key).await?;
                    let mut count = 0;
                    for worklog in worklogs {
                        pmflow_cache::dao::worklogs::upsert_worklog(
                            cache.pool(),
                            &jira_worklog_to_row(&key, worklog)?,
                        )
                        .await?;
                        count += 1;
                    }
                    Ok::<usize, OrchestratorError>(count)
                }
            })
            .buffer_unordered(CONCURRENCY)
            .collect::<Vec<_>>()
            .await;

        let mut total = 0;
        for result in results {
            total += result?;
        }
        Ok(total)
    }
}

#[async_trait]
pub trait OrchestratorRefresh: Send + Sync {
    async fn refresh_sprints(&self) -> Result<Vec<Sprint>>;
    async fn refresh_issues_for_active_sprint(&self) -> Result<usize>;
    async fn refresh_worklogs(&self, since: NaiveDate) -> Result<usize>;
    fn has_bitbucket(&self) -> bool {
        true
    }
    async fn refresh_pull_requests(&self, repos: &[String]) -> Result<usize>;
    async fn refresh_confluence_pages(&self, cql: &str) -> Result<usize>;
}

#[async_trait]
impl OrchestratorRefresh for ProjectOrchestrator {
    async fn refresh_sprints(&self) -> Result<Vec<Sprint>> {
        ProjectOrchestrator::refresh_sprints(self).await
    }

    async fn refresh_issues_for_active_sprint(&self) -> Result<usize> {
        ProjectOrchestrator::refresh_issues_for_active_sprint(self).await
    }

    async fn refresh_worklogs(&self, since: NaiveDate) -> Result<usize> {
        ProjectOrchestrator::refresh_worklogs(self, since).await
    }

    fn has_bitbucket(&self) -> bool {
        ProjectOrchestrator::has_bitbucket(self)
    }

    async fn refresh_pull_requests(&self, repos: &[String]) -> Result<usize> {
        ProjectOrchestrator::refresh_pull_requests(self, repos).await
    }

    async fn refresh_confluence_pages(&self, cql: &str) -> Result<usize> {
        ProjectOrchestrator::refresh_confluence_pages(self, cql).await
    }
}

fn sprint_to_row(sprint: &Sprint) -> SprintRow {
    SprintRow {
        id: sprint.id,
        board_id: sprint.board_id,
        project_key: sprint.project_key.clone(),
        name: Some(sprint.name.clone()),
        state: Some(sprint.state.to_string()),
        start_date: sprint.start_date,
        end_date: sprint.end_date,
        complete_date: sprint.complete_date,
        fetched_at: Utc::now(),
    }
}

fn sprint_from_row(row: SprintRow) -> Result<Sprint> {
    let state = match row.state.as_deref() {
        Some("active") => SprintState::Active,
        Some("closed") => SprintState::Closed,
        Some("future") => SprintState::Future,
        other => {
            return Err(OrchestratorError::InvalidCachedValue(format!(
                "unknown sprint state {other:?}"
            )))
        }
    };
    Ok(Sprint {
        id: row.id,
        board_id: row.board_id,
        project_key: row.project_key,
        name: row.name.unwrap_or_default(),
        state,
        start_date: row.start_date,
        end_date: row.end_date,
        complete_date: row.complete_date,
    })
}

fn issue_to_row(issue: &Issue, raw_json: serde_json::Value) -> IssueRow {
    IssueRow {
        key: issue.key.to_string(),
        project_key: issue.project_key.clone(),
        summary: Some(issue.summary.clone()),
        status: Some(issue.status.to_string()),
        assignee: issue.assignee.clone(),
        sprint_id: issue.sprint_id,
        story_points: issue.story_points,
        original_estimate_hours: issue.original_estimate_hours,
        time_spent_hours: issue.time_spent_hours,
        severity: issue.priority.map(|p| p.to_string()),
        issue_type: Some(issue.issue_type.to_string()),
        created_at: Some(issue.created_at),
        updated_at: Some(issue.updated_at),
        raw_json,
        fetched_at: Utc::now(),
    }
}

fn issue_from_row(row: IssueRow) -> Result<Issue> {
    Ok(Issue {
        key: IssueKey::from_str(&row.key)?,
        project_key: row.project_key,
        summary: row.summary.unwrap_or_default(),
        status: parse_issue_status(row.status.as_deref()),
        issue_type: parse_issue_type(row.issue_type.as_deref()),
        priority: row.severity.as_deref().map(parse_priority),
        resolution: parse_resolution(
            row.raw_json
                .get("fields")
                .and_then(|fields| fields.get("resolution")),
        ),
        assignee: row.assignee,
        reporter: None,
        sprint_id: row.sprint_id,
        story_points: row.story_points,
        original_estimate_hours: row.original_estimate_hours,
        time_spent_hours: row.time_spent_hours,
        labels: Vec::new(),
        created_at: row.created_at.unwrap_or_else(Utc::now),
        updated_at: row.updated_at.unwrap_or_else(Utc::now),
    })
}

async fn record_sprint_memberships(pool: &sqlx::SqlitePool, dto: &JiraIssueDto) -> Result<()> {
    if let Some(changelog) = &dto.changelog {
        for history in &changelog.histories {
            for item in history
                .items
                .iter()
                .filter(|item| item.field.eq_ignore_ascii_case("Sprint"))
            {
                if let Some(sprint_id) =
                    sprint_id_from_changelog_value(item.to.as_deref().or(item.to_string.as_deref()))
                {
                    pmflow_cache::dao::sprints::record_sprint_membership(
                        pool,
                        &pmflow_cache::dao::sprints::SprintMembershipRow {
                            sprint_id,
                            issue_key: dto.key.clone(),
                            added_at: history.created,
                            removed_at: None,
                        },
                    )
                    .await?;
                }
            }
        }
    }
    Ok(())
}

fn sprint_id_from_changelog_value(value: Option<&str>) -> Option<i64> {
    let value = value?;
    value
        .split(|c: char| !(c.is_ascii_digit()))
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<i64>().ok())
        .next()
}

async fn persist_pull_request(
    pool: &sqlx::SqlitePool,
    repo: &str,
    pr: &BbPullRequest,
    commits: &[BbCommit],
    regex: &regex::Regex,
) -> Result<()> {
    let pr_id = format!("{repo}#{}", pr.id);
    let row = PullRequestRow {
        id: pr_id.clone(),
        repo: repo.to_string(),
        title: Some(pr.title.clone()),
        state: Some(format!("{:?}", pr.state)),
        author: Some(pr.author.display_name.clone()),
        source_branch: Some(pr.source.branch.name.clone()),
        target_branch: Some(pr.destination.branch.name.clone()),
        created_at: Some(pr.created_on),
        updated_at: Some(pr.updated_on),
        raw_json: serde_json::to_value(pr).map_err(pmflow_cache::error::CacheError::from)?,
        fetched_at: Utc::now(),
    };
    pmflow_cache::dao::prs::upsert_pr(pool, &row).await?;

    let messages = std::iter::once(pr.title.clone())
        .chain(commits.iter().map(|commit| commit.message.clone()))
        .collect::<Vec<_>>();
    for link in link_pr_to_tickets(&pr.source.branch.name, &messages, regex) {
        pmflow_cache::dao::prs::upsert_pr_jira_link(
            pool,
            &PrJiraLinkRow {
                pr_id: pr_id.clone(),
                ticket_key: link.ticket_key,
                source: match link.source {
                    TicketSource::BranchName => PrLinkSource::Branch,
                    TicketSource::SmartCommit => PrLinkSource::SmartCommit,
                    TicketSource::Manual => PrLinkSource::Manual,
                },
                confidence: link.confidence,
            },
        )
        .await?;
    }
    Ok(())
}

fn page_to_row(page: &ConfluencePage) -> ConfluencePageRow {
    ConfluencePageRow {
        id: page.id.clone(),
        space_key: page.space.as_ref().map(|space| space.key.clone()),
        title: Some(page.title.clone()),
        body_storage: page
            .body
            .as_ref()
            .and_then(|body| body.storage.as_ref().or(body.view.as_ref()))
            .map(|body| body.value.clone()),
        version: page.version.as_ref().map(|version| version.number as i64),
        updated_at: page
            .version
            .as_ref()
            .and_then(|version| version.when.as_deref())
            .and_then(|when| DateTime::parse_from_rfc3339(when).ok())
            .map(|dt| dt.with_timezone(&Utc)),
        fetched_at: Utc::now(),
    }
}

fn jira_worklog_to_row(issue_key: &str, worklog: WorklogDto) -> Result<WorklogRow> {
    Ok(WorklogRow {
        id: worklog
            .id
            .parse::<i64>()
            .map_err(|err| OrchestratorError::InvalidCachedValue(err.to_string()))?,
        issue_key: issue_key.to_string(),
        author: worklog.author.and_then(display_name),
        started: Some(worklog.started),
        time_spent_hours: Some(seconds_to_hours(worklog.time_spent_seconds)),
        source: WorklogSource::Jira,
        fetched_at: Utc::now(),
    })
}

fn display_name(user: pmflow_jira_client::dto::worklog::UserDto) -> Option<String> {
    user.display_name.or(user.name)
}

fn seconds_to_hours(seconds: i64) -> f64 {
    seconds as f64 / 3600.0
}

fn sum_metric(
    keys: &HashSet<IssueKey>,
    issues: &HashMap<IssueKey, &Issue>,
    metric: impl Fn(&Issue) -> Option<f64>,
) -> f64 {
    keys.iter()
        .filter_map(|key| issues.get(key).and_then(|issue| metric(issue)))
        .sum()
}

fn parse_issue_status(value: Option<&str>) -> IssueStatus {
    match value.unwrap_or_default().to_ascii_lowercase().as_str() {
        "in progress" => IssueStatus::InProgress,
        "blocked" => IssueStatus::Blocked,
        "in review" => IssueStatus::InReview,
        "done" => IssueStatus::Done,
        "closed" => IssueStatus::Closed,
        _ => IssueStatus::ToDo,
    }
}

fn parse_issue_type(value: Option<&str>) -> IssueType {
    match value.unwrap_or_default().to_ascii_lowercase().as_str() {
        "bug" => IssueType::Bug,
        "task" => IssueType::Task,
        "subtask" | "sub-task" => IssueType::Subtask,
        "epic" => IssueType::Epic,
        _ => IssueType::Story,
    }
}

fn parse_priority(value: &str) -> Priority {
    match value.to_ascii_lowercase().as_str() {
        "blocker" => Priority::Blocker,
        "critical" => Priority::Critical,
        "minor" => Priority::Minor,
        "trivial" => Priority::Trivial,
        _ => Priority::Major,
    }
}

fn parse_resolution(value: Option<&serde_json::Value>) -> Option<Resolution> {
    let name = value
        .and_then(|value| value.get("name"))
        .and_then(serde_json::Value::as_str)?;
    Some(match name.to_ascii_lowercase().as_str() {
        "won't fix" | "wontfix" | "won'tfix" => Resolution::WontFix,
        "duplicate" => Resolution::Duplicate,
        "incomplete" => Resolution::Incomplete,
        "cannot reproduce" => Resolution::CannotReproduce,
        "done" => Resolution::Done,
        _ => Resolution::Fixed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_fields_includes_configured_customfields() {
        let cfg = JiraConfig {
            story_points_field: "customfield_99999".into(),
            sprint_field: "customfield_88888".into(),
            ..Default::default()
        };

        let fields = issue_fields(&cfg);

        assert!(fields.contains(&"customfield_99999"));
        assert!(fields.contains(&"customfield_88888"));
    }
}
