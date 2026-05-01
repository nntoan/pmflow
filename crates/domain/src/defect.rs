use std::fmt;

use serde::{Deserialize, Serialize};

use crate::issue::{IssueKey, IssueStatus};
use crate::timestamp::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum DefectSeverity {
    Blocker,
    Critical,
    Major,
    Minor,
    Trivial,
}

impl fmt::Display for DefectSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            DefectSeverity::Blocker => "Blocker",
            DefectSeverity::Critical => "Critical",
            DefectSeverity::Major => "Major",
            DefectSeverity::Minor => "Minor",
            DefectSeverity::Trivial => "Trivial",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Defect {
    pub key: IssueKey,
    pub project_key: String,
    pub summary: String,
    pub status: IssueStatus,
    pub severity: DefectSeverity,
    pub assignee: Option<String>,
    pub reporter: Option<String>,
    pub sprint_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EscapedDefect {
    pub key: IssueKey,
    pub severity: DefectSeverity,
    pub escaped_to_env: String,
    pub detected_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reopen {
    pub key: IssueKey,
    pub reopened_at: Timestamp,
    pub reopened_by: String,
    pub reason: Option<String>,
}
