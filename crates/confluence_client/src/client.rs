use anyhow::{anyhow, Context, Result};
use pmflow_common::http::ReadOnlyHttpClient;
use pmflow_common::secrets::{ExposeSecret, SecretString};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use tracing::{info, warn};
use url::Url;

use crate::dto::{ConfluencePage, CqlSearchResult, SpaceListResult, SpaceSummary};
use crate::error::ConfluenceError;

const MAX_BODY_BYTES: usize = 1024 * 1024;
const PAGE_LIMIT: u32 = 50;

pub struct ConfluenceClient {
    http: ReadOnlyHttpClient,
    base_url: Url,
    token: SecretString,
}

impl ConfluenceClient {
    pub fn new(base_url: &str, token: SecretString, http: ReadOnlyHttpClient) -> Result<Self> {
        let base_url = Url::parse(base_url)
            .with_context(|| format!("invalid Confluence base URL: {base_url}"))?;
        Ok(Self {
            http,
            base_url,
            token,
        })
    }

    fn auth_headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        let value = format!("Bearer {}", self.token.expose_secret());
        let header_val =
            HeaderValue::from_str(&value).map_err(|e| anyhow!("invalid auth header value: {e}"))?;
        headers.insert(AUTHORIZATION, header_val);
        Ok(headers)
    }

    fn api_url(&self, path: &str) -> String {
        let mut u = self.base_url.clone();
        u.set_path(&format!("/rest/api{path}"));
        u.to_string()
    }

    fn truncate_body(value: String, label: &str, page_id: &str, title: &str) -> String {
        if value.len() > MAX_BODY_BYTES {
            warn!(
                page_id,
                title,
                body_label = label,
                actual_bytes = value.len(),
                limit_bytes = MAX_BODY_BYTES,
                "body exceeds limit, truncating"
            );
            value[..MAX_BODY_BYTES].to_string()
        } else {
            value
        }
    }

    pub async fn search_cql(
        &self,
        cql: &str,
        limit: u32,
        expand: Option<&[&str]>,
    ) -> Result<CqlSearchResult, ConfluenceError> {
        let effective_limit = limit.min(PAGE_LIMIT);
        let expand_csv = expand
            .map(|e| e.join(","))
            .unwrap_or_else(|| "body.view,space,version".to_string());

        let url = self.api_url("/content/search");
        let headers = self.auth_headers()?;
        let query = [
            ("cql", cql),
            ("limit", &effective_limit.to_string()),
            ("expand", &expand_csv),
        ];

        let resp = self
            .http
            .get_with_query(&url, &query, headers)
            .await
            .map_err(ConfluenceError::Http)?;

        let status = resp.status();
        if !status.is_success() {
            return Err(ConfluenceError::Api {
                status: status.as_u16(),
                message: format!("CQL search failed: {cql}"),
            });
        }

        let result: CqlSearchResult = resp
            .json()
            .await
            .map_err(|e| ConfluenceError::Deserialize(e.to_string()))?;

        info!(
            cql,
            result_count = result.results.len(),
            "CQL search completed"
        );
        Ok(result)
    }

    pub async fn get_page(
        &self,
        page_id: &str,
        expand: Option<&[&str]>,
    ) -> Result<ConfluencePage, ConfluenceError> {
        let expand_csv = expand
            .map(|e| e.join(","))
            .unwrap_or_else(|| "body.storage,body.view,version,space".to_string());

        let url = self.api_url(&format!("/content/{page_id}"));
        let headers = self.auth_headers()?;
        let query = [("expand", expand_csv.as_str())];

        let resp = self
            .http
            .get_with_query(&url, &query, headers)
            .await
            .map_err(ConfluenceError::Http)?;

        let status = resp.status();
        if status.as_u16() == 404 {
            return Err(ConfluenceError::PageNotFound {
                id: page_id.to_string(),
            });
        }
        if !status.is_success() {
            return Err(ConfluenceError::Api {
                status: status.as_u16(),
                message: format!("get_page failed for id={page_id}"),
            });
        }

        let mut page: ConfluencePage = resp
            .json()
            .await
            .map_err(|e| ConfluenceError::Deserialize(e.to_string()))?;

        if let Some(ref mut body) = page.body {
            if let Some(ref mut storage) = body.storage {
                storage.value =
                    Self::truncate_body(storage.value.clone(), "storage", &page.id, &page.title);
            }
            if let Some(ref mut view) = body.view {
                view.value = Self::truncate_body(view.value.clone(), "view", &page.id, &page.title);
            }
        }

        info!(page_id = page.id, title = page.title, "fetched page");
        Ok(page)
    }

    pub async fn list_spaces(&self) -> Result<Vec<SpaceSummary>, ConfluenceError> {
        let mut all = Vec::new();
        let mut start: u32 = 0;

        loop {
            let url = self.api_url("/space");
            let headers = self.auth_headers()?;
            let start_str = start.to_string();
            let limit_str = PAGE_LIMIT.to_string();
            let query = [("start", start_str.as_str()), ("limit", limit_str.as_str())];

            let resp = self
                .http
                .get_with_query(&url, &query, headers)
                .await
                .map_err(ConfluenceError::Http)?;

            let status = resp.status();
            if !status.is_success() {
                return Err(ConfluenceError::Api {
                    status: status.as_u16(),
                    message: "list_spaces failed".to_string(),
                });
            }

            let page: SpaceListResult = resp
                .json()
                .await
                .map_err(|e| ConfluenceError::Deserialize(e.to_string()))?;

            let count = page.results.len() as u32;
            all.extend(page.results);

            if count < PAGE_LIMIT {
                break;
            }
            start += PAGE_LIMIT;
        }

        info!(total_spaces = all.len(), "listed spaces");
        Ok(all)
    }

    pub async fn get_page_by_title(
        &self,
        space_key: &str,
        title: &str,
    ) -> Result<Option<ConfluencePage>, ConfluenceError> {
        let cql = format!(r#"space="{space_key}" AND title="{title}" AND type=page"#);
        let result = self
            .search_cql(&cql, 1, Some(&["body.storage,body.view,version,space"]))
            .await?;

        let Some(summary) = result.results.into_iter().next() else {
            return Ok(None);
        };

        let page = self.get_page(&summary.id, None).await?;
        Ok(Some(page))
    }
}
