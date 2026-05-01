use clap::{Parser, Subcommand};
use std::path::PathBuf;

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
    Setup,
    Doctor,
    Config(ConfigArgs),
    Fields(FieldsArgs),
}

#[derive(Debug, clap::Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: ConfigCommands,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommands {
    Schema,
}

#[derive(Debug, clap::Args)]
pub struct FieldsArgs {
    #[arg(long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: FieldsCommands,
}

#[derive(Debug, Subcommand)]
pub enum FieldsCommands {
    List,
    Refresh,
}
