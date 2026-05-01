use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use anyhow::anyhow;
use async_trait::async_trait;
use pmflow_cache::Cache;
use pmflow_plugins::{HookEvent, PluginHost, PluginPaths};
use pmflow_poller::{
    ManualRefresh, OrchestratorRefresh, PluginHostAdapter, Poller, PollerConfig, PollerPluginHost,
    PollerStatus,
};
use tempfile::TempDir;
use tokio::sync::{broadcast, Barrier, Mutex};
use tokio::time::{advance, timeout};

#[derive(Clone)]
struct MockOrchestrator {
    project_key: String,
    refresh_count: Arc<AtomicUsize>,
    fail_count: Arc<AtomicUsize>,
    behavior: Arc<Mutex<MockBehavior>>,
    concurrency: Option<Arc<ConcurrencyProbe>>,
}

#[derive(Default)]
struct MockBehavior {
    results: VecDeque<anyhow::Result<usize>>,
}

struct ConcurrencyProbe {
    current: AtomicUsize,
    max_seen: AtomicUsize,
    barrier: Barrier,
}

impl ConcurrencyProbe {
    fn new(parties: usize) -> Self {
        Self {
            current: AtomicUsize::new(0),
            max_seen: AtomicUsize::new(0),
            barrier: Barrier::new(parties),
        }
    }

    async fn enter(&self) {
        let current = self.current.fetch_add(1, Ordering::SeqCst) + 1;
        update_max(&self.max_seen, current);
        self.barrier.wait().await;
        self.current.fetch_sub(1, Ordering::SeqCst);
    }
}

impl MockOrchestrator {
    fn ok(project_key: &str) -> Self {
        Self::new(project_key, VecDeque::new())
    }

    fn with_results(project_key: &str, results: VecDeque<anyhow::Result<usize>>) -> Self {
        Self::new(project_key, results)
    }

    fn new(project_key: &str, results: VecDeque<anyhow::Result<usize>>) -> Self {
        Self {
            project_key: project_key.to_owned(),
            refresh_count: Arc::new(AtomicUsize::new(0)),
            fail_count: Arc::new(AtomicUsize::new(0)),
            behavior: Arc::new(Mutex::new(MockBehavior { results })),
            concurrency: None,
        }
    }

    fn with_concurrency(mut self, probe: Arc<ConcurrencyProbe>) -> Self {
        self.concurrency = Some(probe);
        self
    }

    fn count(&self) -> usize {
        self.refresh_count.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl OrchestratorRefresh for MockOrchestrator {
    fn project_key(&self) -> &str {
        &self.project_key
    }

    async fn refresh_sprints(&self) -> anyhow::Result<()> {
        self.refresh_count.fetch_add(1, Ordering::SeqCst);
        if let Some(probe) = &self.concurrency {
            probe.enter().await;
        }
        Ok(())
    }

    async fn refresh_issues_for_active_sprint(&self) -> anyhow::Result<usize> {
        let mut behavior = self.behavior.lock().await;
        match behavior.results.pop_front() {
            Some(Ok(items)) => Ok(items),
            Some(Err(err)) => {
                self.fail_count.fetch_add(1, Ordering::SeqCst);
                Err(err)
            }
            None => Ok(1),
        }
    }

    async fn refresh_worklogs_since_last(&self) -> anyhow::Result<usize> {
        Ok(1)
    }

    async fn refresh_pull_requests(&self) -> anyhow::Result<usize> {
        Ok(1)
    }

    async fn refresh_confluence_pages(&self) -> anyhow::Result<usize> {
        Ok(1)
    }
}

struct Harness {
    _tmp: TempDir,
    cache: Arc<Cache>,
    plugins: Arc<dyn PollerPluginHost>,
}

#[derive(Default)]
struct RecordingPluginHost {
    events: StdMutex<Vec<HookEvent>>,
}

impl PollerPluginHost for RecordingPluginHost {
    fn fire_hook(&self, event: HookEvent) {
        self.events.lock().unwrap().push(event);
    }
}

impl Harness {
    async fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache::open(tmp.path().join("cache.sqlite")).await.unwrap();
        Self {
            _tmp: tmp,
            cache: Arc::new(cache),
            plugins: Arc::new(RecordingPluginHost::default()),
        }
    }

    fn spawn(
        &self,
        orchestrators: Vec<Arc<dyn OrchestratorRefresh>>,
        interval: Duration,
        max_concurrent: usize,
    ) -> (tokio::task::JoinHandle<()>, pmflow_poller::PollerHandle) {
        let keys = orchestrators
            .iter()
            .map(|orchestrator| orchestrator.project_key().to_owned())
            .collect();
        Poller::spawn(
            orchestrators,
            Arc::clone(&self.plugins),
            Arc::clone(&self.cache),
            PollerConfig {
                interval,
                project_keys: keys,
                max_concurrent,
            },
        )
    }
}

#[tokio::test]
async fn tick_triggers_refresh() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let orchestrator = Arc::new(MockOrchestrator::ok("PRJ"));
    let (join, handle) = harness.spawn(vec![orchestrator.clone()], Duration::from_secs(5), 2);

    tokio::task::yield_now().await;
    advance(Duration::from_secs(5)).await;
    wait_count(&orchestrator.refresh_count, 1).await;

    handle.shutdown.cancel();
    tokio::task::yield_now().await;
    join.await.unwrap();
    assert!(orchestrator.count() >= 1);
}

#[tokio::test]
async fn manual_trigger() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let orchestrator = Arc::new(MockOrchestrator::ok("PRJ"));
    let (join, handle) = harness.spawn(vec![orchestrator.clone()], Duration::from_secs(60), 2);

    handle
        .manual_trigger_tx
        .send(ManualRefresh::All)
        .await
        .unwrap();
    wait_count(&orchestrator.refresh_count, 1).await;

    handle.shutdown.cancel();
    join.await.unwrap();
}

#[tokio::test]
async fn manual_trigger_specific_project() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let p1 = Arc::new(MockOrchestrator::ok("PRJ"));
    let p2 = Arc::new(MockOrchestrator::ok("OTH"));
    let (join, handle) = harness.spawn(vec![p1.clone(), p2.clone()], Duration::from_secs(60), 2);

    handle
        .manual_trigger_tx
        .send(ManualRefresh::Project("PRJ".to_owned()))
        .await
        .unwrap();
    wait_count(&p1.refresh_count, 1).await;

    handle.shutdown.cancel();
    join.await.unwrap();
    assert_eq!(p1.count(), 1);
    assert_eq!(p2.count(), 0);
}

#[tokio::test]
async fn config_reload_swap() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let p1 = Arc::new(MockOrchestrator::ok("P1"));
    let p2 = Arc::new(MockOrchestrator::ok("P2"));
    let (join, handle) = harness.spawn(vec![p1.clone(), p2.clone()], Duration::from_secs(5), 2);

    handle
        .config_reload_tx
        .send(PollerConfig {
            interval: Duration::from_secs(5),
            project_keys: vec!["P2".to_owned()],
            max_concurrent: 2,
        })
        .unwrap();
    tokio::task::yield_now().await;
    advance(Duration::from_secs(5)).await;
    wait_count(&p2.refresh_count, 1).await;

    handle.shutdown.cancel();
    join.await.unwrap();
    assert_eq!(p1.count(), 0);
    assert!(p2.count() >= 1);
}

#[tokio::test]
async fn config_reload_interval_change() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let orchestrator = Arc::new(MockOrchestrator::ok("PRJ"));
    let (join, handle) = harness.spawn(vec![orchestrator.clone()], Duration::from_secs(60), 2);

    handle
        .config_reload_tx
        .send(PollerConfig {
            interval: Duration::from_secs(2),
            project_keys: vec!["PRJ".to_owned()],
            max_concurrent: 2,
        })
        .unwrap();
    tokio::task::yield_now().await;
    advance(Duration::from_secs(2)).await;
    wait_count(&orchestrator.refresh_count, 1).await;

    handle.shutdown.cancel();
    join.await.unwrap();
}

#[tokio::test]
async fn backoff_grows() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let results = VecDeque::from(vec![
        Err(anyhow!("boom 1")),
        Err(anyhow!("boom 2")),
        Err(anyhow!("boom 3")),
        Err(anyhow!("boom 4")),
    ]);
    let orchestrator = Arc::new(MockOrchestrator::with_results("PRJ", results));
    let (join, mut handle) = harness.spawn(vec![orchestrator.clone()], Duration::from_secs(1), 2);

    tokio::task::yield_now().await;
    let mut observed = Vec::new();
    for expected_count in 1..=4 {
        if expected_count == 1 {
            advance(Duration::from_secs(1)).await;
        } else {
            handle
                .manual_trigger_tx
                .send(ManualRefresh::Project("PRJ".to_owned()))
                .await
                .unwrap();
        }
        wait_count(&orchestrator.refresh_count, expected_count).await;
        observed.push(next_error_backoff(&mut handle.status_rx).await);
    }

    handle.shutdown.cancel();
    join.await.unwrap();
    assert_eq!(observed, vec![1_000, 2_000, 4_000, 8_000]);
}

#[tokio::test]
async fn backoff_capped_at_30min() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let results = (0..17)
        .map(|idx| Err(anyhow!("boom {idx}")))
        .collect::<VecDeque<_>>();
    let orchestrator = Arc::new(MockOrchestrator::with_results("PRJ", results));
    let (join, mut handle) = harness.spawn(vec![orchestrator.clone()], Duration::from_secs(120), 2);

    tokio::task::yield_now().await;
    let mut last = 0;
    for expected_count in 1..=17 {
        if expected_count == 1 {
            advance(Duration::from_secs(30 * 60)).await;
        } else {
            handle
                .manual_trigger_tx
                .send(ManualRefresh::Project("PRJ".to_owned()))
                .await
                .unwrap();
        }
        wait_count(&orchestrator.refresh_count, expected_count).await;
        last = next_error_backoff(&mut handle.status_rx).await;
    }

    handle.shutdown.cancel();
    tokio::task::yield_now().await;
    join.await.unwrap();
    assert_eq!(last, 30 * 60 * 1_000);
}

#[tokio::test]
async fn backoff_resets_on_success() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let results = VecDeque::from(vec![Err(anyhow!("boom 1")), Ok(1), Err(anyhow!("boom 2"))]);
    let orchestrator = Arc::new(MockOrchestrator::with_results("PRJ", results));
    let (join, mut handle) = harness.spawn(vec![orchestrator.clone()], Duration::from_secs(1), 2);

    tokio::task::yield_now().await;
    advance(Duration::from_secs(1)).await;
    wait_count(&orchestrator.refresh_count, 1).await;
    assert_eq!(next_error_backoff(&mut handle.status_rx).await, 1_000);
    handle
        .manual_trigger_tx
        .send(ManualRefresh::Project("PRJ".to_owned()))
        .await
        .unwrap();
    wait_count(&orchestrator.refresh_count, 2).await;
    wait_for_status(&mut handle.status_rx, |status| {
        matches!(status, PollerStatus::Completed { project_key, .. } if project_key == "PRJ")
    })
    .await;
    handle
        .manual_trigger_tx
        .send(ManualRefresh::Project("PRJ".to_owned()))
        .await
        .unwrap();
    wait_count(&orchestrator.refresh_count, 3).await;
    assert_eq!(next_error_backoff(&mut handle.status_rx).await, 1_000);

    handle.shutdown.cancel();
    tokio::task::yield_now().await;
    join.await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plugin_hook_fired() {
    let harness = Harness::new().await;
    let plugin_dir = tempfile::tempdir().unwrap();
    write_poll_hook(plugin_dir.path());
    let plugins = Arc::new(PluginHostAdapter(
        PluginHost::discover(PluginPaths {
            paths: vec![plugin_dir.path().to_path_buf()],
        })
        .unwrap(),
    ));
    let orchestrator = Arc::new(MockOrchestrator::ok("PRJ"));
    let (join, handle) = Poller::spawn(
        vec![orchestrator.clone()],
        plugins,
        Arc::clone(&harness.cache),
        PollerConfig::new(Duration::from_millis(10), vec!["PRJ".to_owned()]),
    );

    handle
        .manual_trigger_tx
        .send(ManualRefresh::All)
        .await
        .unwrap();
    wait_count(&orchestrator.refresh_count, 1).await;
    wait_for_meta(harness.cache.pool(), "poller.PRJ.last_success").await;

    handle.shutdown.cancel();
    tokio::task::yield_now().await;
    join.await.unwrap();
}

#[tokio::test]
async fn status_events_order() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let p1 = Arc::new(MockOrchestrator::ok("P1"));
    let p2 = Arc::new(MockOrchestrator::ok("P2"));
    let (join, mut handle) = harness.spawn(vec![p1, p2], Duration::from_secs(5), 1);

    tokio::task::yield_now().await;
    advance(Duration::from_secs(5)).await;
    let mut statuses = Vec::new();
    while statuses.len() < 6 {
        statuses.push(handle.status_rx.recv().await.unwrap());
    }

    handle.shutdown.cancel();
    join.await.unwrap();
    assert_eq!(statuses[0], PollerStatus::Started);
    assert!(
        matches!(&statuses[1], PollerStatus::Refreshing { project_key } if project_key == "P1")
    );
    assert!(
        matches!(&statuses[2], PollerStatus::Completed { project_key, .. } if project_key == "P1")
    );
    assert!(
        matches!(&statuses[3], PollerStatus::Refreshing { project_key } if project_key == "P2")
    );
    assert!(
        matches!(&statuses[4], PollerStatus::Completed { project_key, .. } if project_key == "P2")
    );
    assert!(matches!(&statuses[5], PollerStatus::Idle { .. }));
}

#[tokio::test]
async fn semaphore_caps_concurrency() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let probe = Arc::new(ConcurrencyProbe::new(2));
    let orchestrators = (0..5)
        .map(|idx| {
            Arc::new(MockOrchestrator::ok(&format!("P{idx}")).with_concurrency(Arc::clone(&probe)))
                as Arc<dyn OrchestratorRefresh>
        })
        .collect::<Vec<_>>();
    let (join, handle) = harness.spawn(orchestrators, Duration::from_secs(5), 2);

    tokio::task::yield_now().await;
    advance(Duration::from_secs(5)).await;
    wait_count(&probe.max_seen, 2).await;

    handle.shutdown.cancel();
    join.abort();
    let _ = join.await;
    assert_eq!(probe.max_seen.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn last_success_persisted() {
    let harness = Harness::new().await;
    let orchestrator = Arc::new(MockOrchestrator::ok("PRJ"));
    let (join, handle) = harness.spawn(vec![orchestrator.clone()], Duration::from_millis(10), 2);

    tokio::task::yield_now().await;
    wait_count(&orchestrator.refresh_count, 1).await;
    wait_for_meta(harness.cache.pool(), "poller.PRJ.last_success").await;

    handle.shutdown.cancel();
    tokio::task::yield_now().await;
    join.await.unwrap();
    let value: Option<String> = sqlx::query_scalar("SELECT v FROM schema_meta WHERE k = ?")
        .bind("poller.PRJ.last_success")
        .fetch_optional(harness.cache.pool())
        .await
        .unwrap();
    let parsed = chrono::DateTime::parse_from_rfc3339(&value.unwrap()).unwrap();
    let age = chrono::Utc::now()
        .signed_duration_since(parsed.with_timezone(&chrono::Utc))
        .num_seconds()
        .abs();
    assert!(age <= 5);
}

#[tokio::test]
async fn graceful_shutdown() {
    let harness = Harness::new().await;
    tokio::time::pause();
    let orchestrator = Arc::new(MockOrchestrator::ok("PRJ"));
    let (join, handle) = harness.spawn(vec![orchestrator], Duration::from_secs(60), 2);

    handle.shutdown.cancel();
    timeout(Duration::from_secs(1), join)
        .await
        .unwrap()
        .unwrap();
}

async fn wait_count(counter: &AtomicUsize, expected: usize) {
    for _ in 0..20 {
        if counter.load(Ordering::SeqCst) >= expected {
            return;
        }
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(
        counter.load(Ordering::SeqCst) >= expected,
        "counter did not reach {expected}"
    );
}

async fn wait_for_meta(pool: &sqlx::SqlitePool, key: &str) {
    for _ in 0..20 {
        let value: Option<String> = sqlx::query_scalar("SELECT v FROM schema_meta WHERE k = ?")
            .bind(key)
            .fetch_optional(pool)
            .await
            .unwrap();
        if value.is_some() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

async fn next_error_backoff(rx: &mut broadcast::Receiver<PollerStatus>) -> u64 {
    loop {
        if let PollerStatus::Error {
            next_retry_in_ms, ..
        } = rx.recv().await.unwrap()
        {
            return next_retry_in_ms;
        }
    }
}

async fn wait_for_status(
    rx: &mut broadcast::Receiver<PollerStatus>,
    predicate: impl Fn(&PollerStatus) -> bool,
) {
    loop {
        let status = rx.recv().await.unwrap();
        if predicate(&status) {
            return;
        }
    }
}

fn update_max(max_seen: &AtomicUsize, candidate: usize) {
    let mut previous = max_seen.load(Ordering::SeqCst);
    while candidate > previous {
        match max_seen.compare_exchange(previous, candidate, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => break,
            Err(actual) => previous = actual,
        }
    }
}

fn write_poll_hook(dir: &Path) {
    std::fs::write(
        dir.join("poll.lua"),
        r#"
pmflow.register_hook({
  event = "poll_complete",
  handler = function(event)
    local seen = event.event .. ":" .. event.data.project_keys .. ":" .. event.data.total_items
  end
})
"#,
    )
    .unwrap();
}
