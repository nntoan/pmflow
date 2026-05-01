mod cli;
mod doctor;
mod setup;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands, ConfigCommands};

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => {
            println!("TUI not yet implemented (T29)");
            Ok(())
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

fn home_dir() -> Result<std::path::PathBuf> {
    std::env::var("HOME")
        .map(std::path::PathBuf::from)
        .or_else(|_| {
            dirs::home_dir().ok_or_else(|| anyhow::anyhow!("cannot determine home directory"))
        })
}
