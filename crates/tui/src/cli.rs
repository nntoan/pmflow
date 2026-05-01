//! CLI argument structures for the `pmflow` binary.
//!
//! NOTE: This module is used before TUI initialisation; `println!` is safe here.

use clap::{Parser, Subcommand};

/// pmflow — project management workflow tool
#[derive(Debug, Parser)]
#[command(
    name = "pmflow",
    version,
    about = "pmflow — project management workflow tool"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Interactive setup wizard: credentials → keyring, config → ~/.config/pmflow/local.yaml
    Setup,
    /// Run diagnostics and print a health-check table
    Doctor,
    /// Config-related subcommands
    Config(ConfigArgs),
}

#[derive(Debug, clap::Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: ConfigCommands,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommands {
    /// Print the JSON Schema for pmflow.yaml
    Schema,
}
