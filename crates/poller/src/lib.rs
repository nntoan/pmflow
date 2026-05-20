mod orchestrator_trait;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use futures::future::join_all;
use pmflow_cache::Cache;
use pmflow_plugins::{HookEvent, HookEventKind};
use tokio::sync::{broadcast, mpsc, watch, Mutex, Semaphore};
use tokio::time::{interval_at, MissedTickBehavior};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

pub use orchestrator_trait::OrchestratorRefresh;

pub trait PollerPluginHost: Send + Sync {
    fn fire_hook(&self, event: HookEvent);
}

pub struct PluginHostAdapter(pub pmflow_plugins::PluginHost);

// pmflow_plugins::PluginHost is internally single-threaded because Lua registrations use mlua
// handles and Cell counters. The poller stores it behind this adapter and invokes hooks only from
// its owned run loop, while concurrent project refreshes never touch plugin state.
unsafe impl Send for PluginHostAdapter {}
unsafe impl Sync for PluginHostAdapter {}

impl PollerPluginHost for PluginHostAdapter {
    fn fire_hook(&self, event: HookEvent) {
        self.0.fire_hook(event);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManualRefresh {
    All,
    Project(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PollerStatus {
    Started,
    Refreshing {
        project_key: String,
    },
    Completed {
        project_key: String,
        duration_ms: u128,
        items_refreshed: usize,
    },
    Error {
        project_key: String,
        error: String,
        next_retry_in_ms: u64,
    },
    Idle {
        next_run_at: DateTime<Utc>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PollerConfig {
    pub interval: Duration,
    pub project_keys: Vec<String>,
    pub max_concurrent: usize,
}

impl PollerConfig {
    pub fn new(interval: Duration, project_keys: Vec<String>) -> Self {
        Self {
            interval,
            project_keys,
            max_concurrent: 2,
        }
    }

    fn concurrency(&self) -> usize {
        self.max_concurrent.max(1)
    }
}

pub struct PollerHandle {
    pub manual_trigger_tx: mpsc::Sender<ManualRefresh>,
    pub config_reload_tx: watch::Sender<PollerConfig>,
    pub status_rx: broadcast::Receiver<PollerStatus>,
    pub shutdown: CancellationToken,
}

pub struct Poller {
    orchestrators: Arc<Mutex<Vec<Arc<dyn OrchestratorRefresh>>>>,
    plugins: Arc<dyn PollerPluginHost>,
    cache: Arc<Cache>,
    interval: Duration,
    manual_trigger_rx: mpsc::Receiver<ManualRefresh>,
    config_reload_rx: watch::Receiver<PollerConfig>,
    status_tx: broadcast::Sender<PollerStatus>,
    shutdown: CancellationToken,
    semaphore: Arc<Semaphore>,
    state: Arc<Mutex<HashMap<String, ProjectState>>>,
}

#[derive(Clone, Debug, Default)]
struct ProjectState {
    consecutive_errors: u32,
    skip_until: Option<Instant>,
}

#[derive(Clone, Copy, Debug, Default)]
struct CycleSummary {
    total_items: usize,
    duration_ms: u128,
}

impl Poller {
    pub fn spawn(
        orchestrators: Vec<Arc<dyn OrchestratorRefresh>>,
        plugins: Arc<dyn PollerPluginHost>,
        cache: Arc<Cache>,
        config: PollerConfig,
    ) -> (tokio::task::JoinHandle<()>, PollerHandle) {
        let (manual_trigger_tx, manual_trigger_rx) = mpsc::channel(32);
        let (config_reload_tx, config_reload_rx) = watch::channel(config.clone());
        let (status_tx, status_rx) = broadcast::channel(128);
        let shutdown = CancellationToken::new();
        let poller = Self {
            orchestrators: Arc::new(Mutex::new(orchestrators)),
            plugins,
            cache,
            interval: config.interval,
            manual_trigger_rx,
            config_reload_rx,
            status_tx,
            shutdown: shutdown.clone(),
            semaphore: Arc::new(Semaphore::new(config.concurrency())),
            state: Arc::new(Mutex::new(HashMap::new())),
        };
        let join = tokio::spawn(poller.run());
        let handle = PollerHandle {
            manual_trigger_tx,
            config_reload_tx,
            status_rx,
            shutdown,
        };
        (join, handle)
    }

    pub async fn run(mut self) {
        self.emit(PollerStatus::Started);
        let mut ticker = make_interval(self.interval);

        loop {
            tokio::select! {
                _ = self.shutdown.cancelled() => break,
                _ = ticker.tick() => {
                    let summary = self.refresh_all(false).await;
                    self.fire_poll_complete(summary).await;
                    self.emit_idle();
                }
                Some(req) = self.manual_trigger_rx.recv() => {
                    let summary = self.refresh_manual(req).await;
                    self.fire_poll_complete(summary).await;
                    self.emit_idle();
                }
                Ok(()) = self.config_reload_rx.changed() => {
                    let config = self.config_reload_rx.borrow().clone();
                    self.apply_config(config).await;
                    ticker = make_interval(self.interval);
                }
            }
        }
    }

    async fn apply_config(&mut self, config: PollerConfig) {
        let current_keys = self.project_keys().await;
        if current_keys != config.project_keys {
            let mut orchestrators = self.orchestrators.lock().await;
            orchestrators.retain(|orchestrator| {
                config
                    .project_keys
                    .iter()
                    .any(|key| key == orchestrator.project_key())
            });
            let mut state = self.state.lock().await;
            state.retain(|project_key, _| config.project_keys.contains(project_key));
            debug!(project_keys = ?config.project_keys, "poller config project set changed");
        }

        if self.interval != config.interval {
            self.interval = config.interval;
            debug!(
                interval_ms = self.interval.as_millis(),
                "poller interval changed"
            );
        }

        if self.semaphore.available_permits() != config.concurrency() {
            self.semaphore = Arc::new(Semaphore::new(config.concurrency()));
        }
    }

    async fn project_keys(&self) -> Vec<String> {
        self.orchestrators
            .lock()
            .await
            .iter()
            .map(|orchestrator| orchestrator.project_key().to_owned())
            .collect()
    }

    async fn refresh_all(&self, bypass_backoff: bool) -> CycleSummary {
        let started = Instant::now();
        let orchestrators = self.orchestrators.lock().await.clone();
        if self.semaphore.available_permits() <= 1 {
            let mut total_items = 0usize;
            for orchestrator in orchestrators {
                if bypass_backoff || self.should_refresh(orchestrator.project_key()).await {
                    total_items = total_items.saturating_add(self.refresh_one(orchestrator).await);
                }
            }
            return CycleSummary {
                total_items,
                duration_ms: started.elapsed().as_millis(),
            };
        }

        let mut refreshes = Vec::new();
        for orchestrator in orchestrators {
            if bypass_backoff || self.should_refresh(orchestrator.project_key()).await {
                refreshes.push(self.refresh_one(orchestrator));
            }
        }
        let total_items = join_all(refreshes)
            .await
            .into_iter()
            .fold(0usize, usize::saturating_add);
        CycleSummary {
            total_items,
            duration_ms: started.elapsed().as_millis(),
        }
    }

    async fn refresh_manual(&self, req: ManualRefresh) -> CycleSummary {
        match req {
            ManualRefresh::All => self.refresh_all(true).await,
            ManualRefresh::Project(project_key) => {
                let started = Instant::now();
                let orchestrator = self.find_orchestrator(&project_key).await;
                let total_items = match orchestrator {
                    Some(orchestrator) => self.refresh_one(orchestrator).await,
                    None => {
                        self.emit(PollerStatus::Error {
                            project_key,
                            error: "project orchestrator not found".to_owned(),
                            next_retry_in_ms: 0,
                        });
                        0
                    }
                };
                CycleSummary {
                    total_items,
                    duration_ms: started.elapsed().as_millis(),
                }
            }
        }
    }

    async fn find_orchestrator(&self, project_key: &str) -> Option<Arc<dyn OrchestratorRefresh>> {
        self.orchestrators
            .lock()
            .await
            .iter()
            .find(|orchestrator| orchestrator.project_key() == project_key)
            .cloned()
    }

    async fn should_refresh(&self, project_key: &str) -> bool {
        let now = Instant::now();
        let state = self.state.lock().await;
        match state.get(project_key).and_then(|state| state.skip_until) {
            Some(skip_until) => now >= skip_until,
            None => true,
        }
    }

    async fn refresh_one(&self, orchestrator: Arc<dyn OrchestratorRefresh>) -> usize {
        let permit = match self.semaphore.clone().acquire_owned().await {
            Ok(permit) => permit,
            Err(err) => {
                warn!(error = %err, "poller semaphore closed");
                return 0;
            }
        };
        let project_key = orchestrator.project_key().to_owned();
        self.emit(PollerStatus::Refreshing {
            project_key: project_key.clone(),
        });
        let started = Instant::now();
        let result = refresh_project(orchestrator).await;
        drop(permit);

        match result {
            Ok(items_refreshed) => {
                self.record_success(&project_key).await;
                if let Err(err) = self.persist_last_success(&project_key).await {
                    warn!(project_key = %project_key, error = %err, "failed to persist poller last success");
                }
                self.emit(PollerStatus::Completed {
                    project_key,
                    duration_ms: started.elapsed().as_millis(),
                    items_refreshed,
                });
                items_refreshed
            }
            Err(err) => {
                let backoff = self.record_error(&project_key).await;
                self.emit(PollerStatus::Error {
                    project_key,
                    error: err.to_string(),
                    next_retry_in_ms: duration_millis_u64(backoff),
                });
                0
            }
        }
    }

    async fn record_success(&self, project_key: &str) {
        let mut state = self.state.lock().await;
        state.insert(project_key.to_owned(), ProjectState::default());
    }

    async fn record_error(&self, project_key: &str) -> Duration {
        let mut state = self.state.lock().await;
        let project_state = state.entry(project_key.to_owned()).or_default();
        let previous_errors = project_state.consecutive_errors.min(16);
        let multiplier = 2u32.saturating_pow(previous_errors);
        let backoff = self
            .interval
            .saturating_mul(multiplier)
            .min(Duration::from_secs(30 * 60));
        project_state.consecutive_errors = project_state.consecutive_errors.saturating_add(1);
        project_state.skip_until = Some(Instant::now() + backoff);
        backoff
    }

    async fn persist_last_success(&self, project_key: &str) -> anyhow::Result<()> {
        let key = format!("poller.{project_key}.last_success");
        let value = Utc::now().to_rfc3339();
        sqlx::query("INSERT OR REPLACE INTO schema_meta (k, v) VALUES (?, ?)")
            .bind(key)
            .bind(value)
            .execute(self.cache.pool())
            .await?;
        Ok(())
    }

    async fn fire_poll_complete(&self, summary: CycleSummary) {
        let keys = self.project_keys().await.join(",");
        let event = HookEvent::new(HookEventKind::PollComplete)
            .with_data("project_keys", keys)
            .with_data("total_items", summary.total_items.to_string())
            .with_data("duration_ms", summary.duration_ms.to_string());
        self.plugins.fire_hook(event);
    }

    fn emit_idle(&self) {
        let next_run_at = match chrono::Duration::from_std(self.interval) {
            Ok(interval) => Utc::now() + interval,
            Err(err) => {
                warn!(error = %err, "poller interval too large for chrono");
                Utc::now()
            }
        };
        self.emit(PollerStatus::Idle { next_run_at });
    }

    fn emit(&self, status: PollerStatus) {
        let _ = self.status_tx.send(status);
    }
}

async fn refresh_project(orchestrator: Arc<dyn OrchestratorRefresh>) -> anyhow::Result<usize> {
    orchestrator.refresh_sprints().await?;
    let mut total = 0usize;
    total = total.saturating_add(orchestrator.refresh_issues_for_active_sprint().await?);
    total = total.saturating_add(orchestrator.refresh_worklogs_since_last().await?);
    if orchestrator.has_bitbucket() {
        total = total.saturating_add(orchestrator.refresh_pull_requests().await?);
    } else {
        debug!(project_key = orchestrator.project_key(), "Bitbucket not configured; skipping pull request refresh");
    }
    total = total.saturating_add(orchestrator.refresh_confluence_pages().await?);
    Ok(total)
}

fn make_interval(interval: Duration) -> tokio::time::Interval {
    let safe_interval = interval.max(Duration::from_millis(1));
    let mut ticker = interval_at(tokio::time::Instant::now() + safe_interval, safe_interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    ticker
}

fn duration_millis_u64(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}
