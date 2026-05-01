use std::str::FromStr;

use pmflow_domain::{Project, ProjectKey, ProjectMeta};
use serde::{Deserialize, Serialize};

use crate::error::JiraError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    pub id: String,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub lead: Option<UserDto>,
    #[serde(default)]
    pub avatar_urls: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub display_name: Option<String>,
    pub name: Option<String>,
}

impl TryFrom<ProjectDto> for Project {
    type Error = JiraError;

    fn try_from(value: ProjectDto) -> Result<Self, Self::Error> {
        Ok(Self {
            key: ProjectKey::from_str(&value.key)?,
            name: value.name,
            board_ids: Vec::new(),
            meta: Some(ProjectMeta {
                description: value.description,
                lead: value.lead.and_then(|u| u.display_name.or(u.name)),
                url: None,
                avatar_url: value.avatar_urls.get("48x48").cloned(),
            }),
        })
    }
}
