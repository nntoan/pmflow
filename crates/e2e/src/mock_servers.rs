use anyhow::Result;
use pmflow_domain::{Issue, PullRequest, Sprint};
use serde_json::{json, Value};
use wiremock::matchers::{method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::fixture_json;

pub struct MockJiraServer {
    server: MockServer,
}

impl MockJiraServer {
    pub async fn start_with_fixtures(fixtures: &[Issue], sprints: &[Sprint]) -> Result<Self> {
        let server = MockServer::start().await;
        let mock = Self { server };
        mock.mount_fixtures(fixtures, sprints).await;
        Ok(mock)
    }

    pub fn base_url(&self) -> String {
        self.server.uri()
    }

    pub fn uri(&self) -> String {
        self.base_url()
    }

    async fn mount_fixtures(&self, issues: &[Issue], sprints: &[Sprint]) {
        let search_body = json!({
            "startAt": 0,
            "maxResults": issues.len(),
            "total": issues.len(),
            "issues": issues.iter().map(issue_json).collect::<Vec<_>>(),
        });

        Mock::given(method("GET"))
            .and(path("/rest/api/3/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(search_body.clone()))
            .mount(&self.server)
            .await;

        Mock::given(method("POST"))
            .and(path("/rest/api/3/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(search_body))
            .mount(&self.server)
            .await;

        for issue in issues {
            Mock::given(method("GET"))
                .and(path(format!("/rest/api/3/issue/{}", issue.key)))
                .respond_with(ResponseTemplate::new(200).set_body_json(issue_json(issue)))
                .mount(&self.server)
                .await;
        }

        for sprint in sprints {
            Mock::given(method("GET"))
                .and(path(format!("/rest/agile/1.0/sprint/{}", sprint.id)))
                .respond_with(ResponseTemplate::new(200).set_body_json(sprint_json(sprint)))
                .mount(&self.server)
                .await;
        }
    }
}

pub struct MockBitbucketServer {
    server: MockServer,
}

impl MockBitbucketServer {
    pub async fn start_with_fixtures(fixtures: &[PullRequest]) -> Result<Self> {
        let server = MockServer::start().await;
        let mock = Self { server };
        mock.mount_fixtures(fixtures).await;
        Ok(mock)
    }

    pub fn base_url(&self) -> String {
        self.server.uri()
    }

    pub fn uri(&self) -> String {
        self.base_url()
    }

    async fn mount_fixtures(&self, pull_requests: &[PullRequest]) {
        let body = json!({
            "values": pull_requests.iter().map(pull_request_json).collect::<Vec<_>>(),
        });

        Mock::given(method("GET"))
            .and(path_regex(r"/2\.0/repositories/[^/]+/[^/]+/pullrequests"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&self.server)
            .await;
    }
}

pub struct MockServers {
    pub jira: MockServer,
    pub bitbucket: MockServer,
    pub confluence: MockServer,
}

impl MockServers {
    pub async fn start() -> Result<Self> {
        let servers = Self {
            jira: MockServer::start().await,
            bitbucket: MockServer::start().await,
            confluence: MockServer::start().await,
        };
        servers.mount_success_fixtures().await?;
        Ok(servers)
    }

    pub async fn set_jira_503(&self) -> Result<()> {
        self.jira.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503).set_body_json(json!({"error": "unavailable"})))
            .mount(&self.jira)
            .await;
        Ok(())
    }

    async fn mount_success_fixtures(&self) -> Result<()> {
        let jira_projects = fixture_json("jira/projects.json")?;
        let jira_search = fixture_json("jira/search.json")?;
        let jira_issue = jira_search["issues"][0].clone();
        let jira_sprint = fixture_json("jira/sprint.json")?;
        let bitbucket_prs = fixture_json("bitbucket/prs.json")?;
        let confluence_search = fixture_json("confluence/search.json")?;
        let confluence_page = confluence_search["results"][0].clone();

        Mock::given(method("GET"))
            .and(path("/rest/api/2/project"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_projects))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/api/2/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_search.clone()))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/rest/agile/1\.0/board/\d+/sprint"))
            .and(query_param("startAt", "0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_sprint))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/rest/agile/1\.0/sprint/\d+/issue"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_search))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/rest/api/2/issue/[^/]+"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jira_issue))
            .mount(&self.jira)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/repositories/e2e/pmflow/pullrequests"))
            .respond_with(ResponseTemplate::new(200).set_body_json(bitbucket_prs))
            .mount(&self.bitbucket)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/repositories/e2e/pmflow/commits"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "values": [
                    {
                        "hash": "abc123",
                        "message": "PRJ-1234 ship dashboard",
                        "author": { "raw": "Alice <alice@example.com>" },
                        "date": "2026-04-10T01:00:00Z",
                        "parents": []
                    }
                ]
            })))
            .mount(&self.bitbucket)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/api/content/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(confluence_search))
            .mount(&self.confluence)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/rest/api/content/[^/]+"))
            .respond_with(ResponseTemplate::new(200).set_body_json(confluence_page))
            .mount(&self.confluence)
            .await;
        Ok(())
    }
}

fn issue_json(issue: &Issue) -> Value {
    json!({
        "key": issue.key.to_string(),
        "fields": {
            "summary": issue.summary,
            "project": { "key": issue.project_key },
            "status": { "name": issue.status.to_string() },
            "issuetype": { "name": issue.issue_type.to_string() },
            "priority": issue.priority.map(|priority| json!({ "name": priority.to_string() })),
            "assignee": issue.assignee.as_ref().map(|assignee| json!({ "displayName": assignee })),
            "reporter": issue.reporter.as_ref().map(|reporter| json!({ "displayName": reporter })),
            "created": issue.created_at.to_rfc3339(),
            "updated": issue.updated_at.to_rfc3339(),
            "customfield_10016": issue.story_points,
            "timeoriginalestimate": issue.original_estimate_hours.map(hours_to_seconds),
            "timespent": issue.time_spent_hours.map(hours_to_seconds),
            "labels": issue.labels,
        }
    })
}

fn sprint_json(sprint: &Sprint) -> Value {
    json!({
        "id": sprint.id,
        "self": format!("/rest/agile/1.0/sprint/{}", sprint.id),
        "state": sprint.state.to_string(),
        "name": sprint.name,
        "startDate": sprint.start_date.map(|timestamp| timestamp.to_rfc3339()),
        "endDate": sprint.end_date.map(|timestamp| timestamp.to_rfc3339()),
        "completeDate": sprint.complete_date.map(|timestamp| timestamp.to_rfc3339()),
        "originBoardId": sprint.board_id,
    })
}

fn pull_request_json(pr: &PullRequest) -> Value {
    json!({
        "id": pr.id,
        "title": pr.title,
        "state": pr.state.to_string(),
        "author": { "display_name": pr.author },
        "source": { "branch": { "name": pr.source.branch } },
        "destination": { "branch": { "name": pr.target.branch } },
        "created_on": pr.created_at.to_rfc3339(),
        "updated_on": pr.updated_at.to_rfc3339(),
        "participants": pr.reviews.iter().map(|review| json!({
            "role": "REVIEWER",
            "user": { "display_name": review.reviewer },
            "approved": review.approved,
            "participated_on": review.reviewed_at.to_rfc3339(),
        })).collect::<Vec<_>>(),
    })
}

fn hours_to_seconds(hours: f64) -> i64 {
    (hours * 60.0 * 60.0) as i64
}
