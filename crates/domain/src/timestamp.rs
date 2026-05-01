//! Timestamp type alias used throughout pmflow-domain.
//!
//! All timestamps are stored as RFC 3339 strings in JSON (chrono default).

use chrono::{DateTime, Utc};

/// UTC timestamp used for all date/time fields in domain types.
pub type Timestamp = DateTime<Utc>;
