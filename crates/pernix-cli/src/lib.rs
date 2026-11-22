//! `pernix` CLI (P6): one short-lived blocking process per call (design "Overview").
//! `main.rs` keeps the `--version` fast path and hands everything else to [`run`].

pub mod build;
pub mod cli;
pub mod conn;
pub mod exit;
pub mod forms;
pub mod http;
pub mod login;
pub mod media;
pub mod out;
pub mod run;
pub mod spawn;

use std::ffi::OsString;
use std::io::Write;

/// Process environment the CLI reads, read once; tests pass their own.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub home: Option<OsString>,
    pub userprofile: Option<OsString>,
    pub path: Option<OsString>,
    pub orca_terminal_handle: Option<OsString>,
    pub orca_pane_key: Option<OsString>,
    pub orca_worktree_id: Option<OsString>,
    pub pernix_agent: Option<OsString>,
    pub pernix_model: Option<OsString>,
}

impl Env {
    pub fn from_os() -> Env {
        let var = std::env::var_os;
        Env {
            home: var("HOME"),
            userprofile: var("USERPROFILE"),
            path: var("PATH"),
            orca_terminal_handle: var("ORCA_TERMINAL_HANDLE"),
            orca_pane_key: var("ORCA_PANE_KEY"),
            orca_worktree_id: var("ORCA_WORKTREE_ID"),
            pernix_agent: var("PERNIX_AGENT"),
            pernix_model: var("PERNIX_MODEL"),
        }
    }
}

/// Parses `args` (argv incl. program name), runs the call, returns the exit code.
pub fn run<I>(args: I, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = OsString>,
{
    let _ = (args.into_iter(), env, out, err);
    todo!("task 7")
}
