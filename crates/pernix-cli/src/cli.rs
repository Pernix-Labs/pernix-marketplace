//! clap derive tree (DC2). Task 6 fills the groups with their subcommands.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "pernix", disable_version_flag = true)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Debug, Args)]
pub struct Global {
    /// Print the daemon's JSON body unchanged.
    #[arg(long, global = true)]
    pub json: bool,
    /// Data dir (default `~/.pernix`).
    #[arg(long, global = true)]
    pub data_dir: Option<PathBuf>,
    /// Request timeout in seconds.
    #[arg(long, global = true, default_value_t = 30)]
    pub timeout: u64,
    /// Idempotency key base for mutating forms (DC10).
    #[arg(long, global = true)]
    pub key: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    Item,
    Thread,
    Doc,
    Review,
    Qa,
    Pr,
    Repo,
    Logins,
    Session,
    Orca,
    System,
    Daemon,
    Open,
    Render,
}
