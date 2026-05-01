use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::timestamp::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum PrState {
    Open,
    Merged,
    Declined,
    Superseded,
}

impl fmt::Display for PrState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            PrState::Open => "OPEN",
            PrState::Merged => "MERGED",
            PrState::Declined => "DECLINED",
            PrState::Superseded => "SUPERSEDED",
        };
        f.write_str(s)
    }
}

impl PrState {
    pub fn transition_to(self, next: PrState) -> Result<PrState, DomainError> {
        match (self, next) {
            (PrState::Open, PrState::Merged)
            | (PrState::Open, PrState::Declined)
            | (PrState::Open, PrState::Superseded) => Ok(next),
            _ => Err(DomainError::InvalidPrTransition {
                from: self.to_string(),
                to: next.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchRef {
    pub repo: String,
    pub branch: String,
    pub commit_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub message: String,
    pub author: String,
    pub authored_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrReview {
    pub reviewer: String,
    pub approved: bool,
    pub reviewed_at: Timestamp,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub id: i64,
    pub repo: String,
    pub title: String,
    pub state: PrState,
    pub author: String,
    pub source: BranchRef,
    pub target: BranchRef,
    pub linked_tickets: Vec<String>,
    pub reviews: Vec<PrReview>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub last_activity_at: Timestamp,
}
