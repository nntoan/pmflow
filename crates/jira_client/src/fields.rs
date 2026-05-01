use std::collections::HashMap;

use chrono::Utc;
use pmflow_cache::dao::custom_fields::{upsert_custom_field, CustomFieldRow};
use sqlx::SqlitePool;

use crate::dto::FieldMeta;
use crate::error::Result;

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

pub async fn discover_custom_fields(
    project_key: &str,
    list_fields: &[FieldMeta],
    yaml_overrides: &HashMap<String, String>,
    pool: &SqlitePool,
) -> Result<CustomFieldMap> {
    let well_known = [
        ("story_points", "Story Points"),
        ("sprint", "Sprint"),
        ("severity", "Severity"),
        ("epic_link", "Epic Link"),
    ];

    let mut map = HashMap::new();
    for (logical, jira_name) in well_known {
        if let Some(overridden) = yaml_overrides.get(logical) {
            map.insert(logical.to_string(), overridden.clone());
        } else if let Some(field) = list_fields
            .iter()
            .find(|field| field.name.eq_ignore_ascii_case(jira_name))
        {
            map.insert(logical.to_string(), field.id.clone());
        }
    }

    for (logical_name, jira_field_id) in &map {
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

    Ok(CustomFieldMap(map))
}
