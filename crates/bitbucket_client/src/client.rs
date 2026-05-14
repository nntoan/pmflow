use async_stream::try_stream;
use base64::Engine as _;
use chrono::{DateTime, Utc};
use futures::Stream;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use tracing::debug;

use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::{Credential, ExposeSecret};

use crate::dto::{BbCommit, BbPullRequest, Branch, PagedResponse, PrStateFilter, Repo};
use crate::error::BitbucketError;

const DEFAULT_BASE_URL: &str = "https://api.bitbucket.org/2.0";

pub struct BitbucketClient {
    http: ReadOnlyHttpClient,
    workspace: String,
    cred: Credential,
    base_url: String,
}

impl BitbucketClient {
    pub fn new(http: ReadOnlyHttpClient, workspace: String, cred: Credential) -> Self {
        Self {
            http,
            workspace,
            cred,
            base_url: DEFAULT_BASE_URL.to_string(),
        }
    }

    pub fn new_with_base_url(
        http: ReadOnlyHttpClient,
        workspace: String,
        cred: Credential,
        base_url: String,
    ) -> Self {
        Self {
            http,
            workspace,
            cred,
            base_url,
        }
    }

    fn auth_headers(&self) -> Result<HeaderMap, BitbucketError> {
        let raw = format!(
            "{}:{}",
            self.cred.username,
            self.cred.secret().expose_secret()
        );
        let encoded = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
        let value = HeaderValue::from_str(&format!("Basic {encoded}"))
            .map_err(|e| BitbucketError::InvalidUrl(e.to_string()))?;
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, value);
        Ok(headers)
    }

    pub fn list_repos(&self) -> impl Stream<Item = Result<Repo, BitbucketError>> + '_ {
        let url = format!("{}/repositories/{}", self.base_url, self.workspace);
        try_stream! {
            let mut next_url: Option<String> = Some(url);
            while let Some(current_url) = next_url {
                let headers = self.auth_headers()?;
                let page: PagedResponse<Repo> = self
                    .http
                    .get_json(&current_url, headers)
                    .await
                    .map_err(BitbucketError::Http)?;
                debug!(count = page.values.len(), next = ?page.next, "fetched repo page");
                next_url = page.next.clone();
                for repo in page.values {
                    yield repo;
                }
            }
        }
    }

    pub fn list_pull_requests(
        &self,
        repo: &str,
        state: PrStateFilter,
    ) -> impl Stream<Item = Result<BbPullRequest, BitbucketError>> + '_ {
        let base = format!(
            "{}/repositories/{}/{}/pullrequests",
            self.base_url, self.workspace, repo
        );
        let state_param = state.as_query_value().map(|s| s.to_string());
        try_stream! {
            let initial_url = if let Some(ref s) = state_param {
                format!("{base}?state={s}")
            } else {
                base.clone()
            };
            let mut next_url: Option<String> = Some(initial_url);
            while let Some(current_url) = next_url {
                let headers = self.auth_headers()?;
                let page: PagedResponse<BbPullRequest> = self
                    .http
                    .get_json(&current_url, headers)
                    .await
                    .map_err(BitbucketError::Http)?;
                debug!(count = page.values.len(), next = ?page.next, "fetched PR page");
                next_url = page.next.clone();
                for pr in page.values {
                    debug!(
                        pr_id = pr.id,
                        title_len = pr.title.len(),
                        state = ?pr.state,
                        "yielding PR"
                    );
                    yield pr;
                }
            }
        }
    }

    pub async fn get_pull_request(
        &self,
        repo: &str,
        id: i64,
    ) -> Result<BbPullRequest, BitbucketError> {
        let url = format!(
            "{}/repositories/{}/{}/pullrequests/{id}",
            self.base_url, self.workspace, repo
        );
        let headers = self.auth_headers()?;
        let pr: BbPullRequest = self
            .http
            .get_json(&url, headers)
            .await
            .map_err(BitbucketError::Http)?;
        debug!(
            pr_id = pr.id,
            title_len = pr.title.len(),
            state = ?pr.state,
            "fetched single PR"
        );
        Ok(pr)
    }

    pub fn list_branches(
        &self,
        repo: &str,
    ) -> impl Stream<Item = Result<Branch, BitbucketError>> + '_ {
        let url = format!(
            "{}/repositories/{}/{}/refs/branches",
            self.base_url, self.workspace, repo
        );
        try_stream! {
            let mut next_url: Option<String> = Some(url);
            while let Some(current_url) = next_url {
                let headers = self.auth_headers()?;
                let page: PagedResponse<Branch> = self
                    .http
                    .get_json(&current_url, headers)
                    .await
                    .map_err(BitbucketError::Http)?;
                debug!(count = page.values.len(), next = ?page.next, "fetched branch page");
                next_url = page.next.clone();
                for branch in page.values {
                    yield branch;
                }
            }
        }
    }

    pub fn list_commits(
        &self,
        repo: &str,
        since: DateTime<Utc>,
    ) -> impl Stream<Item = Result<BbCommit, BitbucketError>> + '_ {
        let since_str = since.format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let url = format!(
            "{}/repositories/{}/{}/commits?since={since_str}",
            self.base_url, self.workspace, repo
        );
        try_stream! {
            let mut next_url: Option<String> = Some(url);
            while let Some(current_url) = next_url {
                let headers = self.auth_headers()?;
                let page: PagedResponse<BbCommit> = self
                    .http
                    .get_json(&current_url, headers)
                    .await
                    .map_err(BitbucketError::Http)?;
                debug!(count = page.values.len(), next = ?page.next, "fetched commit page");
                next_url = page.next.clone();
                for commit in page.values {
                    yield commit;
                }
            }
        }
    }
}
