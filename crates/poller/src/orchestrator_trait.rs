#[async_trait::async_trait]
pub trait OrchestratorRefresh: Send + Sync {
    fn project_key(&self) -> &str;
    async fn refresh_sprints(&self) -> anyhow::Result<()>;
    async fn refresh_issues_for_active_sprint(&self) -> anyhow::Result<usize>;
    async fn refresh_worklogs_since_last(&self) -> anyhow::Result<usize>;
    fn has_bitbucket(&self) -> bool {
        true
    }
    async fn refresh_pull_requests(&self) -> anyhow::Result<usize>;
    async fn refresh_confluence_pages(&self) -> anyhow::Result<usize>;
}
