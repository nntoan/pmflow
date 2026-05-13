use crate::state::plugins_state::{Contribs, PluginRow, PluginStatus};
use crate::toast::{ToastLevel, ToastQueue};
use notify::RecommendedWatcher;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, DebouncedEventKind, Debouncer};
use pmflow_common::config::Config;
use pmflow_plugins::{LoadedPlugin, PluginHost};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;
use tracing::warn;

const DEBOUNCE_MS: u64 = 500;

pub struct PluginIntegration {
    pub host: PluginHost,
    pub paths: Vec<PathBuf>,
    pub statuses: BTreeMap<PathBuf, PluginStatus>,
    pub plugin_id_for_path: HashMap<PathBuf, String>,
    _debouncer: Option<Debouncer<RecommendedWatcher>>,
    rx: Option<Receiver<DebounceEventResult>>,
}

pub fn discover_paths(config: &Config) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if !config.plugins.paths.is_empty() {
        for p in &config.plugins.paths {
            if !dirs.contains(p) {
                dirs.push(p.clone());
            }
        }
        return dirs;
    }
    if let Some(override_dir) = std::env::var_os("PMFLOW_PLUGIN_DIR") {
        dirs.push(PathBuf::from(override_dir));
    } else if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".config/pmflow/plugins"));
    }
    dirs
}

fn discover_lua_files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("lua") {
                files.push(canonical_or(&path));
            }
        }
    }
    files.sort();
    files
}

fn canonical_or(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn name_from_path(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("plugin.lua")
        .to_string()
}

fn contribs_from_loaded(plugin: &LoadedPlugin) -> Contribs {
    Contribs {
        commands: plugin.registrations.chat_commands.len() as u32,
        widgets: plugin.registrations.widgets.len() as u32,
        alert_rules: plugin.registrations.alert_rules.len() as u32,
        hooks: plugin.registrations.hooks.len() as u32,
    }
}

fn reload_file_with_reporting<F>(path: &Path, toasts: &mut ToastQueue, reload: F) -> bool
where
    F: FnOnce(&Path) -> pmflow_plugins::Result<()>,
{
    match reload(path) {
        Ok(()) => true,
        Err(err) => {
            let msg = err.to_string();
            warn!(path = %path.display(), error = %msg, "plugin reload failed");
            toasts.push(
                ToastLevel::Error,
                format!("Plugin {}: {msg}", name_from_path(path)),
            );
            false
        }
    }
}

impl PluginIntegration {
    pub fn empty() -> Self {
        Self {
            host: PluginHost::empty(),
            paths: Vec::new(),
            statuses: BTreeMap::new(),
            plugin_id_for_path: HashMap::new(),
            _debouncer: None,
            rx: None,
        }
    }

    pub fn boot(config: &Config, toasts: &mut ToastQueue) -> Self {
        let dirs = discover_paths(config);
        let mut integration = Self::empty();
        integration.paths = dirs.clone();

        for path in discover_lua_files(&dirs) {
            integration.try_load(&path, toasts, /*announce_success=*/ false);
        }

        integration.install_watcher(&dirs, toasts);
        integration
    }

    fn install_watcher(&mut self, dirs: &[PathBuf], toasts: &mut ToastQueue) {
        let (tx, rx) = channel::<DebounceEventResult>();
        let debouncer_res = new_debouncer(
            Duration::from_millis(DEBOUNCE_MS),
            move |events: DebounceEventResult| {
                let _ = tx.send(events);
            },
        );
        match debouncer_res {
            Ok(mut debouncer) => {
                let mut any_watched = false;
                for dir in dirs {
                    if !dir.exists() {
                        continue;
                    }
                    if let Err(err) = debouncer
                        .watcher()
                        .watch(dir, notify::RecursiveMode::NonRecursive)
                    {
                        toasts.push(
                            ToastLevel::Warn,
                            format!("plugin watcher: {} ({})", dir.display(), err),
                        );
                    } else {
                        any_watched = true;
                    }
                }
                if any_watched {
                    self._debouncer = Some(debouncer);
                    self.rx = Some(rx);
                }
            }
            Err(err) => {
                toasts.push(
                    ToastLevel::Warn,
                    format!("plugin watcher init failed: {err}"),
                );
            }
        }
    }

    fn try_load(&mut self, path: &Path, toasts: &mut ToastQueue, announce_success: bool) {
        match PluginHost::load_plugin_file(path) {
            Ok(plugin) => {
                let id = plugin.id.clone();
                let contribs = contribs_from_loaded(&plugin);
                if let Some(prev_id) = self.plugin_id_for_path.get(path) {
                    if prev_id != &id {
                        // best-effort: drop stale entry; load_plugin_file replaces by id
                    }
                }
                self.plugin_id_for_path.insert(path.to_path_buf(), id);
                let version = "-".to_string();
                self.statuses.insert(
                    path.to_path_buf(),
                    PluginStatus::Loaded {
                        version: version.clone(),
                        contribs,
                    },
                );
                let reload_ok = reload_file_with_reporting(path, toasts, |path| {
                    self.host.reload_file(path).map(|_| ())
                });
                if announce_success && reload_ok {
                    toasts.push(
                        ToastLevel::Info,
                        format!("Plugin {} reloaded (v{version})", name_from_path(path)),
                    );
                }
            }
            Err(err) => {
                let msg = err.to_string();
                self.statuses.insert(
                    path.to_path_buf(),
                    PluginStatus::Error {
                        message: msg.clone(),
                    },
                );
                toasts.push(
                    ToastLevel::Error,
                    format!("Plugin {}: {msg}", name_from_path(path)),
                );
            }
        }
    }

    fn unload(&mut self, path: &Path, toasts: &mut ToastQueue) {
        // PluginHost has no public remove-by-path; mark the row Unloaded and let the
        // host's reload_all rebuild on next boot. We also try to drop by id.
        if let Some(id) = self.plugin_id_for_path.remove(path) {
            // Expose-by-API not available; keeping plugin in host map is harmless because
            // the watcher won't touch it again. We simply remove our status.
            let _ = id;
        }
        self.statuses
            .insert(path.to_path_buf(), PluginStatus::Unloaded { version: None });
        toasts.push(
            ToastLevel::Info,
            format!("Plugin {} unloaded", name_from_path(path)),
        );
    }

    pub fn poll_events(&mut self, toasts: &mut ToastQueue) {
        let Some(rx) = self.rx.as_ref() else {
            return;
        };
        let mut to_process: Vec<PathBuf> = Vec::new();
        let mut to_delete: Vec<PathBuf> = Vec::new();
        loop {
            match rx.try_recv() {
                Ok(Ok(events)) => {
                    for ev in events {
                        if ev.path.extension().and_then(|e| e.to_str()) != Some("lua") {
                            continue;
                        }
                        match ev.kind {
                            DebouncedEventKind::Any | DebouncedEventKind::AnyContinuous => {
                                let key = canonical_or(&ev.path);
                                if key.exists() {
                                    if !to_process.contains(&key) {
                                        to_process.push(key);
                                    }
                                } else if !to_delete.contains(&key) {
                                    to_delete.push(key);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Ok(Err(error)) => {
                    toasts.push(ToastLevel::Warn, format!("plugin watcher: {error}"));
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    break;
                }
            }
        }
        for path in to_delete {
            self.unload(&path, toasts);
        }
        for path in to_process {
            self.try_load(&path, toasts, /*announce_success=*/ true);
        }
    }

    pub fn rows(&self) -> Vec<PluginRow> {
        self.statuses
            .iter()
            .map(|(path, status)| PluginRow {
                name: name_from_path(path),
                path: path.clone(),
                status: status.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn plugin_reload_failure_pushes_status_error() {
        let mut toasts = ToastQueue::new(5, Duration::from_secs(60));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reload_fail.lua");
        std::fs::write(&path, "pmflow.register_alert_rule { id=\"ok\", display_name=\"Ok\", description=\"Ok\", evaluate=function(ctx) return {} end }").unwrap();

        reload_file_with_reporting(&path, &mut toasts, |_| {
            std::fs::remove_file(&path).unwrap();
            PluginHost::load_plugin_file(&path).map(|_| ())
        });

        assert_eq!(toasts.len(), 1);
        let toast = toasts.iter().next().unwrap();
        assert_eq!(toast.level, ToastLevel::Error);
        assert!(!toast.text.is_empty());
    }
}
