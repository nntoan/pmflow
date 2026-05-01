use chrono::{DateTime, Utc};
use pmflow_domain::{Issue, Project, PullRequest, Sprint};

use crate::state::AlertStateReader;

#[derive(Debug, Clone)]
pub struct AlertConfig {
    pub stuck_threshold_days: i64,
    pub blowout_pct: f64,
    pub spillover_days: i64,
    pub stale_pr_days: i64,
    pub sprint_silent_days: i64,
    pub jira_base_url: String,
}

impl Default for AlertConfig {
    fn default() -> Self {
        Self {
            stuck_threshold_days: 3,
            blowout_pct: 25.0,
            spillover_days: 2,
            stale_pr_days: 5,
            sprint_silent_days: 4,
            jira_base_url: "https://jira.example.com".to_owned(),
        }
    }
}

pub struct AlertContext<'a> {
    pub ticket: &'a Issue,
    pub state: &'a dyn AlertStateReader,
    pub now: DateTime<Utc>,
    pub project: Option<&'a Project>,
    pub sprint: Option<&'a Sprint>,
    pub issues: &'a [Issue],
    pub pull_requests: &'a [PullRequest],
    pub config: &'a AlertConfig,
}
