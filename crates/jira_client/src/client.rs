use std::pin::Pin;
use std::time::{Duration, Instant};

use async_stream::try_stream;
use chrono::NaiveDate;
use futures::Stream;
use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::{Credential, ExposeSecret, SecretStore, Service};
use pmflow_domain::{Issue, Project, Sprint, SprintState};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, OnceCell};
use url::Url;

use crate::dto::worklog::TempoWorklogsResponseDto;
use crate::dto::{
    BoardDto, BoardPageDto, FieldMeta, JiraIssueDto, ProjectDto, SearchPageDto, SprintPageDto,
    WorklogPageDto,
};
use crate::error::{JiraError, Result};

const PAGE_SIZE: i64 = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub board_type: String,
}

impl From<BoardDto> for Board {
    fn from(value: BoardDto) -> Self {
        Self {
            id: value.id,
            name: value.name,
            board_type: value.board_type,
        }
    }
}

pub struct JiraClient {
    http: ReadOnlyHttpClient,
    base_url: Url,
    cred: Credential,
    field_cache: Mutex<Option<(Instant, Vec<FieldMeta>)>>,
    tempo_available: OnceCell<bool>,
}

impl JiraClient {
    pub fn new(base_url: Url, cred: Credential) -> Self {
        Self {
            http: ReadOnlyHttpClient::new(),
            base_url,
            cred,
            field_cache: Mutex::new(None),
            tempo_available: OnceCell::new(),
        }
    }

    pub fn with_http(base_url: Url, cred: Credential, http: ReadOnlyHttpClient) -> Self {
        Self {
            http,
            base_url,
            cred,
            field_cache: Mutex::new(None),
            tempo_available: OnceCell::new(),
        }
    }

    pub fn from_secret_store(base_url: Url, store: &dyn SecretStore) -> Result<Self> {
        let cred = store
            .get(&Service::Jira)
            .map_err(|e| JiraError::Secret(e.to_string()))?;
        Ok(Self::new(base_url, cred))
    }

    pub fn search<'a>(
        &'a self,
        jql: &'a str,
        fields: &'a [&'a str],
        expand: &'a [&'a str],
    ) -> Pin<Box<dyn Stream<Item = Result<Issue>> + Send + 'a>> {
        Box::pin(try_stream! {
            let mut start_at = 0;
            loop {
                let page: SearchPageDto = self.get_json_query(
                    "/rest/api/2/search",
                    &[
                        ("jql", jql.to_string()),
                        ("fields", fields.join(",")),
                        ("expand", expand.join(",")),
                        ("startAt", start_at.to_string()),
                        ("maxResults", PAGE_SIZE.to_string()),
                    ],
                ).await?;
                let total = page.total;
                let count = page.issues.len() as i64;
                for issue in page.issues {
                    yield Issue::try_from(issue)?;
                }
                start_at += count;
                if count == 0 || start_at >= total {
                    break;
                }
            }
        })
    }

    pub async fn get_issue(&self, key: &str, expand: &[&str]) -> Result<JiraIssueDto> {
        self.get_json_query(
            &format!("/rest/api/2/issue/{key}"),
            &[("expand", expand.join(","))],
        )
        .await
    }

    pub async fn list_fields(&self) -> Result<Vec<FieldMeta>> {
        let mut guard = self.field_cache.lock().await;
        if let Some((fetched_at, fields)) = guard.as_ref() {
            if fetched_at.elapsed() < Duration::from_secs(60 * 60) {
                return Ok(fields.clone());
            }
        }
        let fields: Vec<FieldMeta> = self.get_json("/rest/api/2/field").await?;
        *guard = Some((Instant::now(), fields.clone()));
        Ok(fields)
    }

    pub async fn list_projects(&self) -> Result<Vec<Project>> {
        let dtos: Vec<ProjectDto> = self.get_json("/rest/api/2/project").await?;
        dtos.into_iter().map(Project::try_from).collect()
    }

    pub async fn list_boards(&self, project_key: &str) -> Result<Vec<Board>> {
        let page: BoardPageDto = self
            .get_json_query(
                "/rest/agile/1.0/board",
                &[
                    ("projectKeyOrId", project_key.to_string()),
                    ("startAt", "0".to_string()),
                    ("maxResults", PAGE_SIZE.to_string()),
                ],
            )
            .await?;
        Ok(page.values.into_iter().map(Board::from).collect())
    }

    pub async fn list_sprints(
        &self,
        board_id: i64,
        state: Option<SprintState>,
    ) -> Result<Vec<Sprint>> {
        let mut query = vec![
            ("startAt", "0".to_string()),
            ("maxResults", PAGE_SIZE.to_string()),
        ];
        if let Some(state) = state {
            query.push(("state", state.to_string()));
        }
        let page: SprintPageDto = self
            .get_json_query(&format!("/rest/agile/1.0/board/{board_id}/sprint"), &query)
            .await?;
        page.values
            .into_iter()
            .map(|sprint| sprint.into_domain(board_id, String::new()))
            .collect()
    }

    pub fn list_sprint_issues<'a>(
        &'a self,
        sprint_id: i64,
        fields: &'a [&'a str],
    ) -> Pin<Box<dyn Stream<Item = Result<Issue>> + Send + 'a>> {
        Box::pin(try_stream! {
            let mut start_at = 0;
            loop {
                let page: SearchPageDto = self.get_json_query(
                    &format!("/rest/agile/1.0/sprint/{sprint_id}/issue"),
                    &[
                        ("fields", fields.join(",")),
                        ("startAt", start_at.to_string()),
                        ("maxResults", PAGE_SIZE.to_string()),
                    ],
                ).await?;
                let total = page.total;
                let count = page.issues.len() as i64;
                for issue in page.issues {
                    yield Issue::try_from(issue)?;
                }
                start_at += count;
                if count == 0 || start_at >= total {
                    break;
                }
            }
        })
    }

    pub async fn list_worklogs(&self, issue_key: &str) -> Result<Vec<crate::dto::WorklogDto>> {
        let page: WorklogPageDto = self
            .get_json(&format!("/rest/api/2/issue/{issue_key}/worklog"))
            .await?;
        Ok(page.worklogs)
    }

    pub async fn tempo_worklogs(
        &self,
        project_key: &str,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<crate::dto::TempoWorklogDto>> {
        let response = self
            .get_json_query_allow_tempo_404::<TempoWorklogsResponseDto>(
                "/rest/tempo-timesheets/4/worklogs",
                &[
                    ("projectKey", project_key.to_string()),
                    ("from", from.to_string()),
                    ("to", to.to_string()),
                    ("limit", PAGE_SIZE.to_string()),
                ],
            )
            .await?;
        Ok(response.into_items())
    }

    pub async fn tempo_available(&self) -> Result<bool> {
        let value = self
            .tempo_available
            .get_or_try_init(|| async {
                match self
                    .get_json_query_allow_tempo_404::<serde_json::Value>(
                        "/rest/tempo-timesheets/4/worklogs",
                        &[
                            ("from", "2025-01-01".to_string()),
                            ("to", "2025-01-02".to_string()),
                            ("limit", "1".to_string()),
                        ],
                    )
                    .await
                {
                    Ok(_) => Ok(true),
                    Err(JiraError::TempoUnavailable) => Ok(false),
                    Err(err) => Err(err),
                }
            })
            .await?;
        Ok(*value)
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let url = self.url(path, &[])?;
        let resp = self.http.get(url.as_str(), self.headers()?).await?;
        Self::decode_response(url.as_str(), resp).await
    }

    async fn get_json_query<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        let url = self.url(path, query)?;
        let resp = self.http.get(url.as_str(), self.headers()?).await?;
        Self::decode_response(url.as_str(), resp).await
    }

    async fn get_json_query_allow_tempo_404<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        let url = self.url(path, query)?;
        let resp = self.http.get(url.as_str(), self.headers()?).await?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(JiraError::TempoUnavailable);
        }
        Self::decode_response(url.as_str(), resp).await
    }

    async fn decode_response<T: DeserializeOwned>(url: &str, resp: reqwest::Response) -> Result<T> {
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_else(|_| String::new());
            return Err(JiraError::Status { status, body });
        }
        resp.json::<T>()
            .await
            .map_err(|e| anyhow::anyhow!("deserializing response from {url}: {e}").into())
    }

    fn url(&self, path: &str, query: &[(&str, String)]) -> Result<Url> {
        let mut url = self.base_url.join(path.trim_start_matches('/'))?;
        {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in query {
                if !value.is_empty() {
                    pairs.append_pair(key, value);
                }
            }
        }
        Ok(url)
    }

    fn headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        let encoded = basic_auth_value(&self.cred);
        let header = HeaderValue::from_str(&encoded).map_err(|e| {
            JiraError::InvalidResponse(format!("invalid authorization header: {e}"))
        })?;
        headers.insert(AUTHORIZATION, header);
        Ok(headers)
    }
}

fn basic_auth_value(cred: &Credential) -> String {
    let raw = format!("{}:{}", cred.username, cred.secret().expose_secret());
    format!("Basic {}", base64_encode(raw.as_bytes()))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        output.push(TABLE[(b0 >> 2) as usize] as char);
        output.push(TABLE[(((b0 & 0b0000_0011) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            output.push(TABLE[(((b1 & 0b0000_1111) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            output.push('=');
        }
        if chunk.len() > 2 {
            output.push(TABLE[(b2 & 0b0011_1111) as usize] as char);
        } else {
            output.push('=');
        }
    }
    output
}
