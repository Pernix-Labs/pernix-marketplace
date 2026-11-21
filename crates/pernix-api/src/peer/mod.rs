//! CLI peer classification by process ancestry, fail closed (DE6, R4.7-R4.11).
//!
//! Residual risk (R4.11): a process that detaches from its terminal (double fork + `setsid`,
//! env cleared) or that another service starts outside its chain passes as `Outside`.
//! Verification guards mistakes, not a same-user impersonator.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 7"
)]

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use pernix_engine::verify::TermIndex;
use pernix_model::Handle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Os;
#[cfg(target_os = "macos")]
pub use macos::Os;
#[cfg(windows)]
pub use windows::Os;

/// Ancestry walk cap.
pub const MAX_HOPS: u32 = 64;
/// The env var that marks an Orca terminal.
pub const ORCA_ENV: &str = "ORCA_TERMINAL_HANDLE";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub basename: Box<str>,
    pub path: Option<Box<str>>,
}

/// Process table reads, no spawn. Scripted in unit tests.
pub trait ProcInfo {
    fn uid(&self, pid: u32) -> io::Result<u32>;
    fn parent(&self, pid: u32) -> io::Result<Option<u32>>;
    /// `ORCA_TERMINAL_HANDLE` value when set.
    fn orca_env(&self, pid: u32) -> io::Result<Option<Box<str>>>;
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>>;
    fn image(&self, pid: u32) -> io::Result<Image>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrcaHint<'a> {
    pub install_dir: Option<&'a Path>,
    /// Any `OrcaState` except `Unavailable { DiscoveryMissing | DiscoveryInvalid }`.
    pub running: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerClass {
    /// `Human` + `cli-human`.
    Outside,
    /// `NotVerified(InOrcaTerminalWithoutClaim)`; `handle` when it is in `TermIndex`.
    Inside { handle: Option<Handle> },
    /// `NotVerified(PeerUnknown)`.
    Unknown,
}

/// Peer, walk (boundary at a foreign or unreadable uid), session leader, else `Outside`.
pub fn classify(
    pid: u32,
    me: u32,
    procs: &dyn ProcInfo,
    hint: &OrcaHint<'_>,
    terms: &TermIndex,
) -> PeerClass {
    todo!()
}

/// Orca install dir, first hit wins: flag, walk up from the `orca` CLI (`orca_cli`, else a
/// `PATH` scan), known per-user / machine paths holding the Orca executable.
pub fn install_dir(
    flag: Option<&Path>,
    orca_cli: Option<&Path>,
    path_var: Option<&OsStr>,
    known: &[PathBuf],
) -> Option<PathBuf> {
    todo!()
}
