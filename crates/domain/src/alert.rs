use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::timestamp::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RuleId(String);

impl RuleId {
    pub fn new(s: impl Into<String>) -> Self {
        RuleId(s.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum AlertSeverity {
    Info,
    Warn,
    Critical,
}

impl fmt::Display for AlertSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            AlertSeverity::Info => "info",
            AlertSeverity::Warn => "warn",
            AlertSeverity::Critical => "critical",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum AlertCategory {
    SprintHealth,
    DefectRate,
    PrStaleness,
    VelocityDrop,
    Custom,
}

impl fmt::Display for AlertCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            AlertCategory::SprintHealth => "sprintHealth",
            AlertCategory::DefectRate => "defectRate",
            AlertCategory::PrStaleness => "prStaleness",
            AlertCategory::VelocityDrop => "velocityDrop",
            AlertCategory::Custom => "custom",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum AlertState {
    Active,
    Snoozed,
    Acked,
    Resolved,
}

impl fmt::Display for AlertState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            AlertState::Active => "active",
            AlertState::Snoozed => "snoozed",
            AlertState::Acked => "acked",
            AlertState::Resolved => "resolved",
        };
        f.write_str(s)
    }
}

impl AlertState {
    pub fn transition_to(self, next: AlertState) -> Result<AlertState, DomainError> {
        match (self, next) {
            (AlertState::Active, AlertState::Snoozed)
            | (AlertState::Active, AlertState::Acked)
            | (AlertState::Snoozed, AlertState::Active)
            | (AlertState::Acked, AlertState::Resolved) => Ok(next),
            _ => Err(DomainError::InvalidAlertTransition {
                from: self.to_string(),
                to: next.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub rule_id: RuleId,
    pub ticket_key: Option<String>,
    pub severity: AlertSeverity,
    pub category: AlertCategory,
    pub state: AlertState,
    pub summary: String,
    pub fired_at: Timestamp,
    pub project_key: String,
    pub payload: serde_json::Value,
}
