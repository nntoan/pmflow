use serde::{Deserialize, Serialize};

/// Confluence REST API: paginated search result wrapper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CqlSearchResult {
    pub results: Vec<ConfluencePageSummary>,
    pub start: u32,
    pub limit: u32,
    pub size: u32,
}

/// Lightweight page summary returned by CQL search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfluencePageSummary {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub content_type: String,
    pub space: Option<SpaceRef>,
    pub version: Option<VersionRef>,
    pub body: Option<BodyContainer>,
}

/// Full page with both body representations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfluencePage {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub content_type: String,
    pub space: Option<SpaceRef>,
    pub version: Option<VersionRef>,
    pub body: Option<BodyContainer>,
}

/// Space reference embedded in page responses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceRef {
    pub key: String,
    pub name: Option<String>,
}

/// Version reference embedded in page responses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VersionRef {
    pub number: i32,
    pub by: Option<AuthorRef>,
    pub when: Option<String>,
}

/// Author reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorRef {
    pub display_name: Option<String>,
}

/// Body container with storage and view representations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyContainer {
    pub storage: Option<BodyValue>,
    pub view: Option<BodyValue>,
}

/// A single body representation value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyValue {
    pub value: String,
    pub representation: String,
}

/// Paginated list of spaces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceListResult {
    pub results: Vec<SpaceSummary>,
    pub start: u32,
    pub limit: u32,
    pub size: u32,
}

/// Space summary from `/rest/api/space`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceSummary {
    pub key: String,
    pub name: String,
    #[serde(rename = "type")]
    pub space_type: Option<String>,
    pub description: Option<SpaceDescription>,
}

/// Space description container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceDescription {
    pub plain: Option<DescriptionValue>,
}

/// Description value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DescriptionValue {
    pub value: String,
}
