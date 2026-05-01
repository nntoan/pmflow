use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Paginated response envelope from BitBucket Cloud API.
#[derive(Debug, Deserialize)]
pub struct PagedResponse<T> {
    pub values: Vec<T>,
    pub next: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub pagelen: Option<u32>,
}

/// BitBucket Cloud repository.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repo {
    pub slug: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub description: Option<String>,
    pub is_private: bool,
    pub created_on: Option<DateTime<Utc>>,
    pub updated_on: Option<DateTime<Utc>>,
    pub links: RepoLinks,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoLinks {
    #[serde(rename = "self")]
    pub self_link: Option<Link>,
    pub clone: Option<Vec<CloneLink>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloneLink {
    pub href: String,
    pub name: String,
}

/// BitBucket Cloud pull request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbPullRequest {
    pub id: i64,
    pub title: String,
    pub state: BbPrState,
    pub description: Option<String>,
    pub author: BbUser,
    pub source: BbPrEndpoint,
    pub destination: BbPrEndpoint,
    pub created_on: DateTime<Utc>,
    pub updated_on: DateTime<Utc>,
    pub reviewers: Vec<BbUser>,
    pub participants: Vec<BbParticipant>,
    pub links: PrLinks,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BbPrState {
    Open,
    Merged,
    Declined,
    Superseded,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbPrEndpoint {
    pub branch: BbBranchName,
    pub repository: Option<BbRepoRef>,
    pub commit: Option<BbCommitRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbBranchName {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbRepoRef {
    pub full_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbCommitRef {
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbUser {
    pub display_name: String,
    pub account_id: Option<String>,
    pub nickname: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbParticipant {
    pub user: BbUser,
    pub role: String,
    pub approved: bool,
    pub participated_on: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrLinks {
    #[serde(rename = "self")]
    pub self_link: Option<Link>,
}

/// BitBucket Cloud branch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Branch {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub target: Option<BbCommitDetail>,
    pub links: Option<BranchLinks>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchLinks {
    #[serde(rename = "self")]
    pub self_link: Option<Link>,
}

/// BitBucket Cloud commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbCommit {
    pub hash: String,
    pub message: String,
    pub author: BbCommitAuthor,
    pub date: DateTime<Utc>,
    pub parents: Vec<BbCommitRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbCommitDetail {
    pub hash: String,
    pub message: Option<String>,
    pub author: Option<BbCommitAuthor>,
    pub date: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BbCommitAuthor {
    pub raw: String,
    pub user: Option<BbUser>,
}

/// Filter for PR state when listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrStateFilter {
    Open,
    Merged,
    Declined,
    Superseded,
    All,
}

impl PrStateFilter {
    pub fn as_query_value(self) -> Option<&'static str> {
        match self {
            PrStateFilter::Open => Some("OPEN"),
            PrStateFilter::Merged => Some("MERGED"),
            PrStateFilter::Declined => Some("DECLINED"),
            PrStateFilter::Superseded => Some("SUPERSEDED"),
            PrStateFilter::All => None,
        }
    }
}
