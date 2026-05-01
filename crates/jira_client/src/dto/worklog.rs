use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklogPageDto {
    pub start_at: Option<i64>,
    pub max_results: Option<i64>,
    pub total: Option<i64>,
    #[serde(default)]
    pub worklogs: Vec<WorklogDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklogDto {
    pub id: String,
    pub issue_id: Option<String>,
    pub author: Option<UserDto>,
    pub started: chrono::DateTime<chrono::Utc>,
    pub time_spent_seconds: i64,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempoWorklogDto {
    pub tempo_worklog_id: Option<i64>,
    pub issue: Option<TempoIssueDto>,
    pub author: Option<UserDto>,
    pub start_date: chrono::NaiveDate,
    pub time_spent_seconds: i64,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempoIssueDto {
    pub key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub display_name: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TempoWorklogsResponseDto {
    List(Vec<TempoWorklogDto>),
    Page { results: Vec<TempoWorklogDto> },
    Wrapper { worklogs: Vec<TempoWorklogDto> },
}

impl TempoWorklogsResponseDto {
    pub fn into_items(self) -> Vec<TempoWorklogDto> {
        match self {
            Self::List(items) => items,
            Self::Page { results } => results,
            Self::Wrapper { worklogs } => worklogs,
        }
    }
}
