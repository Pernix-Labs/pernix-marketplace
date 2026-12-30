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
    /// `truncated: true`, or a page cap (workers).
    pub truncated: bool,
    /// `hostScope.omittedHostIds`: hosts Orca left out. For `terminal.list` it did not query their
    /// terminals; for `worktree.ps` they have no rows.
    pub omitted_hosts: u32,
}

impl Partial {
    /// Orca cut the rows short (R4.5). Omitted hosts alone are not a cut list
    /// (human ruling 2026-12-04 O2).
    pub fn cut(&self) -> bool {
        self.truncated || self.total.is_some_and(|t| t > self.shown)
    }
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
    pub const CATALOG: Sections = Sections(1 << 9);
    pub const ALL: Sections = Sections((1 << 10) - 1);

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

/// One section: rows from the last good read that changed it, when and how they were read.
#[derive(Debug)]
pub struct Section<T: ?Sized> {
    pub rows: Arc<T>,
    /// Caller clock (`now_ms`) of the read these rows came from; `None` = never read.
    /// Freshness of unchanged sections is `Reader::ages`.
    pub read_at: Option<u64>,
    pub path: Path,
    pub partial: Option<Partial>,
    /// Sorted kept-field row hashes of `rows` (DD3).
    pub(crate) hashes: Arc<[u64]>,
}

// Manual: a derive would require `T: Clone`, but cloning only bumps the `Arc`.
impl<T: ?Sized> Clone for Section<T> {
    fn clone(&self) -> Section<T> {
        Section {
            rows: Arc::clone(&self.rows),
            read_at: self.read_at,
            path: self.path,
            partial: self.partial,
            hashes: Arc::clone(&self.hashes),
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
            hashes: Arc::new([]),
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
    /// Orca's `incarnationId` of the row's terminal process (absent in older Orca).
    pub incarnation: Option<Box<str>>,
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
    /// Terminal handle of the agent (`address`), absent in older Orca.
    pub address: Option<Box<str>>,
    /// Orca wall-clock ms when `state` last changed (`stateStartedAt`).
    pub state_started_at: Option<i64>,
    /// The agent's last message (`lastAssistantMessage`), cut by Orca at 8000 characters.
    pub last_assistant_message: Option<Box<str>>,
    /// `programStatus.kind`, e.g. `permission`.
    pub program_kind: Option<Box<str>>,
    /// `programStatus.message`, e.g. `approve Bash: …`.
    pub program_message: Option<Box<str>>,
    /// `agentWait.source`: `prompt-text`, `title` or `hook`.
    pub wait_source: Option<Box<str>>,
    /// `agentWait.reason`, Orca's reason code.
    pub wait_reason: Option<Box<str>>,
    /// `agentWait.since`, Orca wall-clock ms when the wait began.
    pub wait_since: Option<i64>,
}

/// What a waiting agent asks of the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitKind {
    Trust,
    Permission,
    SignIn,
    Other,
}

/// Maps an Orca wait to its kind (D4). `permission` is `programStatus.kind == "permission"`.
/// A code outside the table is `Other` unless the permission state says otherwise.
pub fn wait_kind(source: Option<&str>, reason: Option<&str>, permission: bool) -> WaitKind {
    match reason {
        Some(r) if r.ends_with("-trust-workspace") => WaitKind::Trust,
        Some("agent-sign-in-prompt") => WaitKind::SignIn,
        Some("agent-approval-prompt") => WaitKind::Permission,
        Some(r) if r.ends_with("-interactive-prompt") => WaitKind::Permission,
        _ if permission || matches!(source, Some("hook" | "title")) => WaitKind::Permission,
        _ => WaitKind::Other,
    }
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
    /// `incarnationId` of the worker's terminal process ([`Terminal::incarnation`]): it stays when
    /// an Orca restart gives the terminal a new handle.
    pub incarnation: Option<Box<str>>,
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
    pub subject: Option<Box<str>>,
    pub read: Option<bool>,
}

/// One enabled agent of `preflight.installedAgents` (R12.1). Socket rows carry no `name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledAgent {
    /// `[a-z0-9-]{1,24}` (`AgentName`).
    pub id: Box<str>,
    pub name: Option<Box<str>>,
    pub is_default: bool,
}

/// One model of an agent's catalog (R12.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogModel {
    /// `[a-z0-9.-]{1,32}` (old `ModelName` shape): the `worker-start --model` value.
    pub id: Box<str>,
    pub label: Option<Box<str>>,
    pub is_default: bool,
    /// Orca's effort `value` strings in Orca order, 1-16 ASCII bytes, unmapped (R-3b).
    pub efforts: Box<[Box<str>]>,
}

/// Why an agent has no catalog this round (design D22).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogMiss {
    /// Orca answered with an error (`ErrorKind::Remote`), e.g. `savedOnly` not supported.
    Refused { code: Box<str>, message: Box<str> },
    /// Unknown answer shape (`Shape` or `Protocol`).
    Shape,
    /// `complete: false`, `listingInProgress: true` or `origin: "unknown"` (probe F6).
    Incomplete,
    /// Connect, timeout or discovery failure.
    Unreachable,
}

/// One installed agent's catalog. `miss` set: this round's read failed and `models` are the last
/// good round's (empty if none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentModels {
    pub agent: Box<str>,
    pub models: Box<[CatalogModel]>,
    pub miss: Option<CatalogMiss>,
}

/// Installed agents (Orca order) and one catalog entry per agent read, in the same order.
/// A read list with no agents is `agents` empty with `read_at` set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub agents: Box<[InstalledAgent]>,
    pub models: Box<[AgentModels]>,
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
    pub catalog: Section<Catalog>,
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
            catalog: Section::new(Arc::new(Catalog::default())),
        }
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
        assert!(Sections::ALL.contains(Sections::CATALOG));
        assert!(!Sections::ALL.contains(Sections(1 << 10)));
    }

    #[test]
    fn empty_snapshot_has_no_rows() {
        let s = Snapshot::empty();
        assert!(s.terminals.rows.is_empty() && s.projects.rows.is_empty());
        assert!(s.terminals.hashes.is_empty() && s.terminals.read_at.is_none());
    }

    #[test]
    fn clone_shares_rows() {
        let s = Snapshot::empty();
        let t = s.clone();
        assert!(Arc::ptr_eq(&s.terminals.rows, &t.terminals.rows));
        assert!(Arc::ptr_eq(&s.terminals.hashes, &t.terminals.hashes));
    }
}
