use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::error::Result;

const DEBOUNCE: Duration = Duration::from_secs(1);

pub struct PluginWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<notify::Result<Event>>,
    last_emit: Option<Instant>,
}

impl PluginWatcher {
    pub fn watch(dirs: Vec<PathBuf>) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })?;
        for dir in dirs {
            if dir.exists() {
                watcher.watch(&dir, RecursiveMode::NonRecursive)?;
            }
        }
        Ok(Self {
            _watcher: watcher,
            rx,
            last_emit: None,
        })
    }

    pub fn changed_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            if let Ok(event) = event {
                paths.extend(event.paths);
            }
        }
        if paths.is_empty() {
            return paths;
        }
        std::thread::sleep(DEBOUNCE);
        paths.sort();
        paths.dedup();
        paths
    }

    pub fn debounce_duration() -> Duration {
        DEBOUNCE
    }

    pub fn mark_reload(&mut self) {
        self.last_emit = Some(Instant::now());
    }
}
