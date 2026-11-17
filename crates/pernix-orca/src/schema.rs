//! Static per-method shapes: check+hash pass and build pass (DD3, DD10). Task 4 fills the bodies.
#![allow(dead_code, unused_variables)] // stub: task 4 implements, task 10 uses

use crate::error::ReadError;
use crate::method::Method;
use crate::snapshot::{
    Agent, Inbox, Partial, Path, Project, Repo, Run, Sections, Snapshot, Status, Terminal, Worker,
    Worktree,
};

/// Reused hash buffers, one per section a method fills (`worktree.ps` fills two).
#[derive(Debug, Default)]
pub struct Scratch {
    pub a: Vec<u64>,
    pub b: Vec<u64>,
}

/// Result of pass 1 over one read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Sections whose sorted row hashes differ from `snap` (empty = unchanged).
    pub changed: Sections,
    /// Rows dropped for row-level drift (R4.2).
    pub dropped: u32,
    pub partial: Option<Partial>,
}

/// Owned rows from pass 2, for changed sections only.
#[derive(Debug)]
pub enum Built {
    Status(Status),
    /// CLI `orca status --json` (DD8).
    CliStatus {
        reachable: bool,
        runtime_id: Option<Box<str>>,
        app_version: Option<Box<str>>,
    },
    Terminals(Box<[Terminal]>),
    Inbox(Inbox),
    Ps {
        worktrees: Box<[Worktree]>,
        agents: Box<[Agent]>,
    },
    /// `terminal.show`: `agentWait` non-null, or `None` when absent.
    Show {
        blocked: Option<bool>,
    },
    Workers(Box<[Worker]>),
    Runs(Box<[Run]>),
    Repos(Box<[Repo]>),
    Projects(Box<[Project]>),
}

/// Pass 1: types, row drops, caps, kept-field hashes into `scratch`, compare with `snap`.
/// Allocates nothing on success (R9.1).
pub fn check(
    method: Method,
    path: Path,
    result: &[u8],
    scratch: &mut Scratch,
    snap: &Snapshot,
) -> Result<Check, ReadError> {
    todo!()
}

/// Pass 2: owned rows for `method`.
pub fn build(method: Method, path: Path, result: &[u8]) -> Result<Built, ReadError> {
    todo!()
}
