use std::collections::HashMap;

use chrono::Utc;
use pmflow_cache::dao::custom_fields::{upsert_custom_field, CustomFieldRow};
use sqlx::SqlitePool;
use tracing::{debug, warn};

use crate::dto::FieldMeta;
use crate::error::Result;

pub const FIELD_STORY_POINTS: &str = "story_points";
pub const FIELD_SPRINT: &str = "sprint";
pub const FIELD_EPIC_LINK: &str = "epic_link";
pub const FIELD_FLAGGED: &str = "flagged";
pub const FIELD_SEVERITY: &str = "severity";
pub const FIELD_ORIGINAL_ESTIMATE: &str = "original_estimate";
pub const FIELD_REMAINING_ESTIMATE: &str = "remaining_estimate";
pub const FIELD_TIME_SPENT: &str = "time_spent";

const WELL_KNOWN: &[(&str, &[&str])] = &[
    (
        FIELD_STORY_POINTS,
        &["Story Points", "Story point estimate", "Story point"],
    ),
    (FIELD_SPRINT, &["Sprint"]),
    (FIELD_EPIC_LINK, &["Epic Link", "Epic Name"]),
    (FIELD_FLAGGED, &["Flagged"]),
    (FIELD_SEVERITY, &["Severity"]),
    (
        FIELD_ORIGINAL_ESTIMATE,
        &["Original Estimate", "timeoriginalestimate"],
    ),
    (
        FIELD_REMAINING_ESTIMATE,
        &["Remaining Estimate", "timeestimate"],
    ),
    (FIELD_TIME_SPENT, &["Time Spent", "timespent"]),
];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CustomFieldMap(HashMap<String, String>);

impl CustomFieldMap {
    pub fn get(&self, logical_name: &str) -> Option<&str> {
        self.0.get(logical_name).map(String::as_str)
    }

    pub fn as_map(&self) -> &HashMap<String, String> {
        &self.0
    }

    pub fn into_inner(self) -> HashMap<String, String> {
        self.0
    }
}

pub type YamlOverrides = HashMap<String, String>;

pub async fn discover_custom_fields(
    project_key: &str,
    list_fields: &[FieldMeta],
    yaml_overrides: &YamlOverrides,
    pool: &SqlitePool,
) -> Result<CustomFieldMap> {
    let discovered = build_discovered_map(list_fields);
    let merged = merge_with_overrides(discovered, yaml_overrides);

    for (logical_name, jira_field_id) in merged.as_map() {
        upsert_custom_field(
            pool,
            &CustomFieldRow {
                project_key: project_key.to_string(),
                logical_name: logical_name.clone(),
                jira_field_id: jira_field_id.clone(),
                fetched_at: Utc::now(),
            },
        )
        .await?;
    }

    Ok(merged)
}

pub fn build_discovered_map(list_fields: &[FieldMeta]) -> CustomFieldMap {
    let mut map = HashMap::new();

    for (logical, display_names) in WELL_KNOWN {
        if let Some(field) = list_fields.iter().find(|f| {
            display_names
                .iter()
                .any(|dn| f.name.eq_ignore_ascii_case(dn))
        }) {
            map.insert(logical.to_string(), field.id.clone());
            debug!(logical, jira_id = %field.id, "discovered custom field");
        } else {
            warn!(
                logical,
                "custom field not found in JIRA instance — degraded functionality"
            );
        }
    }

    CustomFieldMap(map)
}

pub fn merge_with_overrides(
    discovered: CustomFieldMap,
    overrides: &YamlOverrides,
) -> CustomFieldMap {
    let mut map = discovered.into_inner();

    for (logical, override_id) in overrides {
        if let Some(existing) = map.get(logical.as_str()) {
            if existing != override_id {
                debug!(
                    logical,
                    discovered = existing,
                    overridden = override_id,
                    "YAML override replaces discovered field ID"
                );
            }
        }
        map.insert(logical.clone(), override_id.clone());
    }

    CustomFieldMap(map)
}
