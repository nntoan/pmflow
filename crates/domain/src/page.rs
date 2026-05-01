use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PageId(String);

impl PageId {
    pub fn new(s: impl Into<String>) -> Result<Self, crate::error::DomainError> {
        let s = s.into();
        if s.is_empty() {
            Err(crate::error::DomainError::InvalidPageId(s))
        } else {
            Ok(PageId(s))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpaceKey(String);

impl SpaceKey {
    pub fn new(s: impl Into<String>) -> Result<Self, crate::error::DomainError> {
        let s = s.into();
        if s.is_empty() {
            Err(crate::error::DomainError::InvalidSpaceKey(s))
        } else {
            Ok(SpaceKey(s))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SpaceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub key: SpaceKey,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: PageId,
    pub space_key: SpaceKey,
    pub title: String,
    pub body_storage: String,
    pub body_view: Option<String>,
    pub version: i32,
    pub author: Option<String>,
    pub updated_at: crate::timestamp::Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderedPage {
    pub id: PageId,
    pub title: String,
    pub markdown_body: String,
}
