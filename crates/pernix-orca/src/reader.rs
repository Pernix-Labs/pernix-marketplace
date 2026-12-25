//! `Reader`: ties schedule, routes, client, CLI and schemas into `tick` (design "Tick flow").

use std::hash::{DefaultHasher, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use crate::cli::Cli;
use crate::client::{self, Client, Param};
use crate::discovery::{self, Os};
use crate::error::{ErrorKind, ReadError, RowDrop};
use crate::json::MAX_ROWS;
use crate::method::{Method, Tier};
use crate::route::{self, OrcaState, Reason, Route};
use crate::schedule::{self, Due, Schedule};
use crate::schema::{self, Built, Check, Scratch, key_hash};
use crate::snapshot::{
    Agent, AgentModels, BlockedSource, CatalogMiss, CatalogModel, Partial, Path, Run, Section,
    Sections, Snapshot, Status, Terminal, Worker,
};
use crate::{CliEnv, Config, Timeouts};

/// Outcome of one tick (R7.1, R8.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub changed: Sections,
    pub state_changed: bool,
}

/// Reader counters, read by tests and fixture recording. Indexed by `Method::index()`.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub cli_spawns: u64,
    pub cli_wall_ms_total: u64,
    /// Wall ms of the last CLI read per method.
    pub cli_last: [Option<u32>; Method::COUNT],
    /// Rows dropped for row-level drift per method (R4.2).
    pub dropped: [u64; Method::COUNT],
    /// First row drop per method, for the caller's log (R4.2).
    pub first_drop: [Option<RowDrop>; Method::COUNT],
    /// Failed socket recent `workerList` reads, each skipped (R6.3).
    pub recent_failed: u64,
    /// Reason of the last recent read while recent reads fail; `None` after a good one.
    pub recent_failing: Option<Reason>,
}

impl Stats {
    fn drop(&mut self, m: Method, c: &Check) {
        let i = m.index();
        self.dropped[i] += u64::from(c.dropped);
        self.first_drop[i] = self.first_drop[i].or(c.first_drop);
    }
}

/// Page caps (design "Tick flow" step 4).
const MAX_PAGES: u32 = 20;
/// Initial capacity of the reused hash and show buffers (DD4).
const ROWS_HINT: usize = 1024;
const SHOWS_HINT: usize = 64;
const CURSOR_CAP: usize = 1024;
/// Catalog calls per round: agents of the latest installed list, at most this many (C13).
const MAX_AGENTS: usize = 16;

/// One agent's catalog read this round.
enum CatalogGot {
    /// Same answer (or same miss) as last round.
    Same,
    Models(Box<[CatalogModel]>),
    Miss(CatalogMiss),
}

/// D22 cause of a failed catalog read.
fn miss_of(kind: ErrorKind) -> CatalogMiss {
    match kind {
        ErrorKind::Remote { code, message } => CatalogMiss::Refused { code, message },
        ErrorKind::Connect(_) | ErrorKind::Timeout | ErrorKind::Discovery(_) => {
            CatalogMiss::Unreachable
        }
        _ => CatalogMiss::Shape,
    }
}

/// Round signature of a miss (an answer's is its row hashes in Orca order).
fn miss_sig(m: &CatalogMiss) -> u64 {
    let mut h = DefaultHasher::new();
    match m {
        CatalogMiss::Refused { code, message } => {
            h.write_u8(1);
            h.write(code.as_bytes());
            h.write_u8(0xff);
            h.write(message.as_bytes());
        }
        CatalogMiss::Shape => h.write_u8(2),
        CatalogMiss::Incomplete => h.write_u8(3),
        CatalogMiss::Unreachable => h.write_u8(4),
    }
    h.finish()
}

/// `terminal.show` gate state for one agent terminal (design "Tick flow" step 3).
#[derive(Clone, Copy, Debug)]
struct ShowEntry {
    handle_hash: u64,
    blocked: Option<bool>,
    /// Caller clock of the last show; `None` = never.
    at: Option<u64>,
    /// `lastOutputAt` and `ps` state hash seen at the last show.
    out: Option<i64>,
    state: u64,
}

/// One paged read in progress. Socket reads finish in one tick; CLI reads take one page per floor slot.
#[derive(Debug, Default)]
struct Paging {
    scratch: Scratch,
    /// Every page's `result` bytes, back to back (`ends` = end offsets), for the build pass.
    pages: Vec<u8>,
    ends: Vec<usize>,
    cursor: Vec<u8>,
    /// Pages read in this pass (0 = fresh).
    n: u32,
    path: Option<Path>,
    /// `workerList` recent rows (page 0 of `pages`) and their count in `scratch.a`; 0 = none.
    recent: usize,
    recent_page: bool,
    /// Socket `workerList`: page number and `ends` index of the first retained page.
    retained: Option<(u32, usize)>,
}

impl Paging {
    fn with_capacity() -> Paging {
        Paging {
            scratch: Scratch {
                a: Vec::with_capacity(ROWS_HINT),
                b: Vec::with_capacity(ROWS_HINT),
            },
            pages: Vec::with_capacity(crate::transport::INITIAL_BUF),
            ends: Vec::with_capacity(MAX_PAGES as usize),
            cursor: Vec::with_capacity(CURSOR_CAP),
            n: 0,
            path: None,
            recent: 0,
            recent_page: false,
            retained: None,
        }
    }

    fn reset(&mut self, path: Path) {
        self.scratch.a.clear();
        self.scratch.b.clear();
        self.pages.clear();
        self.ends.clear();
        self.cursor.clear();
        self.n = 0;
        self.path = Some(path);
        self.recent = 0;
        self.recent_page = false;
        self.retained = None;
    }

    fn page(&self, i: usize) -> &[u8] {
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        &self.pages[start..self.ends[i]]
    }
}

/// Socket and CLI, plus what they need per call.
struct Io {
    client: Client,
    cli: Cli,
    timeouts: Timeouts,
    /// User-data dir could not be resolved: every socket read is `DiscoveryMissing`.
    no_dir: Option<Reason>,
    stats: Stats,
}

struct Got<'a> {
    result: &'a [u8],
    runtime_changed: bool,
    rejected_full: bool,
}

impl Io {
    fn fetch(
        &mut self,
        m: Method,
        path: Path,
        full: bool,
        param: Param<'_>,
    ) -> Result<Got<'_>, ReadError> {
        match path {
            Path::Socket => {
                if let Some(r) = self.no_dir {
                    return Err(ReadError {
                        method: m,
                        path,
                        kind: ErrorKind::Discovery(r),
                    });
                }
                let timeout = if m == Method::WorkerList {
                    self.timeouts.worker_list
                } else {
                    self.timeouts.socket
                };
                let r = self.client.call(m, param, timeout)?;
                Ok(Got {
                    result: r.result,
                    runtime_changed: r.runtime_changed,
                    rejected_full: false,
                })
            }
            Path::Cli => {
                // `status.get` has no CLI twin: `orca status` is the CLI probe shape (DD8).
                let cm = if m == Method::StatusGet {
                    Method::CliStatus
                } else {
                    m
                };
                let cursor = match param {
                    Param::Cursor(c) => Some(c),
                    _ => None,
                };
                let st = &mut self.stats;
                match self.cli.run(cm, full, cursor, self.client.last_token()) {
                    Ok(r) => {
                        st.cli_wall_ms_total += u64::from(r.wall_ms);
                        st.cli_last[m.index()] = Some(r.wall_ms);
                        Ok(Got {
                            result: r.result,
                            runtime_changed: false,
                            rejected_full: r.rejected_full,
                        })
                    }
                    Err(e) => Err(ReadError { method: m, ..e }),
                }
            }
        }
    }
}

/// Section index (`Reader::ages` order) per section bit.
const SECTION_BITS: [Sections; 9] = [
    Sections::STATUS,
    Sections::TERMINALS,
    Sections::INBOX,
    Sections::WORKTREES,
    Sections::AGENTS,
    Sections::WORKERS,
    Sections::RUNS,
    Sections::REPOS,
    Sections::PROJECTS,
];

fn sections_of(m: Method) -> Sections {
    match m {
        Method::StatusGet | Method::CliStatus => Sections::STATUS,
        Method::TerminalList => Sections::TERMINALS,
        Method::Inbox => Sections::INBOX,
        Method::WorktreePs => Sections::WORKTREES | Sections::AGENTS,
        Method::TerminalShow | Method::AgentLaunch => Sections::EMPTY,
        Method::WorkerList => Sections::WORKERS,
        Method::RunList => Sections::RUNS,
        Method::RepoList => Sections::REPOS,
        Method::ProjectList => Sections::PROJECTS,
        Method::AgentsInstalled | Method::ModelCatalog => Sections::CATALOG,
    }
}

/// Path and read time of `m`'s (first) section.
fn section_meta(s: &Snapshot, m: Method) -> (Path, Option<u64>) {
    match m {
        Method::StatusGet | Method::CliStatus | Method::TerminalShow | Method::AgentLaunch => {
            (s.status.path, s.status.read_at)
        }
        Method::TerminalList => (s.terminals.path, s.terminals.read_at),
        Method::Inbox => (s.inbox.path, s.inbox.read_at),
        Method::WorktreePs => (s.worktrees.path, s.worktrees.read_at),
        Method::WorkerList => (s.workers.path, s.workers.read_at),
        Method::RunList => (s.runs.path, s.runs.read_at),
        Method::RepoList => (s.repos.path, s.repos.read_at),
        Method::ProjectList => (s.projects.path, s.projects.read_at),
        Method::AgentsInstalled | Method::ModelCatalog => (s.catalog.path, s.catalog.read_at),
    }
}

fn put<T: ?Sized>(
    sec: &mut Section<T>,
    rows: Arc<T>,
    hashes: &[u64],
    path: Path,
    partial: Option<Partial>,
    now_ms: u64,
) {
    sec.rows = rows;
    sec.hashes = hashes.into();
    sec.read_at = Some(now_ms);
    sec.path = path;
    sec.partial = partial;
}

/// Recent (or retained) rows whose dispatch is not among the rows before: those win (orca-reader R6.3).
fn merge_recent(active: &[Worker], recent: Vec<Worker>) -> Vec<Worker> {
    recent
        .into_iter()
        .filter(|r| !active.iter().any(|a| a.dispatch_id == r.dispatch_id))
        .collect()
}

fn str_hash(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    h.write(s.as_bytes());
    h.finish()
}

/// Blocked flag `terminal.show` gives `a`, or `None` when `ps` already decided it.
fn show_overlay(
    a: &Agent,
    terminals: &[Terminal],
    shows: &[ShowEntry],
) -> Option<(Option<bool>, Option<BlockedSource>)> {
    if !matches!(a.blocked_source, None | Some(BlockedSource::Show)) {
        return None;
    }
    let blocked = terminals
        .iter()
        .find(|t| *t.pane_key == *a.pane_key)
        .and_then(|t| {
            let h = key_hash(t.handle.as_bytes());
            shows.iter().find(|e| e.handle_hash == h)
        })
        .and_then(|e| e.blocked);
    Some((blocked, blocked.map(|_| BlockedSource::Show)))
}

fn is_hot(agents: &[Agent]) -> bool {
    agents
        .iter()
        .any(|a| matches!(&*a.state, "working" | "waiting") || a.blocked == Some(true))
}

/// Connection-level socket failure: the endpoint is gone, not one method (R5.7).
fn socket_down(kind: &ErrorKind) -> bool {
    matches!(kind, ErrorKind::Connect(_) | ErrorKind::Discovery(_))
}

pub struct Reader {
    io: Io,
    sched: Schedule,
    routes: [Route; Method::COUNT],
    errors: [Option<ReadError>; Method::COUNT],
    snapshot: Arc<Snapshot>,
    state: OrcaState,
    scratch: Scratch,
    /// `[workerList, runList]`.
    paging: [Paging; 2],
    /// Holds a CLI pass set aside by a 60 s socket retry (DD4: no buffer allocated per retry).
    spare: Paging,
    /// Sorted `key_hash` of every run id in the runs section (`runList` stop, step 4).
    run_ids: Vec<u64>,
    /// `(id hash, row hash)` per runs section row, in row order (merge on change).
    run_meta: Vec<(u64, u64)>,
    /// Next `runList` read is a full re-read (start, re-probe) that replaces the section.
    runs_full: bool,
    shows: Vec<ShowEntry>,
    /// `(key_hash(agent id), round signature)` per catalog entry, installed-list order.
    cat: Vec<(u64, u64)>,
    /// Last CLI `status` kept-field hash and its `reachable`.
    cli_status: Option<(u64, bool)>,
    /// Unavailable reason and since (R8.1).
    down: Option<(Reason, u64)>,
    last_read: Option<u64>,
    /// Path and time of the last good read per section (`SECTION_BITS` order), changed or not.
    fresh: [(Path, Option<u64>); 9],
    /// Sections changed outside the tier reads this tick (CLI status probe).
    side: Sections,
    derived: bool,
}

impl Reader {
    /// Allocates every reusable buffer (DD4).
    pub fn new(cfg: Config) -> Reader {
        let mut env = cfg.cli_env.0.into_vec();
        let var = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let (dir, no_dir) =
            match discovery::user_data_dir(cfg.user_data_dir.as_deref(), Os::CURRENT, &var) {
                Ok(dir) => (dir, None),
                Err(r) => (PathBuf::new(), Some(r)),
            };
        // The CLI child reads the same runtime as the socket (R5.9).
        const UDP: &str = "ORCA_USER_DATA_PATH";
        env.retain(|(k, _)| k != UDP);
        if no_dir.is_none() {
            env.push((UDP.into(), dir.clone().into()));
        }
        Reader {
            io: Io {
                client: Client::new(dir),
                cli: Cli::new(cfg.orca_cli, CliEnv(env.into()), cfg.timeouts.cli),
                timeouts: cfg.timeouts,
                no_dir,
                stats: Stats::default(),
            },
            sched: Schedule::new(0),
            routes: std::array::from_fn(|_| Route::new()),
            errors: std::array::from_fn(|_| None),
            snapshot: Arc::new(Snapshot::empty()),
            state: OrcaState::Unavailable {
                reason: Reason::NotRunning,
                since: 0,
                last_good_read: None,
            },
            scratch: Scratch {
                a: Vec::with_capacity(ROWS_HINT),
                b: Vec::with_capacity(ROWS_HINT),
            },
            paging: [Paging::with_capacity(), Paging::with_capacity()],
            spare: Paging::with_capacity(),
            run_ids: Vec::with_capacity(ROWS_HINT),
            run_meta: Vec::with_capacity(ROWS_HINT),
            runs_full: true,
            shows: Vec::with_capacity(SHOWS_HINT),
            cat: Vec::with_capacity(MAX_AGENTS),
            cli_status: None,
            down: None,
            last_read: None,
            fresh: [(Path::Socket, None); 9],
            side: Sections::EMPTY,
            derived: false,
        }
    }

    /// R6.4.
    pub fn set_watched(&mut self, watched: bool) {
        self.sched.set_watched(watched);
    }

    /// Watchdog rung offset (R3.7, R3.8): laddered tiers read `k` rungs slower.
    pub fn set_slow(&mut self, k: u8) {
        self.sched.set_slow(k);
    }

    /// Marks every tier due at the next tick, at most once per 2 s (R6.8).
    pub fn read_now(&mut self, now_ms: u64) {
        self.sched.read_now(now_ms);
    }

    /// Caller-clock ms of the next due read (R6.1).
    pub fn next_due(&self, now_ms: u64) -> u64 {
        self.sched.next_due(now_ms)
    }

    pub fn tick(&mut self, now_ms: u64) -> Tick {
        let routes_before = self.routes.clone();
        for r in &mut self.routes {
            r.expire_off(now_ms);
        }
        let down_before = self.down;
        let partial_before = self.partials();
        self.side = Sections::EMPTY;
        let mut changed = Sections::EMPTY;
        let due = self.sched.due(now_ms);

        if due.contains(Tier::Probe) {
            changed.insert(self.probe(now_ms));
        } else if !due.is_empty() {
            if due.contains(Tier::T0) {
                if due.status_get() {
                    changed.insert(self.read(Method::StatusGet, now_ms));
                }
                changed.insert(self.read(Method::TerminalList, now_ms));
                changed.insert(self.read(Method::Inbox, now_ms));
            }
            // T0 change gate (step 2): `t0_changed` forced T1; a re-probe may have forced the rest.
            let gated = changed.contains(Sections::TERMINALS) || changed.contains(Sections::INBOX);
            let again = if gated && !self.sched.is_unavailable() {
                self.sched.due(now_ms)
            } else {
                Due::default()
            };
            let has = |t: Tier| due.contains(t) || again.contains(t);
            if has(Tier::T1) {
                changed.insert(self.read(Method::WorktreePs, now_ms));
                changed.insert(self.shows(now_ms));
            }
            if has(Tier::T2) {
                changed.insert(self.read_paged(Method::WorkerList, now_ms));
            }
            if has(Tier::T2r) {
                changed.insert(self.read_paged(Method::RunList, now_ms));
            }
            if has(Tier::T2b) {
                changed.insert(self.read(Method::RepoList, now_ms));
                changed.insert(self.read(Method::ProjectList, now_ms));
                changed.insert(self.read(Method::AgentsInstalled, now_ms));
                changed.insert(self.read_models(now_ms));
            }
        }
        changed.insert(self.side);
        // Children actually started this tick; a `CliReply` borrow blocks counting in `fetch`.
        self.io.stats.cli_spawns = self.io.cli.spawns;

        // `derive` allocates: only when an input moved (R9).
        let mut state_changed = false;
        // Terminal, ps and worker rows feed `derive` only through their `partial`.
        let partial = self.partials();
        let inputs_moved = !self.derived
            || self.routes != routes_before
            || self.down != down_before
            || partial != partial_before
            || changed.contains(Sections::STATUS);
        if inputs_moved {
            let none = Partial {
                shown: 0,
                total: None,
                truncated: false,
                omitted_hosts: 0,
            };
            let mut buf = [(Method::TerminalList, none); 3];
            let mut n = 0;
            for (m, p) in [Method::TerminalList, Method::WorktreePs, Method::WorkerList]
                .into_iter()
                .zip(partial)
            {
                // Only cut lists degrade the state; the section keeps every partial (R4.5, R8.4).
                if let Some(p) = p.filter(Partial::cut) {
                    buf[n] = (m, p);
                    n += 1;
                }
            }
            let s = &self.snapshot;
            let status = s.status.read_at.map(|_| &*s.status.rows);
            // Hosts whose terminals Orca did not query; `worktree.ps` omissions are hosts without rows.
            let unread = partial[0].map_or(0, |p| p.omitted_hosts);
            let new = route::derive(
                &self.routes,
                status,
                self.down,
                &buf[..n],
                unread,
                self.last_read,
            );
            state_changed = !self.derived || route::state_changed(&self.state, &new);
            self.state = new;
            self.derived = true;
        }
        Tick {
            changed,
            state_changed,
        }
    }

    /// `partial` of the terminals, worktrees and workers sections, the `derive` inputs they carry.
    fn partials(&self) -> [Option<Partial>; 3] {
        [
            self.snapshot.terminals.partial,
            self.snapshot.worktrees.partial,
            self.snapshot.workers.partial,
        ]
    }

    /// Per section: its bit, path and age in ms of its last good read at `now_ms` (`None` = never
    /// read). Advances on unchanged reads too. No allocation.
    pub fn ages(&self, now_ms: u64) -> [(Sections, Path, Option<u64>); 9] {
        std::array::from_fn(|i| {
            let (path, at) = self.fresh[i];
            (SECTION_BITS[i], path, at.map(|t| now_ms.saturating_sub(t)))
        })
    }

    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    pub fn state(&self) -> &OrcaState {
        &self.state
    }

    /// Unix socket path or pipe name (no NUL) of the current discovery; `None` before one.
    pub fn endpoint_text(&self) -> Option<Box<str>> {
        Some(match &self.io.client.discovery()?.endpoint {
            discovery::Endpoint::Unix(p) => p.to_str()?.into(),
            discovery::Endpoint::Pipe(w) => {
                let w = w.strip_suffix(&[0]).unwrap_or(w);
                String::from_utf16(w).ok()?.into()
            }
        })
    }

    pub fn stats(&self) -> &Stats {
        &self.io.stats
    }

    /// Last failed read of `method`, for logs.
    pub fn last_error(&self, method: Method) -> Option<&ReadError> {
        self.errors[method.index()].as_ref()
    }

    // ---- reads ----

    fn mark_read(&mut self, m: Method, path: Path, now_ms: u64) {
        self.last_read = Some(now_ms);
        for (i, bit) in SECTION_BITS.iter().enumerate() {
            if sections_of(m).contains(*bit) {
                self.fresh[i] = (path, Some(now_ms));
            }
        }
    }

    /// One non-paged method on its routed path (steps 2, 3, 5, 6). Returns the sections it changed.
    fn read(&mut self, m: Method, now_ms: u64) -> Sections {
        if self.sched.is_unavailable() {
            return Sections::EMPTY;
        }
        let r = &self.routes[m.index()];
        let Some(path) = r.next(m, now_ms) else {
            return Sections::EMPTY;
        };
        let full = r.full(m);
        if m == Method::StatusGet && path == Path::Cli {
            let (s, reachable) = self.read_cli_status(now_ms, false);
            // Not running, or the socket was left for transport and the CLI fails too (R8.1).
            // A socket `Shape` with a failed CLI status is a dead route -> `Unsupported` (scenario 8).
            if reachable == Some(false)
                || (reachable.is_none() && self.routes[m.index()].why() != Some(Reason::Shape))
            {
                self.unavailable(Reason::NotRunning, now_ms);
            }
            return s;
        }
        match self.read_on(m, path, full, now_ms) {
            Ok(s) => s,
            Err(e) => {
                self.failed(e, now_ms);
                Sections::EMPTY
            }
        }
    }

    fn read_on(
        &mut self,
        m: Method,
        path: Path,
        full: bool,
        now_ms: u64,
    ) -> Result<Sections, ReadError> {
        let (meta_path, meta_at) = section_meta(&self.snapshot, m);
        let g = self.io.fetch(m, path, full, Param::None)?;
        let (runtime_changed, rejected_full) = (g.runtime_changed, g.rejected_full);
        let res =
            schema::check(m, path, g.result, &mut self.scratch, &self.snapshot).and_then(|c| {
                if c.changed.is_empty() && meta_path == path && meta_at.is_some() {
                    Ok((c, None))
                } else {
                    schema::build(m, path, g.result).map(|b| (c, Some(b)))
                }
            });
        let (c, built) = res?;
        self.ok(m, path, rejected_full, now_ms);
        self.io.stats.drop(m, &c);
        let changed = match built {
            None => Sections::EMPTY,
            Some(b) => self.store(m, path, c, b, now_ms),
        };
        if runtime_changed {
            self.reprobe();
        }
        Ok(changed)
    }

    fn ok(&mut self, m: Method, path: Path, rejected_full: bool, now_ms: u64) {
        let r = &mut self.routes[m.index()];
        match path {
            Path::Socket => r.socket_ok(),
            Path::Cli => {
                r.cli_ok(now_ms);
                if rejected_full {
                    r.rejects_full();
                }
            }
        }
        self.mark_read(m, path, now_ms);
    }

    /// Writes a changed read into the snapshot; T0/T1 side effects (gate, re-probe, hot).
    fn store(&mut self, m: Method, path: Path, c: Check, built: Built, now_ms: u64) -> Sections {
        // Plain copies: holding the old snapshot `Arc` would make `make_mut` deep-clone it.
        let old_status = Arc::clone(&self.snapshot.status.rows);
        let status_read = self.snapshot.status.read_at.is_some();
        // The first inbox read is not a move.
        let old_newest = self
            .snapshot
            .inbox
            .read_at
            .map(|_| self.snapshot.inbox.rows.newest);
        let mut reprobe = false;
        let s = Arc::make_mut(&mut self.snapshot);
        let (a, b) = (&self.scratch.a[..], &self.scratch.b[..]);
        match built {
            Built::Status(st) => {
                reprobe = status_read
                    && (
                        &old_status.app_version,
                        &old_status.runtime_id,
                        old_status.protocol,
                    ) != (&st.app_version, &st.runtime_id, st.protocol);
                put(&mut s.status, Arc::new(st), a, path, None, now_ms);
            }
            Built::Terminals(t) => {
                put(&mut s.terminals, Arc::from(t), a, path, c.partial, now_ms);
                let terms = &s.terminals.rows;
                self.shows.retain(|e| {
                    terms
                        .iter()
                        .any(|t| key_hash(t.handle.as_bytes()) == e.handle_hash)
                });
                self.sched.t0_changed(now_ms, false);
            }
            Built::Inbox(i) => {
                if old_newest.is_some_and(|n| n != i.newest) {
                    self.sched.t0_changed(now_ms, true);
                }
                put(&mut s.inbox, Arc::new(i), a, path, None, now_ms);
            }
            Built::Ps { worktrees, agents } => {
                let mut agents = agents.into_vec();
                for ag in &mut agents {
                    if let Some(o) = show_overlay(ag, &s.terminals.rows, &self.shows) {
                        (ag.blocked, ag.blocked_source) = o;
                    }
                }
                self.sched.set_hot(is_hot(&agents));
                put(
                    &mut s.worktrees,
                    Arc::from(worktrees),
                    a,
                    path,
                    c.partial,
                    now_ms,
                );
                put(&mut s.agents, Arc::from(agents), b, path, None, now_ms);
            }
            Built::Repos(r) => put(&mut s.repos, Arc::from(r), a, path, None, now_ms),
            Built::Projects(p) => put(&mut s.projects, Arc::from(p), a, path, None, now_ms),
            // Catalogs follow in `read_models`, which drops entries of agents no longer listed.
            Built::Installed(agents) => {
                Arc::make_mut(&mut s.catalog.rows).agents = agents;
                s.catalog.hashes = a.into();
                s.catalog.read_at = Some(now_ms);
                s.catalog.path = path;
            }
            // Paged, CLI status and catalog results are stored by their own readers.
            Built::Workers(_)
            | Built::Runs(_)
            | Built::Show
            | Built::CliStatus { .. }
            | Built::Models(_) => {}
        }
        if reprobe {
            self.reprobe();
        }
        sections_of(m)
    }

    /// `orca status --json`: hash-gated, built only on change (R9.2). `probe` = the Unavailable probe
    /// (backoff cadence, not the floor, DD8). Returns changed sections and `reachable` (`None` = failed).
    fn read_cli_status(&mut self, now_ms: u64, probe: bool) -> (Sections, Option<bool>) {
        let m = Method::StatusGet;
        let res = self
            .io
            .fetch(m, Path::Cli, false, Param::None)
            .and_then(|g| {
                let c = schema::check(
                    Method::CliStatus,
                    Path::Cli,
                    g.result,
                    &mut self.scratch,
                    &self.snapshot,
                )?;
                match self.cli_status {
                    Some((h, reachable)) if h == c.hash => Ok((c.hash, reachable, None)),
                    _ => {
                        let b = schema::build(Method::CliStatus, Path::Cli, g.result)?;
                        let reachable = matches!(
                            b,
                            Built::CliStatus {
                                reachable: true,
                                ..
                            }
                        );
                        Ok((c.hash, reachable, Some(b)))
                    }
                }
            });
        let (hash, reachable, built) = match res {
            Ok(x) => x,
            Err(e) if probe => {
                self.errors[Method::CliStatus.index()] = Some(e);
                return (Sections::EMPTY, None);
            }
            Err(e) => {
                self.failed(e, now_ms);
                return (Sections::EMPTY, None);
            }
        };
        self.cli_status = Some((hash, reachable));
        self.routes[m.index()].cli_ok(now_ms);
        if !reachable {
            return (Sections::EMPTY, Some(false));
        }
        self.mark_read(m, Path::Cli, now_ms);
        if built.is_none() && self.snapshot.status.path == Path::Cli {
            return (Sections::EMPTY, Some(true));
        }
        let s = Arc::make_mut(&mut self.snapshot);
        if let Some(Built::CliStatus {
            runtime_id,
            app_version,
            ..
        }) = built
        {
            let old = &s.status.rows;
            let st = Status {
                app_version: app_version.unwrap_or_else(|| old.app_version.clone()),
                runtime_id: runtime_id.unwrap_or_else(|| old.runtime_id.clone()),
                protocol: old.protocol,
            };
            put(
                &mut s.status,
                Arc::new(st),
                &[hash],
                Path::Cli,
                None,
                now_ms,
            );
        } else {
            s.status.path = Path::Cli;
            s.status.read_at = Some(now_ms);
        }
        (Sections::STATUS, Some(true))
    }

    /// While Unavailable: rediscover + `status.get` on the socket, else the CLI probe (step 1, R6.6).
    fn probe(&mut self, now_ms: u64) -> Sections {
        match self.read_on(Method::StatusGet, Path::Socket, false, now_ms) {
            Ok(s) => {
                self.down = None;
                self.sched.probe_ok();
                s
            }
            Err(e) if socket_down(&e.kind) => {
                let reason = e.kind.reason();
                self.errors[Method::StatusGet.index()] = Some(e);
                self.socket_gone(reason, now_ms);
                Sections::EMPTY
            }
            // Orca answered, just not well: up, and the error routes like any other.
            Err(e) => {
                self.down = None;
                self.sched.probe_ok();
                self.failed(e, now_ms);
                Sections::EMPTY
            }
        }
    }

    fn unavailable(&mut self, reason: Reason, now_ms: u64) {
        let since = self.down.map_or(now_ms, |(_, since)| since);
        self.down = Some((reason, since));
        self.sched.probe_failed(now_ms);
    }

    /// Socket endpoint gone after the R1.4 retry (R5.7, DD8): CLI probe only when Orca published an
    /// endpoint; reachable -> every CLI-capable method to `Cli`, else Unavailable.
    fn socket_gone(&mut self, reason: Reason, now_ms: u64) {
        if route::should_probe_cli(reason) {
            let (s, reachable) = self.read_cli_status(now_ms, true);
            self.side.insert(s);
            if reachable == Some(true) {
                for m in Method::ALL {
                    self.routes[m.index()].route_cli(m, Reason::Unreachable, now_ms);
                }
                self.down = None;
                self.sched.probe_ok();
                return;
            }
        }
        self.unavailable(reason, now_ms);
    }

    fn failed(&mut self, e: ReadError, now_ms: u64) {
        let m = e.method;
        let reason = e.kind.reason();
        let r = &mut self.routes[m.index()];
        match e.path {
            // Orca closed (no endpoint): Unavailable whatever the route (R8.1, DD8).
            Path::Socket if socket_down(&e.kind) && !route::should_probe_cli(reason) => {
                self.unavailable(reason, now_ms);
            }
            // Only CLI-capable methods probe the CLI; `terminal.show` just goes off (R8.2).
            Path::Socket
                if socket_down(&e.kind) && m.cli_args().is_some() && r.path() == Path::Socket =>
            {
                self.socket_gone(reason, now_ms);
            }
            Path::Socket => r.socket_failed(m, reason, now_ms),
            Path::Cli => r.cli_failed(reason, now_ms),
        }
        self.errors[m.index()] = Some(e);
    }

    /// R6.7: clear every `Cli` route and `--full` omission, read every method once over the socket.
    fn reprobe(&mut self) {
        for r in &mut self.routes {
            r.reprobe();
        }
        for p in &mut self.paging {
            p.n = 0;
        }
        self.cli_status = None;
        self.runs_full = true;
        self.sched.reprobe();
    }

    /// Gated `terminal.show` per agent terminal (step 3, R6.5); never builds (R9.2).
    fn shows(&mut self, now_ms: u64) -> Sections {
        let m = Method::TerminalShow;
        if self.sched.is_unavailable() || self.routes[m.index()].next(m, now_ms).is_none() {
            return Sections::EMPTY;
        }
        let snap = Arc::clone(&self.snapshot);
        for t in snap.terminals.rows.iter() {
            let Some(agent) = snap.agents.rows.iter().find(|a| a.pane_key == t.pane_key) else {
                continue;
            };
            // Not sendable (R3.4): this terminal only, like a miss; the method stays on.
            if !client::valid_handle(&t.handle) {
                continue;
            }
            let handle_hash = key_hash(t.handle.as_bytes());
            let state = str_hash(&agent.state);
            let i = match self.shows.iter().position(|e| e.handle_hash == handle_hash) {
                Some(i) => i,
                None => {
                    self.shows.push(ShowEntry {
                        handle_hash,
                        blocked: None,
                        at: None,
                        out: None,
                        state,
                    });
                    self.shows.len() - 1
                }
            };
            let e = self.shows[i];
            // Same rule as `show_overlay`: `ps` already decided it.
            let agent_wait = !matches!(agent.blocked_source, None | Some(BlockedSource::Show));
            if !schedule::show_due(
                agent_wait,
                e.out != t.last_output_at,
                e.state != state,
                e.at,
                now_ms,
            ) {
                continue;
            }
            let res = match self
                .io
                .fetch(m, Path::Socket, false, Param::Handle(&t.handle))
            {
                Ok(g) => schema::check(m, Path::Socket, g.result, &mut self.scratch, &snap),
                Err(e) => Err(e),
            };
            let blocked = match res {
                Ok(c) => {
                    self.routes[m.index()].socket_ok();
                    (c.hash == handle_hash).then_some(c.blocked).flatten()
                }
                Err(err) if client::is_miss(&err) => None,
                Err(err) => {
                    self.failed(err, now_ms);
                    break;
                }
            };
            self.shows[i] = ShowEntry {
                handle_hash,
                blocked,
                at: Some(now_ms),
                out: t.last_output_at,
                state,
            };
        }
        let differs = snap.agents.rows.iter().any(|a| {
            show_overlay(a, &snap.terminals.rows, &self.shows)
                .is_some_and(|o| o != (a.blocked, a.blocked_source))
        });
        drop(snap);
        if !differs {
            return Sections::EMPTY;
        }
        let s = Arc::make_mut(&mut self.snapshot);
        let mut agents = s.agents.rows.to_vec();
        for a in &mut agents {
            if let Some((bl, src)) = show_overlay(a, &s.terminals.rows, &self.shows) {
                (a.blocked, a.blocked_source) = (bl, src);
            }
        }
        self.sched.set_hot(is_hot(&agents));
        s.agents.rows = Arc::from(agents);
        Sections::AGENTS
    }

    /// One saved-only `agentSession.modelCatalog` per listed agent (C13, F6). A failed read is that
    /// agent's miss, never a route or state change, except a gone socket. Builds only on change.
    fn read_models(&mut self, now_ms: u64) -> Sections {
        let m = Method::ModelCatalog;
        if self.sched.is_unavailable() {
            return Sections::EMPTY;
        }
        // Off (no CLI path, R8.2): every listed agent misses as `Unreachable` (D22).
        let off = self.routes[m.index()].next(m, now_ms).is_none();
        let snap = Arc::clone(&self.snapshot);
        let listed = &snap.catalog.rows.agents;
        let agents = &listed[..listed.len().min(MAX_AGENTS)];
        let mut got: [Option<CatalogGot>; MAX_AGENTS] = std::array::from_fn(|_| None);
        let mut moved = agents.len() != self.cat.len();
        let (mut down, mut reprobe) = (off, false);
        let mut drops = None;
        for (i, a) in agents.iter().enumerate() {
            let read = if down {
                Err(CatalogMiss::Unreachable)
            } else {
                match self.io.fetch(m, Path::Socket, false, Param::Agent(&a.id)) {
                    Ok(g) => {
                        reprobe |= g.runtime_changed;
                        let res =
                            schema::check(m, Path::Socket, g.result, &mut self.scratch, &snap);
                        match res {
                            Ok(c) => {
                                drops = Some(c);
                                if c.incomplete {
                                    Err(CatalogMiss::Incomplete)
                                } else {
                                    let mut h = DefaultHasher::new();
                                    for x in &self.scratch.a {
                                        h.write_u64(*x);
                                    }
                                    let sig = h.finish();
                                    let key = (key_hash(a.id.as_bytes()), sig);
                                    if self.cat.get(i) == Some(&key) {
                                        Ok((sig, CatalogGot::Same))
                                    } else {
                                        let built = match schema::build(m, Path::Socket, g.result) {
                                            Ok(Built::Models(ms)) => CatalogGot::Models(ms),
                                            _ => CatalogGot::Miss(CatalogMiss::Shape),
                                        };
                                        Ok((sig, built))
                                    }
                                }
                            }
                            Err(e) => {
                                let miss = miss_of(e.kind.clone());
                                self.errors[m.index()] = Some(e);
                                Err(miss)
                            }
                        }
                    }
                    Err(e) => {
                        let miss = miss_of(e.kind.clone());
                        if socket_down(&e.kind) {
                            down = true;
                            self.failed(e, now_ms);
                        } else {
                            // One timeout per tick: the rest miss without waiting it out again.
                            down |= e.kind == ErrorKind::Timeout;
                            self.errors[m.index()] = Some(e);
                        }
                        Err(miss)
                    }
                }
            };
            if let Some(c) = drops.take() {
                self.io.stats.drop(m, &c);
            }
            let (sig, g) = match read {
                Ok(x) => x,
                Err(miss) => (miss_sig(&miss), CatalogGot::Miss(miss)),
            };
            let key = (key_hash(a.id.as_bytes()), sig);
            let g = match self.cat.get_mut(i) {
                Some(k) if *k == key => CatalogGot::Same,
                Some(k) => {
                    *k = key;
                    g
                }
                None => {
                    self.cat.push(key);
                    g
                }
            };
            moved |= !matches!(g, CatalogGot::Same);
            got[i] = Some(g);
        }
        self.cat.truncate(agents.len());
        if reprobe {
            self.reprobe();
        }
        if !moved {
            return Sections::EMPTY;
        }
        let old = &snap.catalog.rows.models;
        let prev = |id: &str| old.iter().find(|e| &*e.agent == id);
        let models: Box<[AgentModels]> = agents
            .iter()
            .zip(got)
            .map(|(a, g)| match g {
                Some(CatalogGot::Models(models)) => AgentModels {
                    agent: a.id.clone(),
                    models,
                    miss: None,
                },
                // Last round's models kept, marked with this round's cause.
                Some(CatalogGot::Miss(miss)) => AgentModels {
                    agent: a.id.clone(),
                    models: prev(&a.id).map(|e| e.models.clone()).unwrap_or_default(),
                    miss: Some(miss),
                },
                _ => prev(&a.id).cloned().unwrap_or_else(|| AgentModels {
                    agent: a.id.clone(),
                    models: Box::default(),
                    miss: Some(CatalogMiss::Unreachable),
                }),
            })
            .collect();
        drop(snap);
        let s = Arc::make_mut(&mut self.snapshot);
        Arc::make_mut(&mut s.catalog.rows).models = models;
        s.catalog.read_at = Some(now_ms);
        Sections::CATALOG
    }

    /// `workerList` / `runList`: pages until done (socket) or one page per CLI slot (step 4).
    fn read_paged(&mut self, m: Method, now_ms: u64) -> Sections {
        if self.sched.is_unavailable() {
            return Sections::EMPTY;
        }
        let i = usize::from(m == Method::RunList);
        let r = &self.routes[m.index()];
        let Some(path) = r.next(m, now_ms) else {
            return Sections::EMPTY;
        };
        let full = r.full(m);
        let (meta_path, meta_at) = section_meta(&self.snapshot, m);
        let p = &mut self.paging[i];
        // 60 s socket retry mid CLI pass: set the pass aside, restored if the socket read fails (R5.3).
        let mut saved = path == Path::Socket && p.n > 0 && p.path == Some(Path::Cli);
        if saved {
            std::mem::swap(p, &mut self.spare);
        }
        if path == Path::Socket || p.n == 0 || p.path != Some(path) {
            p.reset(path);
        }
        // `capped`: the page cap stopped the read with pages still left.
        // Socket `workerList` page 0 is the bounded recent read (orca-reader R3.1, R6.3); active
        // pages follow, then the retained pages. CLI-routed: active only, one page per floor slot
        // (R5.6 budget).
        let first = u32::from(m == Method::WorkerList && path == Path::Socket);
        let (mut recent_drops, mut active_drops) = (0u32, 0u32);
        let capped = loop {
            let p = &mut self.paging[i];
            let recent = first == 1 && p.n == 0;
            let param = if recent {
                Param::Recent
            } else if let Some((r, _)) = p.retained {
                Param::Retained((p.n > r).then_some(&p.cursor[..]))
            } else if p.n == first {
                Param::None
            } else {
                Param::Cursor(&p.cursor)
            };
            let res = match self.io.fetch(m, path, full, param) {
                Ok(g) => {
                    let runtime_changed = g.runtime_changed;
                    let ids_from = p.scratch.b.len();
                    let c = schema::check_page(m, path, g.result, &mut p.scratch);
                    if let Ok(c) = &c {
                        p.pages.extend_from_slice(g.result);
                        p.ends.push(p.pages.len());
                        p.cursor.clear();
                        if let Some(cur) = c.cursor {
                            p.cursor.extend_from_slice(cur.bytes(g.result));
                        }
                    }
                    Ok((runtime_changed, ids_from, c))
                }
                Err(e) => Err(e),
            };
            if recent {
                let st = &mut self.io.stats;
                st.recent_failing = match &res {
                    Err(e) | Ok((_, _, Err(e))) => Some(e.kind.reason()),
                    Ok(_) => None,
                };
                st.recent_failed += u64::from(st.recent_failing.is_some());
            }
            // Best effort: a failed recent read never holds back the active list.
            if recent && !matches!(res, Ok((_, _, Ok(_)))) {
                let p = &mut self.paging[i];
                p.scratch.a.clear();
                p.scratch.b.clear();
                p.pages.clear();
                p.ends.clear();
                p.n = 1;
                continue;
            }
            let (runtime_changed, ids_from, c) = match res {
                Ok(x) => x,
                Err(e) => {
                    if std::mem::take(&mut saved) {
                        std::mem::swap(&mut self.paging[i], &mut self.spare);
                    } else {
                        self.paging[i].n = 0;
                    }
                    self.failed(e, now_ms);
                    return Sections::EMPTY;
                }
            };
            let c = match c {
                Ok(c) => c,
                Err(e) => {
                    if std::mem::take(&mut saved) {
                        std::mem::swap(&mut self.paging[i], &mut self.spare);
                    } else {
                        self.paging[i].n = 0;
                    }
                    self.failed(e, now_ms);
                    return Sections::EMPTY;
                }
            };
            if runtime_changed {
                self.reprobe();
            }
            if recent {
                recent_drops = c.dropped;
                self.io.stats.drop(m, &Check { dropped: 0, ..c });
            } else {
                active_drops = active_drops.saturating_add(c.dropped);
                self.io.stats.drop(m, &c);
            }
            let p = &mut self.paging[i];
            p.n += 1;
            if recent {
                p.recent = p.scratch.a.len();
                p.recent_page = true;
            }
            let next = match m {
                Method::WorkerList => {
                    let more = c.has_more == Some(true) && c.cursor.is_some();
                    // Socket: the retained pages follow the last active page.
                    if !recent && !more && first == 1 && p.retained.is_none() {
                        p.retained = Some((p.n, p.ends.len()));
                        true
                    } else {
                        recent || more
                    }
                }
                _ => {
                    let known = p.scratch.b[ids_from..]
                        .iter()
                        .any(|h| self.run_ids.binary_search(h).is_ok());
                    c.cursor.is_some() && (self.runs_full || !known)
                }
            };
            // Per page: a re-probe on this page turns an incremental `runList` read into a full one.
            let cap = if m == Method::RunList && !self.runs_full {
                1
            } else {
                // shortcut: retained rows never leave Orca's list, so past 20 pages (2000 rows) the
                // read stays cut and nobody gets the R4.6 right; stop at known settled rows then.
                p.retained.map_or(MAX_PAGES + first, |(r, _)| r + MAX_PAGES)
            };
            if !next || p.n >= cap {
                break next;
            }
            if path == Path::Cli {
                // One page per floor slot; the cursor waits for the next slot.
                self.routes[m.index()].cli_ok(now_ms);
                return Sections::EMPTY;
            }
        };
        // The recent page repeats active dispatches: its drops count past the active pages' only.
        // shortcut: dropped rows carry no usable id, so a drifted settled row and a drifted active
        // row in one pass count once; key drops by row content if that undercount matters.
        self.io.stats.dropped[m.index()] += u64::from(recent_drops.saturating_sub(active_drops));
        self.paging[i].n = 0;
        let rejected_full = false;
        self.ok(m, path, rejected_full, now_ms);
        let moved = meta_path != path || meta_at.is_none();
        if m == Method::WorkerList {
            self.finish_workers(path, moved, capped, now_ms)
        } else {
            self.finish_runs(path, moved, capped, now_ms)
        }
    }

    fn build_pages<T>(
        &self,
        i: usize,
        m: Method,
        path: Path,
        pages: std::ops::Range<usize>,
        mut take: impl FnMut(Built, &mut Vec<T>),
    ) -> Result<Vec<T>, ReadError> {
        let p = &self.paging[i];
        let mut rows = Vec::new();
        for k in pages {
            take(schema::build(m, path, p.page(k))?, &mut rows);
        }
        Ok(rows)
    }

    fn finish_workers(&mut self, path: Path, moved: bool, capped: bool, now_ms: u64) -> Sections {
        let m = Method::WorkerList;
        let changed = schema::compare(m, &mut self.paging[0].scratch, &self.snapshot, None);
        let p = &self.paging[0];
        let partial = capped.then(|| Partial {
            shown: u32::try_from(p.scratch.a.len() - p.recent).unwrap_or(u32::MAX),
            total: None,
            truncated: true,
            omitted_hosts: 0,
        });
        if changed.is_empty() && !moved && self.snapshot.workers.partial == partial {
            return Sections::EMPTY;
        }
        let take = |b, v: &mut Vec<Worker>| {
            if let Built::Workers(w) = b {
                v.extend(w.into_vec());
            }
        };
        let skip = usize::from(p.recent_page);
        let end = p.retained.map_or(p.ends.len(), |r| r.1);
        let built = self.build_pages(0, m, path, skip..end, take).and_then(|a| {
            let retained = self.build_pages(0, m, path, end..p.ends.len(), take)?;
            Ok((a, retained, self.build_pages(0, m, path, 0..skip, take)?))
        });
        let rows = match built {
            Ok((mut rows, retained, recent)) => {
                rows.extend(merge_recent(&rows, retained));
                rows.extend(merge_recent(&rows, recent));
                rows
            }
            Err(e) => {
                self.failed(e, now_ms);
                return Sections::EMPTY;
            }
        };
        let s = Arc::make_mut(&mut self.snapshot);
        put(
            &mut s.workers,
            Arc::from(rows),
            &self.paging[0].scratch.a,
            path,
            partial,
            now_ms,
        );
        Sections::WORKERS
    }

    /// Newest-first runs merged onto the known ones: unchanged when every read row is already kept.
    /// A full re-read that reached the last page replaces the section, so runs deleted in Orca go
    /// (unchanged: same row set). One the page cap stopped merges like an incremental read.
    fn finish_runs(&mut self, path: Path, moved: bool, capped: bool, now_ms: u64) -> Sections {
        let m = Method::RunList;
        let full = self.runs_full && !capped;
        let p = &self.paging[1];
        let known = &self.snapshot.runs.hashes;
        if !moved
            && p.scratch.a.iter().all(|h| known.binary_search(h).is_ok())
            && (!full || p.scratch.a.len() == known.len())
        {
            self.runs_full = false;
            return Sections::EMPTY;
        }
        let new = match self.build_pages(1, m, path, 0..p.ends.len(), |b, v| {
            if let Built::Runs(r) = b {
                v.extend(r.into_vec());
            }
        }) {
            Ok(r) => r,
            Err(e) => {
                self.failed(e, now_ms);
                return Sections::EMPTY;
            }
        };
        let p = &self.paging[1];
        let (row_hashes, id_hashes) = (&p.scratch.a, &p.scratch.b);
        let meta: Vec<(u64, u64)> = if new.len() == id_hashes.len() && new.len() == row_hashes.len()
        {
            id_hashes
                .iter()
                .copied()
                .zip(row_hashes.iter().copied())
                .collect()
        } else {
            // Passes disagree (never expected): keep only this read, rehash its ids.
            new.iter()
                .map(|r| (key_hash(r.id.as_bytes()), str_hash(&r.id)))
                .collect()
        };
        // A run on two pages (list shifted while paging, or a repeated page) is kept once, newest first.
        let mut seen = std::collections::HashSet::with_capacity(meta.len());
        let (mut rows, mut meta): (Vec<Run>, Vec<(u64, u64)>) = new
            .into_iter()
            .zip(meta)
            .filter(|(_, m)| seen.insert(m.0))
            .unzip();
        let mut new_ids: Vec<u64> = meta.iter().map(|(id, _)| *id).collect();
        new_ids.sort_unstable();
        let kept = if full { 0 } else { self.run_meta.len() };
        for (old, om) in self.snapshot.runs.rows.iter().zip(&self.run_meta[..kept]) {
            if rows.len() >= MAX_ROWS as usize {
                break;
            }
            if new_ids.binary_search(&om.0).is_err() {
                rows.push(old.clone());
                meta.push(*om);
            }
        }
        let mut hashes: Vec<u64> = meta.iter().map(|(_, h)| *h).collect();
        hashes.sort_unstable();
        self.run_ids.clear();
        self.run_ids.extend(meta.iter().map(|(id, _)| *id));
        self.run_ids.sort_unstable();
        self.run_meta = meta;
        self.runs_full = false;
        let s = Arc::make_mut(&mut self.snapshot);
        put(&mut s.runs, Arc::from(rows), &hashes, path, None, now_ms);
        Sections::RUNS
    }
}
