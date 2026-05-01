use std::str::FromStr;

use pmflow_domain::{Issue, IssueKey, IssueStatus, IssueType, Priority, Resolution};
use serde::{Deserialize, Serialize};

use crate::error::JiraError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPageDto {
    pub start_at: i64,
    pub max_results: i64,
    pub total: i64,
    #[serde(default)]
    pub issues: Vec<JiraIssueDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraIssueDto {
    pub id: String,
    pub key: String,
    pub fields: IssueFieldsDto,
    pub changelog: Option<ChangelogDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueFieldsDto {
    pub summary: String,
    pub project: ProjectRefDto,
    pub status: NamedDto,
    pub issuetype: NamedDto,
    pub priority: Option<NamedDto>,
    pub resolution: Option<NamedDto>,
    pub assignee: Option<UserDto>,
    pub reporter: Option<UserDto>,
    #[serde(default)]
    pub labels: Vec<String>,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
    pub timespent: Option<i64>,
    pub timeoriginalestimate: Option<i64>,
    #[serde(flatten)]
    pub custom: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRefDto {
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedDto {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub display_name: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangelogDto {
    #[serde(default)]
    pub histories: Vec<ChangelogHistoryDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangelogHistoryDto {
    pub created: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub items: Vec<ChangelogItemDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangelogItemDto {
    pub field: String,
    pub from: Option<String>,
    pub from_string: Option<String>,
    pub to: Option<String>,
    pub to_string: Option<String>,
}

impl TryFrom<JiraIssueDto> for Issue {
    type Error = JiraError;

    fn try_from(value: JiraIssueDto) -> Result<Self, Self::Error> {
        Ok(Self {
            key: IssueKey::from_str(&value.key)?,
            project_key: value.fields.project.key,
            summary: value.fields.summary,
            status: map_status(&value.fields.status.name),
            issue_type: map_issue_type(&value.fields.issuetype.name),
            priority: value
                .fields
                .priority
                .as_ref()
                .map(|p| map_priority(&p.name)),
            resolution: value
                .fields
                .resolution
                .as_ref()
                .map(|r| map_resolution(&r.name)),
            assignee: value
                .fields
                .assignee
                .and_then(|u| u.display_name.or(u.name)),
            reporter: value
                .fields
                .reporter
                .and_then(|u| u.display_name.or(u.name)),
            sprint_id: find_sprint_id(&value.fields.custom),
            story_points: find_story_points(&value.fields.custom),
            original_estimate_hours: value.fields.timeoriginalestimate.map(seconds_to_hours),
            time_spent_hours: value.fields.timespent.map(seconds_to_hours),
            labels: value.fields.labels,
            created_at: value.fields.created,
            updated_at: value.fields.updated,
        })
    }
}

fn seconds_to_hours(seconds: i64) -> f64 {
    seconds as f64 / 3600.0
}

fn map_status(name: &str) -> IssueStatus {
    match name.to_ascii_lowercase().as_str() {
        "in progress" => IssueStatus::InProgress,
        "blocked" => IssueStatus::Blocked,
        "in review" => IssueStatus::InReview,
        "done" => IssueStatus::Done,
        "closed" => IssueStatus::Closed,
        _ => IssueStatus::ToDo,
    }
}

fn map_issue_type(name: &str) -> IssueType {
    match name.to_ascii_lowercase().as_str() {
        "bug" => IssueType::Bug,
        "sub-task" | "subtask" => IssueType::Subtask,
        "epic" => IssueType::Epic,
        "task" => IssueType::Task,
        _ => IssueType::Story,
    }
}

fn map_priority(name: &str) -> Priority {
    match name.to_ascii_lowercase().as_str() {
        "blocker" => Priority::Blocker,
        "critical" => Priority::Critical,
        "minor" => Priority::Minor,
        "trivial" => Priority::Trivial,
        _ => Priority::Major,
    }
}

fn map_resolution(name: &str) -> Resolution {
    match name.to_ascii_lowercase().as_str() {
        "won't fix" | "wontfix" | "won'tfix" => Resolution::WontFix,
        "duplicate" => Resolution::Duplicate,
        "incomplete" => Resolution::Incomplete,
        "cannot reproduce" => Resolution::CannotReproduce,
        "done" => Resolution::Done,
        _ => Resolution::Fixed,
    }
}

fn find_story_points(custom: &std::collections::HashMap<String, serde_json::Value>) -> Option<f64> {
    custom
        .iter()
        .filter(|(k, v)| k.starts_with("customfield_") && v.is_number())
        .find_map(|(_, v)| v.as_f64())
}

fn find_sprint_id(custom: &std::collections::HashMap<String, serde_json::Value>) -> Option<i64> {
    custom
        .iter()
        .filter(|(k, _)| k.starts_with("customfield_"))
        .find_map(|(_, v)| sprint_id_from_value(v))
}

fn sprint_id_from_value(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Array(items) => items.iter().find_map(sprint_id_from_value),
        serde_json::Value::Object(map) => map.get("id").and_then(serde_json::Value::as_i64),
        serde_json::Value::String(s) => regex::Regex::new(r"id=(\d+)")
            .ok()
            .and_then(|re| re.captures(s))
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i64>().ok()),
        _ => None,
    }
}
