use pmflow_domain::{Sprint, SprintState};
use serde::{Deserialize, Serialize};

use crate::error::JiraError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SprintPageDto {
    pub max_results: i64,
    pub start_at: i64,
    #[serde(default)]
    pub is_last: bool,
    #[serde(default)]
    pub values: Vec<SprintDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SprintDto {
    pub id: i64,
    pub name: String,
    pub state: String,
    pub start_date: Option<chrono::DateTime<chrono::Utc>>,
    pub end_date: Option<chrono::DateTime<chrono::Utc>>,
    pub complete_date: Option<chrono::DateTime<chrono::Utc>>,
    pub origin_board_id: Option<i64>,
}

impl SprintDto {
    pub fn into_domain(self, board_id: i64, project_key: String) -> Result<Sprint, JiraError> {
        let state = match self.state.as_str() {
            "future" => SprintState::Future,
            "active" => SprintState::Active,
            "closed" => SprintState::Closed,
            other => {
                return Err(JiraError::InvalidResponse(format!(
                    "unknown sprint state {other}"
                )))
            }
        };
        Ok(Sprint {
            id: self.id,
            board_id: self.origin_board_id.unwrap_or(board_id),
            project_key,
            name: self.name,
            state,
            start_date: self.start_date,
            end_date: self.end_date,
            complete_date: self.complete_date,
        })
    }
}
