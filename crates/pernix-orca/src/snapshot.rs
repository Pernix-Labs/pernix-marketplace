//! Typed rows and the immutable snapshot (R7, design "Snapshot").

use std::fmt;
use std::ops::BitOr;
use std::sync::Arc;

/// How a section was last read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Socket,
    Cli,
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Path::Socket => "socket",
            Path::Cli => "cli",
        })
    }
}

/// A list Orca reported as incomplete (R4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partial {
    pub shown: u32,
    pub total: Option<u32>,
    pub omitted_hosts: u32,
}

/// Bitset of snapshot sections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sections(u16);

impl Sections {
    pub const EMPTY: Sections = Sections(0);
    pub const STATUS: Sections = Sections(1);
    pub const TERMINALS: Sections = Sections(1 << 1);
    pub const INBOX: Sections = Sections(1 << 2);
    pub const WORKTREES: Sections = Sections(1 << 3);
    pub const AGENTS: Sections = Sections(1 << 4);
    pub const WORKERS: Sections = Sections(1 << 5);
    pub const RUNS: Sections = Sections(1 << 6);
    pub const REPOS: Sections = Sections(1 << 7);
    pub const PROJECTS: Sections = Sections(1 << 8);
    pub const ALL: Sections = Sections((1 << 9) - 1);

    pub fn contains(self, other: Sections) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, other: Sections) {
        self.0 |= other.0;
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for Sections {
    type Output = Sections;
    fn bitor(self, rhs: Sections) -> Sections {
        Sections(self.0 | rhs.0)
    }
}

/// One section: rows from the last good read, when and how they were read.
#[derive(Debug)]
pub struct Section<T: ?Sized> {
    pub rows: Arc<T>,
    /// Caller clock (`now_ms`) of the last good read; `None` = never read.
    pub read_at: Option<u64>,
    pub path: Path,
    pub partial: Option<Partial>,
    /// Sorted kept-field row hashes of `rows` (DD3).
    pub(crate) hashes: Box<[u64]>,
}

// Manual: a derive would require `T: Clone`, but cloning only bumps the `Arc`.
impl<T: ?Sized> Clone for Section<T> {
    fn clone(&self) -> Section<T> {
        Section {
            rows: Arc::clone(&self.rows),
            read_at: self.read_at,
            path: self.path,
            partial: self.partial,
            hashes: self.hashes.clone(),
        }
    }
}

impl<T: ?Sized> Section<T> {
    fn new(rows: Arc<T>) -> Section<T> {
        Section {
            rows,
            read_at: None,
            path: Path::Socket,
            partial: None,
            hashes: Box::new([]),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub app_version: Box<str>,
    pub runtime_id: Box<str>,
    pub protocol: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub id: Box<str>,
    pub name: Box<str>,
    pub path: Box<str>,
    pub kind: Option<Box<str>>,
    pub remote: Option<Box<str>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: Box<str>,
    pub name: Box<str>,
    pub repo_ids: Box<[Box<str>]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worktree {
    pub id: Box<str>,
    pub repo_id: Box<str>,
    pub path: Box<str>,
    pub branch: Option<Box<str>>,
    pub parent: Option<Box<str>>,
    pub main: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub handle: Box<str>,
    pub tab_id: Box<str>,
    pub leaf_id: Box<str>,
    /// `tabId:leafId`.
    pub pane_key: Box<str>,
    pub pty_id: Option<Box<str>>,
    pub recorded_pane_key: Option<Box<str>>,
    pub worktree_id: Box<str>,
    pub agent_identity: Option<Box<str>>,
    pub connected: bool,
    pub writable: bool,
    pub orphaned: bool,
    /// Orca wall-clock ms.
    pub last_output_at: Option<i64>,
}

/// Where an agent's blocked flag came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockedSource {
    /// `worktree.ps` `agentWait` non-null.
    AgentWait,
    /// `programStatus.kind == "permission"`.
    Permission,
    /// `terminal.show` `agentWait`.
    Show,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub worktree_id: Box<str>,
    pub pane_key: Box<str>,
    pub parent_pane_key: Option<Box<str>>,
    pub state: Box<str>,
    pub agent_type: Option<Box<str>>,
    pub blocked: Option<bool>,
    pub blocked_source: Option<BlockedSource>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worker {
    pub dispatch_id: Box<str>,
    pub task_id: Option<Box<str>>,
    pub run_id: Option<Box<str>>,
    pub terminal_handle: Option<Box<str>>,
    pub terminal_state: Option<Box<str>>,
    pub dispatch_status: Option<Box<str>>,
    pub worktree_id: Option<Box<str>>,
    pub liveness: Option<Box<str>>,
    pub liveness_source: Option<Box<str>>,
    pub observed_at: Option<i64>,
    pub outcome: Option<Box<str>>,
    pub requires_action: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: Box<str>,
    pub coordinator_handle: Option<Box<str>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inbox {
    /// Newest message `sequence` (T1 gate).
    pub newest: Option<i64>,
    pub rows: Box<[Message]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: Box<str>,
    pub sequence: i64,
    pub kind: Box<str>,
    pub from: Option<Box<str>>,
    pub to: Option<Box<str>>,
    pub run_id: Option<Box<str>>,
}

/// Immutable view of every section. Clones share the `Arc`ed rows (R7.2).
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub status: Section<Status>,
    pub terminals: Section<[Terminal]>,
    pub inbox: Section<Inbox>,
    pub worktrees: Section<[Worktree]>,
    pub agents: Section<[Agent]>,
    pub workers: Section<[Worker]>,
    pub runs: Section<[Run]>,
    pub repos: Section<[Repo]>,
    pub projects: Section<[Project]>,
}

impl Snapshot {
    /// Every section empty and never read.
    pub fn empty() -> Snapshot {
        Snapshot {
            status: Section::new(Arc::new(Status::default())),
            terminals: Section::new(Arc::new([])),
            inbox: Section::new(Arc::new(Inbox::default())),
            worktrees: Section::new(Arc::new([])),
            agents: Section::new(Arc::new([])),
            workers: Section::new(Arc::new([])),
            runs: Section::new(Arc::new([])),
            repos: Section::new(Arc::new([])),
            projects: Section::new(Arc::new([])),
        }
    }

    /// Per section: its bit, path and age in ms at `now_ms` (`None` = never read). No allocation.
    pub fn ages(&self, now_ms: u64) -> [(Sections, Path, Option<u64>); 9] {
        let age = |read_at: Option<u64>| read_at.map(|t| now_ms.saturating_sub(t));
        [
            (Sections::STATUS, self.status.path, age(self.status.read_at)),
            (
                Sections::TERMINALS,
                self.terminals.path,
                age(self.terminals.read_at),
            ),
            (Sections::INBOX, self.inbox.path, age(self.inbox.read_at)),
            (
                Sections::WORKTREES,
                self.worktrees.path,
                age(self.worktrees.read_at),
            ),
            (Sections::AGENTS, self.agents.path, age(self.agents.read_at)),
            (
                Sections::WORKERS,
                self.workers.path,
                age(self.workers.read_at),
            ),
            (Sections::RUNS, self.runs.path, age(self.runs.read_at)),
            (Sections::REPOS, self.repos.path, age(self.repos.read_at)),
            (
                Sections::PROJECTS,
                self.projects.path,
                age(self.projects.read_at),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_bitset() {
        let mut s = Sections::EMPTY;
        assert!(s.is_empty());
        s.insert(Sections::RUNS);
        assert!(s.contains(Sections::RUNS));
        assert!(!s.contains(Sections::RUNS | Sections::REPOS));
        assert!(Sections::ALL.contains(Sections::PROJECTS | Sections::STATUS));
        assert!(!Sections::ALL.contains(Sections(1 << 9)));
    }

    #[test]
    fn empty_snapshot_has_no_rows_and_no_ages() {
        let s = Snapshot::empty();
        assert!(s.terminals.rows.is_empty() && s.projects.rows.is_empty());
        assert!(s.terminals.hashes.is_empty());
        let ages = s.ages(1_000);
        assert!(
            ages.iter()
                .all(|(_, p, a)| *p == Path::Socket && a.is_none())
        );
        let mut all = Sections::EMPTY;
        for (bit, _, _) in ages {
            assert!(!all.contains(bit));
            all.insert(bit);
        }
        assert_eq!(all, Sections::ALL);
    }

    #[test]
    fn ages_measure_from_read_at_and_saturate() {
        let mut s = Snapshot::empty();
        s.runs.read_at = Some(400);
        s.runs.path = Path::Cli;
        s.repos.read_at = Some(2_000);
        let ages = s.ages(1_000);
        assert_eq!(ages[6], (Sections::RUNS, Path::Cli, Some(600)));
        assert_eq!(ages[7], (Sections::REPOS, Path::Socket, Some(0)));
    }

    #[test]
    fn clone_shares_rows() {
        let s = Snapshot::empty();
        let t = s.clone();
        assert!(Arc::ptr_eq(&s.terminals.rows, &t.terminals.rows));
    }
}
