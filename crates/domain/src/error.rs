//! Domain-level errors for pmflow-domain.

use thiserror::Error;

/// Errors that can occur within the domain layer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DomainError {
    /// An issue key string did not match the expected `PROJ-123` format.
    #[error("invalid issue key: {0:?}")]
    InvalidIssueKey(String),

    /// A project key string was empty or contained invalid characters.
    #[error("invalid project key: {0:?}")]
    InvalidProjectKey(String),

    /// A page ID string was empty or invalid.
    #[error("invalid page id: {0:?}")]
    InvalidPageId(String),

    /// A space key string was empty or invalid.
    #[error("invalid space key: {0:?}")]
    InvalidSpaceKey(String),

    /// An attempt was made to transition a sprint to an invalid state.
    #[error("invalid sprint state transition from {from} to {to}")]
    InvalidSprintTransition { from: String, to: String },

    /// An attempt was made to transition a PR to an invalid state.
    #[error("invalid PR state transition from {from} to {to}")]
    InvalidPrTransition { from: String, to: String },

    /// An attempt was made to transition an alert to an invalid state.
    #[error("invalid alert state transition from {from} to {to}")]
    InvalidAlertTransition { from: String, to: String },

    /// A required field was missing or empty.
    #[error("missing required field: {0}")]
    MissingField(String),
}
