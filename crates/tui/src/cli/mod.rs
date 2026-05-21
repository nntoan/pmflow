pub mod config;

use self::config::ConfigCommands as LibConfigCommands;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "pmflow",
    version,
    about = "pmflow — project management workflow tool"
)]
pub struct Cli {
    #[arg(long, value_name = "FILE", global = true)]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    Setup(SetupArgs),
    Doctor,
    Config(ConfigArgs),
    Fields(FieldsArgs),
}

#[derive(Debug, clap::Args)]
pub struct SetupArgs {
    #[command(subcommand)]
    pub target: Option<SetupTarget>,
}

#[derive(Debug, Subcommand)]
pub enum SetupTarget {
    Bitbucket {
        #[arg(long)]
        clear: bool,
    },
}

#[derive(Debug, clap::Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: LibConfigCommands,
}

#[derive(Debug, clap::Args)]
pub struct FieldsArgs {
    #[command(subcommand)]
    pub command: FieldsCommands,
}

#[derive(Debug, Subcommand)]
pub enum FieldsCommands {
    List,
    Refresh,
}
