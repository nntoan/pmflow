mod cli;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands, ConfigCommands};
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
        None => {
            // TUI Mode
            run_tui().await
        }
        Some(Commands::Setup) => {
            let home = home_dir()?;
            setup::run_setup_interactive(home.clone())?;
            let all_ok = doctor::run_doctor_interactive(home)?;
            if !all_ok {
                std::process::exit(1);
            }
            Ok(())
        }
        Some(Commands::Doctor) => {
            let home = home_dir()?;
            let all_ok = doctor::run_doctor_interactive(home)?;
            if !all_ok {
                std::process::exit(1);
            }
            Ok(())
        }
        Some(Commands::Config(args)) => match args.command {
            ConfigCommands::Schema => {
                println!("{}", pmflow_common::config::Config::json_schema());
                Ok(())
            }
        },
    }
}

async fn run_tui() -> Result<()> {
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

    let mut app = AppState::new();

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
        println!("{:?}", err);
    }

    Ok(())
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
