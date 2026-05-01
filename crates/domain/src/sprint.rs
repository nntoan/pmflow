use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::timestamp::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum SprintState {
    Future,
    Active,
    Closed,
}

impl fmt::Display for SprintState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            SprintState::Future => "future",
            SprintState::Active => "active",
            SprintState::Closed => "closed",
        };
        f.write_str(s)
    }
}

impl SprintState {
    pub fn transition_to(self, next: SprintState) -> Result<SprintState, DomainError> {
        match (self, next) {
            (SprintState::Future, SprintState::Active)
            | (SprintState::Active, SprintState::Closed) => Ok(next),
            _ => Err(DomainError::InvalidSprintTransition {
                from: self.to_string(),
                to: next.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sprint {
    pub id: i64,
    pub board_id: i64,
    pub project_key: String,
    pub name: String,
    pub state: SprintState,
    pub start_date: Option<Timestamp>,
    pub end_date: Option<Timestamp>,
    pub complete_date: Option<Timestamp>,
}

/// Commitment vs delivered story points for a sprint.
/// Commitment is captured at sprint start; delivered is computed at close (T9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SprintReport {
    pub sprint_id: i64,
    pub committed_points: f64,
    pub delivered_points: f64,
    pub added_mid_sprint: f64,
    pub removed_mid_sprint: f64,
}
