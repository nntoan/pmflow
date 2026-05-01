use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

use crate::config::LoggingConfig;

pub static TUI_ACTIVE: AtomicBool = AtomicBool::new(false);

fn log_dir() -> PathBuf {
    let base = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"));
    base.join(".local/state/pmflow/logs")
}

pub fn init_logging(cfg: &LoggingConfig) -> Result<WorkerGuard> {
    let dir = log_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("creating log dir {}", dir.display()))?;

    let file_appender = rolling::daily(&dir, "pmflow.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let level_str = if cfg.level.is_empty() {
        "pmflow=info,warn".to_string()
    } else {
        cfg.level.clone()
    };

    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(&level_str));

    let file_layer = tracing_subscriber::fmt::layer()
        .json()
        .with_ansi(false)
        .with_span_events(FmtSpan::NONE)
        .with_writer(non_blocking);

    tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer)
        .try_init()
        .ok();

    if cfg.retention_days > 0 {
        let retention = cfg.retention_days;
        let dir_clone = dir.clone();
        std::thread::spawn(move || {
            prune_old_logs(&dir_clone, retention);
        });
    }

    Ok(guard)
}

fn prune_old_logs(dir: &PathBuf, retention_days: u32) {
    let cutoff = std::time::SystemTime::now()
        - std::time::Duration::from_secs(u64::from(retention_days) * 86400);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if modified < cutoff {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = crossterm::terminal::disable_raw_mode();
        let _ = crossterm::execute!(std::io::stderr(), crossterm::terminal::LeaveAlternateScreen);
        default_hook(info);
    }));
}
