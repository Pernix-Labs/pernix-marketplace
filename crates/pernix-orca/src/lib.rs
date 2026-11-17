//! Pernix client for the Orca runtime: the read side (P4). Synchronous; the caller owns the thread.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

pub mod cli;
pub mod client;
pub mod discovery;
mod error;
#[cfg(feature = "fake")]
pub mod fake;
mod json;
pub mod method;
mod reader;
pub mod route;
mod schedule;
mod schema;
pub mod snapshot;
mod transport;

pub use error::{ErrorKind, JsonType, ProtocolReason, ReadError};
pub use method::{Method, NotAllowed};
pub use reader::{Reader, Stats, Tick};
pub use route::{OrcaState, Reason};
pub use snapshot::{
    Agent, BlockedSource, Inbox, Message, Partial, Path, Project, Repo, Run, Section, Sections,
    Snapshot, Status, Terminal, Worker, Worktree,
};

/// Reader configuration. Tests always build it explicitly.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Else `ORCA_USER_DATA_PATH`, else the platform default (R1.1).
    pub user_data_dir: Option<PathBuf>,
    /// Else `PATH` scan, else the macOS app paths (R5.2).
    pub orca_cli: Option<PathBuf>,
    /// Fixed CLI child env (R5.9).
    pub cli_env: CliEnv,
    pub timeouts: Timeouts,
}

impl Config {
    /// Reads the process env once. Tests never use it.
    pub fn from_env() -> Config {
        todo!() // task 10
    }
}

/// The complete env of every CLI child (`env_clear` + these).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CliEnv(pub Box<[(OsString, OsString)]>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeouts {
    pub socket: Duration,
    pub worker_list: Duration,
    pub cli: Duration,
}

impl Default for Timeouts {
    fn default() -> Timeouts {
        Timeouts {
            socket: Duration::from_millis(Method::TerminalList.timeout_ms().into()),
            worker_list: Duration::from_millis(Method::WorkerList.timeout_ms().into()),
            cli: Duration::from_secs(15),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_timeouts() {
        let t = Timeouts::default();
        assert_eq!(t.socket, Duration::from_secs(5));
        assert_eq!(t.worker_list, Duration::from_secs(10));
        assert_eq!(t.cli, Duration::from_secs(15));
    }
}
