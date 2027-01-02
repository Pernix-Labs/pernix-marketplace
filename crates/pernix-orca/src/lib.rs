//! Pernix client for the Orca runtime: the read side (P4), the doorbell send (`bell`),
//! `terminal.focus` and `terminal.close` (`focus`), the terminals and the folder entry of Help (`help`).
//! Synchronous; the caller owns the thread.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

pub mod bell;
// Public for the doorbell `Cli` (watch-doorbell DB1); consumers read through `Reader` (R5.6).
pub mod cli;
// Public for the fake runtime, recorder and tests only.
#[cfg(any(feature = "fake", feature = "record"))]
pub mod client;
#[cfg(not(any(feature = "fake", feature = "record")))]
mod client;
#[cfg(any(feature = "fake", feature = "record"))]
pub mod discovery;
#[cfg(not(any(feature = "fake", feature = "record")))]
mod discovery;
mod error;
#[cfg(feature = "fake")]
pub mod fake;
mod focus;
pub mod help;
mod json;
pub mod method;
mod permission;
mod reader;
pub mod route;
mod schedule;
mod schema;
pub mod snapshot;
mod transport;

/// The `orca` CLI from `PATH` and `HOME` the way the reader finds it, for the CLI writer (D7).
pub use cli::resolve as resolve_cli;
pub use error::{ErrorKind, JsonType, ProtocolReason, ReadError, RowDrop};
pub use focus::{CLOSE, FOCUS, Focus};
pub use method::{Method, NotAllowed};
pub use permission::{Permission, agent_permission};
pub use reader::{Reader, Stats, Tick};
pub use route::{OrcaState, Reason};
pub use snapshot::{
    Agent, AgentModels, BlockedSource, Catalog, CatalogMiss, CatalogModel, Inbox, InstalledAgent,
    Message, Partial, Path, Project, Repo, Run, Section, Sections, Snapshot, Status, Terminal,
    WaitKind, Worker, Worktree, wait_kind,
};

/// Reader configuration. Tests always build it explicitly.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Else `ORCA_USER_DATA_PATH`, else the platform default (R1.1).
    pub user_data_dir: Option<PathBuf>,
    /// Else `PATH` scan, else the macOS app paths (R5.2).
    pub orca_cli: Option<PathBuf>,
    /// Fixed CLI child env (R5.9). The reader sets `ORCA_USER_DATA_PATH` to the dir it resolved.
    pub cli_env: CliEnv,
    pub timeouts: Timeouts,
}

impl Config {
    /// Reads the process env once. Tests never use it.
    pub fn from_env() -> Config {
        Config::from_vars(&|k| std::env::var_os(k))
    }

    /// `from_env` over any env lookup. Empty variables count as unset.
    fn from_vars(var: &dyn Fn(&str) -> Option<OsString>) -> Config {
        const CHILD: &[&str] = if cfg!(windows) {
            &[
                "PATH",
                "APPDATA",
                "LOCALAPPDATA",
                "USERPROFILE",
                "SystemRoot",
                "TEMP",
                "TMP",
            ]
        } else {
            &["PATH", "HOME", "TMPDIR"]
        };
        let get = |k: &str| var(k).filter(|v| !v.is_empty());
        let cli_env = CHILD
            .iter()
            .filter_map(|&k| Some((OsString::from(k), get(k)?)))
            .collect();
        let user_data_dir = discovery::user_data_dir(None, discovery::Os::CURRENT, &get).ok();
        Config {
            user_data_dir,
            orca_cli: None,
            cli_env: CliEnv(cli_env),
            timeouts: Timeouts::default(),
        }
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

    #[test]
    fn from_vars_fixed_child_env_and_dir() {
        let vars = |k: &str| -> Option<OsString> {
            match k {
                "PATH" => Some("/bin".into()),
                "HOME" | "APPDATA" | "USERPROFILE" => Some("/h/u".into()),
                "TMPDIR" | "TEMP" => Some("".into()),
                "ORCA_USER_DATA_PATH" => Some("/o".into()),
                "CLAUDE_CONFIG_DIR" => Some("/c".into()),
                _ => None,
            }
        };
        let c = Config::from_vars(&vars);
        assert_eq!(c.user_data_dir.as_deref(), Some(std::path::Path::new("/o")));
        assert_eq!(c.orca_cli, None);
        let names: Vec<_> = c
            .cli_env
            .0
            .iter()
            .map(|(k, _)| k.to_str().unwrap())
            .collect();
        if cfg!(windows) {
            assert_eq!(names, ["PATH", "APPDATA", "USERPROFILE"]);
        } else {
            assert_eq!(names, ["PATH", "HOME"]);
        }
        // Without the override: the platform default under HOME / APPDATA.
        let c = Config::from_vars(&|k| (k != "ORCA_USER_DATA_PATH").then(|| vars(k)).flatten());
        assert!(c.user_data_dir.unwrap().ends_with("orca"));
    }
}
