//! Static per-method shapes: check+hash pass and build pass (DD3, DD10).

use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher};

use crate::error::{ErrorKind, JsonType, ProtocolReason, ReadError, RowDrop};
use crate::json::{ScanError, Scanner, Span, Token, parse_i64, unescape};
use crate::method::Method;
use crate::snapshot::{
    Agent, BlockedSource, CatalogModel, Inbox, InstalledAgent, Message, Partial, Path, Project,
    Repo, Run, Sections, Snapshot, Status, Terminal, Worker, Worktree,
};

/// Reused hash buffers, one per section a method fills (`worktree.ps` fills two).
/// `runList` also fills `b` with one `key_hash` of `id` per kept row, in row order (newest first).
#[derive(Debug, Default)]
pub struct Scratch {
    pub a: Vec<u64>,
    pub b: Vec<u64>,
}

/// Result of pass 1 over one read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Sections whose sorted row hashes differ from `snap` (empty = unchanged, and always
    /// empty from `check_page`). `terminal.show` and CLI `status` fill no section: see `hash`.
    pub changed: Sections,
    /// Rows dropped for row-level drift (R4.2).
    pub dropped: u32,
    pub first_drop: Option<RowDrop>,
    pub partial: Option<Partial>,
    /// `workerList` `page.hasMore`; `None` for other methods.
    pub has_more: Option<bool>,
    /// `workerList` `page.nextCursor` or `runList` `nextCursor`: escaped string span in `result`.
    pub cursor: Option<Span>,
    /// `terminal.show`: `agentWait` non-null, or `None` when absent.
    pub blocked: Option<bool>,
    /// `agentSession.modelCatalog`: `complete: false`, `listingInProgress: true` or
    /// `origin: "unknown"` (probe F6). Rows are still hashed; the caller keeps no catalog.
    pub incomplete: bool,
    /// `terminal.show`: `key_hash` of `terminal.handle`. CLI `status`: kept-field hash of
    /// `runtime` (reachable, runtimeId, appVersion), compared by the caller. 0 otherwise.
    pub hash: u64,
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
    /// `terminal.show`: nothing kept; the blocked flag is `Check::blocked`.
    Show,
    Workers(Box<[Worker]>),
    Runs(Box<[Run]>),
    Repos(Box<[Repo]>),
    Projects(Box<[Project]>),
    /// Enabled agents: socket ids minus `settings.disabledTuiAgents`, or the CLI rows (F5).
    Installed(Box<[InstalledAgent]>),
    /// One agent's catalog, in Orca order.
    Models(Box<[CatalogModel]>),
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
    scratch.a.clear();
    scratch.b.clear();
    let mut c = check_page(method, path, result, scratch)?;
    c.changed = compare(method, scratch, snap, c.partial);
    Ok(c)
}

/// Pass 1 over one page of a paged read: appends kept-field hashes to `scratch` without
/// clearing or sorting it. Clear `scratch` before the first page and `compare` after the last.
pub fn check_page(
    method: Method,
    path: Path,
    result: &[u8],
    scratch: &mut Scratch,
) -> Result<Check, ReadError> {
    let (_, top, dropped, first_drop) = run(method, path, result, Some(scratch))?;
    let cursor = |v: V| match v {
        V::Str(s) => Some(s),
        _ => None,
    };
    let mut c = Check {
        dropped,
        first_drop,
        partial: partial(method, &top, dropped),
        ..Check::default()
    };
    match method {
        Method::StatusGet => scratch.a.push(row_hash(result, &top)),
        // Socket: one hash over the id list, disabled list and default (no rows).
        Method::AgentsInstalled if path == Path::Socket => {
            scratch.a.push(row_hash(result, &top));
        }
        Method::ModelCatalog => c.incomplete = incomplete(result, &top),
        Method::CliStatus => c.hash = row_hash(result, &top),
        Method::TerminalShow => {
            c.blocked = show_blocked(top[1]);
            if let V::Str(h) = top[0] {
                c.hash = key_hash(h.bytes(result));
            }
        }
        Method::WorkerList => {
            c.has_more = flag(top[1]);
            c.cursor = cursor(top[2]);
        }
        Method::RunList => c.cursor = cursor(top[1]),
        _ => {}
    }
    Ok(c)
}

/// Sorts `scratch` (catalog rows excepted) and returns the sections that differ from `snap` (with `partial` from
/// the read). `terminal.show` and CLI `status` fill no section: always empty.
pub fn compare(
    method: Method,
    scratch: &mut Scratch,
    snap: &Snapshot,
    partial: Option<Partial>,
) -> Sections {
    // Catalog rows stay in Orca order: a reorder is a change (C13).
    if method != Method::ModelCatalog {
        scratch.a.sort_unstable();
    }
    let mut changed = Sections::EMPTY;
    let mut cmp = |bit, old: &[u64], new: &[u64], moved: bool| {
        if old != new || moved {
            changed.insert(bit);
        }
    };
    let a = &scratch.a[..];
    match method {
        Method::StatusGet => cmp(Sections::STATUS, &snap.status.hashes, a, false),
        Method::TerminalList => cmp(
            Sections::TERMINALS,
            &snap.terminals.hashes,
            a,
            partial != snap.terminals.partial,
        ),
        Method::Inbox => cmp(Sections::INBOX, &snap.inbox.hashes, a, false),
        Method::WorktreePs => {
            scratch.b.sort_unstable();
            let moved = partial != snap.worktrees.partial;
            cmp(Sections::WORKTREES, &snap.worktrees.hashes, a, moved);
            cmp(Sections::AGENTS, &snap.agents.hashes, &scratch.b, false);
        }
        Method::WorkerList => cmp(Sections::WORKERS, &snap.workers.hashes, a, false),
        // `b` holds run ids in row order for the caller: not sorted here.
        Method::RunList => cmp(Sections::RUNS, &snap.runs.hashes, a, false),
        Method::RepoList => cmp(Sections::REPOS, &snap.repos.hashes, a, false),
        Method::ProjectList => cmp(
            Sections::PROJECTS,
            &snap.projects.hashes,
            a,
            partial != snap.projects.partial,
        ),
        Method::AgentsInstalled => cmp(Sections::CATALOG, &snap.catalog.hashes, a, false),
        // Compared per agent by the reader over `a` in row order.
        Method::TerminalShow | Method::CliStatus | Method::ModelCatalog | Method::AgentLaunch => {}
    }
    changed
}

/// Hash of a string's raw (escaped) JSON bytes: `terminal.show` handles, `runList` ids.
pub fn key_hash(raw: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    h.write(raw);
    h.finish()
}

fn show_blocked(agent_wait: V) -> Option<bool> {
    match agent_wait {
        V::Absent => None,
        V::Null => Some(false),
        _ => Some(true),
    }
}

/// Pass 2: owned rows for `method`.
pub fn build(method: Method, path: Path, result: &[u8]) -> Result<Built, ReadError> {
    let (out, top, ..) = run(method, path, result, None)?;
    let proto = |e: ScanError| read_error(method, path, Stop::Scan(e), &Where::default());
    let text = |v: V| opt_text(result, v).map_err(proto);
    Ok(match method {
        Method::StatusGet => Built::Status(Status {
            runtime_id: text(top[0])?.unwrap_or_default(),
            app_version: text(top[1])?.unwrap_or_default(),
            protocol: num(top[2]).and_then(|n| u32::try_from(n).ok()),
        }),
        Method::CliStatus => Built::CliStatus {
            reachable: flag(top[0]).unwrap_or_default(),
            runtime_id: text(top[1])?,
            app_version: text(top[2])?,
        },
        Method::TerminalList => Built::Terminals(out.terminals.into()),
        Method::Inbox => Built::Inbox(Inbox {
            newest: out.messages.iter().map(|m| m.sequence).max(),
            rows: out.messages.into(),
        }),
        Method::WorktreePs => Built::Ps {
            worktrees: out.worktrees.into(),
            agents: out.agents.into(),
        },
        Method::TerminalShow | Method::AgentLaunch => Built::Show,
        Method::WorkerList => Built::Workers(out.workers.into()),
        Method::RunList => Built::Runs(out.runs.into()),
        Method::RepoList => Built::Repos(out.repos.into()),
        Method::ProjectList => Built::Projects(out.projects.into()),
        Method::AgentsInstalled if path == Path::Socket => {
            let default = text(top[2])?;
            let disabled = out.strs;
            Built::Installed(
                out.ids
                    .into_iter()
                    .filter(|id| !disabled.contains(id))
                    .map(|id| InstalledAgent {
                        is_default: default.as_deref() == Some(&*id),
                        id,
                        name: None,
                    })
                    .collect(),
            )
        }
        Method::AgentsInstalled => Built::Installed(out.installed.into()),
        Method::ModelCatalog => Built::Models(out.models.into()),
    })
}

/// `AgentName` rule of `pernix-model` (`[a-z0-9-]{1,24}`), kept here: no dependency on it.
pub(crate) fn agent_id(b: &[u8]) -> bool {
    (1..=24).contains(&b.len())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Old `ModelName` shape of `pernix-model` (`[a-z0-9.-]{1,32}`), for Orca's own model ids.
fn model_id(b: &[u8]) -> bool {
    (1..=32).contains(&b.len())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.'))
}

/// Effort `value`: 1-16 printable ASCII bytes with no escape, so raw = text (R-3b; `Effort` parse
/// is the engine's).
fn effort_value(b: &[u8]) -> bool {
    // Length cap: `Ty::Str(EFFORT_LEN)`.
    !b.is_empty() && b.iter().all(|c| (0x20..0x7f).contains(c) && *c != b'\\')
}

/// Probe F6: no saved catalog yet, or a listing still running.
fn incomplete(src: &[u8], top: &[V; N]) -> bool {
    top[1] == V::Bool(false)
        || top[2] == V::Bool(true)
        || matches!(top[3], V::Str(s) if s.bytes(src) == b"unknown")
}

// ---- static schemas (design "Schemas"; string caps R4.7) ----

const ID: u32 = 256;
const HANDLE: u32 = 64;
/// Paths, worktree ids, pty ids, and tab ids / pane keys (a placeholder tab id embeds a path).
const PATH: u32 = 4096;
const VERSION: u32 = 64;
const CURSOR: u32 = 1024;
const AGENT_ID: u32 = 24;
const MODEL_ID: u32 = 32;
const EFFORT_LEN: u32 = 16;
/// `lastAssistantMessage` (Orca cuts it at 8000 characters, A.5 C4) and `programStatus.message`:
/// raw escaped bytes, room for 8000 `\uXXXX` pairs.
const AGENT_TEXT: u32 = 8000 * 12;

#[derive(Clone, Copy)]
enum Ty {
    Str(u32),
    /// String or null.
    StrN(u32),
    /// Integer number (`i64`).
    Num,
    Bool,
    /// Present, null ok; only presence and nullness are kept.
    Any,
    /// Present, null ok; a string value is kept (capped).
    AnyStr(u32),
    /// Nested object; its fields' slots belong to the enclosing row.
    Obj(&'static [F]),
    /// Object whose kept fields are walked, marked `Present` at the slot; other shapes as `Any`.
    Wait(&'static [F]),
    /// Array of strings; non-string elements dropped.
    Strs(u32),
    /// Array kept as its length.
    Count,
    /// Array of agent ids (`agent_id`); other elements dropped and counted like rows (F5).
    Ids,
    Rows(&'static Table),
}

impl Ty {
    fn json(self) -> JsonType {
        match self {
            Ty::Str(_) | Ty::StrN(_) => JsonType::Str,
            Ty::Num => JsonType::Num,
            Ty::Bool => JsonType::Bool,
            Ty::Any | Ty::AnyStr(_) => JsonType::Any,
            Ty::Obj(_) | Ty::Wait(_) => JsonType::Obj,
            Ty::Strs(_) | Ty::Count | Ty::Ids | Ty::Rows(_) => JsonType::Arr,
        }
    }
}

/// One kept key. `req` = R at the top level, W in a row (DD10). `slot` indexes the row's values.
struct F {
    key: &'static str,
    ty: Ty,
    req: bool,
    slot: usize,
}

const fn req(key: &'static str, ty: Ty, slot: usize) -> F {
    F {
        key,
        ty,
        req: true,
        slot,
    }
}

const fn opt(key: &'static str, ty: Ty, slot: usize) -> F {
    F {
        key,
        ty,
        req: false,
        slot,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Terminal,
    Message,
    Worktree,
    Agent,
    Worker,
    Run,
    Repo,
    Project,
    Installed,
    Model,
    Effort,
}

struct Table {
    kind: Kind,
    fields: &'static [F],
}

/// `truncated`, `totalCount`, `hostScope.omittedHostIds` in slots 1-3 (R4.5).
const HOST_SCOPE: &[F] = &[opt("omittedHostIds", Ty::Count, 3)];

const STATUS_GET: &[F] = &[
    req("runtimeId", Ty::Str(ID), 0),
    req("appVersion", Ty::Str(VERSION), 1),
    opt("runtimeProtocolVersion", Ty::Num, 2),
];

const CLI_STATUS: &[F] = &[req(
    "runtime",
    Ty::Obj(&[
        req("reachable", Ty::Bool, 0),
        opt("runtimeId", Ty::StrN(ID), 1),
        opt("appVersion", Ty::Str(VERSION), 2),
    ]),
    0,
)];

const TERMINAL: Table = Table {
    kind: Kind::Terminal,
    fields: &[
        req("handle", Ty::Str(HANDLE), 0),
        req("tabId", Ty::Str(PATH), 1),
        req("leafId", Ty::Str(ID), 2),
        req("worktreeId", Ty::Str(PATH), 3),
        req("connected", Ty::Bool, 4),
        req("writable", Ty::Bool, 5),
        req("orphaned", Ty::Bool, 6),
        opt("ptyId", Ty::Str(PATH), 7),
        opt("recordedPaneKey", Ty::Str(PATH), 8),
        opt("agentIdentity", Ty::Str(ID), 9),
        opt("lastOutputAt", Ty::Num, 10),
        opt("incarnationId", Ty::Str(ID), 11),
    ],
};

const TERMINAL_LIST: &[F] = &[
    req("terminals", Ty::Rows(&TERMINAL), 0),
    opt("truncated", Ty::Bool, 1),
    opt("totalCount", Ty::Num, 2),
    opt("hostScope", Ty::Obj(HOST_SCOPE), 0),
];

const MESSAGE: Table = Table {
    kind: Kind::Message,
    fields: &[
        req("id", Ty::Str(ID), 0),
        req("type", Ty::Str(ID), 1),
        req("sequence", Ty::Num, 2),
        opt("run_id", Ty::StrN(ID), 3),
        opt("from_handle", Ty::StrN(HANDLE), 4),
        opt("to_handle", Ty::StrN(HANDLE), 5),
        opt("subject", Ty::StrN(PATH), 6),
        opt("read", Ty::Num, 7),
    ],
};

const INBOX: &[F] = &[req("messages", Ty::Rows(&MESSAGE), 0)];

const AGENT: Table = Table {
    kind: Kind::Agent,
    fields: &[
        req("paneKey", Ty::Str(PATH), 0),
        req("state", Ty::Str(ID), 1),
        opt("parentPaneKey", Ty::StrN(PATH), 2),
        opt("agentType", Ty::StrN(ID), 3),
        opt(
            "agentWait",
            Ty::Wait(&[
                opt("source", Ty::StrN(ID), 10),
                opt("reason", Ty::StrN(ID), 11),
                opt("since", Ty::Num, 12),
            ]),
            4,
        ),
        opt(
            "programStatus",
            Ty::Obj(&[
                opt("kind", Ty::Str(ID), 5),
                opt("message", Ty::StrN(AGENT_TEXT), 9),
            ]),
            0,
        ),
        opt("address", Ty::StrN(HANDLE), 6),
        opt("stateStartedAt", Ty::Num, 7),
        opt("lastAssistantMessage", Ty::StrN(AGENT_TEXT), 8),
    ],
};

const WORKTREE: Table = Table {
    kind: Kind::Worktree,
    fields: &[
        req("worktreeId", Ty::Str(PATH), 0),
        req("repoId", Ty::Str(ID), 1),
        req("path", Ty::Str(PATH), 2),
        req("agents", Ty::Rows(&AGENT), 3),
        opt("branch", Ty::StrN(ID), 4),
        opt("parentWorktreeId", Ty::StrN(PATH), 5),
        opt("isMainWorktree", Ty::Bool, 6),
    ],
};

const PS: &[F] = &[
    req("worktrees", Ty::Rows(&WORKTREE), 0),
    opt("truncated", Ty::Bool, 1),
    opt("totalCount", Ty::Num, 2),
    opt("hostScope", Ty::Obj(HOST_SCOPE), 0),
];

const SHOW: &[F] = &[req(
    "terminal",
    Ty::Obj(&[
        req("handle", Ty::Str(HANDLE), 0),
        opt("agentWait", Ty::Any, 1),
    ]),
    0,
)];

const WORKER: Table = Table {
    kind: Kind::Worker,
    fields: &[
        req("dispatchId", Ty::Str(ID), 0),
        opt("taskId", Ty::StrN(ID), 1),
        opt("runId", Ty::StrN(ID), 2),
        opt("agentTerminalHandle", Ty::StrN(HANDLE), 3),
        opt("terminalState", Ty::StrN(ID), 4),
        opt("dispatchStatus", Ty::StrN(ID), 5),
        opt(
            "resource",
            Ty::Obj(&[
                opt("worktreeId", Ty::Str(PATH), 6),
                opt("endpointIncarnation", Ty::StrN(PATH), 12),
            ]),
            0,
        ),
        opt(
            "projection",
            Ty::Obj(&[
                opt(
                    "liveness",
                    Ty::Obj(&[
                        opt("verdict", Ty::Str(ID), 7),
                        opt("source", Ty::Str(ID), 8),
                        opt("observedAt", Ty::Num, 9),
                    ]),
                    0,
                ),
                opt("outcome", Ty::Str(ID), 10),
                opt(
                    "attention",
                    Ty::Obj(&[opt("requiresAction", Ty::Bool, 11)]),
                    0,
                ),
            ]),
            0,
        ),
    ],
};

const WORKER_LIST: &[F] = &[
    req("workers", Ty::Rows(&WORKER), 0),
    req(
        "page",
        Ty::Obj(&[
            req("hasMore", Ty::Bool, 1),
            opt("nextCursor", Ty::StrN(CURSOR), 2),
        ]),
        0,
    ),
    opt("scope", Ty::Obj(&[opt("source", Ty::AnyStr(ID), 3)]), 0),
];

const RUN: Table = Table {
    kind: Kind::Run,
    fields: &[
        req("id", Ty::Str(ID), 0),
        req("coordinator_handle", Ty::AnyStr(HANDLE), 1),
    ],
};

const RUN_LIST: &[F] = &[
    req("runs", Ty::Rows(&RUN), 0),
    opt("nextCursor", Ty::StrN(CURSOR), 1),
];

const REPO: Table = Table {
    kind: Kind::Repo,
    fields: &[
        req("id", Ty::Str(ID), 0),
        req("displayName", Ty::Str(ID), 1),
        req("path", Ty::Str(PATH), 2),
        opt("kind", Ty::Str(ID), 3),
        opt(
            "gitRemoteIdentity",
            Ty::Obj(&[opt("canonicalKey", Ty::Str(ID), 4)]),
            0,
        ),
    ],
};

const REPO_LIST: &[F] = &[req("repos", Ty::Rows(&REPO), 0)];

const PROJECT: Table = Table {
    kind: Kind::Project,
    fields: &[
        req("id", Ty::Str(ID), 0),
        req("displayName", Ty::Str(ID), 1),
        req("sourceRepoIds", Ty::Strs(ID), 2),
    ],
};

const PROJECT_LIST: &[F] = &[
    req("projects", Ty::Rows(&PROJECT), 0),
    opt("truncated", Ty::Bool, 1),
];

/// Socket `preflight.installedAgents`: bare ids plus settings (probe F5).
const INSTALLED_SOCKET: &[F] = &[
    req("agents", Ty::Ids, 0),
    opt(
        "settings",
        Ty::Obj(&[
            opt("disabledTuiAgents", Ty::Strs(ID), 1),
            opt("defaultTuiAgent", Ty::StrN(ID), 2),
        ]),
        0,
    ),
];

/// CLI `agent installed --json`: rows mapped by the CLI, disabled agents already left out.
const INSTALLED: Table = Table {
    kind: Kind::Installed,
    fields: &[
        req("id", Ty::Str(AGENT_ID), 0),
        opt("name", Ty::Str(ID), 1),
        opt("default", Ty::Bool, 2),
    ],
};

const INSTALLED_CLI: &[F] = &[req("agents", Ty::Rows(&INSTALLED), 0)];

const EFFORT_ROW: Table = Table {
    kind: Kind::Effort,
    fields: &[req("value", Ty::Str(EFFORT_LEN), 0)],
};

const MODEL_ROW: Table = Table {
    kind: Kind::Model,
    fields: &[
        req("id", Ty::Str(MODEL_ID), 0),
        opt("label", Ty::Str(ID), 1),
        opt("isDefault", Ty::Bool, 2),
        opt("efforts", Ty::Rows(&EFFORT_ROW), 3),
    ],
};

/// `models` may be absent only in an incomplete answer (`origin: "unknown"`).
const MODEL_CATALOG: &[F] = &[
    opt("models", Ty::Rows(&MODEL_ROW), 0),
    opt("complete", Ty::Bool, 1),
    opt("listingInProgress", Ty::Bool, 2),
    opt("origin", Ty::Str(ID), 3),
];

fn fields(method: Method, path: Path) -> &'static [F] {
    match method {
        Method::StatusGet => STATUS_GET,
        Method::CliStatus => CLI_STATUS,
        Method::TerminalList => TERMINAL_LIST,
        Method::Inbox => INBOX,
        Method::WorktreePs => PS,
        Method::TerminalShow => SHOW,
        Method::WorkerList => WORKER_LIST,
        Method::RunList => RUN_LIST,
        Method::RepoList => REPO_LIST,
        Method::ProjectList => PROJECT_LIST,
        Method::AgentsInstalled if path == Path::Cli => INSTALLED_CLI,
        Method::AgentsInstalled => INSTALLED_SOCKET,
        Method::ModelCatalog => MODEL_CATALOG,
        // Read by `permission.rs`, never by the reader.
        Method::AgentLaunch => &[],
    }
}

// ---- walker ----

/// Kept values of one object (row or top level), indexed by `F::slot`.
const N: usize = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum V {
    Absent,
    Null,
    /// `Any` with a non-null value.
    Present,
    Str(Span),
    Num(i64),
    Bool(bool),
    Count(u32),
    /// Hash of a `Strs` array's kept elements, in order.
    List(u64),
    /// A rows array: elements seen and kept. Not part of the row hash.
    Rows {
        n: u32,
        kept: u32,
    },
}

#[derive(Clone, Copy, Debug, Default)]
struct Seg {
    key: &'static str,
    idx: Option<u32>,
}

/// Current path; rendered to a string only on failure.
#[derive(Clone, Copy, Debug, Default)]
struct Where {
    segs: [Seg; 8],
    n: usize,
}

impl Where {
    fn push(&mut self, key: &'static str) {
        if let Some(s) = self.segs.get_mut(self.n) {
            *s = Seg { key, idx: None };
        }
        self.n += 1;
    }

    fn pop(&mut self) {
        self.n = self.n.saturating_sub(1);
    }

    fn set_idx(&mut self, idx: Option<u32>) {
        if let Some(s) = self.n.checked_sub(1).and_then(|i| self.segs.get_mut(i)) {
            s.idx = idx;
        }
    }

    /// Innermost key, `result` at the top.
    fn key(&self) -> &'static str {
        self.n
            .checked_sub(1)
            .and_then(|i| self.segs.get(i))
            .map_or("result", |s| s.key)
    }

    fn render(&self) -> Box<str> {
        let mut out = String::new();
        for (i, s) in self.segs.iter().take(self.n).enumerate() {
            if i > 0 {
                out.push('.');
            }
            out.push_str(s.key);
            if let Some(idx) = s.idx {
                let _ = write!(out, "[{idx}]");
            }
        }
        if out.is_empty() {
            out.push_str("result");
        }
        out.into()
    }
}

#[derive(Clone, Copy, Debug)]
struct Bad {
    at: Where,
    expected: JsonType,
    got: JsonType,
}

enum Stop {
    Scan(ScanError),
    // Boxed: failure path only, keeps `Result` small.
    Shape(Box<Bad>),
}

impl From<ScanError> for Stop {
    fn from(e: ScanError) -> Stop {
        Stop::Scan(e)
    }
}

const BAD: ScanError = ScanError::Malformed(ProtocolReason::NotJson);

fn read_error(method: Method, path: Path, stop: Stop, at: &Where) -> ReadError {
    let kind = match stop {
        Stop::Scan(ScanError::Malformed(r)) => ErrorKind::Protocol(r),
        Stop::Scan(ScanError::Cap(got)) => ErrorKind::Shape {
            path: at.render(),
            expected: JsonType::Any,
            got,
        },
        Stop::Shape(b) => ErrorKind::Shape {
            path: b.at.render(),
            expected: b.expected,
            got: b.got,
        },
    };
    ReadError { method, path, kind }
}

/// Owned rows (build pass only).
#[derive(Default)]
struct Out {
    terminals: Vec<Terminal>,
    messages: Vec<Message>,
    worktrees: Vec<Worktree>,
    agents: Vec<Agent>,
    workers: Vec<Worker>,
    runs: Vec<Run>,
    repos: Vec<Repo>,
    projects: Vec<Project>,
    strs: Vec<Box<str>>,
    ids: Vec<Box<str>>,
    installed: Vec<InstalledAgent>,
    models: Vec<CatalogModel>,
    efforts: Vec<Box<str>>,
}

/// Lengths to roll back to when a row drops (nested agents, `Strs` elements).
#[derive(Clone, Copy)]
struct Mark {
    b: usize,
    agents: usize,
    strs: usize,
    efforts: usize,
    nested: (u32, u32, Option<Bad>),
}

struct Walk<'a, 's> {
    sc: Scanner<'a>,
    src: &'a [u8],
    at: Where,
    /// Rows arrays currently open; the all-rows-dropped rule applies at depth 0 only.
    nest: u32,
    dropped: u32,
    first_drop: Option<RowDrop>,
    /// Nested (agent) rows seen and kept across the whole read, and the first nested failure.
    nested_seen: u32,
    nested_kept: u32,
    nested_bad: Option<Bad>,
    /// Inside an `agentWait` object: an over-long string there reads as absent (CTR-3).
    in_wait: bool,
    /// `Some` = check pass, `None` = build pass.
    hashes: Option<&'s mut Scratch>,
    out: Out,
}

/// Rows, top-level values, rows dropped and the first drop.
type Walked = (Out, [V; N], u32, Option<RowDrop>);

fn run(
    method: Method,
    path: Path,
    result: &[u8],
    hashes: Option<&mut Scratch>,
) -> Result<Walked, ReadError> {
    let sc = Scanner::new(result)
        .map_err(|e| read_error(method, path, Stop::Scan(e), &Where::default()))?;
    let mut w = Walk {
        sc,
        src: result,
        at: Where::default(),
        nest: 0,
        dropped: 0,
        first_drop: None,
        nested_seen: 0,
        nested_kept: 0,
        nested_bad: None,
        in_wait: false,
        hashes,
        out: Out::default(),
    };
    let top = match w.top(fields(method, path)) {
        Ok(top) => top,
        Err(stop) => return Err(read_error(method, path, stop, &w.at)),
    };
    // R4.2 / DD10 for nested rows: agents seen but none valid fails the read.
    if w.nested_seen > 0
        && w.nested_kept == 0
        && let Some(b) = w.nested_bad
    {
        return Err(read_error(method, path, Stop::Shape(Box::new(b)), &b.at));
    }
    if method == Method::ModelCatalog && top[0] == V::Absent && !incomplete(result, &top) {
        let mut at = Where::default();
        at.push("models");
        let bad = Bad {
            at,
            expected: JsonType::Arr,
            got: JsonType::Missing,
        };
        return Err(read_error(method, path, Stop::Shape(Box::new(bad)), &at));
    }
    // CLI only: a narrowed `worker-list` scope is drift (dashboard `cliScopeAll`).
    if method == Method::WorkerList && path == Path::Cli {
        let got = match top[3] {
            V::Absent | V::Null => None,
            V::Str(s) if s.bytes(result) == b"all" => None,
            V::Str(_) => Some(JsonType::Str),
            _ => Some(JsonType::Any),
        };
        if let Some(got) = got {
            let mut at = Where::default();
            at.push("scope");
            at.push("source");
            let bad = Bad {
                at,
                expected: JsonType::Str,
                got,
            };
            return Err(read_error(method, path, Stop::Shape(Box::new(bad)), &at));
        }
    }
    Ok((w.out, top, w.dropped, w.first_drop))
}

fn kind_of(t: Token) -> JsonType {
    match t {
        Token::ObjStart | Token::ObjEnd => JsonType::Obj,
        Token::ArrStart | Token::ArrEnd => JsonType::Arr,
        Token::Key(_) | Token::Str(_) => JsonType::Str,
        Token::Num(_) => JsonType::Num,
        Token::Bool(_) => JsonType::Bool,
        Token::Null => JsonType::Null,
    }
}

fn set(vals: &mut [V; N], slot: usize, v: V) {
    if let Some(s) = vals.get_mut(slot) {
        *s = v;
    }
}

fn span_len(s: Span) -> u32 {
    s.end.saturating_sub(s.start)
}

impl Walk<'_, '_> {
    fn bad(&self, expected: JsonType, got: JsonType) -> Bad {
        Bad {
            at: self.at,
            expected,
            got,
        }
    }

    fn top(&mut self, fields: &'static [F]) -> Result<[V; N], Stop> {
        let mut vals = [V::Absent; N];
        let bad = match self.sc.next_token()?.ok_or(BAD)? {
            Token::ObjStart => self.obj(fields, &mut vals)?,
            t => Some(self.bad(JsonType::Obj, kind_of(t))),
        };
        if let Some(b) = bad {
            return Err(Stop::Shape(Box::new(b)));
        }
        self.sc.finish()?;
        Ok(vals)
    }

    /// After `{`: walks to the matching `}`. Returns the first failure (missing or wrong
    /// required field, any cap, duplicate kept key); the caller drops the row or fails the read.
    fn obj(&mut self, fields: &'static [F], vals: &mut [V; N]) -> Result<Option<Bad>, Stop> {
        let mut seen = 0u32;
        let mut bad = None;
        while let Some(k) = self.sc.next_key()? {
            let key = k.bytes(self.src);
            let Some((i, f)) = fields
                .iter()
                .enumerate()
                .find(|(_, f)| f.key.as_bytes() == key)
            else {
                self.sc.skip_value()?; // unknown, duplicates included
                continue;
            };
            self.at.push(f.key);
            let r = if seen & 1 << i != 0 {
                self.sc.skip_value()?;
                Some(self.bad(f.ty.json(), JsonType::TooMany))
            } else {
                seen |= 1 << i;
                self.field(f, vals)?
            };
            self.at.pop();
            bad = bad.or(r);
        }
        if bad.is_none()
            && let Some((_, f)) = fields
                .iter()
                .enumerate()
                .find(|(i, f)| f.req && seen & 1 << i == 0)
        {
            self.at.push(f.key);
            bad = Some(self.bad(f.ty.json(), JsonType::Missing));
            self.at.pop();
        }
        Ok(bad)
    }

    fn field(&mut self, f: &F, vals: &mut [V; N]) -> Result<Option<Bad>, Stop> {
        let tok = self.sc.next_token()?.ok_or(BAD)?;
        let got = match (f.ty, tok) {
            (Ty::Wait(sub), Token::ObjStart) => {
                set(vals, f.slot, V::Present);
                let outer = std::mem::replace(&mut self.in_wait, true);
                let r = self.obj(sub, vals);
                self.in_wait = outer;
                return r;
            }
            (Ty::Obj(sub), Token::ObjStart) => return self.obj(sub, vals),
            (Ty::Rows(t), Token::ArrStart) => return self.rows(t, f.slot, vals),
            (Ty::Strs(cap), Token::ArrStart) => return self.strs(cap, f.slot, vals),
            (Ty::Ids, Token::ArrStart) => return self.ids(f.slot, vals),
            (Ty::Count, Token::ArrStart) => {
                let mut n = 0;
                while self.sc.next_elem(n)? {
                    self.sc.skip_value()?;
                    n += 1;
                }
                set(vals, f.slot, V::Count(n));
                return Ok(None);
            }
            (Ty::Str(cap) | Ty::StrN(cap) | Ty::AnyStr(cap), Token::Str(s)) => {
                if span_len(s) > cap {
                    // design D1: an over-long wait string is no reason, the agent still waits.
                    if self.in_wait {
                        set(vals, f.slot, V::Null);
                        return Ok(None);
                    }
                    return Ok(Some(self.bad(JsonType::Str, JsonType::TooLong)));
                }
                set(vals, f.slot, V::Str(s));
                return Ok(None);
            }
            (Ty::StrN(_) | Ty::Any | Ty::Wait(_) | Ty::AnyStr(_), Token::Null) => {
                set(vals, f.slot, V::Null);
                return Ok(None);
            }
            (Ty::Any | Ty::Wait(_) | Ty::AnyStr(_), t) => {
                self.skip_rest(t)?;
                set(vals, f.slot, V::Present);
                return Ok(None);
            }
            (Ty::Num, Token::Num(s)) => match parse_i64(s.bytes(self.src)) {
                Some(n) => {
                    set(vals, f.slot, V::Num(n));
                    return Ok(None);
                }
                None => JsonType::Num,
            },
            (Ty::Bool, Token::Bool(b)) => {
                set(vals, f.slot, V::Bool(b));
                return Ok(None);
            }
            (_, t) => {
                self.skip_rest(t)?;
                kind_of(t)
            }
        };
        // Optional and of another type: reads as absent (R4.3).
        Ok(f.req.then(|| self.bad(f.ty.json(), got)))
    }

    /// Consumes the rest of a value whose first token was `first`.
    fn skip_rest(&mut self, first: Token) -> Result<(), Stop> {
        let mut open = u32::from(matches!(first, Token::ObjStart | Token::ArrStart));
        while open > 0 {
            match self.sc.next_token()?.ok_or(BAD)? {
                Token::ObjStart | Token::ArrStart => open += 1,
                Token::ObjEnd | Token::ArrEnd => open -= 1,
                _ => {}
            }
        }
        Ok(())
    }

    fn strs(&mut self, cap: u32, slot: usize, vals: &mut [V; N]) -> Result<Option<Bad>, Stop> {
        let mut h = DefaultHasher::new();
        let mut bad = None;
        let mut n = 0;
        while self.sc.next_elem(n)? {
            self.at.set_idx(Some(n));
            match self.sc.next_token()?.ok_or(BAD)? {
                Token::Str(s) if span_len(s) <= cap => {
                    let raw = s.bytes(self.src);
                    h.write(raw);
                    h.write_u8(0xff);
                    if self.hashes.is_none() {
                        self.out.strs.push(unescape(raw)?);
                    }
                }
                Token::Str(_) => {
                    bad = bad.or_else(|| Some(self.bad(JsonType::Str, JsonType::TooLong)));
                }
                // Non-string element dropped; counted in a row (project repo ids).
                t => {
                    self.skip_rest(t)?;
                    if self.nest > 0 {
                        self.dropped += 1;
                        let b = self.bad(JsonType::Str, kind_of(t));
                        self.first_drop.get_or_insert_with(|| RowDrop {
                            key: b.at.key(),
                            expected: b.expected,
                            got: b.got,
                        });
                    }
                }
            }
            n += 1;
        }
        self.at.set_idx(None);
        set(vals, slot, V::List(h.finish()));
        Ok(bad)
    }

    /// Like `rows` for an array of bare ids: invalid elements dropped and counted; a non-empty
    /// array with none kept fails the read (R4.2).
    fn ids(&mut self, slot: usize, vals: &mut [V; N]) -> Result<Option<Bad>, Stop> {
        let mut h = DefaultHasher::new();
        let (mut n, mut kept, mut first) = (0, 0, None);
        while self.sc.next_elem(n)? {
            self.at.set_idx(Some(n));
            let got = match self.sc.next_token()?.ok_or(BAD)? {
                Token::Str(s) if agent_id(s.bytes(self.src)) => {
                    let raw = s.bytes(self.src);
                    h.write(raw);
                    h.write_u8(0xff);
                    if self.hashes.is_none() {
                        self.out.ids.push(unescape(raw)?);
                    }
                    kept += 1;
                    None
                }
                Token::Str(_) => Some(JsonType::Str),
                t => {
                    self.skip_rest(t)?;
                    Some(kind_of(t))
                }
            };
            if let Some(got) = got {
                let b = self.bad(JsonType::Str, got);
                self.dropped += 1;
                self.first_drop.get_or_insert_with(|| RowDrop {
                    key: b.at.key(),
                    expected: b.expected,
                    got: b.got,
                });
                first = first.or(Some(b));
            }
            n += 1;
        }
        self.at.set_idx(None);
        set(vals, slot, V::List(h.finish()));
        match first {
            Some(b) if kept == 0 => Err(Stop::Shape(Box::new(b))),
            _ => Ok(None),
        }
    }

    /// A kept row whose id (or effort value) fails its name rule, as a row drop.
    fn invalid(&self, t: &Table, row: &[V; N]) -> Option<Bad> {
        let ok: fn(&[u8]) -> bool = match t.kind {
            Kind::Installed => agent_id,
            Kind::Model => model_id,
            Kind::Effort => effort_value,
            _ => return None,
        };
        match row[0] {
            V::Str(s) if ok(s.bytes(self.src)) => None,
            _ => {
                let mut at = self.at;
                at.push(t.fields[0].key);
                Some(Bad {
                    at,
                    expected: JsonType::Str,
                    got: JsonType::Str,
                })
            }
        }
    }

    fn rows(
        &mut self,
        t: &'static Table,
        slot: usize,
        vals: &mut [V; N],
    ) -> Result<Option<Bad>, Stop> {
        let nested = self.nest > 0;
        self.nest += 1;
        let (mut n, mut kept, mut first) = (0, 0, None);
        while self.sc.next_elem(n)? {
            self.at.set_idx(Some(n));
            let mark = self.mark();
            let mut row = [V::Absent; N];
            let bad = match self.sc.next_token()?.ok_or(BAD)? {
                Token::ObjStart => match self.obj(t.fields, &mut row)? {
                    None => self.invalid(t, &row),
                    bad => bad,
                },
                tok => {
                    self.skip_rest(tok)?;
                    Some(self.bad(JsonType::Obj, kind_of(tok)))
                }
            };
            match bad {
                None => {
                    self.finish_row(t.kind, &row, mark)?;
                    kept += 1;
                }
                Some(b) => {
                    self.dropped += 1;
                    self.first_drop.get_or_insert_with(|| RowDrop {
                        key: b.at.key(),
                        expected: b.expected,
                        got: b.got,
                    });
                    self.reset(mark);
                    first = first.or(Some(b));
                }
            }
            n += 1;
        }
        self.at.set_idx(None);
        self.nest -= 1;
        set(vals, slot, V::Rows { n, kept });
        // Only agent rows: a model whose efforts all drop keeps the model (R12.2).
        if nested && t.kind == Kind::Agent {
            self.nested_seen += n;
            self.nested_kept += kept;
            self.nested_bad = self.nested_bad.or(first);
        }
        // R4.2: a non-empty top array with no row left fails the read.
        match first {
            Some(b) if !nested && kept == 0 => Err(Stop::Shape(Box::new(b))),
            _ => Ok(None),
        }
    }

    fn mark(&self) -> Mark {
        Mark {
            b: self.hashes.as_ref().map_or(0, |s| s.b.len()),
            agents: self.out.agents.len(),
            strs: self.out.strs.len(),
            efforts: self.out.efforts.len(),
            nested: (self.nested_seen, self.nested_kept, self.nested_bad),
        }
    }

    fn reset(&mut self, m: Mark) {
        if let Some(s) = self.hashes.as_deref_mut() {
            s.b.truncate(m.b);
        }
        self.out.agents.truncate(m.agents);
        self.out.strs.truncate(m.strs);
        self.out.efforts.truncate(m.efforts);
        (self.nested_seen, self.nested_kept, self.nested_bad) = m.nested;
    }

    fn finish_row(&mut self, kind: Kind, r: &[V; N], m: Mark) -> Result<(), Stop> {
        let src = self.src;
        if let Some(s) = self.hashes.as_deref_mut() {
            let h = row_hash(src, r);
            match kind {
                Kind::Agent => s.b.push(h),
                Kind::Worktree => {
                    // An agent row's worktree id comes from its parent, seen only now.
                    let wid = match r[0] {
                        V::Str(sp) => sp.bytes(src),
                        _ => &[],
                    };
                    for a in s.b.get_mut(m.b..).unwrap_or_default() {
                        let mut x = DefaultHasher::new();
                        x.write_u64(*a);
                        x.write(wid);
                        *a = x.finish();
                    }
                    s.a.push(h);
                }
                Kind::Effort => s.b.push(h),
                // Efforts in Orca order, folded into their model's hash.
                Kind::Model => {
                    let mut x = DefaultHasher::new();
                    x.write_u64(h);
                    for e in s.b.get(m.b..).unwrap_or_default() {
                        x.write_u64(*e);
                    }
                    s.b.truncate(m.b);
                    s.a.push(x.finish());
                }
                Kind::Run => {
                    s.a.push(h);
                    s.b.push(match r[0] {
                        V::Str(id) => key_hash(id.bytes(src)),
                        _ => 0,
                    });
                }
                _ => s.a.push(h),
            }
            return Ok(());
        }
        let s = |v: V| Ok::<_, Stop>(opt_text(src, v)?.unwrap_or_default());
        let o = |v: V| Ok::<_, Stop>(opt_text(src, v)?);
        let out = &mut self.out;
        match kind {
            Kind::Terminal => {
                let (tab_id, leaf_id) = (s(r[1])?, s(r[2])?);
                out.terminals.push(Terminal {
                    handle: s(r[0])?,
                    pane_key: {
                        // Exact capacity: one allocation, no growth (R9.2 changed-tick bound).
                        let mut k = String::with_capacity(tab_id.len() + 1 + leaf_id.len());
                        k.push_str(&tab_id);
                        k.push(':');
                        k.push_str(&leaf_id);
                        k.into_boxed_str()
                    },
                    tab_id,
                    leaf_id,
                    pty_id: o(r[7])?,
                    recorded_pane_key: o(r[8])?,
                    worktree_id: s(r[3])?,
                    agent_identity: o(r[9])?,
                    connected: flag(r[4]).unwrap_or_default(),
                    writable: flag(r[5]).unwrap_or_default(),
                    orphaned: flag(r[6]).unwrap_or_default(),
                    last_output_at: num(r[10]),
                    incarnation: o(r[11])?,
                });
            }
            Kind::Message => out.messages.push(Message {
                id: s(r[0])?,
                kind: s(r[1])?,
                sequence: num(r[2]).unwrap_or_default(),
                run_id: o(r[3])?,
                from: o(r[4])?,
                to: o(r[5])?,
                subject: o(r[6])?,
                read: num(r[7]).map(|n| n != 0),
            }),
            Kind::Worktree => {
                let id = s(r[0])?;
                for a in out.agents.get_mut(m.agents..).unwrap_or_default() {
                    a.worktree_id = id.clone();
                }
                out.worktrees.push(Worktree {
                    id,
                    repo_id: s(r[1])?,
                    path: s(r[2])?,
                    branch: o(r[4])?,
                    parent: o(r[5])?,
                    main: flag(r[6]),
                });
            }
            Kind::Agent => {
                let permission = matches!(r[5], V::Str(k) if k.bytes(src) == b"permission");
                let (blocked, blocked_source) = match r[4] {
                    V::Present => (Some(true), Some(BlockedSource::AgentWait)),
                    _ if permission => (Some(true), Some(BlockedSource::Permission)),
                    V::Null => (Some(false), Some(BlockedSource::AgentWait)),
                    _ => (None, None),
                };
                out.agents.push(Agent {
                    worktree_id: Box::default(), // set by the parent worktree row
                    pane_key: s(r[0])?,
                    parent_pane_key: o(r[2])?,
                    state: s(r[1])?,
                    agent_type: o(r[3])?,
                    blocked,
                    blocked_source,
                    address: o(r[6])?,
                    state_started_at: num(r[7]),
                    last_assistant_message: o(r[8])?,
                    program_kind: o(r[5])?,
                    program_message: o(r[9])?,
                    wait_source: o(r[10])?,
                    wait_reason: o(r[11])?,
                    wait_since: num(r[12]),
                });
            }
            Kind::Worker => out.workers.push(Worker {
                dispatch_id: s(r[0])?,
                task_id: o(r[1])?,
                run_id: o(r[2])?,
                terminal_handle: o(r[3])?,
                terminal_state: o(r[4])?,
                dispatch_status: o(r[5])?,
                worktree_id: o(r[6])?,
                liveness: o(r[7])?,
                liveness_source: o(r[8])?,
                observed_at: num(r[9]),
                outcome: o(r[10])?,
                requires_action: flag(r[11]),
                // `<ptyId>:<incarnationId>`; the ptyId holds a path and may hold `:` itself.
                incarnation: o(r[12])?.and_then(|e| {
                    let (_, i) = e.rsplit_once(':')?;
                    (!i.is_empty()).then(|| i.into())
                }),
            }),
            Kind::Run => out.runs.push(Run {
                id: s(r[0])?,
                coordinator_handle: o(r[1])?,
            }),
            Kind::Repo => out.repos.push(Repo {
                id: s(r[0])?,
                name: s(r[1])?,
                path: s(r[2])?,
                kind: o(r[3])?,
                remote: o(r[4])?,
            }),
            Kind::Installed => out.installed.push(InstalledAgent {
                id: s(r[0])?,
                name: o(r[1])?,
                is_default: flag(r[2]).unwrap_or_default(),
            }),
            Kind::Effort => out.efforts.push(s(r[0])?),
            Kind::Model => {
                let efforts = out.efforts.drain(m.efforts..).collect();
                out.models.push(CatalogModel {
                    id: s(r[0])?,
                    label: o(r[1])?,
                    is_default: flag(r[2]).unwrap_or_default(),
                    efforts,
                });
            }
            Kind::Project => {
                let repo_ids = out.strs.drain(m.strs..).collect();
                out.projects.push(Project {
                    id: s(r[0])?,
                    name: s(r[1])?,
                    repo_ids,
                });
            }
        }
        Ok(())
    }
}

/// Kept-field hash of one row, in slot order (key order in the JSON does not matter).
fn row_hash(src: &[u8], vals: &[V; N]) -> u64 {
    let mut h = DefaultHasher::new();
    for v in vals {
        match *v {
            V::Absent => h.write_u8(0),
            V::Null => h.write_u8(1),
            V::Present => h.write_u8(2),
            V::Str(s) => {
                h.write_u8(3);
                h.write(s.bytes(src));
                h.write_u8(0xff); // never in UTF-8: ends the string
            }
            V::Num(n) => {
                h.write_u8(4);
                h.write_i64(n);
            }
            V::Bool(b) => h.write_u8(if b { 5 } else { 6 }),
            V::Count(n) => {
                h.write_u8(7);
                h.write_u32(n);
            }
            V::List(x) => {
                h.write_u8(8);
                h.write_u64(x);
            }
            V::Rows { .. } => h.write_u8(9),
        }
    }
    h.finish()
}

fn opt_text(src: &[u8], v: V) -> Result<Option<Box<str>>, ScanError> {
    match v {
        V::Str(s) => unescape(s.bytes(src)).map(Some),
        _ => Ok(None),
    }
}

fn num(v: V) -> Option<i64> {
    match v {
        V::Num(n) => Some(n),
        _ => None,
    }
}

fn flag(v: V) -> Option<bool> {
    match v {
        V::Bool(b) => Some(b),
        _ => None,
    }
}

/// `truncated` / `hostScope.omittedHostIds` -> `Partial` (R4.5). A project list is also cut short
/// when a repo id or a row of it was dropped (expert-projects D4).
fn partial(method: Method, top: &[V; N], dropped: u32) -> Option<Partial> {
    if !matches!(
        method,
        Method::TerminalList | Method::WorktreePs | Method::ProjectList
    ) {
        return None;
    }
    let shown = match top[0] {
        V::Rows { n, .. } => n,
        _ => 0,
    };
    let omitted_hosts = match top[3] {
        V::Count(n) => n,
        _ => 0,
    };
    let truncated = top[1] == V::Bool(true) || (method == Method::ProjectList && dropped > 0);
    (truncated || omitted_hosts > 0).then(|| Partial {
        shown,
        total: num(top[2]).and_then(|n| u32::try_from(n).ok()),
        truncated,
        omitted_hosts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::MAX_ROWS;

    const T1: &str = r#"{"handle":"term_1","tabId":"tab-a","leafId":"leaf-1","worktreeId":"r1::/h/u/w","connected":true,"writable":true,"orphaned":false,"ptyId":"pty-1","title":"vim","preview":"$ ls","lastOutputAt":1700000000000}"#;
    const T2: &str = r#"{"handle":"term_2","tabId":"tab-b","leafId":"leaf-2","worktreeId":"r1::/h/u/w","connected":false,"writable":false,"orphaned":true,"recordedPaneKey":"tab-b:leaf-2","agentIdentity":"claude"}"#;

    fn terminals(rows: &[&str]) -> String {
        format!(r#"{{"terminals":[{}]}}"#, rows.join(","))
    }

    fn chk_at(m: Method, p: Path, json: &str) -> Result<(Check, Scratch), ReadError> {
        let mut s = Scratch::default();
        let c = check(m, p, json.as_bytes(), &mut s, &Snapshot::empty())?;
        Ok((c, s))
    }

    fn chk(m: Method, json: &str) -> (Check, Scratch) {
        chk_at(m, Path::Socket, json).unwrap()
    }

    fn shape_at(m: Method, p: Path, json: &str) -> (String, JsonType, JsonType) {
        let e = chk_at(m, p, json).map(|(c, _)| c).unwrap_err();
        assert_eq!((e.method, e.path), (m, p));
        assert!(build(m, p, json.as_bytes()).is_err(), "build agrees");
        match e.kind {
            ErrorKind::Shape {
                path,
                expected,
                got,
            } => (path.into(), expected, got),
            k => panic!("not shape: {k:?}"),
        }
    }

    fn shape(m: Method, json: &str) -> (String, JsonType, JsonType) {
        shape_at(m, Path::Socket, json)
    }

    fn built(m: Method, json: &str) -> Built {
        build(m, Path::Socket, json.as_bytes()).unwrap()
    }

    fn same(m: Method, x: &str, y: &str) -> bool {
        let (a, b) = (chk(m, x).1, chk(m, y).1);
        a.a == b.a && a.b == b.b
    }

    // ---- status.get ----

    #[test]
    fn status_get_builds_and_hashes() {
        let j = r#"{"runtimeId":"rt-1","appVersion":"1.4.259","runtimeProtocolVersion":3,"pid":7}"#;
        let (c, s) = chk(Method::StatusGet, j);
        assert_eq!(c.changed, Sections::STATUS);
        assert_eq!(s.a.len(), 1);
        let Built::Status(st) = built(Method::StatusGet, j) else {
            panic!()
        };
        assert_eq!(
            st,
            Status {
                app_version: "1.4.259".into(),
                runtime_id: "rt-1".into(),
                protocol: Some(3)
            }
        );
        assert!(same(
            Method::StatusGet,
            j,
            r#"{"pid":9,"appVersion":"1.4.259","runtimeProtocolVersion":3,"runtimeId":"rt-1"}"#
        ));
        assert!(!same(
            Method::StatusGet,
            j,
            r#"{"runtimeId":"rt-1","appVersion":"1.4.260","runtimeProtocolVersion":3}"#
        ));
    }

    #[test]
    fn status_get_required_and_optional() {
        assert_eq!(
            shape(Method::StatusGet, r#"{"runtimeId":"rt"}"#),
            ("appVersion".into(), JsonType::Str, JsonType::Missing)
        );
        assert_eq!(
            shape(Method::StatusGet, r#"{"runtimeId":1,"appVersion":"v"}"#),
            ("runtimeId".into(), JsonType::Str, JsonType::Num)
        );
        let long = format!(r#"{{"runtimeId":"rt","appVersion":"{}"}}"#, "9".repeat(65));
        assert_eq!(
            shape(Method::StatusGet, &long),
            ("appVersion".into(), JsonType::Str, JsonType::TooLong)
        );
        // Optional of another type reads as absent.
        let Built::Status(st) = built(
            Method::StatusGet,
            r#"{"runtimeId":"rt","appVersion":"v","runtimeProtocolVersion":"3"}"#,
        ) else {
            panic!()
        };
        assert_eq!(st.protocol, None);
        assert_eq!(
            shape(Method::StatusGet, "[]"),
            ("result".into(), JsonType::Obj, JsonType::Arr)
        );
    }

    // ---- CLI status ----

    #[test]
    fn cli_status_builds() {
        let j = r#"{"app":{"running":true},"runtime":{"state":"ready","reachable":true,"runtimeId":null,"appVersion":"1.4.259"}}"#;
        let (c, _) = chk(Method::CliStatus, j);
        assert_eq!(c.changed, Sections::EMPTY);
        let Built::CliStatus {
            reachable,
            runtime_id,
            app_version,
        } = built(Method::CliStatus, j)
        else {
            panic!()
        };
        assert!(reachable);
        assert_eq!(runtime_id, None);
        assert_eq!(app_version.as_deref(), Some("1.4.259"));
    }

    #[test]
    fn cli_status_check_hash_detects_change() {
        let j = r#"{"app":{"running":true},"runtime":{"state":"ready","reachable":true,"runtimeId":"rt","appVersion":"1.4.259"}}"#;
        let h = |j: &str| chk(Method::CliStatus, j).0.hash;
        assert_ne!(h(j), 0);
        let noise = j
            .replace(r#""running":true"#, r#""running":false"#)
            .replace(r#""state":"ready""#, r#""state":"x""#);
        assert_eq!(h(j), h(&noise));
        assert_ne!(h(j), h(&j.replace("1.4.259", "1.4.260")));
        assert_ne!(
            h(j),
            h(&j.replace(r#""reachable":true"#, r#""reachable":false"#))
        );
        assert_ne!(h(j), h(&j.replace(r#""rt""#, "null")));
    }

    #[test]
    fn cli_status_required() {
        assert_eq!(
            shape(Method::CliStatus, r#"{"runtime":{"state":"x"}}"#),
            (
                "runtime.reachable".into(),
                JsonType::Bool,
                JsonType::Missing
            )
        );
        assert_eq!(
            shape(Method::CliStatus, r#"{"runtime":null}"#),
            ("runtime".into(), JsonType::Obj, JsonType::Null)
        );
    }

    // ---- terminal.list ----

    #[test]
    fn terminal_list_builds_expected_rows() {
        let Built::Terminals(t) = built(Method::TerminalList, &terminals(&[T1, T2])) else {
            panic!()
        };
        assert_eq!(
            t[0],
            Terminal {
                handle: "term_1".into(),
                tab_id: "tab-a".into(),
                leaf_id: "leaf-1".into(),
                pane_key: "tab-a:leaf-1".into(),
                pty_id: Some("pty-1".into()),
                recorded_pane_key: None,
                worktree_id: "r1::/h/u/w".into(),
                agent_identity: None,
                connected: true,
                writable: true,
                orphaned: false,
                last_output_at: Some(1_700_000_000_000),
                incarnation: None,
            }
        );
        assert_eq!(t[1].pane_key.as_ref(), "tab-b:leaf-2");
        assert_eq!(t[1].recorded_pane_key.as_deref(), Some("tab-b:leaf-2"));
        assert_eq!(t[1].agent_identity.as_deref(), Some("claude"));
        assert_eq!(t[1].last_output_at, None);
    }

    #[test]
    fn terminal_list_row_drops() {
        let missing = T2.replace(r#""handle":"term_2","#, "");
        let (c, s) = chk(Method::TerminalList, &terminals(&[T1, &missing]));
        assert_eq!((c.dropped, s.a.len()), (1, 1));
        let wrong = T2.replace(r#""connected":false"#, r#""connected":"no""#);
        assert_eq!(
            chk(Method::TerminalList, &terminals(&[T1, &wrong]))
                .0
                .dropped,
            1
        );
        let long = T2.replace("term_2", &"x".repeat(65));
        assert_eq!(
            chk(Method::TerminalList, &terminals(&[T1, &long]))
                .0
                .dropped,
            1
        );
        // O-in-row over cap drops the row too (R4.7).
        let long_opt = T2.replace("claude", &"x".repeat(257));
        assert_eq!(
            chk(Method::TerminalList, &terminals(&[T1, &long_opt]))
                .0
                .dropped,
            1
        );
        // Non-object row.
        assert_eq!(
            chk(Method::TerminalList, &terminals(&[T1, "7"])).0.dropped,
            1
        );
        // Optional wrong type keeps the row.
        let opt = T2.replace(
            r#""agentIdentity":"claude""#,
            r#""agentIdentity":5,"ptyId":null"#,
        );
        let (c, _) = chk(Method::TerminalList, &terminals(&[T1, &opt]));
        assert_eq!(c.dropped, 0);
        let Built::Terminals(t) = built(Method::TerminalList, &terminals(&[&opt])) else {
            panic!()
        };
        assert_eq!(
            (t[0].agent_identity.as_deref(), t[0].pty_id.as_deref()),
            (None, None)
        );
    }

    #[test]
    fn terminal_list_all_rows_bad_is_shape() {
        let bad = T1.replace(r#""handle":"term_1""#, r#""handle":1"#);
        assert_eq!(
            shape(Method::TerminalList, &terminals(&[&bad, "null"])),
            ("terminals[0].handle".into(), JsonType::Str, JsonType::Num)
        );
        let missing = T2.replace(r#","orphaned":true"#, "");
        assert_eq!(
            shape(Method::TerminalList, &terminals(&[&missing])),
            (
                "terminals[0].orphaned".into(),
                JsonType::Bool,
                JsonType::Missing
            )
        );
        // Empty array is a valid, empty read.
        let (c, s) = chk(Method::TerminalList, r#"{"terminals":[]}"#);
        assert_eq!((c.dropped, s.a.len(), c.changed), (0, 0, Sections::EMPTY));
    }

    #[test]
    fn terminal_list_top_level_shape() {
        assert_eq!(
            shape(Method::TerminalList, r#"{"terminals":{}}"#),
            ("terminals".into(), JsonType::Arr, JsonType::Obj)
        );
        assert_eq!(
            shape(Method::TerminalList, r#"{"total":1}"#),
            ("terminals".into(), JsonType::Arr, JsonType::Missing)
        );
        // Duplicate kept key at top level: Shape.
        assert_eq!(
            shape(Method::TerminalList, r#"{"terminals":[],"terminals":[]}"#),
            ("terminals".into(), JsonType::Arr, JsonType::TooMany)
        );
    }

    #[test]
    fn terminal_list_duplicate_keys() {
        let dup = T2.replace(
            r#""handle":"term_2","#,
            r#""handle":"term_2","handle":"term_3","#,
        );
        assert_eq!(
            chk(Method::TerminalList, &terminals(&[T1, &dup])).0.dropped,
            1
        );
        let unknown = T2.replace(r#""handle":"term_2","#, r#""handle":"term_2","x":1,"x":2,"#);
        assert_eq!(
            chk(Method::TerminalList, &terminals(&[T1, &unknown]))
                .0
                .dropped,
            0
        );
    }

    #[test]
    fn terminal_list_hash_is_order_insensitive_and_ignores_unkept() {
        let a = terminals(&[T1, T2]);
        assert!(same(Method::TerminalList, &a, &terminals(&[T2, T1])));
        let noisy = T1
            .replace(r#""title":"vim""#, r#""title":"emacs""#)
            .replace(
                r#""preview":"$ ls""#,
                r#""preview":"$ make","prompt":{"x":[1,2]}"#,
            );
        assert!(same(Method::TerminalList, &a, &terminals(&[&noisy, T2])));
        // Key order inside a row does not matter.
        let reordered = r#"{"worktreeId":"r1::/h/u/w","lastOutputAt":1700000000000,"orphaned":false,"writable":true,"connected":true,"leafId":"leaf-1","tabId":"tab-a","handle":"term_1","ptyId":"pty-1"}"#;
        assert!(same(Method::TerminalList, &a, &terminals(&[T2, reordered])));
        let moved = T1.replace("1700000000000", "1700000000001");
        assert!(!same(Method::TerminalList, &a, &terminals(&[&moved, T2])));
        let flipped = T2.replace(r#""connected":false"#, r#""connected":true"#);
        assert!(!same(Method::TerminalList, &a, &terminals(&[T1, &flipped])));
    }

    #[test]
    fn terminal_list_compares_with_snapshot() {
        let a = terminals(&[T1, T2]);
        let (_, s) = chk(Method::TerminalList, &a);
        let mut snap = Snapshot::empty();
        snap.terminals.hashes = s.a.into();
        let mut s = Scratch::default();
        let c = check(
            Method::TerminalList,
            Path::Socket,
            terminals(&[T2, T1]).as_bytes(),
            &mut s,
            &snap,
        )
        .unwrap();
        assert_eq!(c.changed, Sections::EMPTY);
        let c = check(
            Method::TerminalList,
            Path::Socket,
            terminals(&[T1]).as_bytes(),
            &mut s,
            &snap,
        )
        .unwrap();
        assert_eq!(c.changed, Sections::TERMINALS);
    }

    #[test]
    fn terminal_list_partial() {
        let j = format!(
            r#"{{"terminals":[{T1}],"truncated":true,"totalCount":40,"hostScope":{{"omittedHostIds":["h1","h2"]}}}}"#
        );
        let (c, _) = chk(Method::TerminalList, &j);
        assert_eq!(
            c.partial,
            Some(Partial {
                shown: 1,
                total: Some(40),
                truncated: true,
                omitted_hosts: 2
            })
        );
        assert_eq!(c.changed, Sections::TERMINALS);
        let j = format!(
            r#"{{"terminals":[{T1}],"truncated":false,"hostScope":{{"omittedHostIds":[]}}}}"#
        );
        assert_eq!(chk(Method::TerminalList, &j).0.partial, None);
        // Partial flips with equal rows: still a change.
        let (_, s) = chk(Method::TerminalList, &terminals(&[T1]));
        let mut snap = Snapshot::empty();
        snap.terminals.hashes = s.a.into();
        let j = format!(r#"{{"terminals":[{T1}],"truncated":true}}"#);
        let c = check(
            Method::TerminalList,
            Path::Socket,
            j.as_bytes(),
            &mut Scratch::default(),
            &snap,
        )
        .unwrap();
        assert_eq!(c.changed, Sections::TERMINALS);
    }

    #[test]
    fn terminal_list_scanner_caps_are_shape() {
        let deep = format!(r#"{{"terminals":[{}]}}"#, "[".repeat(70) + &"]".repeat(70));
        let (_, _, got) = shape(Method::TerminalList, &deep);
        assert_eq!(got, JsonType::TooDeep);
        let many = format!(
            r#"{{"terminals":[{}]}}"#,
            vec![T1; MAX_ROWS as usize + 1].join(",")
        );
        let (path, _, got) = shape(Method::TerminalList, &many);
        assert_eq!(got, JsonType::TooMany);
        assert!(path.starts_with("terminals["), "{path}");
        let e = chk_at(Method::TerminalList, Path::Socket, r#"{"terminals":[}"#)
            .map(|(c, _)| c)
            .unwrap_err();
        assert!(matches!(e.kind, ErrorKind::Protocol(_)), "{e:?}");
    }

    // ---- orchestration.inbox ----

    const MSGS: &str = r#"{"messages":[{"id":"msg_1","type":"worker_done","sequence":4,"from_handle":"term_1","to_handle":null,"run_id":"run_1","subject":"s","body":"b","payload":{"x":1},"read":0},{"id":"msg_2","type":"ask","sequence":9}]}"#;

    #[test]
    fn inbox_builds_newest_and_rows() {
        let (c, s) = chk(Method::Inbox, MSGS);
        assert_eq!((c.changed, s.a.len()), (Sections::INBOX, 2));
        let Built::Inbox(i) = built(Method::Inbox, MSGS) else {
            panic!()
        };
        assert_eq!(i.newest, Some(9));
        assert_eq!(
            i.rows[0],
            Message {
                id: "msg_1".into(),
                sequence: 4,
                kind: "worker_done".into(),
                from: Some("term_1".into()),
                to: None,
                run_id: Some("run_1".into()),
                subject: Some("s".into()),
                read: Some(false),
            }
        );
        assert_eq!((i.rows[1].subject.as_deref(), i.rows[1].read), (None, None));
    }

    #[test]
    fn inbox_drops_and_ignored_fields() {
        let frac = MSGS.replace(r#""sequence":9"#, r#""sequence":9.5"#);
        assert_eq!(chk(Method::Inbox, &frac).0.dropped, 1);
        let body = MSGS.replace(r#""body":"b""#, r#""body":"changed""#);
        assert!(same(Method::Inbox, MSGS, &body));
        let read = MSGS.replace(r#""read":0"#, r#""read":1"#);
        assert!(!same(Method::Inbox, MSGS, &read));
        assert_eq!(
            shape(Method::Inbox, r#"{"messages":[{"id":"m","type":"t"}]}"#),
            (
                "messages[0].sequence".into(),
                JsonType::Num,
                JsonType::Missing
            )
        );
    }

    // ---- worktree.ps ----

    const PS_J: &str = r#"{"worktrees":[{"worktreeId":"r1::/h/u/a","repoId":"r1","path":"/h/u/a","branch":"refs/heads/main","isMainWorktree":true,"displayName":"a","agents":[
        {"paneKey":"t1:l1","state":"working","agentType":"claude","agentWait":null,"preview":"p"},
        {"paneKey":"t1:l2","state":"waiting","agentWait":{"since":5},"parentPaneKey":"t1:l1"}]},
      {"agents":[{"paneKey":"t2:l1","state":"idle","programStatus":{"kind":"permission","message":"m"}},{"paneKey":"t2:l2","state":"idle"}],"worktreeId":"r1::/h/u/b","repoId":"r1","path":"/h/u/b","parentWorktreeId":null}]}"#;

    #[test]
    fn ps_agent_wait_keeps_source_reason_and_since() {
        let j = r#"{"worktrees":[{"worktreeId":"w","repoId":"r","path":"/p","agents":[
            {"paneKey":"a","state":"waiting","agentWait":{"source":"prompt-text","reason":"agent-trust-workspace","since":42}},
            {"paneKey":"b","state":"working","agentWait":null},
            {"paneKey":"c","state":"waiting","agentWait":"odd"},
            {"paneKey":"d","state":"waiting","agentWait":{"reason":"LONG","since":7}}]}]}"#
            .replace("LONG", &"x".repeat(257));
        let Built::Ps { agents, .. } = built(Method::WorktreePs, &j) else {
            panic!()
        };
        let got: Vec<_> = agents
            .iter()
            .map(|a| {
                (
                    a.blocked,
                    a.wait_source.as_deref(),
                    a.wait_reason.as_deref(),
                    a.wait_since,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (
                    Some(true),
                    Some("prompt-text"),
                    Some("agent-trust-workspace"),
                    Some(42)
                ),
                (Some(false), None, None, None),
                (Some(true), None, None, None),
                (Some(true), None, None, Some(7)),
            ]
        );
    }

    #[test]
    fn ps_builds_worktrees_and_agents_with_blocked_flag() {
        let (c, s) = chk(Method::WorktreePs, PS_J);
        assert_eq!(c.changed, Sections::WORKTREES | Sections::AGENTS);
        assert_eq!((s.a.len(), s.b.len()), (2, 4));
        let Built::Ps { worktrees, agents } = built(Method::WorktreePs, PS_J) else {
            panic!()
        };
        assert_eq!(
            worktrees[0],
            Worktree {
                id: "r1::/h/u/a".into(),
                repo_id: "r1".into(),
                path: "/h/u/a".into(),
                branch: Some("refs/heads/main".into()),
                parent: None,
                main: Some(true),
            }
        );
        assert_eq!(worktrees[1].main, None);
        let got: Vec<_> = agents
            .iter()
            .map(|a| (&*a.worktree_id, &*a.pane_key, a.blocked, a.blocked_source))
            .collect();
        assert_eq!(
            got,
            [
                (
                    "r1::/h/u/a",
                    "t1:l1",
                    Some(false),
                    Some(BlockedSource::AgentWait)
                ),
                (
                    "r1::/h/u/a",
                    "t1:l2",
                    Some(true),
                    Some(BlockedSource::AgentWait)
                ),
                (
                    "r1::/h/u/b",
                    "t2:l1",
                    Some(true),
                    Some(BlockedSource::Permission)
                ),
                ("r1::/h/u/b", "t2:l2", None, None),
            ]
        );
        assert_eq!(agents[1].parent_pane_key.as_deref(), Some("t1:l1"));
        assert_eq!(agents[0].agent_type.as_deref(), Some("claude"));
    }

    #[test]
    fn ps_dropped_worktree_drops_its_agents() {
        let j = PS_J.replace(r#""repoId":"r1","path":"/h/u/b""#, r#""repoId":"r1""#);
        let (c, s) = chk(Method::WorktreePs, &j);
        assert_eq!((c.dropped, s.a.len(), s.b.len()), (1, 1, 2));
        let Built::Ps { agents, .. } = built(Method::WorktreePs, &j) else {
            panic!()
        };
        assert_eq!(agents.len(), 2);
        // A bad agent drops only that agent.
        let j = PS_J.replace(
            r#"{"paneKey":"t2:l2","state":"idle"}"#,
            r#"{"paneKey":"t2:l2"}"#,
        );
        let (c, s) = chk(Method::WorktreePs, &j);
        assert_eq!((c.dropped, s.a.len(), s.b.len()), (1, 2, 3));
        // `agents` is row-required.
        let j = r#"{"worktrees":[{"worktreeId":"w","repoId":"r","path":"/p"}]}"#;
        assert_eq!(
            shape(Method::WorktreePs, j),
            (
                "worktrees[0].agents".into(),
                JsonType::Arr,
                JsonType::Missing
            )
        );
    }

    #[test]
    fn ps_all_agents_bad_is_shape() {
        let j = PS_J.replace(r#""state":"#, r#""status":"#);
        assert_eq!(
            shape(Method::WorktreePs, &j),
            (
                "worktrees[0].agents[0].state".into(),
                JsonType::Str,
                JsonType::Missing
            )
        );
        // One worktree's agents all bad, another's fine: rows drop, read succeeds.
        let j = PS_J
            .replace(r#"{"paneKey":"t2:l1","#, r#"{"paneKey":1,"#)
            .replace(r#""paneKey":"t2:l2""#, r#""paneKey":2"#);
        let (c, s) = chk(Method::WorktreePs, &j);
        assert_eq!((c.dropped, s.a.len(), s.b.len()), (2, 2, 2));
        // Worktrees with empty agent arrays are fine.
        let j = r#"{"worktrees":[{"worktreeId":"w","repoId":"r","path":"/p","agents":[]}]}"#;
        assert_eq!(chk(Method::WorktreePs, j).1.b.len(), 0);
        // A dropped worktree's valid agents do not count: every surviving agent bad is Shape.
        let j = r#"{"worktrees":[{"worktreeId":"w1","path":"/p","agents":[{"paneKey":"t:l","state":"idle"}]},{"worktreeId":"w2","repoId":"r","path":"/q","agents":[{"paneKey":"t:m"}]}]}"#;
        assert_eq!(
            shape(Method::WorktreePs, j),
            (
                "worktrees[1].agents[0].state".into(),
                JsonType::Str,
                JsonType::Missing
            )
        );
    }

    #[test]
    fn ps_sections_change_independently() {
        let agent_moved = PS_J.replace(r#""state":"working""#, r#""state":"idle""#);
        let (x, y) = (
            chk(Method::WorktreePs, PS_J).1,
            chk(Method::WorktreePs, &agent_moved).1,
        );
        assert_eq!(x.a, y.a);
        assert_ne!(x.b, y.b);
        // Same agent under another worktree is a different agent row.
        let swapped = PS_J.replace("r1::/h/u/a", "r1::/h/u/z");
        let y = chk(Method::WorktreePs, &swapped).1;
        assert_ne!(x.b, y.b);
        // Ignored: displayName, preview.
        let noisy = PS_J
            .replace(r#""displayName":"a""#, r#""displayName":"b""#)
            .replace(r#""preview":"p""#, r#""preview":"q""#);
        assert!(same(Method::WorktreePs, PS_J, &noisy));
        // Kept: a new wait `since` publishes a change (D1).
        let waited = PS_J.replace(r#"{"since":5}"#, r#"{"since":6}"#);
        assert!(!same(Method::WorktreePs, PS_J, &waited));
        // Kept: the permission text an expert turn shows (experts D6a 5).
        let asked = PS_J.replace(r#""message":"m""#, r#""message":"n""#);
        assert!(!same(Method::WorktreePs, PS_J, &asked));
    }

    // ---- terminal.show ----

    #[test]
    fn show_blocked_flag() {
        let b = |j: &str| chk(Method::TerminalShow, j).0.blocked;
        assert_eq!(
            b(r#"{"terminal":{"handle":"term_1","agentWait":{"kind":"x"}}}"#),
            Some(true)
        );
        assert_eq!(
            b(r#"{"terminal":{"handle":"term_1","agentWait":null}}"#),
            Some(false)
        );
        assert_eq!(b(r#"{"terminal":{"handle":"term_1","preview":"x"}}"#), None);
        assert_eq!(
            chk(Method::TerminalShow, r#"{"terminal":{"handle":"term_1"}}"#)
                .0
                .changed,
            Sections::EMPTY
        );
    }

    #[test]
    fn show_check_yields_blocked_and_handle_hash() {
        let c = |j: &str| chk(Method::TerminalShow, j).0;
        let x = c(r#"{"terminal":{"handle":"term_1","agentWait":{"kind":"x"},"preview":"a"}}"#);
        assert_eq!((x.blocked, x.hash), (Some(true), key_hash(b"term_1")));
        let x = c(r#"{"terminal":{"handle":"term_1","agentWait":null}}"#);
        assert_eq!((x.blocked, x.hash), (Some(false), key_hash(b"term_1")));
        let x = c(r#"{"terminal":{"handle":"term_2"}}"#);
        assert_eq!((x.blocked, x.hash), (None, key_hash(b"term_2")));
    }

    #[test]
    fn show_required() {
        assert_eq!(
            shape(Method::TerminalShow, r#"{"terminal":{"agentWait":null}}"#),
            ("terminal.handle".into(), JsonType::Str, JsonType::Missing)
        );
        assert_eq!(
            shape(Method::TerminalShow, r#"{"handle":"term_1"}"#),
            ("terminal".into(), JsonType::Obj, JsonType::Missing)
        );
    }

    // ---- orchestration.workerList ----

    const WORKERS: &str = r#"{"workers":[{"dispatchId":"ctx_1","taskId":"task_1","runId":"run_1","agentTerminalHandle":"term_1","terminalState":"active","dispatchStatus":"dispatched","taskTitle":"t","resource":{"worktreeId":"r1::/h/u/a","endpointIncarnation":"r1::/h/u/a@@9f:inc-1","archive":{"x":{"y":1}}},"projection":{"liveness":{"verdict":"alive","source":"pty","observedAt":1700000000000},"outcome":"none","attention":{"requiresAction":true},"stage":{"a":[1]}}},{"dispatchId":"ctx_2","taskId":null,"resource":null}],"page":{"hasMore":false,"nextCursor":null},"scope":{"source":"all"}}"#;

    #[test]
    fn worker_list_builds() {
        let (c, s) = chk(Method::WorkerList, WORKERS);
        assert_eq!((c.changed, s.a.len()), (Sections::WORKERS, 2));
        let Built::Workers(w) = built(Method::WorkerList, WORKERS) else {
            panic!()
        };
        assert_eq!(
            w[0],
            Worker {
                dispatch_id: "ctx_1".into(),
                task_id: Some("task_1".into()),
                run_id: Some("run_1".into()),
                terminal_handle: Some("term_1".into()),
                terminal_state: Some("active".into()),
                dispatch_status: Some("dispatched".into()),
                worktree_id: Some("r1::/h/u/a".into()),
                liveness: Some("alive".into()),
                liveness_source: Some("pty".into()),
                observed_at: Some(1_700_000_000_000),
                outcome: Some("none".into()),
                requires_action: Some(true),
                incarnation: Some("inc-1".into()),
            }
        );
        assert_eq!(
            (w[1].task_id.as_deref(), w[1].worktree_id.as_deref()),
            (None, None)
        );
        let noisy = WORKERS
            .replace(r#""taskTitle":"t""#, r#""taskTitle":"u""#)
            .replace(r#""a":[1]"#, r#""a":[2]"#);
        assert!(same(Method::WorkerList, WORKERS, &noisy));
    }

    #[test]
    fn worker_list_required() {
        let j = WORKERS.replace(r#""hasMore":false,"#, "");
        assert_eq!(
            shape(Method::WorkerList, &j),
            ("page.hasMore".into(), JsonType::Bool, JsonType::Missing)
        );
        let j = WORKERS.replace(r#""dispatchId":"ctx_2""#, r#""dispatchId":null"#);
        assert_eq!(chk(Method::WorkerList, &j).0.dropped, 1);
        let long = WORKERS.replace(
            r#""nextCursor":null"#,
            &format!(r#""nextCursor":"{}""#, "c".repeat(1025)),
        );
        assert_eq!(
            shape(Method::WorkerList, &long),
            ("page.nextCursor".into(), JsonType::Str, JsonType::TooLong)
        );
    }

    #[test]
    fn worker_list_cli_scope_must_be_all() {
        let run = WORKERS.replace(r#""source":"all""#, r#""source":"run""#);
        assert_eq!(
            shape_at(Method::WorkerList, Path::Cli, &run),
            ("scope.source".into(), JsonType::Str, JsonType::Str)
        );
        assert!(chk_at(Method::WorkerList, Path::Socket, &run).is_ok());
        assert!(chk_at(Method::WorkerList, Path::Cli, WORKERS).is_ok());
        let none = WORKERS.replace(r#","scope":{"source":"all"}"#, "");
        assert!(chk_at(Method::WorkerList, Path::Cli, &none).is_ok());
    }

    #[test]
    fn worker_list_paging_accumulates_across_pages() {
        let p1 = r#"{"workers":[{"dispatchId":"ctx_1"},{"dispatchId":"ctx_2"}],"page":{"hasMore":true,"nextCursor":"c\/2"}}"#;
        let p2 =
            r#"{"workers":[{"dispatchId":"ctx_3"}],"page":{"hasMore":false,"nextCursor":null}}"#;
        let all = r#"{"workers":[{"dispatchId":"ctx_3"},{"dispatchId":"ctx_1"},{"dispatchId":"ctx_2"}],"page":{"hasMore":false}}"#;
        let mut s = Scratch::default();
        let c = check_page(Method::WorkerList, Path::Socket, p1.as_bytes(), &mut s).unwrap();
        assert_eq!(c.has_more, Some(true));
        assert_eq!(
            c.cursor.map(|sp| sp.bytes(p1.as_bytes())),
            Some(&b"c\\/2"[..])
        );
        let c = check_page(Method::WorkerList, Path::Socket, p2.as_bytes(), &mut s).unwrap();
        assert_eq!(
            (c.has_more, c.cursor, c.changed),
            (Some(false), None, Sections::EMPTY)
        );
        assert_eq!(s.a.len(), 3);
        let mut snap = Snapshot::empty();
        snap.workers.hashes = chk(Method::WorkerList, all).1.a.into();
        assert_eq!(
            compare(Method::WorkerList, &mut s, &snap, None),
            Sections::EMPTY
        );
        // Single-page `check` misses ctx_3: changed.
        let mut s = Scratch::default();
        let c = check(
            Method::WorkerList,
            Path::Socket,
            p1.as_bytes(),
            &mut s,
            &snap,
        )
        .unwrap();
        assert_eq!(c.changed, Sections::WORKERS);
    }

    // ---- orchestration.runList ----

    #[test]
    fn run_list_builds() {
        let j = r#"{"runs":[{"id":"run_1","coordinator_handle":"term_1","objective":"o"},{"id":"run_2","coordinator_handle":null}],"nextCursor":null}"#;
        let Built::Runs(r) = built(Method::RunList, j) else {
            panic!()
        };
        assert_eq!(
            &*r,
            [
                Run {
                    id: "run_1".into(),
                    coordinator_handle: Some("term_1".into())
                },
                Run {
                    id: "run_2".into(),
                    coordinator_handle: None
                },
            ]
        );
        assert_eq!(chk(Method::RunList, j).0.changed, Sections::RUNS);
    }

    #[test]
    fn run_list_concise_rows_are_shape() {
        let j = r#"{"runs":[{"id":"run_1","status":"active"},{"id":"run_2"}]}"#;
        assert_eq!(
            shape(Method::RunList, j),
            (
                "runs[0].coordinator_handle".into(),
                JsonType::Any,
                JsonType::Missing
            )
        );
        let j = r#"{"runs":[{"id":"run_1","coordinator_handle":"term_1"},{"id":"run_2"}]}"#;
        assert_eq!(chk(Method::RunList, j).0.dropped, 1);
    }

    #[test]
    fn run_list_cursor_and_id_hashes_in_row_order() {
        let j = r#"{"runs":[{"id":"run_9","coordinator_handle":null},{"id":"run_8"},{"id":"run_7","coordinator_handle":"term_1"}],"nextCursor":"n1"}"#;
        let (c, s) = chk(Method::RunList, j);
        assert_eq!(c.cursor.map(|sp| sp.bytes(j.as_bytes())), Some(&b"n1"[..]));
        assert_eq!((c.dropped, c.has_more), (1, None));
        assert_eq!(s.b, [key_hash(b"run_9"), key_hash(b"run_7")]);
        // Id hash ignores coordinator_handle; the row hash does not.
        let moved = j.replace(r#""term_1""#, r#""term_2""#);
        let (_, t) = chk(Method::RunList, &moved);
        assert_eq!(s.b, t.b);
        assert_ne!(s.a, t.a);
        let last = j.replace(r#""n1""#, "null");
        assert_eq!(chk(Method::RunList, &last).0.cursor, None);
    }

    // ---- repo.list ----

    #[test]
    fn repo_list_builds() {
        let j = r#"{"repos":[{"id":"r1","displayName":"repo-1","path":"C:\\h\\u\\r","kind":"git","gitRemoteIdentity":{"canonicalKey":"github.com/o/r","host":"github.com"},"repoIcon":{}},{"id":"r2","displayName":"repo-2","path":"/h/u/f","kind":7}]}"#;
        let Built::Repos(r) = built(Method::RepoList, j) else {
            panic!()
        };
        assert_eq!(
            r[0],
            Repo {
                id: "r1".into(),
                name: "repo-1".into(),
                path: "C:\\h\\u\\r".into(),
                kind: Some("git".into()),
                remote: Some("github.com/o/r".into()),
            }
        );
        assert_eq!((r[1].kind.as_deref(), r[1].remote.as_deref()), (None, None));
        assert_eq!(chk(Method::RepoList, j).0.changed, Sections::REPOS);
    }

    #[test]
    fn repo_list_shape() {
        assert_eq!(
            shape(Method::RepoList, r#"{"repos":{"id":"r1"}}"#),
            ("repos".into(), JsonType::Arr, JsonType::Obj)
        );
        let long = format!(
            r#"{{"repos":[{{"id":"r","displayName":"d","path":"{}"}}]}}"#,
            "p".repeat(4097)
        );
        assert_eq!(
            shape(Method::RepoList, &long),
            ("repos[0].path".into(), JsonType::Str, JsonType::TooLong)
        );
    }

    // ---- project.list ----

    #[test]
    fn project_list_builds_and_drops_non_string_ids() {
        let j = r#"{"projects":[{"id":"p1","displayName":"P","sourceRepoIds":["r1",2,null,"r2"]},{"id":"p2","displayName":"Q","sourceRepoIds":[]}]}"#;
        let Built::Projects(p) = built(Method::ProjectList, j) else {
            panic!()
        };
        assert_eq!(
            p[0],
            Project {
                id: "p1".into(),
                name: "P".into(),
                repo_ids: ["r1".into(), "r2".into()].into(),
            }
        );
        assert!(p[1].repo_ids.is_empty());
        assert!(!same(
            Method::ProjectList,
            j,
            &j.replace(r#""r2"]"#, r#""r3"]"#)
        ));
    }

    #[test]
    fn project_list_drops() {
        let long = format!(
            r#"{{"projects":[{{"id":"p1","displayName":"P","sourceRepoIds":["{}"]}},{{"id":"p2","displayName":"Q","sourceRepoIds":["r"]}}]}}"#,
            "r".repeat(257)
        );
        assert_eq!(chk(Method::ProjectList, &long).0.dropped, 1);
        let Built::Projects(p) = built(Method::ProjectList, &long) else {
            panic!()
        };
        assert_eq!(&*p[0].repo_ids, [Box::<str>::from("r")]);
        assert_eq!(
            shape(
                Method::ProjectList,
                r#"{"projects":[{"id":"p","displayName":"P"}]}"#
            ),
            (
                "projects[0].sourceRepoIds".into(),
                JsonType::Arr,
                JsonType::Missing
            )
        );
    }
}
