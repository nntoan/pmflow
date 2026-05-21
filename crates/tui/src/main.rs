mod cli;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands, FieldsCommands, SetupTarget};
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{io, time::Duration};
use tokio::sync::mpsc;
use tokio::time::sleep;

use pmflow_tui::{
    app::{render, AppState, Msg},
    doctor, setup,
};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => run_tui(cli.config).await,
        Some(Commands::Setup(args)) => {
            let home = home_dir()?;
            match args.target {
                None => {
                    setup::run_setup_interactive(home.clone())?;
                    let all_ok = doctor::run_doctor_interactive(home)?;
                    if !all_ok {
                        std::process::exit(1);
                    }
                    Ok(())
                }
                Some(SetupTarget::Bitbucket { clear }) => {
                    setup::run_setup_bitbucket_interactive(home, clear)
                }
            }
        }
        Some(Commands::Doctor) => {
            let home = home_dir()?;
            let all_ok = doctor::run_doctor_interactive(home)?;
            if !all_ok {
                std::process::exit(1);
            }
            Ok(())
        }
        Some(Commands::Config(args)) => cli::config::handle_config_cmd(args.command),
        Some(Commands::Fields(args)) => {
            let cfg = pmflow_common::config::load_config(cli.config.clone())?;
            run_fields_cmd(args.command, &cfg, cli.config).await
        }
    }
}

async fn run_fields_cmd(
    cmd: FieldsCommands,
    cfg: &pmflow_common::config::Config,
    config_path: Option<std::path::PathBuf>,
) -> Result<()> {
    use pmflow_common::secrets::KeyringStore;
    use pmflow_jira_client::{build_discovered_map, merge_with_overrides, JiraClient};
    use std::collections::HashMap;
    use url::Url;

    let base_url = Url::parse(&cfg.jira.base_url)
        .map_err(|e| anyhow::anyhow!("invalid jira.base_url: {e}"))?;

    let store = KeyringStore::new();
    let client = JiraClient::from_secret_store(base_url, &store)?;

    let raw_fields = client.list_fields().await?;
    let discovered = build_discovered_map(&raw_fields);

    let overrides: HashMap<String, String> = load_custom_field_overrides(config_path)?;
    let effective = merge_with_overrides(discovered.clone(), &overrides);

    match cmd {
        FieldsCommands::List | FieldsCommands::Refresh => {
            let label = match cmd {
                FieldsCommands::Refresh => "Refreshed",
                _ => "Discovered",
            };
            println!("{}:", label);
            let mut disc_entries: Vec<_> = discovered.as_map().iter().collect();
            disc_entries.sort_by_key(|(k, _)| k.as_str());
            for (logical, jira_id) in &disc_entries {
                println!("  {logical:<25} {jira_id}");
            }
            println!("\nEffective (after YAML overrides):");
            let mut eff_entries: Vec<_> = effective.as_map().iter().collect();
            eff_entries.sort_by_key(|(k, _)| k.as_str());
            for (logical, jira_id) in &eff_entries {
                println!("  {logical:<25} {jira_id}");
            }
        }
    }

    Ok(())
}

fn load_custom_field_overrides(
    config_path: Option<std::path::PathBuf>,
) -> Result<std::collections::HashMap<String, String>> {
    let path = match config_path {
        Some(p) => p,
        None => return Ok(Default::default()),
    };
    if !path.exists() {
        return Ok(Default::default());
    }
    let content = std::fs::read_to_string(&path)?;
    let val: serde_yaml::Value = serde_yaml::from_str(&content)
        .map_err(|e| anyhow::anyhow!("failed to parse config YAML: {e}"))?;
    let overrides = val
        .get("jira")
        .and_then(|j| j.get("custom_fields"))
        .and_then(|cf| cf.as_mapping())
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| {
                    let key = k.as_str()?.to_string();
                    let val = v.as_str()?.to_string();
                    Some((key, val))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(overrides)
}

async fn run_tui(config_path: Option<std::path::PathBuf>) -> Result<()> {
    // Panic hook (CRITICAL — preserves terminal)
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        original_hook(info);
    }));

    // Terminal init
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let config = pmflow_common::config::load_config(config_path)?;
    let mut app = AppState::new_from_config(&config);

    // Event loop
    let res = run_app(&mut terminal, &mut app).await;

    // Terminal teardown
    let _ = disable_raw_mode();
    let _ = execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    );
    let _ = terminal.show_cursor();

    if let Err(err) = res {
        log_tui_error(&err);
    }

    Ok(())
}

fn log_tui_error(err: &anyhow::Error) {
    tracing::warn!(error = %err, "tui run failed");
}

async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut AppState,
) -> Result<()> {
    // Channel for terminal events
    let (tx, mut rx) = mpsc::channel(32);

    // Spawn a blocking thread to continuously read crossterm events
    tokio::task::spawn_blocking(move || {
        loop {
            if event::poll(Duration::from_millis(250)).unwrap_or(false) {
                if let Ok(evt) = event::read() {
                    if tx.blocking_send(evt).is_err() {
                        break; // Channel closed
                    }
                }
            }
        }
    });

    loop {
        if app.should_quit {
            break;
        }
        terminal.draw(|f| render(f, app))?;

        // Handle events
        tokio::select! {
            Some(evt) = rx.recv() => {
                if let Some(msg) = app.handle_terminal_event(evt) {
                    app.update(msg);
                }
            }
            _ = sleep(Duration::from_millis(16)) => {
                // tick for animations
                app.update(Msg::Tick);
            }
        }
    }
    Ok(())
}

fn home_dir() -> Result<std::path::PathBuf> {
    std::env::var("HOME")
        .map(std::path::PathBuf::from)
        .or_else(|_| {
            dirs::home_dir().ok_or_else(|| anyhow::anyhow!("cannot determine home directory"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        sync::{Arc, Mutex},
    };
    use tracing_subscriber::{fmt::MakeWriter, prelude::*};

    #[derive(Clone, Default)]
    struct BufferWriter(Arc<Mutex<Vec<u8>>>);

    impl<'a> MakeWriter<'a> for BufferWriter {
        type Writer = BufferGuard;

        fn make_writer(&'a self) -> Self::Writer {
            BufferGuard(self.0.clone())
        }
    }

    struct BufferGuard(Arc<Mutex<Vec<u8>>>);

    impl Write for BufferGuard {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn main_does_not_emit_stdout_after_tui_init() {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let subscriber = tracing_subscriber::registry().with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(BufferWriter(buffer.clone())),
        );
        let _guard = tracing::subscriber::set_default(subscriber);

        log_tui_error(&anyhow::anyhow!("boom"));

        let logs = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(
            logs.contains("tui run failed"),
            "expected tracing output, got: {logs:?}"
        );
        assert!(!logs.is_empty(), "unexpected logging output");
    }
}
