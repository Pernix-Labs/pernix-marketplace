//! `Core`: open repos, the index, derived data, event log, logins, config. Every write =
//! verify actor -> channel table -> load -> rules -> save -> index -> events (design "Overview").

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pernix_model::chat::{
    ChatId, HelpState, HelpView, NoAnswerReason, ReplyKeyFile, SentFile, Taken,
};
use pernix_model::note;
use pernix_model::text::{
    check_message_note, check_message_text, parse_handle, parse_machine_name, parse_project_key,
    parse_repo_key,
};
use pernix_model::wire::{
    self, ActorView, AssigneeView, AssignmentView, AttachmentView, BoardQuery, CiWait, EventView,
    ExpertReason, HistoryView, ItemView, MoveVerdictView, MoveView, Needs, NoteState, NoteView,
    PostView, QaView, ReadMark, ReviewView, RoundView, RunView, SealView, Staged, SubmissionView,
    ThreadStateView, ThreadView,
};
use pernix_model::{
    AI_HELP_AGENTS, Actor, AgentFile, AgentName, AiHelpRefusal, Assignee, AttachmentId, Author,
    Channel, ChatAnswer, ChatChange, ChatEvent, ChatFile, ChatHead, ChatNote, ChatRefusal,
    ChatReply, ChatSource, ChatView, Command, CreateItem, EntryFile, FlagSet, HELP_CHAT_AGENTS,
    Handle, IdemKey, Item, ItemId, ItemType, MachineName, MediaType, MessageId, Millis, ModelName,
    Observations, Op, PostId, ProjectKey, QaPhase, ReplySource, RepoKey, Role, RoleAgent,
    RuleError, SealCheck, TextError, TextField, ThreadId, ThreadState, Turn, TurnFile, TurnState,
};
use pernix_orca::Sections;
use pernix_rules::matrix::{Matrix, MatrixSource};
use pernix_rules::{Inputs, MoveVerdict, ROUND_CAP, counts_toward_cap, fingerprint, moves};
use pernix_store::{
    Begin, DefaultPolicy, Due, Entry, FetchJob, FetchResult, GitEnv, Index, Opening, PushJob,
    PushResult, Repo, RepoOpts, SealState, StoreError, StoreLock, Who,
};

use crate::board::{self, IndexBoard};
use crate::catalog;
use crate::channels::{CHANNELS, ChannelNotAllowed, check, tag};
use crate::chats::KeyRec;
use crate::ci::{
    self, CiStatus, Decision, Fail, GitHub, MergeDone, MergeJob, Outcome, Recorder, Round,
};
use crate::clock::{Clock, Entropy};
use crate::derived::{Derived, Started, dependents, derive, seen, unseen};
use crate::events::{ActorKey, EventLog, Parts, actor_key, actor_view, store_code, view};
use crate::help::{
    Doing, Entry as HelpEntry, HelpCtx, HelpJob, HelpResult, IDLE_MS, MAX_TERMINALS,
    ORCA_MESSAGE_MAX, ORPHAN, RETIRED, SETUP, SetupFile, StartFail, StartOf, Starting, Stop, Term,
    TwoReads, Typed, UNKNOWN, agent_name, all_read, complete, doing, in_folder, no_answer_text,
    read_at, typed_text, wait_text,
};
use crate::lease::{LeaseRef, Leases, START_LEASE};
use crate::liveness::{self, LiveTracker, Open};
use crate::logins::{Logins, valid_login};
use crate::messages::{self, Messages};
use crate::orca::{Published, up};
use crate::pause::{self, agent_row};
use crate::reads::Reads;
use crate::roots::{self, Root};
use crate::sched::{Flight, STAGING_TTL_MS, SlotIx};
use crate::settings::{self, Settings};
use crate::verify::TermIndex;
use crate::watch::{ArmCtx, Armed, KeyRef, Watch, WatchArgs};

/// The daemon data dir (`$HOME/.pernix`, `%USERPROFILE%\.pernix`); P8 may move it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataDir(pub PathBuf);

impl DataDir {
    /// Creates the dir owner-only (0700; owner-only DACL on Windows).
    pub fn create(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700))?;
        }
        // Windows: the owner-only DACL is set by task 8 through a pernix-api helper the daemon calls right after this.
        Ok(())
    }
}

/// Engine configuration; tests inject clock, entropy, git env and the Orca reader config.
pub struct Config {
    pub data: DataDir,
    /// In-progress item limit when `<data>/settings.json` has none (daemon `--cap`, default 3).
    pub cap: u16,
    /// `credential_filter` on (DE10).
    pub git: GitEnv,
    pub orca: pernix_orca::Config,
    /// `--orca-install-dir`.
    pub orca_install_dir: Option<PathBuf>,
    pub clock: Arc<dyn Clock>,
    pub entropy: Arc<dyn Entropy>,
    /// CI recorder port (`GhCli` in the daemon); no default, so every site picks one (R11.2).
    pub github: Arc<dyn GitHub>,
}

/// Fixed-capacity ring, oldest dropped.
#[derive(Debug)]
pub struct Ring<T, const N: usize> {
    buf: std::collections::VecDeque<T>,
}

impl<T, const N: usize> Ring<T, N> {
    pub fn new() -> Self {
        Ring {
            buf: std::collections::VecDeque::with_capacity(N),
        }
    }

    pub fn push(&mut self, v: T) {
        if self.buf.len() == N {
            self.buf.pop_front();
        }
        self.buf.push_back(v);
    }

    pub fn last(&self) -> Option<&T> {
        self.buf.back()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.buf.iter()
    }
}

impl<T, const N: usize> Default for Ring<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Screen 12 row state (R15.2), from the slot's last push/fetch/open error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoState {
    InSync,
    LocalCommitsOnly,
    PushFailing { reason: Box<str> },
    PushNeedsCredentials { command: Box<str> },
    FetchFailing { reason: Box<str> },
    FetchNeedsCredentials { command: Box<str> },
    NeedsLogin,
    SkippedNotGit,
    Unreadable { reason: Box<str> },
}

/// Last successful network operations of a slot, and the last staging sweep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LastOps {
    pub push: Option<Millis>,
    pub fetch: Option<Millis>,
    pub sweep: Option<Millis>,
}

/// One Orca repo: open `Repo` or the reason it is not.
#[derive(Debug)]
pub struct Slot {
    pub repo: Option<Repo>,
    pub orca_id: Box<str>,
    /// Orca display name (`Root.name`).
    pub name: Box<str>,
    pub path: PathBuf,
    /// Non-git Orca repo kind: `skipped-not-git`, never opened (R12.1).
    pub folder: bool,
    /// Orca canonical remote key of the repo (`Root.remote`).
    pub remote: Option<Box<str>>,
    pub state: RepoState,
    pub last: LastOps,
    pub reports: Ring<StoreError, 16>,
    pub flight: Flight,
    /// Waiting for its first fetch on `pernix-net` (fetch-off-core-lock C4); `repo` is `None`.
    pub opening: Option<Opening>,
    pub retry: Retry,
}

/// How a closed slot opens again off the core lock (it_432d0be173).
#[derive(Debug, Default)]
pub struct Retry {
    /// Next try. Set while one runs: own logins changed, so its result is dropped.
    at: Option<Millis>,
    /// Failed tries so far; the pause grows with it.
    tries: u32,
    /// `OpenJob::id` of the try that runs now.
    running: Option<u64>,
    /// Asked for while one runs: if that one fails, the next is due at once.
    again: bool,
    /// Login and machine of the `repo login` that left the slot closed.
    bind: Option<(Box<str>, Option<MachineName>)>,
}

/// Pause after the first failed open; it doubles up to `RETRY_MAX_MS`.
const RETRY_MS: i64 = 5_000;
const RETRY_MAX_MS: i64 = 300_000;

/// Outcome of an open and its first fetch, as `Opening::finish` gives it.
type Opened = Result<(Repo, Vec<StoreError>, Option<StoreError>), (StoreError, Option<StoreError>)>;

/// One new try to open a closed repo. Runs off the core lock and off `pernix-net`.
pub struct OpenJob {
    pub key: SlotKey,
    pub id: u64,
    bind: Option<(Box<str>, Option<MachineName>)>,
    /// Login an automatic bind would use (`auto_bind`).
    auto: Option<Box<str>>,
    own: Vec<Box<str>>,
    git: GitEnv,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
}

impl OpenJob {
    /// The whole open, first fetch included. A refusal comes before the first write.
    pub fn run(&self) -> Opened {
        let path = &self.key.1;
        let own: Vec<&str> = self.own.iter().map(|l| &**l).collect();
        let opts = |login| RepoOpts {
            path,
            login,
            own_logins: &own,
            policy: &DefaultPolicy,
            git: self.git.clone(),
            crash_at: None,
        };
        let fail = |e| (e, None);
        let bind = self.bind.as_ref().map(|(l, _)| &**l);
        let login = match (Repo::check(&opts(bind)), self.auto.as_deref()) {
            (Err(StoreError::UserUnset), Some(auto)) => {
                Repo::check(&opts(Some(auto))).map_err(fail)?;
                // A mark that fails for good leaves the login needed, as in `auto_bind`.
                Repo::mark_bind(&self.git, path, None).map_err(|e| match e.passes() {
                    true => fail(e),
                    false => (StoreError::UserUnset, Some(e)),
                })?;
                Some(auto)
            }
            (r, _) => {
                r.map_err(fail)?;
                if bind.is_some() {
                    // Again, because the mark of `bind_login` can have failed too.
                    Repo::mark_bind(&self.git, path, bind).map_err(fail)?;
                }
                bind
            }
        };
        let machine = self.bind.as_ref().and_then(|(_, m)| m.as_ref());
        let now = self.clock.now();
        let (mut repo, mut reports, fetch_err) =
            match Repo::begin(&opts(login), now).map_err(fail)? {
                Begin::Open(repo, reports) => (repo, reports, None),
                Begin::Fetch(op) => {
                    let r = op.job().run();
                    op.finish(r, &own, &DefaultPolicy, now)?
                }
            };
        match machine {
            Some(m) => reports.extend(repo.set_machine(m).err()),
            None => name_machine(&*self.entropy, &mut repo, &mut reports),
        }
        Ok((repo, reports, fetch_err))
    }
}

impl Slot {
    /// Closed by `e`: its state, and the next try when `e` passes by itself.
    fn close(&mut self, e: StoreError, now: Millis) {
        self.state = open_state(&self.orca_id, &e);
        self.retry.at = e.passes().then(|| {
            let pause = (RETRY_MS << self.retry.tries.min(6)).min(RETRY_MAX_MS);
            Millis(now.0.saturating_add(pause))
        });
        self.retry.tries = self.retry.tries.saturating_add(1);
        // The same failure on every try is reported once.
        if self.reports.last() != Some(&e) {
            self.reports.push(e);
        }
    }

    /// Its store lock, still held, ending its open or pending repo.
    fn take_lock(&mut self) -> Option<StoreLock> {
        let repo = self.repo.take().map(Repo::into_lock);
        repo.or_else(|| self.opening.take().map(Opening::into_lock))
    }

    /// Closed by an open error, with no try running.
    fn can_retry(&self) -> bool {
        matches!(self.state, RepoState::Unreadable { .. }) && self.retry.running.is_none()
    }

    /// `pernix.user` of the open repo, else of the pending one.
    pub fn login(&self) -> Option<&str> {
        match (&self.repo, &self.opening) {
            (Some(r), _) => Some(r.login()),
            (None, Some(o)) => Some(o.login()),
            (None, None) => None,
        }
    }

    /// `pernix.machine` of the open repo, else of the pending one.
    pub fn machine(&self) -> Option<MachineName> {
        match (&self.repo, &self.opening) {
            (Some(r), _) => r.machine(),
            (None, Some(o)) => o.machine(),
            (None, None) => None,
        }
    }

    fn root(&self) -> Root {
        Root {
            orca_id: self.orca_id.clone(),
            name: self.name.clone(),
            path: self.path.clone(),
            folder: self.folder,
            remote: self.remote.clone(),
        }
    }

    /// Why this slot has no open repo (see `refusal`).
    pub fn refusal(&self) -> CoreError {
        refusal(&self.orca_id, self.opening.is_some(), &self.state)
    }

    /// The code of `refusal`, for a slot without an open repo.
    pub(crate) fn closed_code(&self) -> ExpertReason {
        match self.state {
            _ if self.opening.is_some() => ExpertReason::RepoOpening,
            RepoState::NeedsLogin | RepoState::SkippedNotGit => ExpertReason::RepoNotSetUp,
            _ => ExpertReason::RepoClosed,
        }
    }
}

/// Why a slot has no open repo: `Pending` while its first fetch runs, else the closed reason with
/// the next step (it_dd45ee26dc).
fn refusal(orca_id: &str, opening: bool, state: &RepoState) -> CoreError {
    if opening {
        return CoreError::Pending(format!("repo {orca_id}: first fetch pending").into());
    }
    CoreError::Closed(closed_text(orca_id, state))
}

/// The reason and next step of a closed slot.
fn closed_text(orca_id: &str, state: &RepoState) -> Box<str> {
    let why = match state {
        RepoState::NeedsLogin => {
            format!("needs a login: run `pernix repo login {orca_id} --login <login>`")
        }
        RepoState::SkippedNotGit => "is not a git checkout, so pernix does not open it".to_owned(),
        RepoState::Unreadable { reason } => format!("cannot be read: {reason}"),
        _ => "is not open".to_owned(),
    };
    format!("repo {orca_id}: {why}").into()
}

/// The open repo of a slot, else why it is closed.
fn open_repo(s: &Slot) -> Result<&Repo, CoreError> {
    s.repo.as_ref().ok_or_else(|| s.refusal())
}

/// The open repo of a slot, else why it is closed.
pub(crate) fn open_repo_mut(s: &mut Slot) -> Result<&mut Repo, CoreError> {
    let Slot {
        repo,
        orca_id,
        opening,
        state,
        ..
    } = s;
    match repo.as_mut() {
        Some(r) => Ok(r),
        None => Err(refusal(orca_id, opening.is_some(), state)),
    }
}

/// A slot's repo (`orca_id`, path): net folds find their slot by it, not by position.
pub type SlotKey = (Box<str>, PathBuf);

/// First handle -> stderr line of a paused project's agent (pause-agents C6).
pub type PausedLines = Arc<std::sync::Mutex<Arc<HashMap<Handle, Box<str>>>>>;

/// Reason chars in the `Pernix-Paused` header: the CLI refuses a response head over 4 KiB.
/// The full reason stays in the watch line and `pernix project show` (foreman ruling).
const HEADER_REASON_CHARS: usize = 200;

/// R3.7 text: `Agents are paused in <project>: <reason>. Wait for resume.`
fn paused_line(project: &str, reason: Option<&str>) -> Box<str> {
    // One header line: a reason's line breaks become spaces; a long reason is cut at a char.
    let reason = reason.map(|r| {
        let mut out: String = r
            .chars()
            .take(HEADER_REASON_CHARS)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if r.chars().nth(HEADER_REASON_CHARS).is_some() {
            out.push_str("...");
        }
        out
    });
    match reason {
        Some(r) => format!("Agents are paused in {project}: {r}. Wait for resume.").into(),
        None => format!("Agents are paused in {project}. Wait for resume.").into(),
    }
}

/// Errors of the command and read paths; `pernix-api` maps them to `wire::Error`.
#[derive(Debug)]
pub enum CoreError {
    Rule(RuleError),
    Store(StoreError),
    ChannelNotAllowed(ChannelNotAllowed),
    /// Field name (`via`, `upload-expired`, ...).
    BadRequest(&'static str),
    /// Field name and why, for a value whose shape is fine but which cannot be taken now.
    BadValue {
        field: &'static str,
        reason: &'static str,
    },
    NotFound(ItemId),
    /// Repo id of a route body that names no slot.
    NoRepo(Box<str>),
    /// A repo name several slots carry; preformatted, names their ids (2026-12-04 ruling).
    AmbiguousRepo(Box<str>),
    Unavailable(&'static str),
    /// Write to a repo whose first fetch is pending; preformatted reason (D5).
    Pending(Box<str>),
    /// Use of a repo closed for another reason; preformatted reason and next step.
    Closed(Box<str>),
    /// `repo login` left the repo closed: the open error, and the slot's reason and next step
    /// as its text (it_dd45ee26dc).
    StillClosed(StoreError, Box<str>),
    /// Unknown watch stream id (`not-found`, id `watch`).
    NoWatch,
    /// Unknown `ruling`, `context` or `project` (project-store D7, DV5): `not-found` with this id.
    NoEntry(&'static str),
    /// A refused expert save: its code and each project's reason (expert-projects D6).
    ExpertSave(wire::ExpertSaveRefusal),
}

pub struct Core {
    pub(crate) repos: Vec<Slot>,
    /// Orca id of each slot and why it is closed, as open pages were last told (`note_closed`).
    closed: Vec<(Box<str>, Option<ExpertReason>)>,
    index: Index,
    /// Slot of each index scan position (`Index::source`).
    src: Vec<usize>,
    derived: HashMap<ItemId, Derived>,
    /// Key of each item's `Created` event (DE3, R1.6).
    creates: HashMap<IdemKey, ItemId>,
    pub(crate) log: EventLog,
    logins: Logins,
    pub(crate) cfg: Config,
    /// Set by the first `verify_seals`; later rescans verify again (P3 NFR: not before listeners).
    seals: bool,
    watch: Watch,
    /// Human read marks (DS4-DS7).
    reads: Reads,
    /// Foreman messages (foreman-messages C2).
    messages: Messages,
    /// Help chats in memory: heads and summaries; entries are read from their files (Help chats 1).
    chats: crate::chats::Chats,
    /// Setup of Help and what memory knows of its terminals.
    help: crate::help::Lane,
    /// Wakes the help lane: an Orca change or a change of a chat or of setup.
    help_wake: Arc<tokio::sync::Notify>,
    /// Wakes the title lane: a first question queued a title run.
    title_wake: Arc<tokio::sync::Notify>,
    /// `Watch::foreman_state` UI streams were last told of.
    foreman: wire::ForemanState,
    /// CI recorder state; targets come only from `note_ci` after a derive (R1.6).
    ci: Recorder,
    /// Merge executor (design P3): wanted items in FIFO order with their earliest try time.
    merges: Vec<(ItemId, Millis)>,
    merge_flight: Option<ItemId>,
    /// Merges retried after a failure that can be brief (it_abec27b9b0): head, counted tries, first failure.
    merge_tries: HashMap<ItemId, (pernix_model::GitSha, u8, Millis)>,
    /// `OpenJob`s handed out so far; the count is the next id.
    opens: u64,
    /// The CI lane is gone: merges stop with CI.
    merge_off: bool,
    /// Open agent assignments, kept on every item load that derives (R6.9).
    open: Vec<Open>,
    /// Liveness join state (C5), memory only.
    live: LiveTracker,
    /// Start leases (D12), memory only.
    pub(crate) leases: Leases,
    /// DAG leases (spec-engine "Leases"), memory only; never counted toward the limit.
    pub(crate) dag_leases: Leases<crate::dag::Pending>,
    /// Project lines per slot, same order as `repos` (project-store D2, R5.6).
    pub(crate) projects: Vec<crate::project::SlotProject>,
    /// Last Orca snapshot seen: repo -> project key for project members (D1).
    pub(crate) orca_projects: Arc<pernix_orca::Snapshot>,
    /// Agent matrix every rules call reads (D14).
    pub(crate) matrix: Arc<Matrix>,
    /// Stored settings (`settings.json`): in-progress limit and Auto Merge default. Every
    /// derive and view reads it when it builds, never a captured copy (D10).
    pub(crate) settings: Settings,
    matrix_in: Option<(Arc<pernix_orca::Catalog>, bool)>,
    /// Last `Index::scan` duration, monotonic ms (R1.6).
    scan_ms: Option<u64>,
    /// Bumped per `Index::scan`; the meter holds after each change (R3.2).
    scans: Arc<AtomicU32>,
    /// Consultation watch over this machine's expert terminals (experts D6a, D16), memory only.
    pub(crate) consults: crate::consult::Consults,
    /// Agents of each item that wait for the person (wait-permission D8), memory only.
    waits: crate::waits::Waits,
    /// Who has to act when nobody works (quiet-items C2).
    quiet: crate::quiet::Quiet,
    /// A join without workers, runs or agents read changed waits: the next read join hands the
    /// foreman's set every wait (review round 2 DATA-1).
    waits_skipped: bool,
    /// `terminal.close` writer for expert terminals (D16), made on first use.
    pub(crate) closer: Option<crate::consult::Closer>,
    /// Whether a pid runs, for the sweep of expert agent files (expert-agents D3). Default: every
    /// pid runs, so nothing is deleted until the daemon sets its probe.
    pub(crate) pid_alive: Arc<dyn Fn(u32) -> bool + Send + Sync>,
    /// Each read item's `experts.jsonl` lines (it_6ecb454421 D2), memory only: kept by every
    /// read, append and merge of the file, so a warm item read never opens it.
    pub(crate) expert_lines: HashMap<ItemId, Vec<pernix_model::ExpertAssignLine>>,
    /// Each read item's `starts.jsonl` lines (wait-permission D14), memory only, as `expert_lines`.
    start_lines: HashMap<ItemId, Vec<pernix_model::StartBlockedLine>>,
    /// Last wait of each assignment or run-worker dispatch (wait-permission D13), memory only: a
    /// pernixd restart forgets it, so a later failure writes no line.
    last_wait: HashMap<pernix_model::DispatchId, (ItemId, wire::AgentWait)>,
    /// First handle of each open assignee in a paused project -> its stderr line (pause-agents C6).
    paused_lines: PausedLines,
    /// Handles of `open`, shared with every `TermIndex` (R4.6).
    assignees: crate::verify::Assignees,
    /// The last Orca publish, for the restart view (pause-agents C9).
    orca_pub: Option<Published>,
    /// Restart view of the last run; empty while no project is paused (C9).
    restart: Vec<wire::AgentSeen>,
    foreman_clear: pause::ForemanClear,
    woke: pause::Woke,
    /// Test seam (auto-merge-default R3.5): runs in `command` after `repo.save`, before `after_write`.
    #[cfg(feature = "seams")]
    after_save_hook: Option<Box<dyn FnMut() + Send>>,
    /// Test seam (DA2): the next `bell_job` panics.
    #[cfg(feature = "seams")]
    bell_panic: bool,
    /// Test seam (R1-F4): the next `fold_bell` panics.
    #[cfg(feature = "seams")]
    fold_panic: bool,
    /// Test seam (migrate D2): every `migrate` id is the same id.
    #[cfg(feature = "seams")]
    migrate_same_id: bool,
}

/// What the start check phase hands the route (C8): the item and its repo slot.
pub struct StartReady {
    pub item: Item,
    /// The Coordinator's entry for this start and its level.
    pub entry: pernix_model::RoleAgentView,
    /// Lease token, hex.
    pub lease: Box<str>,
    /// Orca repo id of the item's slot.
    pub repo: Box<str>,
    pub path: PathBuf,
}

/// One CI round to run off the core lock (`run`), then `Core::fold_ci`.
pub struct CiJob {
    pub round: Round,
    pub body: Vec<u8>,
    pub github: Arc<dyn GitHub>,
}

impl CiJob {
    pub fn run(self, cancel: &AtomicBool) -> CiDone {
        let res = self.github.round(&self.round.login, &self.body, cancel);
        CiDone {
            round: self.round,
            res,
        }
    }
}

pub struct CiDone {
    pub round: Round,
    pub res: Result<Vec<u8>, Fail>,
}

/// A job on the `pernix-ci` lane: a CI round or a merge (design P3).
pub enum GhJob {
    Ci(CiJob),
    Merge(MergeJob),
}

pub enum GhDone {
    Ci(CiDone),
    Merge(MergeDone),
}

/// One doorbell to send off the core lock (doorbell DB1, DB10), then `Core::fold_bell`.
#[derive(Debug)]
pub struct BellJob {
    pub w: u32,
    /// Cycle start the ring announces (R1-F3: a fold from an earlier cycle changes nothing).
    pub since: Millis,
    pub ring: pernix_orca::bell::Ring,
    snap: Arc<pernix_orca::Snapshot>,
}

impl BellJob {
    /// Repo and worktree paths of the snapshot the ring was addressed from (cwd guard, DB4).
    pub fn roots(&self) -> Vec<&str> {
        let s = &self.snap;
        s.repos
            .rows
            .iter()
            .map(|r| &*r.path)
            .chain(s.worktrees.rows.iter().map(|w| &*w.path))
            .collect()
    }
}

/// Orca's answer to a `BellJob`.
#[derive(Debug)]
pub struct BellDone {
    pub w: u32,
    /// `BellJob::since` of the ring.
    pub since: Millis,
    pub to: pernix_orca::bell::Mailbox,
    pub out: pernix_orca::bell::Outcome,
}

/// Renders markdown for views (`pernix-api` markdown cache); engine stays renderer-free.
pub type Render<'r> = &'r mut dyn FnMut(&str, ItemId) -> Arc<str>;

/// `IdCollision` retries with fresh entropy (R1.2).
const TRIES: usize = 4;
/// Entropy per attempt: 64 ids of 5 bytes.
// shortcut: a post with more than 62 images gets `EntropyExhausted`; raise if P2 ever allows that many.
const ENTROPY: usize = 5 * 64;

/// Seal from the index entry; liveness, dispatch and heartbeat of the open record (C5); CI auth
/// failure of the login reading its PR (R5-1).
fn obs(
    e: &Entry,
    live: &LiveTracker,
    ci: &Recorder,
    item: &Item,
    cs: &crate::consult::Consults,
    waits: &crate::waits::Waits,
    here: Option<&MachineName>,
) -> Observations {
    let o = open_record(item)
        .map(|r| live.obs(&r.dispatch))
        .unwrap_or_default();
    Observations {
        seal: match e.seal {
            SealState::Checked(c, at) => Some((c, at)),
            SealState::Open | SealState::Unchecked => None,
        },
        ci_auth: ci.auth_since(item.id),
        ci_stalled: ci.stalled_since(item.id),
        expert_waiting: cs.waiting(item.id),
        agent_waiting: waits.agent_waiting(item.id),
        elsewhere: !item.home(here),
        ..o
    }
}

/// The record without an end (`pernix_rules` `open_assignment`).
fn open_record(item: &Item) -> Option<&pernix_model::AssignmentRecord> {
    item.assignments.iter().find(|r| r.end.is_none())
}

/// `item`'s open agent assignment, if any. Not when another computer started it (R12.2).
fn open_of(item: &Item, here: Option<&MachineName>) -> Option<Open> {
    let r = open_record(item).filter(|_| item.home(here))?;
    let a = item.actors.get(usize::from(r.actor))?;
    Some(Open {
        item: item.id,
        dispatch: r.dispatch,
        handle: a.handle,
        agent: a.agent,
        model: a.model,
        started: r.started,
    })
}

/// `ActorNotAllowed { action: Start }` unless `actor` may spawn on `item` (C8).
fn may_spawn(item: &Item, actor: &Actor) -> Result<(), CoreError> {
    let roles = pernix_rules::roles(item, actor);
    if pernix_rules::start::may_spawn(roles) {
        return Ok(());
    }
    let role = [Role::H, Role::FM, Role::AS, Role::RV, Role::QA]
        .into_iter()
        .find(|r| roles.contains(*r))
        .unwrap_or(Role::AG);
    Err(CoreError::Rule(RuleError::ActorNotAllowed {
        role,
        action: pernix_model::Action::Start,
    }))
}

fn seal_view(s: SealState) -> SealView {
    match s {
        SealState::Open | SealState::Unchecked => SealView::Unchecked,
        SealState::Checked(SealCheck::Match, _) => SealView::Match,
        SealState::Checked(SealCheck::Mismatch, _) => SealView::Mismatch,
    }
}

pub(crate) fn millis_time(m: Millis) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(u64::try_from(m.0).unwrap_or(0))
}

/// Serializes a wire view into `out` (cleared first). A macro: the engine names no `serde` trait.
macro_rules! json {
    ($v:expr, $out:expr $(,)?) => {{
        let out: &mut Vec<u8> = $out;
        out.clear();
        // Wire views hold only serializable data and a `Vec` writer cannot fail.
        let _ = serde_json::to_writer(out, &$v);
    }};
}

/// Opens one root, keeping `lock` when it is this root's. Failures become the slot state
/// (R12, R15.2).
fn open_slot(
    cfg: &Config,
    root: &Root,
    own: &[Box<str>],
    login: Option<&str>,
    lock: Option<StoreLock>,
) -> Slot {
    let own: Vec<&str> = own.iter().map(|l| &**l).collect();
    let o = RepoOpts {
        path: &root.path,
        login,
        own_logins: &own,
        policy: &DefaultPolicy,
        git: cfg.git.clone(),
        crash_at: None,
    };
    let mut slot = Slot {
        repo: None,
        orca_id: root.orca_id.clone(),
        name: root.name.clone(),
        path: root.path.clone(),
        folder: root.folder,
        remote: root.remote.clone(),
        state: RepoState::InSync,
        last: LastOps::default(),
        reports: Ring::new(),
        flight: Flight::default(),
        opening: None,
        retry: Retry::default(),
    };
    if root.folder {
        slot.state = RepoState::SkippedNotGit;
        return slot;
    }
    match Repo::begin_held(&o, lock, cfg.clock.now()) {
        Ok(Begin::Open(mut repo, mut reports)) => {
            name_machine(&*cfg.entropy, &mut repo, &mut reports);
            reports.into_iter().for_each(|r| slot.reports.push(r));
            slot.repo = Some(repo);
        }
        Ok(Begin::Fetch(mut op)) => {
            // Same default as `name_machine`, before the fold, so a pending bind reports it (R5.1).
            if op.machine().is_none()
                && let Err(e) = op.ensure_machine(seed(&*cfg.entropy))
            {
                slot.reports.push(e);
            }
            slot.opening = Some(op);
            slot.state = RepoState::LocalCommitsOnly;
        }
        Err(e) => slot.close(e, cfg.clock.now()),
    }
    slot
}

/// Default `<os>-<4 hex>` once per clone (R5.5); a failed write leaves it unset.
fn name_machine(entropy: &dyn Entropy, repo: &mut Repo, reports: &mut Vec<StoreError>) {
    if repo.machine().is_none()
        && let Err(e) = repo.ensure_machine(seed(entropy))
    {
        reports.push(e);
    }
}

/// The one own login equal, any case, to the owner of a `github.com/<owner>/<repo>` remote key.
fn owner_login<'a>(own: &'a [Box<str>], remote: &str) -> Option<&'a str> {
    let (owner, _) = ci::github_slug(remote)?;
    let mut hits = own.iter().filter(|l| l.eq_ignore_ascii_case(owner));
    match (hits.next(), hits.next()) {
        (Some(l), None) => Some(l),
        _ => None,
    }
}

/// Two entropy bytes for a default machine name (R5.5).
fn seed(entropy: &dyn Entropy) -> [u8; 2] {
    let mut seed = [0u8; 2];
    entropy.fill(&mut seed);
    seed
}

/// Slot state of an open error (R12, R15.2). A reason that does not pass by itself ends with the
/// command that tries again once its step is done.
fn open_state(orca_id: &str, e: &StoreError) -> RepoState {
    match e {
        StoreError::UserUnset => RepoState::NeedsLogin,
        StoreError::NotARepo { .. } | StoreError::BareRepo { .. } => RepoState::SkippedNotGit,
        e if e.passes() => RepoState::Unreadable {
            reason: e.closed_text().into(),
        },
        e => RepoState::Unreadable {
            reason: format!("{}, then run `pernix repo sync {orca_id}`", e.closed_text()).into(),
        },
    }
}

/// Slot state of a failed fetch.
fn fetch_state(repo: &Repo, e: &StoreError) -> RepoState {
    match e {
        StoreError::CredentialsNeeded { .. } => RepoState::FetchNeedsCredentials {
            command: net_command(repo, "fetch"),
        },
        e => RepoState::FetchFailing {
            reason: store_code(e).into(),
        },
    }
}

fn net_command(repo: &Repo, op: &str) -> Box<str> {
    format!("git -C {} {op} origin pernix", repo.data_dir().display()).into()
}

impl Core {
    /// [`Core::new`], then [`Core::open_roots`].
    pub fn open(cfg: Config, roots: &[Root], boot: u64) -> Core {
        let mut core = Core::new(cfg, boot);
        core.open_roots(roots);
        core
    }

    /// A core without repos: reads only the data dir, so it never waits for a git.
    pub fn new(cfg: Config, boot: u64) -> Core {
        let logins = Logins::load(&cfg.data).unwrap_or_default();
        let reads = Reads::load(&cfg.data, cfg.clock.now());
        let matrix = catalog::load(&cfg.data, cfg.clock.now());
        let settings = settings::load(&cfg.data, cfg.clock.now());
        let messages = Messages::load(&cfg.data, cfg.clock.now());
        let chats = crate::chats::load(&cfg.data);
        let help = crate::help::Lane::load(&cfg.data);
        Core {
            repos: Vec::new(),
            closed: Vec::new(),
            index: Index::default(),
            src: Vec::new(),
            derived: HashMap::new(),
            creates: HashMap::new(),
            log: EventLog::new(boot),
            logins,
            cfg,
            seals: false,
            watch: Watch::default(),
            reads,
            messages,
            chats,
            help,
            help_wake: Arc::default(),
            title_wake: Arc::default(),
            foreman: wire::ForemanState::Unknown,
            ci: Recorder::default(),
            merges: Vec::new(),
            merge_flight: None,
            merge_tries: HashMap::new(),
            opens: 0,
            merge_off: false,
            open: Vec::new(),
            live: LiveTracker::default(),
            leases: Leases::default(),
            dag_leases: Leases::default(),
            projects: Vec::new(),
            orca_projects: Arc::new(pernix_orca::Snapshot::empty()),
            matrix: Arc::new(matrix),
            matrix_in: None,
            settings,
            scan_ms: None,
            scans: Arc::new(AtomicU32::new(0)),
            consults: crate::consult::Consults::default(),
            waits: crate::waits::Waits::default(),
            quiet: crate::quiet::Quiet::default(),
            waits_skipped: false,
            closer: None,
            pid_alive: Arc::new(|_| true),
            expert_lines: HashMap::new(),
            start_lines: HashMap::new(),
            last_wait: HashMap::new(),
            paused_lines: PausedLines::default(),
            assignees: crate::verify::Assignees::default(),
            orca_pub: None,
            restart: Vec::new(),
            foreman_clear: pause::ForemanClear::default(),
            woke: pause::Woke::default(),
            #[cfg(feature = "seams")]
            after_save_hook: None,
            #[cfg(feature = "seams")]
            bell_panic: false,
            #[cfg(feature = "seams")]
            fold_panic: false,
            #[cfg(feature = "seams")]
            migrate_same_id: false,
        }
    }

    /// Opens every root, scans the index and runs the warm pass (DE3), once after [`Core::new`].
    /// Open and scan errors land in slots.
    pub fn open_roots(&mut self, roots: &[Root]) {
        self.set_roots(roots);
        let path = self.cfg.data.0.join("watch.jsonl");
        let (index, open) = (&self.index, self.all_open());
        self.watch = Watch::load(&path, self.cfg.clock.now(), |id| {
            !open || index.index(id).is_some()
        });
        // The load made a new handle.
        self.quiet.wakes(self.watch.bell_wake());
        self.watch
            .set_messages(self.messages.unfinished().flat_map(messages::events));
        self.watch.set_pauses(&self.settings.pauses);
        self.note_news();
        self.watch.set_news(&self.settings.upgrade_news);
        self.note_pause_audience();
        // A stored pause shows Orca unseen until the first publish (C9).
        self.restart_seen(false);
    }

    /// Stores now as the first start with each new row of `UPGRADE_NEWS`. Not written: the start
    /// goes on, no line, the next start tries again.
    fn note_news(&mut self) {
        if self.settings.keep_file() {
            return;
        }
        let now = self.cfg.clock.now();
        let mut news = self.settings.upgrade_news.clone();
        for (n, ..) in pernix_model::wire::UPGRADE_NEWS {
            news.entry(n).or_insert(now);
        }
        if news.len() == self.settings.upgrade_news.len() {
            return;
        }
        match settings::save_news(&self.cfg.data, &news) {
            Ok(()) => self.settings.upgrade_news = news,
            Err(e) => eprintln!("pernixd: settings upgradeNews not written, no upgrade line: {e}"),
        }
    }

    /// Changes `from..` of `projectPauses` are stored: the watch owes their lines (pause-agents
    /// C2, C5), after the write.
    pub(crate) fn pauses_changed(&mut self, from: usize, now: Millis) {
        self.note_pause_audience();
        self.watch.pause(&self.settings.pauses, from, now);
        self.restart_seen(false);
        // A paused project excuses its items.
        self.mark_active(now);
    }

    /// Reruns the restart view (C9); `publish` = on an Orca publish, which also moves the
    /// foreman and woke facts. A changed view resyncs the board (R9.9). No project paused: none.
    pub(crate) fn restart_seen(&mut self, publish: bool) {
        let paused: Vec<ProjectKey> = self
            .settings
            .paused()
            .filter_map(|(p, _)| parse_project_key(p).ok())
            .collect();
        if paused.is_empty() {
            self.restart.clear();
            self.foreman_clear = pause::ForemanClear::default();
            self.woke = pause::Woke::default();
            return;
        }
        // No publish yet: Orca not read, so `seen` shows it as unavailable.
        let p = self.orca_pub.as_ref();
        let bells = self.watch.pause_bells();
        if let Some(p) = p.filter(|p| publish && crate::orca::up(&p.state)) {
            self.woke.observe(p, &bells);
            let (foremen, heard) = self.watch.pause_foremen();
            self.foreman_clear.update(p, foremen, &heard, &paused);
        }
        let bells = self.woke.filter(bells);
        let index = &self.index;
        let entry = |id| index.index(id).map(|ix| index.get(ix));
        let v = pause::seen(
            p,
            &self.open,
            &|id| entry(id).map(|e| e.title.to_string()),
            &|id| entry(id).map(|e| *index.project(e)),
            &paused,
            &self.foreman_clear,
            &bells,
        );
        if v != self.restart {
            self.restart = v;
            self.log.resync();
        }
    }

    /// Open assignment handles of each paused project, for the pause lines (pause-agents C5), and
    /// of all projects, for the upgrade lines.
    /// Called whenever `open` or the pauses change.
    pub(crate) fn note_pause_audience(&mut self) {
        let mut a: HashMap<ProjectKey, Vec<Handle>> = self
            .settings
            .paused()
            .filter_map(|(p, _)| parse_project_key(p).ok())
            .map(|k| (k, Vec::new()))
            .collect();
        let mut lines = HashMap::new();
        if !a.is_empty() {
            for o in &self.open {
                let Some(ix) = self.index.index(o.item) else {
                    continue;
                };
                let k = self.index.project(self.index.get(ix));
                if let Some(hs) = a.get_mut(k) {
                    hs.push(o.handle);
                    let reason = self
                        .project_pause(k.as_str())
                        .and_then(|c| c.reason.as_deref());
                    lines.insert(o.handle, paused_line(k.as_str(), reason));
                }
            }
        }
        *self
            .paused_lines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(lines);
        self.watch.set_pause_audience(a);
        self.watch
            .set_owners(self.open.iter().map(|o| o.handle).collect());
    }

    /// Replaces the repo set after an Orca repos-section change: open/close slots, rescan, warm new items.
    pub fn set_roots(&mut self, roots: &[Root]) {
        self.set_roots_held(roots, Vec::new());
    }

    /// `set_roots`; a new slot on the path of a lock in `held` or of a removed slot keeps that
    /// lock, so a child's copy of it can never refuse the reopen (it_031bc6caa3).
    fn set_roots_held(&mut self, roots: &[Root], mut held: Vec<(PathBuf, StoreLock)>) {
        let mut old = std::mem::take(&mut self.repos);
        let kept: Vec<Option<Slot>> = roots
            .iter()
            .map(|r| {
                let i = old.iter().position(|s| {
                    s.orca_id == r.orca_id && s.path == r.path && s.folder == r.folder
                })?;
                let mut s = old.swap_remove(i);
                s.remote.clone_from(&r.remote);
                s.name.clone_from(&r.name);
                Some(s)
            })
            .collect();
        held.extend(
            old.iter_mut()
                .filter_map(|s| Some((s.path.clone(), s.take_lock()?))),
        );
        for (r, s) in roots.iter().zip(kept) {
            let s = s.unwrap_or_else(|| {
                let lock = held
                    .iter()
                    .position(|(p, _)| *p == r.path)
                    .map(|i| held.swap_remove(i).1);
                open_slot(&self.cfg, r, self.logins.own(), None, lock)
            });
            self.repos.push(s);
        }
        drop((old, held)); // releases the store locks of removed repos
        // Own logins of the new set first: a removed repo's login does not bind.
        self.union_logins();
        self.auto_bind();
        self.ci.roots_changed();
        if let Err(e) = roots::save(&self.cfg.data, roots) {
            // The file lists every repo, so each slot reports it.
            for s in &mut self.repos {
                s.reports.push(StoreError::Io {
                    path: self.cfg.data.0.join(roots::FILE),
                    kind: e.kind(),
                });
            }
        }
        self.rescan();
        self.note_closed();
    }

    /// Binds each clone without `pernix.user` whose `github.com` owner exactly one own login
    /// matches, any case, as `bind_login` would; a bound clone is never touched (2026-12-04 ruling).
    /// The bind is marked `auto`, so the clone does not push until a trigger (2026-12-05 ruling).
    fn auto_bind(&mut self) {
        for ix in 0..self.repos.len() {
            let s = &self.repos[ix];
            if s.state != RepoState::NeedsLogin || s.repo.is_some() || s.opening.is_some() {
                continue;
            }
            let Some(login) = s
                .remote
                .as_deref()
                .and_then(|r| owner_login(self.logins.own(), r))
            else {
                continue;
            };
            let login: Box<str> = login.into();
            let root = s.root();
            // Marked before the bind, so a crash between them never leaves a pushing clone.
            if let Err(e) = Repo::mark_bind(&self.cfg.git, &root.path, None) {
                if e.passes() {
                    self.repos[ix].close(e, self.cfg.clock.now()); // the next try binds it
                    continue;
                }
                // Every later `set_roots` retries: report the same failure once.
                let reports = &mut self.repos[ix].reports;
                if reports.last() != Some(&e) {
                    reports.push(e);
                }
                continue;
            }
            self.repos[ix] = open_slot(&self.cfg, &root, self.logins.own(), Some(&login), None);
        }
    }

    /// Own logins: the file plus every slot's login, open or pending (R5.1).
    fn union_logins(&mut self) {
        let logins: Vec<&str> = self.repos.iter().filter_map(Slot::login).collect();
        self.logins.union(&logins);
    }

    /// Own logins, index scan and warm pass for items without derived data.
    fn rescan(&mut self) {
        self.union_logins();
        let open: Vec<(usize, &Repo)> = self
            .repos
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.repo.as_ref().map(|r| (i, r)))
            .collect();
        let refs: Vec<&Repo> = open.iter().map(|(_, r)| *r).collect();
        let t0 = self.cfg.clock.mono_ms();
        let (index, errors) = Index::scan(&refs);
        self.scan_ms = Some(self.cfg.clock.mono_ms().saturating_sub(t0));
        self.scans.fetch_add(1, Ordering::Release);
        self.src = open.iter().map(|(i, _)| *i).collect();
        self.index = index;
        self.expert_lines.clear(); // slots changed: cached lines may name another repo's file
        self.start_lines.clear();
        for e in errors {
            if let Some(s) = self.repos.first_mut() {
                s.reports.push(e);
            }
        }
        let (ids, kept): (Vec<ItemId>, Vec<ItemId>) = (0..self.index.len())
            .map(|ix| self.index.get(ix).id)
            .partition(|id| !self.derived.contains_key(id));
        let (index, recorder, now) = (&self.index, &mut self.ci, self.cfg.clock.now());
        self.derived.retain(|id, _| {
            let keep = index.index(*id).is_some();
            if !keep {
                recorder.note(*id, None, now, 0);
            }
            keep
        });
        self.open.retain(|o| index.index(o.item).is_some());
        self.rederive(&ids, true);
        // Slots and own logins may have changed: re-note kept items so targets follow (R1.3, R1.4).
        // Only items In Progress through PR can be targets; the rest are dropped without a disk
        // read (R5.1).
        for id in kept {
            use pernix_model::Status as S;
            let active = self.index.index(id).is_some_and(|ix| {
                matches!(
                    self.index.get(ix).status,
                    S::InProgress | S::CodeReview | S::Qa | S::Pr
                )
            });
            if !active {
                self.ci.note(id, None, now, 0);
            } else if let Ok((_, item)) = self.load(id) {
                self.note_ci(&item, true);
            }
        }
        // A fresh index has unchecked seals.
        if self.seals {
            self.verify_seals();
        }
        self.load_projects();
        self.note_pause_audience();
    }

    /// Loads each id and recomputes its derived data (DE4); `creates` learns `Created` keys.
    /// Open assignments noted on the way can move the count: Planned items derived before
    /// that rederive once more (boot, rescan).
    fn rederive(&mut self, ids: &[ItemId], seen_too: bool) {
        let before = self.in_progress_for(None);
        self.derive_ids(ids, seen_too);
        if before != self.in_progress_for(None) {
            let mut ixs = Vec::new();
            self.planned_ixs(&mut ixs);
            let ids: Vec<ItemId> = ixs.into_iter().map(|ix| self.index.get(ix).id).collect();
            self.derive_ids(&ids, false);
        }
        self.note_assignees();
    }

    /// Republishes the handles of `open` to every `TermIndex` (R4.6).
    fn note_assignees(&self) {
        let mut v: Vec<u64> = self
            .open
            .iter()
            .map(|o| crate::verify::fnv64(o.handle.as_str()))
            .collect();
        v.sort_unstable();
        v.dedup();
        *self
            .assignees
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = v.into();
    }

    /// Shares the open-assignment handles with the Orca thread's `TermIndex` (R4.6).
    pub fn set_assignees(&mut self, a: crate::verify::Assignees) {
        self.assignees = a;
        self.note_assignees();
    }

    /// The daemon's pid probe for the expert agent file sweep (expert-agents D3).
    pub fn set_pid_alive(&mut self, alive: Arc<dyn Fn(u32) -> bool + Send + Sync>) {
        self.pid_alive = alive;
    }

    fn derive_ids(&mut self, ids: &[ItemId], seen_too: bool) {
        let now = self.cfg.clock.now();
        for &id in ids {
            let board = IndexBoard {
                index: &self.index,
                matrix: &self.matrix,
                ci: &self.ci,
                in_progress: self.in_progress_for(Some(id)),
                auto_merge_default: self.auto_merge_default(),
                auto_approve_default: self.auto_approve_default(),
                roles: crate::board::RoleDefaults {
                    projects: &self.projects,
                    global: &self.settings.role_agents,
                },
            };
            let Some(ix) = self.index.index(id) else {
                continue;
            };
            let e = self.index.get(ix);
            if e.error.is_some() {
                continue;
            }
            let slot = self.src[usize::from(self.index.source(ix))];
            let machine = self.repos[slot].machine();
            let Some(repo) = self.repos[slot].repo.as_mut() else {
                continue;
            };
            let Ok(item) = repo.load(id) else {
                continue;
            };
            // Unreadable lines watch nothing; `consultations` reports the error.
            let lines = repo.consults(id).unwrap_or_default();
            self.consults.note(&item, machine, &lines);
            note_open(&mut self.open, &item, machine.as_ref());
            let mut d = derive(
                &item,
                &board,
                &obs(
                    e,
                    &self.live,
                    &self.ci,
                    &item,
                    &self.consults,
                    &self.waits,
                    machine.as_ref(),
                ),
                self.limit(),
                now,
            );
            if !seen_too && let Some(old) = self.derived.get_mut(&id) {
                d.seen = std::mem::take(&mut old.seen);
            }
            if let Some(ev) = item.history.as_slice().first()
                && matches!(ev.op, Op::Created { .. })
            {
                self.creates.insert(ev.key, id);
            }
            self.derived.insert(id, d);
            self.mark(id, now);
            // Rescans (startup, roots change) spread first polls over 30 s (R4.6).
            self.note_ci(&item, seen_too);
        }
    }

    /// Feeds the CI recorder from a derive site (rederive, after_write, rescan); no other path produces targets (R1.6).
    fn note_ci(&mut self, item: &Item, jitter: bool) {
        let target = self.index.index(item.id).and_then(|ix| {
            let login = self.index.name(u32::from(self.index.get(ix).login));
            let slot = self.src[usize::from(self.index.source(ix))];
            ci_target(item, login, self.logins.own(), slot)
        });
        let mut e = [0u8; 2];
        if jitter && target.is_some() {
            self.cfg.entropy.fill(&mut e);
        }
        let now = self.cfg.clock.now();
        self.ci.note(item.id, target, now, u16::from_le_bytes(e));
    }

    /// Every repo slot is open: only then does an item absent from the index count as gone
    /// for watch retention (an unopened slot's items keep their delivered records).
    fn all_open(&self) -> bool {
        !self.repos.is_empty() && self.repos.iter().all(|s| s.folder || s.repo.is_some())
    }

    pub fn slots(&self) -> &[Slot] {
        &self.repos
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    /// Cold scan counter, shared with the Orca thread's meter (R3.2 hold).
    pub fn scans(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.scans)
    }

    /// The map `note_pause_audience` rebuilds, shared with the CLI listener (pause-agents C6).
    pub fn paused_lines(&self) -> PausedLines {
        Arc::clone(&self.paused_lines)
    }

    /// Last cold scan duration in ms (R1.6).
    pub fn scan_ms(&self) -> Option<u64> {
        self.scan_ms
    }

    pub fn log(&self) -> &EventLog {
        &self.log
    }

    pub fn own_logins(&self) -> &[Box<str>] {
        self.logins.own()
    }

    pub fn cfg(&self) -> &Config {
        &self.cfg
    }

    pub fn derived(&self, id: ItemId) -> Option<&Derived> {
        self.derived.get(&id)
    }

    /// `verify_seals` after listeners are up (P3 NFR).
    pub fn verify_seals(&mut self) {
        self.seals = true;
        let now = self.cfg.clock.now();
        let refs: Vec<&Repo> = self.repos.iter().filter_map(|s| s.repo.as_ref()).collect();
        self.index.verify_seals(&refs, now);
        let sealed: Vec<ItemId> = (0..self.index.len())
            .map(|ix| self.index.get(ix))
            .filter(|e| matches!(e.seal, SealState::Checked(..)))
            .map(|e| e.id)
            .collect();
        self.rederive(&sealed, false);
    }

    /// Slot holding index entry `id`.
    pub(crate) fn slot_of(&self, id: ItemId) -> Result<usize, CoreError> {
        let ix = self.index.index(id).ok_or(CoreError::NotFound(id))?;
        let slot = self.src[usize::from(self.index.source(ix))];
        if self.repos[slot].repo.is_none() {
            return Err(self.repos[slot].refusal());
        }
        Ok(slot)
    }

    pub(crate) fn load(&mut self, id: ItemId) -> Result<(usize, Item), CoreError> {
        load_from(&mut self.repos, &self.index, &self.src, id)
    }

    /// Writes `wire::Applied` JSON into `out`. A `Start` or `Restart` is refused while another
    /// caller holds the item's start lease (D12).
    pub fn command(
        &mut self,
        id: ItemId,
        cmd: Command,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        self.start_gate(id, &cmd, None, actor)?;
        if let pernix_model::CommandKind::Dag(d) = &cmd.kind {
            // Only override is a plain command (D7); the rest go through `dag_check` / `dag_record`.
            if !matches!(**d, pernix_model::DagCommand::Override { .. }) {
                return Err(CoreError::BadRequest("dag"));
            }
            self.dag_gate(id, actor)?;
        }
        self.apply(id, cmd, actor, channel, render, out)
    }

    /// `command` that passes the lease gate with `lease` (or as its holder), then releases the
    /// lease whether the command committed or was refused (R5.6).
    #[allow(clippy::too_many_arguments, reason = "command plus the lease token")]
    pub fn command_leased(
        &mut self,
        id: ItemId,
        cmd: Command,
        actor: &Actor,
        channel: Channel,
        lease: Option<&str>,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        self.start_gate(id, &cmd, lease, actor)?;
        let r = self.apply(id, cmd, actor, channel, render, out);
        let now = self.cfg.clock.now();
        let before = self.in_progress_for(None);
        if let Some(t) = lease {
            self.leases.release(id, LeaseRef::Token(t), now);
        }
        if let Actor::Agent(a) = actor {
            self.leases.release(id, LeaseRef::Holder(&a.handle), now);
        }
        self.lease_moved(before);
        r
    }

    /// R2-7 (model-rules R12.5): a `done` end over an ended `dropped` record is the foreman's
    /// correction, allowed only when Orca reported the record's dispatch `succeeded`. A real
    /// drop stays ended: refused like any end without an open record.
    fn correction_gate(
        &self,
        item: &Item,
        kind: &pernix_model::CommandKind,
    ) -> Result<(), CoreError> {
        let pernix_model::CommandKind::EndAssignment {
            reason: pernix_model::EndReason::Done,
            ..
        } = kind
        else {
            return Ok(());
        };
        let refuse = item.assignments.iter().all(|r| r.end.is_some())
            && item.assignments.last().is_some_and(|r| {
                r.end
                    .as_ref()
                    .is_some_and(|e| e.reason == pernix_model::EndReason::Dropped)
                    && !self.live.succeeded(&r.dispatch)
            });
        if refuse {
            return Err(CoreError::Rule(RuleError::NoOpenAssignment {
                action: pernix_model::Action::EndAssignment,
            }));
        }
        Ok(())
    }

    fn start_gate(
        &mut self,
        id: ItemId,
        cmd: &Command,
        lease: Option<&str>,
        actor: &Actor,
    ) -> Result<(), CoreError> {
        if !matches!(
            cmd.kind,
            pernix_model::CommandKind::Start(_) | pernix_model::CommandKind::Restart(_)
        ) {
            return Ok(());
        }
        let holder = match actor {
            Actor::Agent(a) => Some(a.handle),
            Actor::Human | Actor::System => None,
        };
        let by: Vec<LeaseRef<'_>> = lease
            .map(LeaseRef::Token)
            .into_iter()
            .chain(holder.as_ref().map(LeaseRef::Holder))
            .collect();
        let now = self.cfg.clock.now();
        self.leases
            .gate(id, &by, now)
            .map_err(|_| CoreError::Rule(RuleError::AssignmentOpen))
    }

    /// Takes `id`'s start lease for `holder`; a live lease refuses `AssignmentOpen` (D11b).
    pub fn lease_take(&mut self, id: ItemId, holder: &Handle) -> Result<Box<str>, CoreError> {
        let mut b = [0u8; 8];
        self.cfg.entropy.fill(&mut b);
        let token: Box<str> = b.iter().map(|x| format!("{x:02x}")).collect();
        let now = self.cfg.clock.now();
        let before = self.in_progress_for(None);
        self.leases
            .take(id, *holder, token.clone(), now, START_LEASE)
            .map_err(|_| CoreError::Rule(RuleError::AssignmentOpen))?;
        self.lease_moved(before);
        Ok(token)
    }

    /// Releases `id`'s lease named by token or holder; absent or expired = no-op.
    pub fn lease_release(&mut self, id: ItemId, by: LeaseRef<'_>) {
        let now = self.cfg.clock.now();
        let before = self.in_progress_for(None);
        self.leases.release(id, by, now);
        self.lease_moved(before);
    }

    /// Start check phase (C8): the caller may spawn, the item would start, then the lease.
    /// Nothing about the item changes.
    pub fn start_check(
        &mut self,
        id: ItemId,
        actor: &Actor,
        capacity_override: Option<&str>,
        restart_cause: Option<&str>,
        once: Option<&pernix_model::OnceAgent>,
    ) -> Result<StartReady, CoreError> {
        let (slot, item) = self.load(id)?;
        self.refuse_paused(&item)?;
        may_spawn(&item, actor)?;
        let Actor::Agent(caller) = actor else {
            return Err(CoreError::BadRequest("actor"));
        };
        {
            let board = IndexBoard {
                index: &self.index,
                matrix: &self.matrix,
                ci: &self.ci,
                in_progress: self.in_progress_for(Some(id)),
                auto_merge_default: self.auto_merge_default(),
                auto_approve_default: self.auto_approve_default(),
                roles: crate::board::RoleDefaults {
                    projects: &self.projects,
                    global: &self.settings.role_agents,
                },
            };
            let ctx = pernix_rules::Ctx {
                now: self.cfg.clock.now(),
                entropy: &[],
                board: &board,
                cap: self.limit(),
                channel: Channel::CliTerminal,
            };
            pernix_rules::start::check_ready(
                &item,
                actor,
                &ctx,
                capacity_override,
                restart_cause,
                once,
            )
            .map_err(CoreError::Rule)?;
        }
        let entry = self.coordinator_entry(&item, once.map(|o| o.entry));
        let lease = self.lease_take(id, &caller.handle)?;
        self.leases
            .stamp(id, (Some(entry.entry.agent), entry.entry.model));
        let s = &self.repos[slot];
        Ok(StartReady {
            entry,
            item,
            lease,
            repo: s.orca_id.clone(),
            path: s.path.clone(),
        })
    }

    /// First start check (C8): `actor` may spawn on `id`, before any terminal check.
    pub fn start_may_spawn(&mut self, id: ItemId, actor: &Actor) -> Result<(), CoreError> {
        let (_, item) = self.load(id)?;
        self.refuse_paused(&item)?;
        may_spawn(&item, actor)
    }

    /// `pernix role start`: the caller is `id`'s Coordinator; returns the role's agent, `once`
    /// first. Nothing about the item changes.
    pub fn role_start_check(
        &mut self,
        id: ItemId,
        req: &wire::RoleStartRequest,
        actor: &Actor,
    ) -> Result<pernix_model::RoleAgent, CoreError> {
        let (_, item) = self.load(id)?;
        self.refuse_paused(&item)?;
        let board = self.role_board();
        let once = req.once.as_ref();
        pernix_rules::role_agent::check_role_start(&item, req.role, once, actor, &self.matrix)
            .map_err(CoreError::Rule)?;
        let view = pernix_rules::role_agent::chosen(&item, req.role, &board, once.map(|o| o.entry));
        Ok(view.entry)
    }

    /// Start record phase (C8): the receipt as a `Start` (or, with `restart_cause`, a `Restart`)
    /// whose assignee carries the item's agent and model, through `command_leased`.
    #[allow(
        clippy::too_many_arguments,
        reason = "receipt fields plus the command inputs"
    )]
    pub fn start_record(
        &mut self,
        id: ItemId,
        key: IdemKey,
        capacity_override: Option<Box<str>>,
        restart_cause: Option<Box<str>>,
        receipt: &wire::StartReceipt,
        worktree: Box<str>,
        actor: &Actor,
        lease: Option<&str>,
        once: Option<pernix_model::OnceAgent>,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let (_, item) = self.load(id)?;
        // The lease holds the pick the check saw (and the caller spawned); edits since don't count.
        let now = self.cfg.clock.now();
        let (agent, model) = lease
            .and_then(|t| self.leases.pick(id, t, now))
            .unwrap_or_else(|| {
                let e = self
                    .coordinator_entry(&item, once.as_ref().map(|o| o.entry))
                    .entry;
                (Some(e.agent), e.model)
            });
        // Unset since the check: `unknown` reaches the rules; no model (R12.7) -> `default`.
        let agent = agent.or_else(|| AgentName::new("unknown"));
        let model = model.or_else(|| ModelName::new("default"));
        let (Some(agent), Some(model)) = (agent, model) else {
            return Err(CoreError::BadRequest("agent"));
        };
        let start = pernix_model::AssignmentStart {
            dispatch: receipt.dispatch,
            task: receipt.task,
            worktree,
            actor: pernix_model::AgentActor {
                handle: receipt.terminal,
                agent,
                model: Some(model),
                foreman: false,
            },
            once: once.map(Box::new),
        };
        let kind = match restart_cause {
            Some(cause) => {
                pernix_model::CommandKind::Restart(pernix_model::RestartArgs { cause, start })
            }
            None => pernix_model::CommandKind::Start(pernix_model::StartArgs {
                assignee: pernix_model::StartAssignee::Agent(start),
                capacity_override,
                quote: None,
            }),
        };
        let cmd = Command { key, kind };
        self.command_leased(id, cmd, actor, Channel::CliTerminal, lease, render, out)?;
        // The worker may not exist: attention at once, not after the grace (D3a).
        if &*receipt.state == "outcome_unknown" {
            self.live.mark_unknown(receipt.dispatch);
        }
        Ok(())
    }

    /// Agent and model of the open assignment whose record actor is `handle` (C7, Q10).
    pub fn assignee_identity(&self, handle: &str) -> Option<(AgentName, Option<ModelName>)> {
        let o = self.open.iter().find(|o| o.handle.as_str() == handle)?;
        Some((o.agent, o.model))
    }

    #[allow(
        clippy::needless_pass_by_value,
        reason = "owned API; rules consume one clone per IdCollision try"
    )]
    pub(crate) fn apply(
        &mut self,
        id: ItemId,
        mut cmd: Command,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        check(&CHANNELS, tag(&cmd.kind), channel).map_err(CoreError::ChannelNotAllowed)?;
        if let pernix_model::CommandKind::ApproveDoc { via, .. } = &cmd.kind
            && !crate::verify::via_ok(*via, channel)
        {
            return Err(CoreError::BadRequest("via"));
        }
        // Stored under the agent's first handle, so a changed agent keeps one identity in items.
        if let pernix_model::CommandKind::Start(pernix_model::StartArgs {
            assignee: pernix_model::StartAssignee::Agent(a),
            ..
        })
        | pernix_model::CommandKind::Restart(pernix_model::RestartArgs { start: a, .. })
        | pernix_model::CommandKind::RecordDispatch(a) = &mut cmd.kind
        {
            a.actor.handle = self.watch.terms().first(a.actor.handle);
        }
        let (slot, mut item) = self.load(id)?;
        let without = self.approved_without(slot, &item, &cmd);
        self.case_ids(slot, &item, &mut cmd)?;
        self.tasks_gate(&item, &cmd.kind)?;
        self.correction_gate(&item, &cmd.kind)?;
        let now = self.cfg.clock.now();
        let before = item.history.len();
        let attached = item.attachments.len();
        let records = item.assignments.len();
        let (status, counted) = (item.status, counts_toward_cap(&item));
        let mut entropy = [0u8; ENTROPY];
        let mut result = Err(RuleError::IdCollision);
        {
            let board = IndexBoard {
                index: &self.index,
                matrix: &self.matrix,
                ci: &self.ci,
                in_progress: self.in_progress_for(Some(id)),
                auto_merge_default: self.auto_merge_default(),
                auto_approve_default: self.auto_approve_default(),
                roles: crate::board::RoleDefaults {
                    projects: &self.projects,
                    global: &self.settings.role_agents,
                },
            };
            for _ in 0..TRIES {
                self.cfg.entropy.fill(&mut entropy);
                let ctx = pernix_rules::Ctx {
                    now,
                    entropy: &entropy,
                    board: &board,
                    cap: self.limit(),
                    channel,
                };
                result = pernix_rules::apply(&mut item, cmd.clone(), actor, &ctx);
                if result != Err(RuleError::IdCollision) {
                    break;
                }
            }
        }
        // R2-12: an approval refused for CI not green reads CI now, so a stale pending clears.
        if let Err(RuleError::Preconditions(r)) = &result
            && r.primary == pernix_model::PreFailure::CiNotGreen
            && matches!(
                cmd.kind,
                pernix_model::CommandKind::RecordVerdict { .. }
                    | pernix_model::CommandKind::GrantMerge
            )
        {
            self.ci.poke(now, |i, _| i == id);
        }
        let applied = result.map_err(CoreError::Rule)?;
        if applied.replayed {
            let range = usize::try_from(applied.first_seq.saturating_sub(1)).unwrap_or(0)
                ..usize::try_from(applied.first_seq.saturating_sub(1))
                    .unwrap_or(0)
                    .saturating_add(usize::from(applied.count));
            self.write_applied(slot, &item, range, None, true, actor, channel, render, out);
            return Ok(());
        }
        // Records this command adds name this computer (R12.1); older records keep theirs.
        let here = self.repos[slot].machine();
        for r in item.assignments.iter_mut().skip(records) {
            r.machine = here;
        }
        if item.status.is_terminal() && !status.is_terminal() {
            self.consult_seal(id);
        }
        let repo = open_repo_mut(&mut self.repos[slot])?;
        // R2-10: a round opened after a rebase starts at the merge-base, not the old head.
        let opened = item.history.as_slice()[before..]
            .iter()
            .any(|e| matches!(e.op, pernix_model::history::Op::ReviewOpened { .. }));
        if opened
            && let Some(r) = item.review.rounds.last_mut()
            && let Some(from) = r.from
        {
            r.from = Some(repo.review_base(from, r.to));
        }
        // New attachments must declare what the upload checks saw (R9.1, R9.2).
        for a in &item.attachments[attached..] {
            match repo.staged(&a.hash).map_err(save_error)? {
                Some((m, s)) if m == a.media && s.size == a.size && s.lines == a.lines => {}
                _ => return Err(CoreError::BadRequest("attachment")),
            }
        }
        // Record first, then the approval, both under its key (required-consult D6): a crash or
        // refusal between them leaves a record History doesn't show, and a retry writes no second.
        if let Some((doc, experts)) = without
            && let Some(at) = item.history.as_slice()[before..]
                .iter()
                .find_map(|e| match &e.op {
                    Op::DocApproved { doc: d, approval } if *d == doc => Some(approval.at),
                    _ => None,
                })
        {
            let line = pernix_model::ExpertAssignLine::ApprovedWithout {
                key: cmd.key,
                at,
                by: *actor,
                channel,
                doc,
                experts,
            };
            repo.append_expert_assign(id, &line, now)
                .map_err(save_error)?;
            self.expert_lines.entry(id).or_default().push(line);
        }
        // A failed save drops `item`: memory equals disk (R1.5).
        repo.save(&item, now).map_err(save_error)?;
        self.index.put(repo, &item);
        #[cfg(feature = "seams")]
        if let Some(hook) = self.after_save_hook.as_mut() {
            hook();
        }
        // The start the lease guarded has committed, by whichever route (D12).
        if matches!(
            cmd.kind,
            pernix_model::CommandKind::Start(_) | pernix_model::CommandKind::Restart(_)
        ) {
            self.leases.clear(id);
        }
        self.after_write(&item, status, counted, now);
        self.note_merge(&item, now);
        // R6-4: a merge moved the base: GitHub recomputes the other open PRs' mergeability, so
        // read them a minute later, once it has, also when a sync reads before that, and a conflict
        // shows without a sync. At the merge instant GitHub may still serve a cached `MERGEABLE`.
        if item.history.as_slice()[before..]
            .iter()
            .any(|e| matches!(e.op, Op::Merged(_)))
        {
            self.ci
                .recheck(Millis(now.0.saturating_add(60_000)), |i, t| {
                    i != id && usize::from(t.slot) == slot && t.branch.is_none()
                });
        }
        // An edge resolves when its target reaches Done (model-rules D1): merge edges on it clear.
        let done = pernix_model::Status::Done;
        if item.status == done && status != done {
            self.note_merges(now);
        }
        self.watch.auto(&item, before, actor, now);
        let poss = self.publish(&item, before);
        self.own_post_read(&item, &cmd.kind, actor);
        let len = item.history.len();
        self.write_applied(
            slot,
            &item,
            before..len,
            Some(&poss),
            false,
            actor,
            channel,
            render,
            out,
        );
        // The pages read the item again for the command's own event.
        self.judge_due(now, Some(id));
        Ok(())
    }

    /// The doc an approval in `cmd` approves and its missing experts, unless a record of that key
    /// is on file already (required-consult D6). Read before the rules, while the doc waits.
    fn approved_without(
        &mut self,
        slot: usize,
        item: &Item,
        cmd: &Command,
    ) -> Option<(pernix_model::DocKind, Vec<pernix_model::MissingExpert>)> {
        let pernix_model::CommandKind::ApproveDoc { doc, .. } = cmd.kind else {
            return None;
        };
        let experts = self
            .missing_experts(slot, item)
            .into_iter()
            .find(|m| m.doc == doc)?
            .experts;
        let on_file = self.expert_lines(slot, item.id).iter().any(|l| {
            matches!(l, pernix_model::ExpertAssignLine::ApprovedWithout { key, .. } if *key == cmd.key)
        });
        (!on_file).then_some((doc, experts))
    }

    /// `pernix.machine` of the repo that holds `id`: the computer this one is for the item (R12).
    fn here_of(&self, id: ItemId) -> Option<MachineName> {
        let ix = self.index.index(id)?;
        self.repos[self.src[usize::from(self.index.source(ix))]].machine()
    }

    /// Derived refresh after a save of `item` (DE4).
    fn after_write(
        &mut self,
        item: &Item,
        status: pernix_model::Status,
        counted: bool,
        now: Millis,
    ) {
        let here = self.here_of(item.id);
        note_open(&mut self.open, item, here.as_ref());
        self.prune_waits(item.id, now);
        self.note_assignees();
        self.note_pause_audience();
        let board = IndexBoard {
            index: &self.index,
            matrix: &self.matrix,
            ci: &self.ci,
            in_progress: self.in_progress_for(Some(item.id)),
            auto_merge_default: self.auto_merge_default(),
            auto_approve_default: self.auto_approve_default(),
            roles: crate::board::RoleDefaults {
                projects: &self.projects,
                global: &self.settings.role_agents,
            },
        };
        let e = self.index.index(item.id).map(|ix| {
            obs(
                self.index.get(ix),
                &self.live,
                &self.ci,
                item,
                &self.consults,
                &self.waits,
                here.as_ref(),
            )
        });
        let d = derive(item, &board, &e.unwrap_or_default(), self.limit(), now);
        self.derived.insert(item.id, d);
        self.mark(item.id, now);
        self.note_ci(item, false);
        if item.status == status && counted == counts_toward_cap(item) {
            return;
        }
        let mut ixs = Vec::new();
        dependents(&self.index, item.id, &mut ixs);
        if counted != counts_toward_cap(item) {
            self.planned_ixs(&mut ixs);
        }
        let ids: Vec<ItemId> = ixs
            .into_iter()
            .map(|ix| self.index.get(ix).id)
            .filter(|id| *id != item.id)
            .collect();
        self.rederive(&ids, false);
    }

    /// Appends history events `from..` of `item` to the log; returns their positions.
    fn publish(&mut self, item: &Item, from: usize) -> Vec<u64> {
        (from..item.history.len())
            .map(|ix| self.append(item, ix))
            .collect()
    }

    /// `EventLog::append` plus watch dispatch of the same frame (DW1).
    fn append(&mut self, item: &Item, ix: usize) -> u64 {
        // A submit names the required experts its doc waits for (required-consult D8).
        let missing = match item.history.as_slice()[ix].op {
            Op::DocSubmitted(d) => self
                .slot_of(item.id)
                .map(|slot| self.missing_experts(slot, item))
                .unwrap_or_default()
                .into_iter()
                .find(|m| m.doc == d)
                .map(|m| m.experts),
            _ => None,
        };
        let (pos, meta, frame) =
            self.log
                .append_with(item, ix, missing.as_deref().unwrap_or_default());
        if let Some(e) = self.index.index(item.id).map(|i| self.index.get(i)) {
            self.watch.dispatch(&self.index, e, &meta, &frame);
        }
        pos
    }

    /// `wire::Applied` for history events `range`; `poss` = log positions (0 on replay).
    #[allow(
        clippy::too_many_arguments,
        reason = "one internal writer shared by command and create"
    )]
    pub(crate) fn write_applied(
        &mut self,
        slot: usize,
        item: &Item,
        range: std::ops::Range<usize>,
        poss: Option<&[u64]>,
        replayed: bool,
        viewer: &Actor,
        channel: Channel,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) {
        let boot = self.log.boot();
        let mut parts: Vec<Parts> = range.clone().map(|_| Parts::default()).collect();
        let events: Vec<EventView<'_>> = parts
            .iter_mut()
            .zip(range)
            .enumerate()
            .map(|(n, (p, ix))| {
                let pos = poss.and_then(|v| v.get(n)).copied().unwrap_or(0);
                view(item, ix, pos, boot, p)
            })
            .collect();
        let texts = self.texts(slot, item, viewer, render);
        let v = self.item_view(item, viewer, &texts, channel);
        json!(
            wire::Applied {
                item: item.id,
                replayed,
                events: Cow::Borrowed(&events),
                item_view: Some(v),
            },
            out,
        );
    }

    /// `IdCollision` retried 4 times (R1.2); a known key replays (R1.6). Writes `wire::Applied` JSON.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "owned API; rules consume one clone per IdCollision try"
    )]
    pub fn create(
        &mut self,
        cmd: CreateItem,
        key: IdemKey,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<ItemId, CoreError> {
        check(&CHANNELS, crate::CmdTag::Create, channel).map_err(CoreError::ChannelNotAllowed)?;
        let mut cmd = cmd;
        if let Some(&id) = self.creates.get(&key) {
            let (slot, item) = self.load(id)?;
            // A retry by the item's repo name matches the stored fingerprint, even when the
            // name has since become ambiguous.
            if *self.repos[slot].name == *cmd.repo.as_str() {
                cmd.repo = item.repo;
            }
            let first = item.history.as_slice().first();
            if first.is_none_or(|e| e.fingerprint != fingerprint(&cmd)) {
                return Err(CoreError::Rule(RuleError::IdempotencyConflict));
            }
            let n = item
                .history
                .as_slice()
                .iter()
                .take_while(|e| e.key == key)
                .count();
            self.write_applied(slot, &item, 0..n, None, true, actor, channel, render, out);
            return Ok(id);
        }
        cmd.repo = self.repo_key(cmd.repo)?;
        let slot = self.repo_slot(cmd.repo.as_str())?;
        self.pending(slot)?;
        if self.repos[slot].repo.is_none() {
            return Err(self.repos[slot].refusal());
        }
        let now = self.cfg.clock.now();
        let mut entropy = [0u8; ENTROPY];
        let mut result = Err(RuleError::IdCollision);
        {
            let board = IndexBoard {
                index: &self.index,
                matrix: &self.matrix,
                ci: &self.ci,
                in_progress: self.in_progress_for(None),
                auto_merge_default: self.auto_merge_default(),
                auto_approve_default: self.auto_approve_default(),
                roles: crate::board::RoleDefaults {
                    projects: &self.projects,
                    global: &self.settings.role_agents,
                },
            };
            for _ in 0..TRIES {
                self.cfg.entropy.fill(&mut entropy);
                let ctx = pernix_rules::Ctx {
                    now,
                    entropy: &entropy,
                    board: &board,
                    cap: self.limit(),
                    channel,
                };
                result = pernix_rules::create(cmd.clone(), key, actor, &ctx);
                if !matches!(result, Err(RuleError::IdCollision)) {
                    break;
                }
            }
        }
        let item = result.map_err(CoreError::Rule)?;
        let repo = open_repo_mut(&mut self.repos[slot])?;
        repo.create(&item, now).map_err(CoreError::Store)?;
        // The first item created releases an automatic bind's push hold (2026-12-05 ruling).
        if repo.push_held()
            && let Err(e) = repo.release_hold()
        {
            self.repos[slot].reports.push(e);
        }
        let repo = open_repo(&self.repos[slot])?;
        self.index.put(repo, &item);
        self.creates.insert(key, item.id);
        self.after_write(&item, item.status, false, now);
        self.watch.auto(&item, 0, actor, now);
        let poss = self.publish(&item, 0);
        let len = item.history.len();
        self.write_applied(
            slot,
            &item,
            0..len,
            Some(&poss),
            false,
            actor,
            channel,
            render,
            out,
        );
        Ok(item.id)
    }

    /// `POST /api/repos/migrate` (migrate D2, D3): the id derived from the slot's repo key.
    pub fn migrate(
        &mut self,
        req: &wire::MigrateRequest,
        now: Millis,
    ) -> Result<wire::MigrateResult, CoreError> {
        let slot = self.migrate_slot(req)?;
        let source = &*req.item.source;
        #[cfg(feature = "seams")]
        let source = if self.migrate_same_id { "seam" } else { source };
        let id = self.migrate_id(slot, source);
        self.migrate_with(req, id, now)
    }

    /// D2 id of `source`: the remote-derived id, unless only the orca_id-derived one is held
    /// (review r2 F1: a slot learns its remote from Orca after a first run).
    fn migrate_id(&self, slot: usize, source: &str) -> ItemId {
        let s = &self.repos[slot];
        let base = crate::migrate::id_of(&s.orca_id, source);
        match s
            .remote
            .as_deref()
            .map(|r| crate::migrate::id_of(r, source))
        {
            Some(id) if self.index.index(id).is_some() || self.index.index(base).is_none() => id,
            _ => base,
        }
    }

    /// Test seam (migrate D2 collisions): `migrate` with a forced `id`.
    #[cfg(feature = "seams")]
    pub fn migrate_at(
        &mut self,
        req: &wire::MigrateRequest,
        id: ItemId,
        now: Millis,
    ) -> Result<wire::MigrateResult, CoreError> {
        self.migrate_with(req, id, now)
    }

    fn migrate_slot(&self, req: &wire::MigrateRequest) -> Result<usize, CoreError> {
        let slot = self
            .repos
            .iter()
            .position(|s| *s.orca_id == *req.repo.as_str())
            .ok_or_else(|| CoreError::NoRepo(req.repo.as_str().into()))?;
        self.pending(slot)?;
        if self.repos[slot].repo.is_none() {
            return Err(self.repos[slot].refusal());
        }
        Ok(slot)
    }

    /// `migrate` at `id`. A held id writes nothing; a dry run runs the create checks only.
    fn migrate_with(
        &mut self,
        req: &wire::MigrateRequest,
        id: ItemId,
        now: Millis,
    ) -> Result<wire::MigrateResult, CoreError> {
        use crate::migrate::{self as m, KEY_PREFIX};
        use wire::MigrateStatus as R;
        let slot = self.migrate_slot(req)?;
        let rec = &req.item;
        m::check(rec).map_err(CoreError::BadRequest)?;
        let fp = m::source_hash(rec);
        let mut warnings: Vec<Box<str>> = Vec::new();
        let result = match self.load(id) {
            Err(CoreError::NotFound(_)) => R::Created,
            // Review r2 F3: answer and go on, so later records are still created.
            Err(_) => {
                warnings.push("held item unreadable".into());
                R::Changed
            }
            Ok((_, item)) => match item.history.as_slice().first() {
                Some(e) if e.key.as_str().starts_with(KEY_PREFIX) => {
                    if m::recorded_as(&item, &rec.source) {
                        if e.fingerprint == fp {
                            R::Existing
                        } else {
                            R::Changed
                        }
                    } else {
                        // Collision first: never `existing` or `changed` for another key (D2).
                        let k = m::recorded_key(&item).unwrap_or("unrecorded source key");
                        warnings.push(k.into());
                        R::Collision
                    }
                }
                _ => {
                    warnings.push("id held by a native item".into());
                    R::Changed
                }
            },
        };
        for k in &rec.also {
            let other = self.migrate_id(slot, k);
            if other != id && self.index.index(other).is_some() {
                warnings.push(format!("already migrated as {other}, not merged").into());
            }
        }
        let done = |result| wire::MigrateResult {
            id,
            result,
            warnings: warnings.into(),
        };
        if result != R::Created {
            return Ok(done(result));
        }
        let sup = match &rec.outcome {
            Some(wire::MigrateOutcome::Superseded(src)) => Some(self.migrate_id(slot, src)),
            _ => None,
        };
        let repo = open_repo_mut(&mut self.repos[slot])?;
        if req.dry_run {
            // The real run's refusals (size limit, `writable`, `check_md`), nothing written.
            let staged = m::attached(rec)
                .map(|f| repo.measure(f.text.as_bytes(), &m::media_of(&f.name)))
                .collect::<Result<Vec<_>, _>>()
                .map_err(CoreError::Store)?;
            let item = m::build(rec, id, req.repo, req.project, sup, &staged, now);
            repo.check_create(&item).map_err(CoreError::Store)?;
            return Ok(done(result));
        }
        let staged = m::attached(rec)
            .map(|f| repo.stage(f.text.as_bytes(), &m::media_of(&f.name)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(CoreError::Store)?;
        let item = m::build(rec, id, req.repo, req.project, sup, &staged, now);
        repo.create(&item, now).map_err(CoreError::Store)?;
        self.index.put(repo, &item);
        self.after_write(&item, item.status, false, now);
        self.publish(&item, 0);
        Ok(done(R::Created))
    }

    fn writable(&self, e: &Entry) -> bool {
        e.error.is_none() && !e.status.is_terminal() && self.own_login(e)
    }

    /// Writes `wire::Board` JSON from the index (R2.5, R2.6). Human viewer: each readable entry
    /// carries the moves derived for it (R6, DS13); other viewers get no moves here, the route
    /// reads theirs sliced (`board_begin` / `board_load`).
    pub fn board(
        &self,
        q: &BoardQuery,
        viewer: &Actor,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let human = matches!(viewer, Actor::Human);
        let codes: Vec<Option<String>> = (0..self.index.len())
            .map(|ix| self.index.get(ix).error.as_deref().map(store_code))
            .collect();
        // Presized: a filtered iterator's `collect` grows from 4 (one realloc per doubling).
        let mut entries = Vec::with_capacity(self.index.len() as usize);
        entries.extend(
            (0..self.index.len())
                .map(|ix| self.index.get(ix))
                .zip(&codes)
                .filter(|(e, _)| board::matches(&self.index, e, q))
                .map(|(e, code)| self.entry(e, code.as_deref(), human)),
        );
        json!(
            wire::Board {
                entries,
                at: self.cfg.clock.now(),
                in_progress: Some(self.in_progress_view()),
                cards_per_column: Some(self.cards_per_column()),
                message_questions: human
                    .then(|| u32::try_from(self.messages.questions()).unwrap_or(u32::MAX))
                    .filter(|n| *n > 0),
                pauses: Some(self.pause_views()).filter(|p| !p.is_empty()),
                restart: self.settings.paused().next().map(|_| self.restart.clone()),
            },
            out,
        );
        Ok(())
    }

    fn entry<'a>(
        &'a self,
        e: &'a Entry,
        error: Option<&'a str>,
        human: bool,
    ) -> wire::BoardEntry<'a> {
        let d = self.derived.get(&e.id);
        let name = |n: Option<u16>| n.map(|n| self.index.name(u32::from(n)));
        wire::BoardEntry {
            priority: e.priority,
            size: e.size,
            category: e.category,
            id: e.id,
            ty: e.ty,
            title: &e.title,
            status: e.status,
            status_since: e.status_since,
            assignee: match e.assignee {
                Who::None => AssigneeView::None,
                Who::Human => AssigneeView::Human,
                Who::Agent(h) => AssigneeView::Agent {
                    handle: self.index.name(h),
                    agent: name(e.agent).unwrap_or("unknown"),
                    model: name(e.model),
                },
            },
            agent: name(e.agent),
            model: name(e.model),
            repo: self.index.repo_key(e).as_str(),
            project: self.index.project(e).as_str(),
            login: self.index.name(u32::from(e.login)),
            gates: d.and_then(|d| d.gates),
            seal: seal_view(e.seal),
            flags: self.flags(e.id, d),
            writable: self.writable(e),
            error,
            moves: d
                .filter(|_| human && e.error.is_none())
                .map(|d| d.moves_h.each_ref().map(move_view)),
            skips: Some(e.skips),
            liveness: self.open.iter().find(|o| o.item == e.id).map(|o| {
                let now = self.cfg.clock.now();
                let mono = self.cfg.clock.mono_ms();
                self.live.view(&o.dispatch, o.started, now, mono).state
            }),
            outcome: d.and_then(|d| d.outcome),
            start_agent: self.start_agent(e, d),
            wait: self.waits.of(e.id).first().map(|w| w.wait.clone()),
            standing: self.standing(e.id),
        }
    }

    /// The card's agent (`startAgent`, C3): the entry the next start takes, or the agent that
    /// really started. None for an unreadable entry, a human's start, and a finished item
    /// without an agent.
    fn start_agent(&self, e: &Entry, d: Option<&Derived>) -> Option<wire::StartAgent> {
        if e.error.is_some() {
            return None;
        }
        use pernix_model::Status as S;
        let next = matches!(e.status, S::Draft | S::Planned)
            || (!e.status.is_terminal() && e.assignee == Who::None);
        if next {
            let agent = e
                .agent
                .and_then(|a| AgentName::new(self.index.name(u32::from(a))));
            let model = e
                .model
                .and_then(|m| ModelName::new(self.index.name(u32::from(m))));
            let effort = d.and_then(|d| d.effort);
            let (entry, usable) = pernix_rules::role_agent::next_coordinator(
                self.index.project(e),
                agent,
                model,
                effort,
                &self.role_board(),
            );
            if usable {
                return Some(wire::StartAgent {
                    state: wire::StartAgentState::Planned,
                    agent: Some(entry.agent),
                    model: entry.model,
                    effort: entry.effort,
                });
            }
            // The start refuses the agent: an own model or effort with no own agent names none.
            let bare = agent.is_none() && (model.is_some() || effort.is_some());
            return Some(wire::StartAgent {
                state: wire::StartAgentState::Missing,
                agent: (!bare).then_some(entry.agent),
                model: None,
                effort: None,
            });
        }
        let Who::Agent(_) = e.assignee else {
            return None;
        };
        let s = d?.started.as_deref()?;
        Some(self.started_view(e, s))
    }

    /// `startAgent` of an item whose agent started (C3 step 6): the started agent and model, and
    /// the effort of the entry it started with when that is known and the same agent.
    fn started_view(&self, e: &Entry, s: &Started) -> wire::StartAgent {
        let plain = |model| wire::StartAgent {
            state: wire::StartAgentState::Started,
            agent: Some(s.agent),
            model,
            effort: None,
        };
        let Some(at) = s.at else {
            return plain(s.model);
        };
        if s.own.is_none() && !self.own_login(e) {
            return plain(s.model);
        }
        let [p, g] = self.role_board().roles.get_at(
            self.index.project(e),
            pernix_model::AgentRole::Coordinator,
            at,
        );
        let entry = pernix_model::role_agent::resolve(
            pernix_model::AgentRole::Coordinator,
            None,
            s.own,
            p,
            g,
        )
        .entry;
        if entry.agent != s.agent {
            return plain(s.model);
        }
        wire::StartAgent {
            state: wire::StartAgentState::Started,
            agent: Some(s.agent),
            model: s.model.or(entry.model),
            effort: entry.effort,
        }
    }

    /// The login of `e` is one of this daemon's own logins.
    fn own_login(&self, e: &Entry) -> bool {
        self.logins
            .own()
            .iter()
            .any(|l| **l == *self.index.name(u32::from(e.login)))
    }

    /// Agent-viewer board read, step 1 (one core-lock hold, DS13): entries JSON without moves,
    /// the readable entries to load, and a `SnapBoard` copy for `moves`.
    pub fn board_begin(&self, q: &BoardQuery, viewer: &Actor) -> BoardRead {
        let mut json = Vec::new();
        let mut todo = Vec::new();
        json.extend_from_slice(b"{\"entries\":[");
        let mut first = true;
        for e in (0..self.index.len()).map(|ix| self.index.get(ix)) {
            if !board::matches(&self.index, e, q) {
                continue;
            }
            if !std::mem::take(&mut first) {
                json.push(b',');
            }
            let code = e.error.as_deref().map(store_code);
            let _ = serde_json::to_writer(&mut json, &self.entry(e, code.as_deref(), false));
            if e.error.is_none() {
                // Offset of the entry's closing `}`: moves are spliced in before it.
                todo.push((e.id, json.len() - 1));
            }
        }
        json.extend_from_slice(b"],\"at\":");
        let _ = serde_json::to_writer(&mut json, &self.cfg.clock.now());
        json.push(b'}');
        BoardRead {
            out: Vec::with_capacity(json.len() * 4),
            json,
            todo,
            next: 0,
            loaded: Vec::new(),
            cursor: 0,
            snap: board::SnapBoard::new(
                &IndexBoard {
                    index: &self.index,
                    matrix: &self.matrix,
                    ci: &self.ci,
                    in_progress: self.in_progress_for(None),
                    auto_merge_default: self.auto_merge_default(),
                    auto_approve_default: self.auto_approve_default(),
                    roles: crate::board::RoleDefaults {
                        projects: &self.projects,
                        global: &self.settings.role_agents,
                    },
                },
                Arc::clone(&self.matrix),
                self.lease_only().collect(),
            ),
            cap: self.limit(),
            viewer: *viewer,
        }
    }

    /// Agent-viewer board read, step 2 (its own core-lock hold): loads whole items until the
    /// slice crosses `budget` (`watch::SLICE`); `true` = more left. An item gone or unreadable
    /// is skipped: its entry gets no moves.
    pub fn board_load(&mut self, r: &mut BoardRead, budget: Duration) -> bool {
        let t = std::time::Instant::now();
        while let Some(&(id, _)) = r.todo.get(r.next) {
            if let Ok((_, item)) = self.load(id) {
                r.loaded.push((r.next, item));
            }
            r.next += 1;
            if t.elapsed() >= budget {
                break;
            }
        }
        r.next < r.todo.len()
    }

    /// Writes `wire::SearchHits` JSON: ids of the board entries for `q` whose id, title or
    /// description contains `text`, lowercase fold both sides; unreadable items match on id only
    /// (R2, DS3).
    pub fn search(&self, q: &BoardQuery, text: &str, out: &mut Vec<u8>) -> Result<(), CoreError> {
        let field = TextField::Body;
        let refuse = |e| CoreError::Rule(RuleError::Text(e));
        match text.chars().count() {
            0 => return Err(refuse(TextError::TooShort { field, min: 1 })),
            201.. => return Err(refuse(TextError::TooLong { field, max: 200 })),
            _ => {}
        }
        let needle: String = text.chars().flat_map(char::to_lowercase).collect();
        let mut ids = Vec::new();
        let mut id_buf = [0u8; 16];
        for e in (0..self.index.len()).map(|ix| self.index.get(ix)) {
            if !board::matches(&self.index, e, q) {
                continue;
            }
            let mut w = std::io::Cursor::new(&mut id_buf[..]);
            let _ = std::io::Write::write_fmt(&mut w, format_args!("{}", e.id));
            let n = usize::try_from(w.position()).unwrap_or_default();
            let id = std::str::from_utf8(&id_buf[..n]).unwrap_or_default();
            let hit = id.contains(&needle)
                || match self.derived.get(&e.id).filter(|_| e.error.is_none()) {
                    Some(d) => folded_contains(&e.title, &needle) || d.text.contains(&needle),
                    None => false,
                };
            if hit {
                ids.push(e.id);
            }
        }
        json!(
            wire::SearchHits {
                ids,
                at: self.cfg.clock.now(),
            },
            out,
        );
        Ok(())
    }

    /// Writes `wire::ItemView` JSON; notes filtered for `viewer` (R6.2).
    pub fn item(
        &mut self,
        id: ItemId,
        viewer: &Actor,
        channel: Channel,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let (slot, item) = self.load(id)?;
        let texts = self.texts(slot, &item, viewer, render);
        let v = self.item_view(&item, viewer, &texts, channel);
        json!(v, out);
        Ok(())
    }

    /// Writes `wire::Notes` JSON for one attachment version, or the description (`at` None);
    /// drafts only to their author (R10.2).
    pub fn notes(
        &mut self,
        id: ItemId,
        at: Option<AttachmentId>,
        viewer: &Actor,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let (slot, item) = self.load(id)?;
        let file = match at {
            Some(at) => {
                &*item
                    .attachments
                    .iter()
                    .find(|a| a.id == at)
                    .ok_or(CoreError::Rule(RuleError::UnknownAttachment(at)))?
                    .name
            }
            None => note::DESCRIPTION,
        };
        let texts = self.texts(slot, &item, viewer, render);
        let notes = note_views(&item, viewer, &texts)
            .into_iter()
            .filter(|(target, _)| *target == at)
            .map(|(_, v)| v)
            .collect();
        json!(
            wire::Notes {
                attachment: at,
                file,
                notes,
            },
            out,
        );
        Ok(())
    }

    /// The item description's markdown source.
    pub fn description(&mut self, id: ItemId) -> Result<Box<str>, CoreError> {
        Ok(self.load(id)?.1.description)
    }

    /// Rendered markdown and note excerpts an `ItemView` borrows.
    fn texts(&mut self, slot: usize, item: &Item, viewer: &Actor, render: Render<'_>) -> Texts {
        let description = render(&item.description, item.id);
        let posts = item
            .threads
            .iter()
            .flat_map(|t| &t.posts)
            .map(|p| render(&p.body, item.id))
            .collect();
        let me = viewer_key(viewer);
        let visible: Vec<&pernix_model::Note> = item
            .notes
            .iter()
            .filter(|n| n.sent.is_some() || Some(actor_key(item, n.author)) == me)
            .collect();
        let notes = visible.iter().map(|n| render(&n.body, item.id)).collect();
        let mut files: Vec<(AttachmentId, String)> = Vec::new();
        if let Some(repo) = self.repos[slot].repo.as_ref() {
            for at in visible.iter().filter_map(|n| n.target) {
                if files.iter().any(|(a, _)| *a == at) {
                    continue;
                }
                let mut text = String::new();
                if let Ok(mut f) = repo.open_attachment(item.id, at) {
                    let _ = f.read_to_string(&mut text);
                }
                files.push((at, text));
            }
        }
        let experts = self.expert_lines(slot, item.id);
        let starts = cached_starts(&mut self.repos, &mut self.start_lines, slot, item.id).to_vec();
        let missing = self.missing_experts(slot, item);
        let board = IndexBoard {
            index: &self.index,
            matrix: &self.matrix,
            ci: &self.ci,
            in_progress: self.in_progress_for(Some(item.id)),
            auto_merge_default: self.auto_merge_default(),
            auto_approve_default: self.auto_approve_default(),
            roles: crate::board::RoleDefaults {
                projects: &self.projects,
                global: &self.settings.role_agents,
            },
        };
        Texts {
            description,
            posts,
            notes,
            files,
            moves: moves(item, viewer, &board, self.limit()),
            experts,
            starts,
            missing,
        }
    }

    /// Auto Merge default for unset Spec and Task items: stored value, else off (R2.1).
    pub fn auto_merge_default(&self) -> bool {
        self.settings.auto_merge.is_some_and(|d| d.on)
    }

    /// The default as `GET /api/settings/auto-merge` serves it (D8).
    pub fn auto_merge_default_view(&self) -> wire::AutoMergeDefault {
        self.settings.auto_merge.unwrap_or(wire::AutoMergeDefault {
            on: false,
            changed_at: None,
            changed_by: None,
        })
    }

    /// Sets the Auto Merge default (R2.2, R2.3, R2.6): H only, written before it applies, then
    /// unset Spec and Task items swap to their flags under the new default (no item read, review F3) and
    /// UI streams get one `resync` frame. The stored value again is a no-op (review F6); an
    /// unstored default set to off is stored, the human chose it. One `&mut self` call, so no
    /// derive in a command can read the old value after it (D10). No item is written.
    pub fn set_auto_merge_default(
        &mut self,
        on: bool,
        actor: &Actor,
        channel: Channel,
    ) -> Result<wire::AutoMergeDefault, CoreError> {
        if *actor != Actor::Human {
            return Err(CoreError::Rule(RuleError::HumanOnly {
                action: pernix_model::Action::SetAutoMerge,
            }));
        }
        if self.settings.auto_merge.is_some_and(|d| d.on == on) {
            return Ok(self.auto_merge_default_view());
        }
        let d = wire::AutoMergeDefault {
            on,
            changed_at: Some(self.cfg.clock.now()),
            changed_by: Some(channel),
        };
        let old = self.auto_merge_default();
        self.save_settings(Settings {
            auto_merge: Some(d),
            ..self.settings.clone()
        })?;
        if old == on {
            return Ok(d);
        }
        let word = |b: bool| if b { "on" } else { "off" };
        let ch = serde_json::to_value(channel).unwrap_or_default();
        eprintln!(
            "pernixd: settings auto-merge-default {} -> {} by human ({})",
            word(old),
            word(on),
            ch.as_str().unwrap_or("?")
        );
        for d in self.derived.values_mut() {
            if let Some(other) = d.other.as_mut() {
                std::mem::swap(&mut d.flags, other);
            }
            if let (Some(a), Some(b)) = (d.other_approve.as_mut(), d.other_both.as_mut()) {
                std::mem::swap(a, b);
            }
        }
        self.note_merges(self.cfg.clock.now());
        self.mark_active(self.cfg.clock.now());
        self.log.resync();
        Ok(d)
    }

    /// Auto Approve default for unset Spec items (D8): stored value, else On (R2.1); an
    /// unreadable stored value reads off (R2.5).
    pub fn auto_approve_default(&self) -> bool {
        self.settings
            .auto_approve
            .map_or(!self.settings.auto_approve_bad, |d| d.on)
    }

    /// The default as `GET /api/settings/auto-approve` serves it (D8).
    pub fn auto_approve_default_view(&self) -> wire::AutoApproveDefault {
        self.settings
            .auto_approve
            .unwrap_or(wire::AutoApproveDefault {
                on: !self.settings.auto_approve_bad,
                changed_at: None,
                changed_by: None,
            })
    }

    /// Sets the Auto Approve default (R2.2, R2.3, R2.6), as `set_auto_merge_default`: H only,
    /// written before it applies, then unset Spec items swap to their flags under the new
    /// default (D10, no item read) and UI streams get one `resync` frame. No lock check (R5.2).
    pub fn set_auto_approve_default(
        &mut self,
        on: bool,
        actor: &Actor,
        channel: Channel,
    ) -> Result<wire::AutoApproveDefault, CoreError> {
        if *actor != Actor::Human {
            return Err(CoreError::Rule(RuleError::HumanOnly {
                action: pernix_model::Action::SetAutoApprove,
            }));
        }
        if self.settings.auto_approve.is_some_and(|d| d.on == on) {
            return Ok(self.auto_approve_default_view());
        }
        let d = wire::AutoApproveDefault {
            on,
            changed_at: Some(self.cfg.clock.now()),
            changed_by: Some(channel),
        };
        let old = self.auto_approve_default();
        self.save_settings(Settings {
            auto_approve: Some(d),
            auto_approve_bad: false,
            ..self.settings.clone()
        })?;
        if old == on {
            return Ok(d);
        }
        let word = |b: bool| if b { "on" } else { "off" };
        let ch = serde_json::to_value(channel).unwrap_or_default();
        eprintln!(
            "pernixd: settings auto-approve-default {} -> {} by human ({})",
            word(old),
            word(on),
            ch.as_str().unwrap_or("?")
        );
        for d in self.derived.values_mut() {
            if let Some(a) = d.other_approve.as_mut() {
                std::mem::swap(&mut d.flags, a);
            }
            if let (Some(a), Some(b)) = (d.other.as_mut(), d.other_both.as_mut()) {
                std::mem::swap(a, b);
            }
        }
        self.mark_active(self.cfg.clock.now());
        self.log.resync();
        Ok(d)
    }

    /// Configured listen addresses (listen-addresses C2), bad stored entries already dropped.
    pub fn listen_addrs(&self) -> &[wire::ListenAddr] {
        self.settings.listen.as_deref().unwrap_or_default()
    }

    /// Adds a listen address (listen-addresses C3): H only, validated by `listen::check_add`,
    /// written before it applies; a failed write changes nothing (R1.10). `on_tailscale`: a
    /// Tailscale-named interface holds the address now, decided by the caller.
    pub fn add_listen_addr(
        &mut self,
        req: &wire::AddListenAddr,
        on_tailscale: bool,
        actor: &Actor,
        channel: Channel,
    ) -> Result<wire::ListenAddr, CoreError> {
        if *actor != Actor::Human {
            return Err(CoreError::Rule(RuleError::HumanOnly {
                action: pernix_model::Action::SetListenAddrs,
            }));
        }
        let have = self.listen_addrs();
        let a = crate::listen::check_add(&req.addr, req.allow_unencrypted, on_tailscale, have)
            .map_err(|code| CoreError::Rule(RuleError::Listen { code }))?;
        let mut next = have.to_vec();
        next.push(a);
        self.save_settings(Settings {
            listen: Some(next),
            ..self.settings.clone()
        })?;
        let ch = serde_json::to_value(channel).unwrap_or_default();
        eprintln!(
            "pernixd: settings listen add {}{} by human ({})",
            a.addr,
            if a.allow_unencrypted {
                " (unencrypted allowed)"
            } else {
                ""
            },
            ch.as_str().unwrap_or("?")
        );
        Ok(a)
    }

    /// Removes a listen address, as `add_listen_addr` (listen-addresses C3).
    pub fn remove_listen_addr(
        &mut self,
        text: &str,
        actor: &Actor,
        channel: Channel,
    ) -> Result<std::net::IpAddr, CoreError> {
        if *actor != Actor::Human {
            return Err(CoreError::Rule(RuleError::HumanOnly {
                action: pernix_model::Action::SetListenAddrs,
            }));
        }
        let have = self.listen_addrs();
        let ip = crate::listen::check_remove(text, have)
            .map_err(|code| CoreError::Rule(RuleError::Listen { code }))?;
        let next = have.iter().filter(|a| a.addr != ip).copied().collect();
        self.save_settings(Settings {
            listen: Some(next),
            ..self.settings.clone()
        })?;
        let ch = serde_json::to_value(channel).unwrap_or_default();
        eprintln!(
            "pernixd: settings listen remove {ip} by human ({})",
            ch.as_str().unwrap_or("?")
        );
        Ok(ip)
    }

    /// Writes `next` to `settings.json`, then swaps it in; a failed write changes nothing.
    pub(crate) fn save_settings(&mut self, mut next: Settings) -> Result<(), CoreError> {
        settings::remember_names(&mut next);
        settings::save(&self.cfg.data, &next).map_err(|e| {
            CoreError::Store(StoreError::Io {
                path: self.cfg.data.0.join("settings.json"),
                kind: e.kind(),
            })
        })?;
        self.settings = next;
        Ok(())
    }

    fn item_view<'a>(
        &'a self,
        item: &'a Item,
        viewer: &Actor,
        t: &'a Texts,
        channel: Channel,
    ) -> ItemView<'a> {
        let default = self.auto_merge_default();
        let approve = self.auto_approve_default();
        let av = |r| actor_view(item, r);
        let entry = self.index.index(item.id).map(|ix| self.index.get(ix));
        let mut posts = t.posts.iter();
        let h = item.history.as_slice();
        let me = viewer_key(viewer);
        // Unread for the human only; agents get no key (DS4).
        let reads = matches!(viewer, Actor::Human).then_some(&self.reads);
        // Draft note events reach their author only, as on SSE (R3.9, R10.2).
        let mut order: Vec<usize> = (0..h.len())
            .filter(|&i| match crate::events::audience(item, i) {
                // Waits and their early ends stand in everybody's History (quiet-items R5.5).
                _ if matches!(h[i].op, Op::Waits { .. } | Op::WaitEnded { .. }) => true,
                crate::events::Audience::All => true,
                crate::events::Audience::Author(k) => Some(k) == me,
                // Only the watch keeps a message to one agent from the others.
                crate::events::Audience::Only(_) | crate::events::Audience::Foreman => true,
            })
            .collect();
        order.sort_by_key(|&i| h[i].at); // stable: file order breaks ties (R3.3)
        ItemView {
            priority: item.priority,
            size: item.size_resolved(),
            category: item.category,
            waits: Some(self.waits.of(item.id))
                .filter(|v| !v.is_empty())
                .map(|v| v.iter().map(|w| w.wait.clone()).collect()),
            standing: self.standing(item.id),
            id: item.id,
            ty: item.ty,
            status: item.status,
            status_since: item.status_since,
            title: &item.title,
            description: &item.description,
            description_html: &t.description,
            project: item.project.as_str(),
            repo: item.repo.as_str(),
            login: entry.map_or("", |e| self.index.name(u32::from(e.login))),
            agent: item.agent.as_ref().map(|a| a.as_str()),
            model: item.model.as_ref().map(|m| m.as_str()),
            effort: item.effort,
            assignee: match item.assignee {
                Assignee::None => AssigneeView::None,
                Assignee::Human => AssigneeView::Human,
                Assignee::Agent(i) => match av(pernix_model::ActorRef::Agent(i)) {
                    ActorView::Agent {
                        handle,
                        agent,
                        model,
                        ..
                    } => AssigneeView::Agent {
                        handle,
                        agent,
                        model,
                    },
                    _ => AssigneeView::None,
                },
            },
            deps: Cow::Borrowed(&item.deps),
            skips: item.skips,
            auto_approve: item.auto_approve_resolved(approve),
            auto_merge: item.auto_merge_resolved(default),
            docs: item.docs.as_deref().map(Cow::Borrowed),
            branch: item.branch.as_deref(),
            head: item.head,
            review: ReviewView {
                rounds: item
                    .review
                    .rounds
                    .iter()
                    .map(|r| RoundView {
                        n: r.n,
                        from: r.from,
                        to: r.to,
                        report: r.report,
                        reviewer: r.reviewer.map(av),
                        verdict: r.verdict,
                        findings: r.findings,
                    })
                    .collect(),
                rejections: item.review.rejections,
                overrides: item.review.overrides,
                held_since: item.review.held_since,
                last_reviewed: item.review.last_reviewed,
                cap: Some(ROUND_CAP),
            },
            qa: QaView {
                // R8-1: QA declared no reads as skipped, not as the default `cases` phase.
                phase: if item.skips.contains(pernix_model::Stage::Qa) {
                    QaPhase::Skipped
                } else {
                    item.qa.phase
                },
                case_author: item.qa.case_author.map(av),
                cases: item.qa.cases,
                case_reviewer: item.qa.case_review.map(|(r, _)| av(r)),
                case_verdict: item.qa.case_review.map(|(_, v)| v),
                runs: item
                    .qa
                    .runs
                    .iter()
                    .map(|r| RunView {
                        attachment: r.attachment,
                        by: av(r.by),
                        head: r.head,
                        at: r.at,
                        cases: Cow::Borrowed(&r.cases),
                    })
                    .collect(),
                rejections: item.qa.rejections,
                overrides: item.qa.overrides,
                held_since: item.qa.held_since,
                cap: Some(ROUND_CAP),
                case_reviews: Cow::Borrowed(&item.qa.case_reviews),
            },
            pr: item.pr.as_ref().map(Cow::Borrowed),
            assignments: item
                .assignments
                .iter()
                .map(|a| AssignmentView {
                    dispatch: a.dispatch,
                    task: a.task,
                    worktree: &a.worktree,
                    actor: av(pernix_model::ActorRef::Agent(a.actor)),
                    started: a.started,
                    end: a.end.as_ref().map(Cow::Borrowed),
                    last_pushed: a.last_pushed,
                    pause: a.pause.as_ref().map(Cow::Borrowed),
                    worktree_fate: a.worktree_fate.as_ref().map(Cow::Borrowed),
                    liveness: a.end.is_none().then(|| {
                        let (now, mono) = (self.cfg.clock.now(), self.cfg.clock.mono_ms());
                        self.live.view(&a.dispatch, a.started, now, mono)
                    }),
                    pushed_at: a.last_pushed.and_then(|sha| {
                        let end = a.end.as_ref().map_or(Millis(i64::MAX), |e| e.at);
                        item.history.as_slice().iter().rev().find_map(|e| {
                            (e.op == Op::Push(sha) && a.started <= e.at && e.at <= end)
                                .then_some(e.at)
                        })
                    }),
                })
                .collect(),
            attachments: item
                .attachments
                .iter()
                .map(|a| AttachmentView {
                    id: a.id,
                    name: &a.name,
                    media: Cow::Borrowed(&a.media),
                    size: a.size,
                    hash: a.hash,
                    lines: a.lines,
                    kind: a.kind,
                    origin: a.origin,
                    by: av(a.by),
                    at: a.at,
                })
                .collect(),
            threads: item
                .threads
                .iter()
                .map(|th| {
                    let mark = reads.map(|r| r.mark_ix(item.id, th.id, &th.posts));
                    let unread = |i, p| reads.zip(mark).map(|(r, m)| r.unread(m, i, p));
                    ThreadView {
                        id: th.id,
                        opened_by: av(th.opened_by),
                        at: th.at,
                        state: match &th.state {
                            ThreadState::Open => ThreadStateView::Open,
                            ThreadState::Resolved { by, at, note } => ThreadStateView::Resolved {
                                by: av(*by),
                                at: *at,
                                note: note.as_deref(),
                            },
                        },
                        posts: th
                            .posts
                            .iter()
                            .enumerate()
                            .map(|(i, p)| PostView {
                                id: p.id,
                                author: av(p.author),
                                at: p.at,
                                body: &p.body,
                                body_html: posts.next().map_or("", |h| h),
                                needs_reply: p.needs_reply,
                                images: Cow::Borrowed(&p.images),
                                cites: Cow::Borrowed(&p.cites),
                                unread: unread(i, p),
                            })
                            .collect(),
                        title: th.title.as_deref(),
                        unread: reads.map(|_| {
                            th.posts
                                .iter()
                                .enumerate()
                                .any(|(i, p)| unread(i, p) == Some(true))
                        }),
                    }
                })
                .collect(),
            notes: note_views(item, viewer, t)
                .into_iter()
                .map(|(_, v)| v)
                .collect(),
            submissions: item
                .submissions
                .iter()
                .map(|s| SubmissionView {
                    id: s.id,
                    by: av(s.by),
                    at: s.at,
                    target: s.target,
                    notes: Cow::Borrowed(&s.notes),
                })
                .collect(),
            actors: (0..item.actors.len())
                .map(|i| {
                    av(pernix_model::ActorRef::Agent(
                        u16::try_from(i).unwrap_or(u16::MAX),
                    ))
                })
                .collect(),
            created_by: av(item.created_by),
            human_go: item.human_go,
            relates_to: Cow::Borrowed(&item.relates_to),
            outcome: item.outcome,
            history: {
                let mut v: Vec<HistoryView<'_>> = order
                    .into_iter()
                    .map(|i| HistoryView {
                        id: wire::EventId {
                            item: item.id,
                            key: h[i].key.as_str(),
                            group: crate::events::group(item, i),
                        },
                        at: h[i].at,
                        actor: av(h[i].actor),
                        channel: h[i].channel,
                        op: Cow::Borrowed(&h[i].op),
                    })
                    .collect();
                // D7: assignment lines join History by time; item events first on a tie.
                if !t.experts.is_empty() || !t.starts.is_empty() {
                    v.extend(t.experts.iter().filter_map(|l| expert_history(item, l)));
                    v.extend(t.starts.iter().map(|l| start_history(item.id, l)));
                    v.sort_by_key(|e| e.at);
                }
                v
            },
            moves: t.moves.each_ref().map(move_view),
            flags: self.flags(item.id, self.derived.get(&item.id)),
            seal: entry.map_or(SealView::Unchecked, |e| seal_view(e.seal)),
            writable: entry.is_some_and(|e| self.writable(e)),
            locks: Some(pernix_rules::locks(item)),
            pr_url: item.pr.as_ref().and_then(|pr| {
                let ix = self.index.index(item.id)?;
                let slot = self.src[usize::from(self.index.source(ix))];
                pr_url(self.repos[slot].remote.as_deref()?, pr.number)
            }),
            // DS7: computed at read, not cached; a git failure leaves `[]` beside `seal: mismatch`.
            tampered: Some(match entry.map(|e| e.seal) {
                Some(SealState::Checked(SealCheck::Mismatch, _)) => self
                    .slot_of(item.id)
                    .ok()
                    .and_then(|s| self.repos[s].repo.as_ref())
                    .and_then(|r| r.seal_paths(item.id).ok())
                    .unwrap_or_default(),
                _ => Vec::new(),
            }),
            start_request: item.start_request.map(|r| wire::StartRequestView {
                by: av(r.by),
                at: r.at,
                restart: r.restart,
            }),
            dag: crate::dag::dag_view(item),
            // D9: the own value and the default reach the UI listener only; a Spike never merges.
            auto_merge_setting: (channel == Channel::Ui && item.ty != ItemType::Spike).then_some(
                wire::AutoMergeSetting {
                    own: item.auto_merge,
                    default,
                },
            ),
            auto_approve_setting: (channel == Channel::Ui && item.ty != ItemType::Spike).then_some(
                wire::AutoApproveSetting {
                    own: item.auto_approve,
                    default: approve,
                },
            ),
            needs_qa: item.needs_qa,
            spike: item.spike.as_deref().map(Cow::Borrowed),
            merge_waiting: self.merge_tries.get(&item.id).map(|t| t.2),
            role_agents: Some(pernix_rules::role_agent::all(item, &self.role_board())),
            missing_experts: (!t.missing.is_empty()).then(|| t.missing.clone()),
        }
    }

    /// A board for the role resolution, which reads only the project and global entries.
    fn role_board(&self) -> IndexBoard<'_> {
        IndexBoard {
            index: &self.index,
            matrix: &self.matrix,
            ci: &self.ci,
            in_progress: 0,
            auto_merge_default: false,
            auto_approve_default: false,
            roles: crate::board::RoleDefaults {
                projects: &self.projects,
                global: &self.settings.role_agents,
            },
        }
    }

    /// The Coordinator's entry and level for the next start of `item`, `once` first (it_59e90fcbf6).
    pub fn coordinator_entry(
        &self,
        item: &Item,
        once: Option<pernix_model::RoleAgent>,
    ) -> pernix_model::RoleAgentView {
        let role = pernix_model::AgentRole::Coordinator;
        pernix_rules::role_agent::chosen(item, role, &self.role_board(), once)
    }

    /// `GET /api/settings/role-agents`.
    pub fn role_agents_global(&self) -> wire::RoleAgents {
        let history = self.settings.role_agents.clone();
        let role_agents = pernix_model::AgentRole::ALL
            .into_iter()
            .filter_map(|r| history.iter().rfind(|s| s.role == r).cloned())
            .collect();
        wire::RoleAgents {
            role_agents,
            history,
            built_in: pernix_model::RoleAgent::builtin(),
        }
    }

    /// Who may set a global value, and the quote's check (it_59e90fcbf6, assist-agent D6): the
    /// human, or the foreman with the human's quote.
    fn check_global_set(
        actor: &Actor,
        quote: Option<&str>,
        action: pernix_model::Action,
    ) -> Result<(), CoreError> {
        let human = *actor == Actor::Human;
        let foreman = matches!(actor, Actor::Agent(a) if a.foreman);
        if !human && !foreman {
            return Err(CoreError::Rule(RuleError::HumanOnly { action }));
        }
        if !human && quote.is_none() {
            return Err(CoreError::Rule(RuleError::HumanWordRequired));
        }
        if let Some(q) = quote {
            pernix_model::text::check_quote(q).map_err(|e| CoreError::Rule(RuleError::Text(e)))?;
        }
        Ok(())
    }

    /// Sets the global entry of a role (it_59e90fcbf6): the human, or the foreman with the
    /// human's quote. Every change is kept with actor, time and quote.
    pub fn set_role_agent_global(
        &mut self,
        req: wire::SetRoleAgent,
        actor: &Actor,
    ) -> Result<wire::RoleAgents, CoreError> {
        Self::check_global_set(
            actor,
            req.quote.as_deref(),
            pernix_model::Action::SetRoleAgent,
        )?;
        if let Some(e) = &req.entry {
            self.matrix
                .check(Some(e.agent.as_str()), None, None, false)
                .map_err(|_| CoreError::BadRequest("agent"))?;
        }
        let set = pernix_model::RoleAgentSet {
            role: req.role,
            entry: req.entry,
            at: self.cfg.clock.now(),
            by: *actor,
            quote: req.quote,
        };
        let mut next = self.settings.clone();
        // shortcut: no cap, each change needs the human's word; cap it when settings.json grows.
        next.role_agents.push(set);
        self.save_settings(next)?;
        self.log.resync();
        Ok(self.role_agents_global())
    }

    /// `GET /api/settings/models`: the saved names of every own-model agent, in table order.
    pub fn own_models_view(&self) -> wire::OwnModelsView {
        let agents = pernix_model::own_model::OWN_MODELS
            .iter()
            .map(|row| wire::OwnModelNames {
                agent: row.agent.into(),
                names: self
                    .settings
                    .own_models
                    .get(row.agent)
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect();
        wire::OwnModelsView { agents }
    }

    /// Saves a name for an own-model agent (custom-models R2.2, R2.3): the human, or the foreman
    /// with the human's quote.
    pub fn set_own_model(
        &mut self,
        req: &wire::OwnModelChange,
        actor: &Actor,
    ) -> Result<wire::OwnModelsView, CoreError> {
        Self::check_global_set(
            actor,
            req.quote.as_deref(),
            pernix_model::Action::SetRoleAgent,
        )?;
        let mut next = self.settings.clone();
        settings::add_own_model(&mut next, &req.agent, &req.name).map_err(CoreError::Rule)?;
        self.save_settings(next)?;
        Ok(self.own_models_view())
    }

    /// Forgets a saved name (custom-models R2.4): the human, or the foreman with the human's
    /// quote. A name not saved changes nothing.
    pub fn remove_own_model(
        &mut self,
        req: &wire::OwnModelChange,
        actor: &Actor,
    ) -> Result<wire::OwnModelsView, CoreError> {
        Self::check_global_set(
            actor,
            req.quote.as_deref(),
            pernix_model::Action::SetRoleAgent,
        )?;
        let mut next = self.settings.clone();
        if settings::remove_own_model(&mut next, &req.agent, &req.name) {
            self.save_settings(next)?;
        }
        Ok(self.own_models_view())
    }

    /// `GET /api/settings/form-help` (assist-agent D5).
    pub fn ai_help_view(&self) -> wire::AiHelpView {
        wire::AiHelpView {
            entry: self.settings.ai_help_set().cloned(),
            built_in: RoleAgent::ai_help_builtin(),
            agents: AI_HELP_AGENTS.iter().map(|a| (*a).into()).collect(),
            history: self.settings.ai_help.clone(),
        }
    }

    /// `GET /api/settings/help-chats` (Help chats 1, R12.2). `agents` leaves out an agent the gate
    /// refuses.
    pub fn help_chats_view(&self) -> wire::AiHelpView {
        wire::AiHelpView {
            entry: self.settings.help_chats_set().cloned(),
            built_in: RoleAgent::builtin(),
            agents: help_chat_agents().into_iter().map(Into::into).collect(),
            history: self.settings.help_chats.clone(),
        }
    }

    /// The entry Form help runs now: the setting, else the built-in default (assist-agent R1.2, R5.1).
    pub fn ai_help_entry(&self) -> RoleAgent {
        self.settings
            .ai_help_set()
            .cloned()
            .unwrap_or_else(RoleAgent::ai_help_builtin)
    }

    /// The entry Help chats run now: the setting, else `RoleAgent::builtin()` (R12.10).
    pub fn help_chats_entry(&self) -> RoleAgent {
        self.settings
            .help_chats_set()
            .cloned()
            .unwrap_or_else(RoleAgent::builtin)
    }

    /// Sets the Form help entry (assist-agent D5, D6): the human, or the foreman with the human's
    /// quote. `entry` None clears it. The built-in entry is always allowed. Installed and signed in
    /// are not looked at (R2.5).
    pub fn set_ai_help(
        &mut self,
        req: wire::SetAiHelp,
        actor: &Actor,
    ) -> Result<wire::AiHelpView, CoreError> {
        self.set_entry(HelpSetting::FormHelp, req, actor)?;
        Ok(self.ai_help_view())
    }

    /// Sets the Help chats entry (R12.2, R12.3): same rules as `set_ai_help`, other agents.
    pub fn set_help_chats(
        &mut self,
        req: wire::SetAiHelp,
        actor: &Actor,
    ) -> Result<wire::AiHelpView, CoreError> {
        self.set_entry(HelpSetting::HelpChats, req, actor)?;
        Ok(self.help_chats_view())
    }

    fn set_entry(
        &mut self,
        which: HelpSetting,
        req: wire::SetAiHelp,
        actor: &Actor,
    ) -> Result<(), CoreError> {
        Self::check_global_set(
            actor,
            req.quote.as_deref(),
            pernix_model::Action::SetRoleAgent,
        )?;
        let bad = match which {
            HelpSetting::FormHelp => self.settings.ai_help_bad,
            HelpSetting::HelpChats => self.settings.help_chats_bad,
        };
        if bad {
            return Err(CoreError::Unavailable(which.key()));
        }
        if let Some(e) = req.entry.as_ref().filter(|e| **e != which.builtin()) {
            self.check_entry(which, e)?;
        }
        let set = pernix_model::AiHelpSet {
            entry: req.entry,
            at: self.cfg.clock.now(),
            by: *actor,
            quote: req.quote,
        };
        let mut next = self.settings.clone();
        // shortcut: no cap, each change needs the human's word; cap it when settings.json grows.
        match which {
            HelpSetting::FormHelp => settings::push_ai_help(&mut next, set),
            HelpSetting::HelpChats => settings::push_help_chats(&mut next, set),
        }
        .ok_or_else(|| CoreError::BadValue {
            field: which.key(),
            reason: "settings.json is unreadable",
        })?;
        self.save_settings(next)?;
        self.log.resync();
        Ok(())
    }

    /// The entry check of the setting "Help chats", for a setup with `e`.
    pub fn check_help_chats(&self, e: &RoleAgent) -> Result<(), CoreError> {
        if *e == HelpSetting::HelpChats.builtin() {
            return Ok(());
        }
        self.check_chat_agent(e)
    }

    /// The agent check of a chat route and of setup (design section 3): a model or effort that
    /// can't be used is `agent-unusable` with its reason, never the setting's `ai-help`. The reason
    /// has no final period: `ChatRefusal` adds it to the message.
    fn check_chat_agent(&self, e: &RoleAgent) -> Result<(), CoreError> {
        self.check_entry(HelpSetting::HelpChats, e)
            .map_err(|err| match err {
                CoreError::Rule(r @ (RuleError::AiHelp { .. } | RuleError::OwnModel(_))) => {
                    refuse_chat(ChatRefusal::AgentUnusable {
                        reason: r.to_string().trim_end_matches('.').into(),
                    })
                }
                other => other,
            })
    }

    /// Whether a request with `key` was stored already: the repeat goes to the core before Help's
    /// state is looked at (design section 3).
    pub fn chat_key_known(&self, key: &IdemKey) -> bool {
        self.chats.keyed(key.as_str()).is_some()
    }

    /// Who may set up Help (R3.12): as for the setting, which a setup can store.
    pub fn help_setup_who(actor: &Actor, quote: Option<&str>) -> Result<(), CoreError> {
        Self::check_global_set(actor, quote, pernix_model::Action::SetRoleAgent)
    }

    /// The agent check of an entry: Form help takes `AI_HELP_AGENTS`; Help chats takes
    /// `HELP_CHAT_AGENTS`, and Codex only while `codex_gate()` lets it (R12.3). Then model and effort.
    fn check_entry(&self, which: HelpSetting, e: &RoleAgent) -> Result<(), CoreError> {
        let agent = e.agent.as_str();
        match which {
            HelpSetting::FormHelp if !AI_HELP_AGENTS.contains(&agent) => {
                return Err(CoreError::Rule(RuleError::AiHelp {
                    code: Box::new(AiHelpRefusal::Agent {
                        agent: agent.into(),
                    }),
                }));
            }
            HelpSetting::FormHelp => {}
            HelpSetting::HelpChats => {
                if !HELP_CHAT_AGENTS.contains(&agent) {
                    return Err(help_chat_agent_refusal(&format!(
                        "{agent} is not a Help chats agent; use {}",
                        help_chat_agents().join(" or ")
                    )));
                }
                if agent == "codex" {
                    pernix_rules::help::codex_gate().map_err(help_chat_agent_refusal)?;
                }
            }
        }
        self.check_model_effort(e)
    }

    /// The model and effort checks of an entry (assist-agent D6, R2.2, R2.3). Models and efforts
    /// come from the agent matrix; when none is known, nothing is refused. An own-model agent takes
    /// its own names: checked by its pattern, never refused for missing from Orca's list
    /// (custom-models D14).
    fn check_model_effort(&self, e: &RoleAgent) -> Result<(), CoreError> {
        let refuse = |code: AiHelpRefusal| {
            CoreError::Rule(RuleError::AiHelp {
                code: Box::new(code),
            })
        };
        let agent = e.agent.as_str();
        if pernix_model::own_model::of(agent).is_some() {
            return pernix_model::own_model::check(agent, e.model.as_ref(), e.effort)
                .map_err(|r| CoreError::Rule(RuleError::OwnModel(r)));
        }
        let models = self.matrix.agent(agent).map_or(&[][..], |a| &a.models[..]);
        if models.is_empty() {
            return Ok(());
        }
        match (&e.model, &e.effort) {
            (Some(m), effort) => {
                let Some(listed) = models.iter().find(|x| x.id.as_str() == m.as_str()) else {
                    return Err(refuse(AiHelpRefusal::Model {
                        agent: agent.into(),
                        model: m.as_str().into(),
                    }));
                };
                match effort {
                    Some(x) if !listed.efforts.contains(x) => Err(refuse(AiHelpRefusal::Effort {
                        model: m.as_str().into(),
                        effort: x.as_str().into(),
                    })),
                    _ => Ok(()),
                }
            }
            // An effort without a model: some model of the agent must offer it.
            (None, Some(x)) if !models.iter().any(|m| m.efforts.contains(x)) => {
                Err(refuse(AiHelpRefusal::Effort {
                    model: agent.into(),
                    effort: x.as_str().into(),
                }))
            }
            (None, _) => Ok(()),
        }
    }

    /// `POST /api/experts/commands` (global experts D4, D10): add, edit or remove an expert for
    /// all projects on this computer, with the checks of a project expert, kept in
    /// `settings.json`. No project history and no event text: open streams resync.
    pub fn global_expert_command(
        &mut self,
        cmd: &wire::ProjectCommand,
        k: pernix_model::IdemKey,
        actor: &Actor,
        channel: Channel,
    ) -> Result<wire::ProjectWriteResult, CoreError> {
        use wire::ProjectCommand as C;
        if !matches!(
            cmd,
            C::AddExpert { .. } | C::EditExpert { .. } | C::RmExpert { .. }
        ) {
            return Err(CoreError::BadRequest("command"));
        }
        pernix_rules::project::authorize(cmd, actor).map_err(crate::project::refused)?;
        // New experts belong to projects (expert-projects R10.8): only the web UI's channel may add a global one.
        if matches!(cmd, C::AddExpert { .. }) && channel != Channel::Ui {
            return Err(CoreError::ExpertSave(wire::ExpertSaveRefusal {
                code: wire::ExpertSaveCode::NoNewGlobal,
                projects: vec![],
            }));
        }
        // A broken `experts` is the server's state, not the request's: one answer for all three.
        if self.settings.experts_bad {
            return Err(CoreError::Unavailable("experts"));
        }
        // No repo holds a global expert.
        let done = |id| wire::ProjectWriteResult {
            id,
            held: 0,
            repos: 0,
            summary: "Saved.".into(),
            partial: None,
        };
        let key = settings::global_key();
        let fold =
            pernix_rules::project::fold(self.settings.experts.iter(), std::iter::empty(), &key);
        let mut ev = match self.checked_event(&fold, key, cmd, k, actor, channel)? {
            crate::project::Checked::Repeat(id) => return Ok(done(id)),
            crate::project::Checked::New(ev) => *ev,
        };
        // A copy in a project can have a later line (expert-projects D7).
        if let C::EditExpert { expert, .. } | C::RmExpert { expert, .. } = cmd {
            ev.at = self.line_time(*expert);
        }
        let id = ev.id;
        let mut next = self.settings.clone();
        // shortcut: no cap, each add or edit keeps up to 100 KB of instructions; cap it when settings.json grows.
        settings::push_expert(&mut next, ev).ok_or(CoreError::BadValue {
            field: "experts",
            reason: "settings.json experts is unreadable",
        })?;
        self.save_settings(next)?;
        self.log.resync();
        // An expert that is in projects too: its copies there follow.
        self.sync_experts();
        Ok(done(id))
    }

    /// DS8 show changes of a sealed item.
    pub fn seal_changes(&self, id: ItemId) -> Result<wire::SealChanges, CoreError> {
        let slot = self.slot_of(id)?;
        let repo = open_repo(&self.repos[slot])?;
        repo.seal_changes(id).map_err(CoreError::Store)
    }

    /// DS9 restore: sealed bytes back, seal re-checked, derived refreshed, `seal-restored`
    /// reported to watchers. The write commits by the normal due.
    pub fn restore(&mut self, id: ItemId) -> Result<wire::Restored, CoreError> {
        let slot = self.slot_of(id)?;
        let now = self.cfg.clock.now();
        let repo = open_repo_mut(&mut self.repos[slot])?;
        let paths = repo.restore_sealed(id, now).map_err(CoreError::Store)?;
        // Tampered (status, counted), so a restored status refreshes dependents and capacity.
        let prev = [self.index.index(id).map(|ix| {
            let e = self.index.get(ix);
            (
                e.status,
                board::counts(e, self.open.iter().any(|o| o.item == id)),
            )
        })];
        // The tamper may have changed `item.md` keys the board and search read (R4.4).
        self.index.refresh(repo, &[id]);
        // shortcut: re-checks every sealed item of this repo (Index has no per-id seal setter); restore is rare.
        self.index.verify_seals(&[&*repo], now);
        self.merged(slot, &[id], &prev);
        let report = StoreError::SealRestored {
            item: id,
            paths: paths.iter().map(|p| PathBuf::from(&*p.path)).collect(),
        };
        self.log.report(id, &report, now);
        self.repos[slot].reports.push(report);
        Ok(wire::Restored { item: id, paths })
    }

    /// DS10 absolute item dir.
    pub fn item_path(&self, id: ItemId) -> Result<PathBuf, CoreError> {
        let slot = self.slot_of(id)?;
        self.repos[slot]
            .repo
            .as_ref()
            .and_then(|r| r.item_dir(id))
            .ok_or(CoreError::NotFound(id))
    }

    /// Test-cases upload: ids parsed from the staged bytes replace any client value (R5.1).
    /// Bytes already taken (a replay) leave `None`; missing bytes on a new key are the
    /// attachment refusal the save would give (R9.1).
    fn case_ids(&self, slot: usize, item: &Item, cmd: &mut Command) -> Result<(), CoreError> {
        let pernix_model::CommandKind::UploadDoc {
            doc: pernix_model::DocKind::TestCases,
            file,
            cases,
        } = &mut cmd.kind
        else {
            return Ok(());
        };
        *cases = None;
        let repo = open_repo(&self.repos[slot])?;
        let Ok(bytes) = repo.staged_bytes(&file.hash) else {
            let replay = item.history.as_slice().iter().any(|e| e.key == cmd.key);
            return if replay {
                Ok(())
            } else {
                Err(CoreError::BadRequest("attachment"))
            };
        };
        let invalid = |line| CoreError::Rule(RuleError::CasesInvalid { line });
        let text = std::str::from_utf8(&bytes).map_err(|_| invalid(1))?;
        let ids = pernix_rules::cases::parse_case_ids(text).map_err(invalid)?;
        *cases = Some(ids.into_iter().map(Box::from).collect());
        Ok(())
    }

    /// Stages upload bytes in the item's repo (R9.1, R9.2).
    pub fn stage(
        &mut self,
        id: ItemId,
        bytes: &[u8],
        media: &MediaType,
    ) -> Result<Staged, CoreError> {
        let slot = self.slot_of(id)?;
        let repo = open_repo_mut(&mut self.repos[slot])?;
        let s = repo.stage(bytes, media).map_err(CoreError::Store)?;
        Ok(Staged {
            hash: s.hash,
            size: s.size,
            lines: s.lines,
            media: media.clone(),
        })
    }

    /// Attachment bytes and media type (R9.6).
    pub fn attachment(
        &mut self,
        id: ItemId,
        at: AttachmentId,
    ) -> Result<(File, MediaType), CoreError> {
        let (slot, item) = self.load(id)?;
        let media = item
            .attachments
            .into_iter()
            .find(|a| a.id == at)
            .ok_or(CoreError::Rule(RuleError::UnknownAttachment(at)))?
            .media;
        let repo = open_repo(&self.repos[slot])?;
        let f = repo.open_attachment(id, at).map_err(CoreError::Store)?;
        Ok((f, media))
    }

    /// Binds an unbound or automatically bound clone to `login` (R6.7, 2026-12-05 ruling); a
    /// manually bound clone keeps its `pernix.user`.
    /// `machine` sets `pernix.machine` for later writes, bound or not (R5.6).
    pub fn bind_login(
        &mut self,
        repo: &str,
        login: &str,
        machine: Option<&str>,
    ) -> Result<(), CoreError> {
        let login = valid_login(login).ok_or(CoreError::BadRequest("login"))?;
        let machine = machine
            .map(parse_machine_name)
            .transpose()
            .map_err(|_| CoreError::BadRequest("machine"))?;
        let ix = self.repo_slot(repo)?;
        self.pending(ix)?;
        if self.repos[ix].retry.running.is_some() {
            return Err(CoreError::Pending(
                format!(
                    "repo {}: pernix tries to open it now",
                    self.repos[ix].orca_id
                )
                .into(),
            ));
        }
        if let Some(r) = self.repos[ix].repo.as_mut()
            && !r.auto_bound()
        {
            if let Some(m) = &machine {
                r.set_machine(m).map_err(CoreError::Store)?;
            }
            return Ok(());
        }
        let path = self.repos[ix].path.clone();
        let marked = Repo::mark_bind(&self.cfg.git, &path, Some(&login));
        if self.repos[ix].repo.is_some() {
            // Auto-bound and open: a failed mark changed nothing, so the bind stops here.
            marked.clone().map_err(CoreError::Store)?;
        }
        // The reopen keeps the store lock (it_031bc6caa3).
        let lock = self.repos[ix].take_lock();
        let slot = open_slot(
            &self.cfg,
            &self.repos[ix].root(),
            self.logins.own(),
            Some(&login),
            lock,
        );
        let err =
            (slot.repo.is_none() && slot.opening.is_none()).then(|| slot.reports.last().cloned());
        self.repos[ix] = slot;
        self.note_closed();
        if err.is_some() {
            self.repos[ix].retry.bind = Some((login, machine));
        }
        if let Err(e) = &marked {
            self.repos[ix].reports.push(e.clone());
        }
        if let Some(e) = err {
            let s = &self.repos[ix];
            // A folder slot is never opened, so it has no report.
            let e = e.unwrap_or(StoreError::NotARepo { path });
            return Err(CoreError::StillClosed(e, closed_text(&s.orca_id, &s.state)));
        }
        // Pending: no items until the first fold, so no rescan (R5.3).
        if self.repos[ix].opening.is_some() {
            self.union_logins();
        }
        if let Some(op) = self.repos[ix].opening.as_mut() {
            return match &machine {
                Some(m) => op.set_machine(m).and(marked).map_err(CoreError::Store),
                None => marked.map_err(CoreError::Store),
            };
        }
        let set = match (&machine, self.repos[ix].repo.as_mut()) {
            (Some(m), Some(r)) => r.set_machine(m),
            _ => Ok(()),
        };
        // The slot is replaced: its items reach the board even when the machine write fails.
        self.rescan();
        set.and(marked).map_err(CoreError::Store)
    }

    /// Replaces `<data>/logins` (R6.7) and reopens every repo not pending its first fetch, so
    /// writes see the new set. An unreadable repo is tried again off the core lock.
    pub fn set_logins(&mut self, logins: &[Box<str>]) -> Result<(), CoreError> {
        if logins.iter().any(|l| valid_login(l).is_none()) {
            return Err(CoreError::BadRequest("logins"));
        }
        let repos: Vec<Box<str>> = self
            .repos
            .iter()
            .filter_map(|s| s.login().map(Into::into))
            .collect();
        let repos: Vec<&str> = repos.iter().map(|l| &**l).collect();
        self.logins
            .set(&self.cfg.data, logins, &repos)
            .map_err(|_| CoreError::Unavailable("logins"))?;
        let roots: Vec<Root> = self.repos.iter().map(Slot::root).collect();
        // Reopens every other slot on its own store lock; a pending or unreadable slot stays,
        // so `set_roots` keeps it by key with its `Opening` and in-flight job (R1.4, R1.5).
        let (mut kept, mut held) = (Vec::new(), Vec::new());
        let now = self.cfg.clock.now();
        for mut s in std::mem::take(&mut self.repos) {
            let closed = matches!(s.state, RepoState::Unreadable { .. });
            if closed {
                s.retry.at = Some(now);
            }
            if closed || s.opening.is_some() {
                kept.push(None);
                self.repos.push(s);
            } else {
                let open = s.repo.is_some().then_some((s.state.clone(), s.last));
                held.extend(s.take_lock().map(|l| (s.path.clone(), l)));
                kept.push(Some((s.flight, open)));
            }
        }
        let reopened: Vec<bool> = kept
            .iter()
            .map(|k| matches!(k, Some((_, Some(_)))))
            .collect();
        self.set_roots_held(&roots, held);
        // A net job still running keeps its slot single-flight after the reopen; an open repo
        // keeps its sync state and last times.
        for (s, k) in self.repos.iter_mut().zip(kept) {
            let Some((f, old)) = k else { continue };
            if s.opening.is_some() {
                continue;
            }
            s.flight = f;
            if let (Some((state, last)), Some(_)) = (old, &s.repo) {
                s.state = state;
                s.last = last;
            }
        }
        // A repo this reopen left closed is an error, not Ok (it_031bc6caa3).
        match self
            .repos
            .iter()
            .zip(&reopened)
            .find(|(s, r)| **r && s.repo.is_none() && s.opening.is_none())
        {
            Some((s, _)) => {
                let e = s.reports.last().cloned();
                let e = e.unwrap_or_else(|| StoreError::NotARepo {
                    path: s.path.clone(),
                });
                Err(CoreError::StillClosed(e, closed_text(&s.orca_id, &s.state)))
            }
            None => Ok(()),
        }
    }

    /// `Repo::set_push` (R6.3); returns the effective push state.
    pub fn set_push(&mut self, repo: &str, on: bool) -> Result<bool, CoreError> {
        let ix = self.repo_slot(repo)?;
        self.pending(ix)?;
        let r = open_repo_mut(&mut self.repos[ix])?;
        r.set_push(on).map_err(CoreError::Store)?;
        Ok(r.push_ok())
    }

    /// `Pending` while the slot's first fetch has not folded (R3.2, D5).
    pub fn pending(&self, slot: usize) -> Result<(), CoreError> {
        match self.repos.get(slot) {
            Some(s) if s.opening.is_some() => Err(CoreError::Pending(
                format!("repo {}: first fetch pending", s.orca_id).into(),
            )),
            _ => Ok(()),
        }
    }

    pub fn slot_ix(&self, repo: &str) -> Option<SlotIx> {
        self.repo_slot(repo)
            .ok()
            .and_then(|i| SlotIx::try_from(i).ok())
    }

    /// Slot of a repo argument: the Orca id, else the one repo with that name (2026-12-04
    /// ruling). Several with the name: `AmbiguousRepo` naming their ids; none: `NoRepo`.
    pub fn repo_slot(&self, repo: &str) -> Result<usize, CoreError> {
        if let Some(i) = self.repos.iter().position(|s| *s.orca_id == *repo) {
            return Ok(i);
        }
        let named: Vec<usize> = (0..self.repos.len())
            .filter(|&i| *self.repos[i].name == *repo)
            .collect();
        match named[..] {
            [i] => Ok(i),
            [] => Err(CoreError::NoRepo(repo.into())),
            _ => {
                let ids: Vec<&str> = named.iter().map(|&i| &*self.repos[i].orca_id).collect();
                Err(CoreError::AmbiguousRepo(
                    format!("repo name {repo} matches {}; use one id", ids.join(", ")).into(),
                ))
            }
        }
    }

    /// A board filter's repo by `repo_key`.
    pub fn repo_query(&self, q: &mut BoardQuery) -> Result<(), CoreError> {
        q.repo = q.repo.take().map(|r| self.repo_key(r)).transpose()?;
        Ok(())
    }

    /// `key` as the Orca id `repo_slot` resolves it to; an unknown key stays as given.
    pub fn repo_key(&self, key: RepoKey) -> Result<RepoKey, CoreError> {
        match self.repo_slot(key.as_str()) {
            Ok(i) => {
                parse_repo_key(&self.repos[i].orca_id).map_err(|_| CoreError::BadRequest("repo"))
            }
            Err(CoreError::NoRepo(_)) => Ok(key),
            Err(e) => Err(e),
        }
    }

    pub fn due(&self, ix: SlotIx) -> Option<Due> {
        self.repos
            .get(usize::from(ix))?
            .repo
            .as_ref()
            .map(Repo::due)
    }

    /// Marks the slot's fetch in flight; the key routes the fold back to this repo.
    pub fn fetch_job(&mut self, ix: SlotIx) -> Option<(FetchJob, SlotKey)> {
        let s = self.repos.get_mut(usize::from(ix))?;
        if s.flight.fetch {
            return None;
        }
        let job = s.repo.as_ref()?.fetch_job()?;
        s.flight.fetch = true;
        Some((job, (s.orca_id.clone(), s.path.clone())))
    }

    /// Retry push (R6.4): commits everything due, then `fetch_job` for `repo` at its current
    /// position, so a reorder after the request still retries the asked repo. An unreadable repo
    /// has no fetch: its next `open_jobs` is due now.
    pub fn sync_job(&mut self, repo: &str, now: Millis) -> Option<(FetchJob, SlotKey)> {
        self.commit_due(now, true);
        let ix = self.slot_ix(repo)?;
        let s = &mut self.repos[usize::from(ix)];
        if s.can_retry() {
            s.retry.at = Some(now);
        } else {
            s.retry.again = s.retry.running.is_some();
        }
        self.fetch_job(ix)
    }

    /// Opens due at `now`, one per repo at a time, and when the next one is due. The caller runs
    /// each off the core lock, then `fold_open`.
    pub fn open_jobs(&mut self, now: Millis) -> (Vec<OpenJob>, Option<Millis>) {
        let (mut jobs, mut next) = (Vec::new(), None);
        for s in self.repos.iter_mut().filter(|s| s.can_retry()) {
            let Some(at) = s.retry.at else { continue };
            if at > now {
                next = Some(next.map_or(at, |n: Millis| n.min(at)));
                continue;
            }
            self.opens += 1;
            s.retry.at = None;
            s.retry.running = Some(self.opens);
            s.retry.again = false;
            jobs.push(OpenJob {
                key: (s.orca_id.clone(), s.path.clone()),
                id: self.opens,
                bind: s.retry.bind.clone(),
                auto: s
                    .remote
                    .as_deref()
                    .and_then(|r| owner_login(self.logins.own(), r))
                    .map(Into::into),
                own: self.logins.own().to_vec(),
                git: self.cfg.git.clone(),
                clock: Arc::clone(&self.cfg.clock),
                entropy: Arc::clone(&self.cfg.entropy),
            });
        }
        (jobs, next)
    }

    /// An `OpenJob` that got no thread: tried again later, like a git that does not answer.
    pub fn open_lost(&mut self, key: &SlotKey, id: u64, now: Millis) {
        let op = pernix_store::GitOp::Bootstrap;
        self.fold_open(key, id, Err((StoreError::GitTimeout { op }, None)), now);
    }

    /// Folds `OpenJob::run`. A result of a slot that was removed or replaced meanwhile is dropped,
    /// and its store lock with it.
    pub fn fold_open(&mut self, key: &SlotKey, id: u64, r: Opened, now: Millis) {
        let Some(i) = self.slot_at(key) else { return };
        let s = &mut self.repos[i];
        if s.retry.running != Some(id) {
            return;
        }
        s.retry.running = None;
        if s.retry.at.is_some() {
            return; // opened with the own logins of before `set_logins`
        }
        let again = s.retry.again;
        self.settle(i, r, now);
        if again && self.repos[i].can_retry() {
            self.repos[i].retry.at = Some(now);
        }
    }

    /// Marks the slot's push in flight; the key routes the fold back to this repo.
    pub fn push_job(&mut self, ix: SlotIx) -> Option<(PushJob, SlotKey)> {
        let s = self.repos.get_mut(usize::from(ix))?;
        if s.flight.push {
            return None;
        }
        let job = s.repo.as_ref()?.push_job()?;
        s.flight.push = true;
        Some((job, (s.orca_id.clone(), s.path.clone())))
    }

    /// First fetches not yet in flight, each once (R1.5); the scheduler runs them on `pernix-net`.
    pub fn first_jobs(&mut self) -> Vec<(FetchJob, SlotKey)> {
        self.repos
            .iter_mut()
            .filter(|s| !s.flight.fetch)
            .filter_map(|s| {
                let job = s.opening.as_ref()?.job();
                s.flight.fetch = true;
                Some((job, (s.orca_id.clone(), s.path.clone())))
            })
            .collect()
    }

    /// Folds a first fetch with local git only: `Opening::finish`, slot state, rescan (C4).
    pub fn fold_first(&mut self, key: &SlotKey, r: FetchResult, now: Millis) {
        let Some(i) = self.slot_at(key) else { return };
        let s = &mut self.repos[i];
        s.flight.fetch = false;
        // Already folded by the other job of a re-added slot (E5).
        let Some(op) = s.opening.take() else { return };
        let own: Vec<&str> = self.logins.own().iter().map(|l| &**l).collect();
        let r = op
            .finish(r, &own, &DefaultPolicy, now)
            .map(|(mut repo, mut reports, e)| {
                name_machine(&*self.cfg.entropy, &mut repo, &mut reports);
                (repo, reports, e)
            });
        self.settle(i, r, now);
    }

    /// The outcome of an open into its slot, then the rescan.
    fn settle(&mut self, i: usize, r: Opened, now: Millis) {
        let s = &mut self.repos[i];
        match r {
            Ok((repo, reports, fetch_err)) => {
                s.state = match fetch_err {
                    Some(e) => {
                        let state = fetch_state(&repo, &e);
                        s.reports.push(e);
                        state
                    }
                    None => RepoState::InSync,
                };
                reports.into_iter().for_each(|r| s.reports.push(r));
                s.repo = Some(repo);
                s.retry = Retry::default();
                self.rescan();
            }
            Err((e, fetch_err)) => {
                if let Some(f) = fetch_err {
                    s.reports.push(f);
                }
                s.close(e, now);
                // `bind_login` added the pending slot's login; a failed open must not keep it.
                self.union_logins();
            }
        }
        self.note_closed();
    }

    /// Open pages read again when a slot opened, closed or is closed for another reason: no event
    /// says so. A retry that fails the same way is silent.
    fn note_closed(&mut self) {
        let code = |s: &Slot| s.repo.is_none().then(|| s.closed_code());
        let now: Vec<_> = self
            .repos
            .iter()
            .map(|s| (s.orca_id.clone(), code(s)))
            .collect();
        if now != self.closed {
            self.closed = now;
            self.log.resync();
        }
    }

    /// Current position of the slot `key` names; `None` once the repo was removed.
    fn slot_at(&self, key: &SlotKey) -> Option<usize> {
        self.repos
            .iter()
            .position(|s| s.orca_id == key.0 && s.path == key.1)
    }

    /// `merge_fetched` -> index refresh -> derived + events (DE5) -> slot state.
    pub fn fold_fetch(&mut self, key: &SlotKey, r: FetchResult, now: Millis) {
        let Some(i) = self.slot_at(key) else { return };
        let s = &mut self.repos[i];
        s.flight.fetch = false;
        let Some(repo) = s.repo.as_mut() else { return };
        match repo.merge_fetched(r, now) {
            Ok(out) => {
                s.last.fetch = Some(now);
                if matches!(
                    s.state,
                    RepoState::FetchFailing { .. } | RepoState::FetchNeedsCredentials { .. }
                ) {
                    s.state = RepoState::InSync;
                }
                // Pre-merge (status, counted) per changed id; a new item counts as not counted.
                let prev: Vec<_> = out
                    .changed
                    .iter()
                    .map(|&id| {
                        self.index.index(id).map(|ix| {
                            let e = self.index.get(ix);
                            (
                                e.status,
                                board::counts(e, self.open.iter().any(|o| o.item == id)),
                            )
                        })
                    })
                    .collect();
                self.index.refresh(repo, &out.changed);
                for e in out.reports {
                    if let Some(item) = report_item(&e) {
                        self.log.report(item, &e, now);
                    }
                    s.reports.push(e);
                }
                self.merged(i, &out.changed, &prev);
                self.reload_project(i);
            }
            Err(e) => {
                s.state = fetch_state(repo, &e);
                s.reports.push(e);
            }
        }
    }

    /// Events for history identities a merge brought in, once each (R3.1, DE5); derived refresh.
    fn merged(
        &mut self,
        slot: usize,
        changed: &[ItemId],
        prev: &[Option<(pernix_model::Status, bool)>],
    ) {
        let now = self.cfg.clock.now();
        let mut fresh = Vec::new();
        for (&id, &prev) in changed.iter().zip(prev) {
            let Some(repo) = self.repos[slot].repo.as_mut() else {
                return;
            };
            let Ok(item) = repo.load(id) else { continue };
            // Lines a merge brought in (a stop or an end on another computer) reach the watch.
            let lines = repo.consults(id).unwrap_or_default();
            let machine = self.repos[slot].machine();
            if self.consults.note(&item, machine, &lines) {
                let mut sessions: Vec<pernix_model::ConsultId> = Vec::new();
                for l in &lines {
                    if !sessions.contains(&l.id()) {
                        sessions.push(l.id());
                        self.log.consultation(id, l.id(), now);
                    }
                }
            }
            // Assignment lines a merge brought in reach open panels (it_6ecb454421 task 2).
            if self.expert_lines_fresh(slot, id) {
                self.log.item_experts(id, now);
            }
            // Start-blocked lines a merge brought in reach streams like a local one (D15). An
            // uncached item was read by no page or watch since this pernixd started: no event.
            let old = self.start_lines.remove(&id);
            if let Some(lines) = self.repos[slot]
                .repo
                .as_mut()
                .and_then(|r| r.start_blocked_lines(id).ok())
            {
                if let Some(old) = old {
                    let mut with = item.clone();
                    for l in lines.iter().filter(|l| old.iter().all(|o| o.key != l.key)) {
                        fold_start(&mut with, l);
                        self.append(&with, with.history.len() - 1);
                    }
                }
                self.start_lines.insert(id, lines);
            }
            let known: &[u64] = self.derived.get(&id).map_or(&[], |d| &d.seen);
            unseen(&item, known, &mut fresh);
            self.watch.reopen(&item, &fresh);
            for &(ix, _) in &fresh {
                self.append(&item, ix);
            }
            // A merged status change refreshes dependents and capacity like a local one.
            let (status, counted) = prev.unwrap_or((item.status, false));
            self.after_write(&item, status, counted, now);
            if let Some(d) = self.derived.get_mut(&id) {
                d.seen = seen(&item);
            }
            if let Some(ev) = item.history.as_slice().first()
                && matches!(ev.op, Op::Created { .. })
            {
                self.creates.insert(ev.key, id);
            }
        }
    }

    pub fn watch(&self) -> &Watch {
        &self.watch
    }

    /// Test seam: the watch registry, mutable (journal fault injection).
    #[cfg(feature = "seams")]
    pub fn watch_mut(&mut self) -> &mut Watch {
        &mut self.watch
    }

    /// Replay step 1 (design "Replay", one core-lock hold). `snap`, `terms`: the request's
    /// `Published`, the one its claim was verified against.
    pub fn watch_arm_begin(
        &mut self,
        k: KeyRef<'_>,
        a: &WatchArgs,
        snap: &pernix_orca::Snapshot,
        terms: &TermIndex,
        tx: tokio::sync::mpsc::Sender<bytes::Bytes>,
    ) -> Result<Armed, CoreError> {
        let ctx = ArmCtx {
            index: &self.index,
            boot: self.log.boot(),
            now: self.cfg.clock.now(),
            orca: Some((snap, terms)),
            entropy: &*self.cfg.entropy,
        };
        let armed = self.watch.arm_begin(k, a, &ctx, tx);
        self.note_foreman();
        armed
    }

    /// Tells UI streams when "a foreman runs" changed (foreman-messages C4).
    fn note_foreman(&mut self) {
        let now = self.watch.foreman_state();
        if std::mem::replace(&mut self.foreman, now) != now {
            self.log.message();
        }
    }

    /// Stages one image of a message not yet submitted.
    pub fn message_stage(&self, bytes: &[u8], media: &MediaType) -> Result<Staged, CoreError> {
        messages::stage(&self.cfg.data, bytes, media)
    }

    /// Stores a message of the human in the web app and wakes the foreman; a known key replays
    /// (foreman-messages C2).
    pub fn message_submit(
        &mut self,
        req: wire::SubmitMessage,
        key: IdemKey,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
    ) -> Result<wire::MessageView, CoreError> {
        messages::only_human(actor, channel)?;
        let (cfg, now) = (&self.cfg, self.cfg.clock.now());
        let (id, new) = self
            .messages
            .submit(&cfg.data, &*cfg.entropy, now, req, key)?;
        self.message_changed(id, new, true)?;
        // A retry after the foreman finished it answers with the finished message.
        let m = self.messages.get_or_finished(id)?;
        Ok(messages::view(&self.cfg.data, m, channel, render))
    }

    /// The human's answer to the open question of `id`.
    pub fn message_answer(
        &mut self,
        id: MessageId,
        req: &wire::AnswerMessage,
        key: IdemKey,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
    ) -> Result<wire::MessageView, CoreError> {
        messages::only_human(actor, channel)?;
        let now = self.cfg.clock.now();
        let new = self.messages.answer(&self.cfg.data, now, id, req, key)?;
        self.message_changed(id, new, true)?;
        let m = self.messages.get_or_finished(id)?;
        Ok(messages::view(&self.cfg.data, m, channel, render))
    }

    /// The foreman's question about `id`.
    pub fn message_ask(
        &mut self,
        id: MessageId,
        req: &wire::AskMessage,
        key: IdemKey,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
    ) -> Result<wire::MessageView, CoreError> {
        messages::only_foreman(actor)?;
        let now = self.cfg.clock.now();
        let new = self.messages.ask(&self.cfg.data, now, id, &req.text, key)?;
        self.message_changed(id, new, false)?;
        let m = self.messages.get_or_finished(id)?;
        Ok(messages::view(&self.cfg.data, m, channel, render))
    }

    /// The foreman's result of `id`, which deletes it; every item it names must exist.
    pub fn message_finish(
        &mut self,
        id: MessageId,
        req: wire::FinishMessage,
        key: IdemKey,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
    ) -> Result<wire::MessageView, CoreError> {
        messages::only_foreman(actor)?;
        let (now, index) = (self.cfg.clock.now(), &self.index);
        let exists = |it| index.index(it).is_some();
        let m = self
            .messages
            .finish(&self.cfg.data, now, id, req, key, exists)?;
        self.watch.message_done(id);
        self.log.message();
        Ok(messages::view(&self.cfg.data, &m, channel, render))
    }

    /// After a stored change (`new`, else a replay): its newest event to the foreman when
    /// `deliver`, and UI streams reread.
    fn message_changed(
        &mut self,
        id: MessageId,
        new: bool,
        deliver: bool,
    ) -> Result<(), CoreError> {
        if !new {
            return Ok(());
        }
        if deliver && let Some(ev) = messages::events(self.messages.get(id)?).last() {
            self.watch.message(&ev);
        }
        self.log.message();
        Ok(())
    }

    /// Unfinished messages.
    pub fn messages(&self, channel: Channel, render: Render<'_>) -> wire::Messages {
        wire::Messages {
            foreman: self.watch.foreman_state(),
            messages: self
                .messages
                .listed()
                .into_iter()
                .map(|m| messages::view(&self.cfg.data, m, channel, render))
                .collect(),
        }
    }

    /// One unfinished message.
    pub fn message(
        &self,
        id: MessageId,
        channel: Channel,
        render: Render<'_>,
    ) -> Result<wire::MessageView, CoreError> {
        let m = self.messages.get(id)?;
        Ok(messages::view(&self.cfg.data, m, channel, render))
    }

    /// Bytes and media type of image `n` (from 1) of message `id`.
    pub fn message_image(&self, id: MessageId, n: u32) -> Result<(File, MediaType), CoreError> {
        self.messages.image(&self.cfg.data, id, n)
    }

    /// Replay step 2: one slice of whole items, stopping after the item crossing `budget`
    /// (`watch::SLICE`, 4 ms); `true` = more left.
    pub fn watch_arm_slice(&mut self, sid: u64, budget: Duration) -> bool {
        let ctx = ArmCtx {
            index: &self.index,
            boot: self.log.boot(),
            now: self.cfg.clock.now(),
            orca: None,
            entropy: &*self.cfg.entropy,
        };
        let (repos, src, cache) = (&mut self.repos, &self.src, &mut self.expert_lines);
        let starts = &mut self.start_lines;
        let (projects, local, global) = (
            &self.projects,
            &self.settings.local_experts,
            &self.settings.experts,
        );
        let mut load = |id| {
            let (slot, mut item) = load_from(repos, ctx.index, src, id)?;
            let missing = crate::item_experts::missing_in(
                cache,
                &mut repos[slot],
                projects,
                local,
                global,
                &item,
            );
            // Start-blocked lines replay as item events (wait-permission D15); this copy is never saved.
            for l in cached_starts(repos, starts, slot, id) {
                fold_start(&mut item, l);
            }
            Ok((item, missing))
        };
        self.watch.arm_slice_with(sid, &ctx, &mut load, budget)
    }

    /// Replay step 3: the frames to write before the stream's channel.
    pub fn watch_arm_finish(&mut self, sid: u64) -> Vec<bytes::Bytes> {
        let index = &self.index;
        self.watch.drop_answered(|id| index.index(id).is_some());
        self.watch.arm_finish(sid)
    }

    /// `POST /api/watch/acks` from caller `k` (built as for `watch_arm_begin`): an unknown
    /// stream, or a stream of another watcher key -> `NoWatch` (key existence does not leak).
    pub fn watch_ack(
        &mut self,
        k: KeyRef<'_>,
        a: &wire::WatchAck<'_>,
        now: Millis,
    ) -> Result<(), CoreError> {
        let w = self.watch.ack_key(k).ok_or(CoreError::NoWatch)?;
        let (index, open) = (&self.index, self.all_open());
        self.watch
            .ack(w, a, now, |id| !open || index.index(id).is_some())?;
        self.restart_seen(false);
        Ok(())
    }

    /// Read marks damage found at start (system status): when, bytes moved aside.
    pub fn read_marks_damage(&self) -> Option<(Millis, u64)> {
        self.reads.damage().map(|d| (d.at, d.bytes))
    }

    /// Moves the human's read mark of `th` to `up_to` (newest when absent), never back (R2.4,
    /// R2.14-R2.16). Written only when moved; a failed write reverts the move.
    pub fn mark_read(
        &mut self,
        id: ItemId,
        th: ThreadId,
        up_to: Option<PostId>,
        viewer: &Actor,
    ) -> Result<ReadMark, CoreError> {
        if !matches!(viewer, Actor::Human) {
            return Err(CoreError::BadRequest("viewer"));
        }
        let (_, item) = self.load(id)?;
        let t = item
            .threads
            .iter()
            .find(|t| t.id == th)
            .ok_or(CoreError::Rule(RuleError::UnknownThread(th)))?;
        let ix = match up_to {
            None => t.posts.len().checked_sub(1),
            Some(p) => t.posts.iter().position(|q| q.id == p),
        }
        .ok_or(CoreError::BadRequest("upTo"))?;
        let prev = self.reads.mark(id, th);
        if self.reads.advance(id, th, &t.posts, ix) && self.reads.save(&self.cfg.data).is_err() {
            self.reads.revert(id, th, prev);
            return Err(CoreError::Unavailable("read-marks"));
        }
        Ok(ReadMark {
            item: id,
            thread: th,
            up_to: self.reads.mark(id, th).unwrap_or(t.posts[ix].id),
        })
    }

    /// R2.6: a human post marks its thread read up to that post. Not a command (R2.7, R2.8). A
    /// failed write is logged and the mark kept in memory; the post never fails (R2.17).
    fn own_post_read(&mut self, item: &Item, kind: &pernix_model::CommandKind, actor: &Actor) {
        use pernix_model::CommandKind as K;
        let th = match kind {
            K::OpenThread(_) if matches!(actor, Actor::Human) => item.threads.last(),
            K::Reply { thread, .. } if matches!(actor, Actor::Human) => {
                item.threads.iter().find(|t| t.id == *thread)
            }
            _ => return,
        };
        if let Some(t) = th
            && let Some(ix) = t.posts.len().checked_sub(1)
            && self.reads.advance(item.id, t.id, &t.posts, ix)
            && let Err(e) = self.reads.save(&self.cfg.data)
        {
            eprintln!("pernix: read marks: {e}");
        }
    }

    /// Watch journal damage found at start (system status): when, bytes moved aside.
    pub fn watch_journal_damage(&self) -> Option<(Millis, u64)> {
        self.watch.journal_damage().map(|d| (d.at, d.bytes))
    }

    /// Orca change (`orca_changed`, `Published.{snap, terms}`): mailboxes, current terminals
    /// for watch keys.
    pub fn watch_orca(&mut self, snap: &Arc<pernix_orca::Snapshot>, terms: &Arc<TermIndex>) {
        self.help_wake.notify_one();
        // Up/down of the same publish: `sync_matrix` runs first on every Orca change.
        let up = self.matrix_in.as_ref().is_none_or(|m| m.1);
        self.watch.orca(snap, terms, up, self.cfg.clock.now());
        self.note_foreman();
        // Every Orca publish passes here: project members follow its repo -> project map.
        self.observe_projects(snap);
        self.observe_consults(snap, terms);
        self.restart_seen(true);
    }

    /// Earliest doorbell due time; `None` = no cycle can send now. O(keys), no allocation.
    pub fn bell_due(&self) -> Option<Millis> {
        self.watch
            .bell_due()
            .into_iter()
            .chain(self.quiet.due())
            .min()
    }

    /// The doorbell due by `now`, marked in flight; only the bell lane calls it (C4). Due items
    /// are checked first: a wake-up is a history line, which the doorbell then owes.
    pub fn bell_job(&mut self, now: Millis) -> Option<BellJob> {
        #[cfg(feature = "seams")]
        assert!(
            !std::mem::take(&mut self.bell_panic),
            "seam: bell_job panic"
        );
        self.judge_due(now, None);
        let index = &self.index;
        self.watch.drop_answered(|id| index.index(id).is_some());
        let (w, since, ring, snap) = self.watch.bell_job(now)?;
        Some(BellJob {
            w,
            since,
            ring,
            snap,
        })
    }

    /// Folds a finished doorbell (`rang` op) and wakes the lane.
    pub fn fold_bell(&mut self, d: BellDone, now: Millis) {
        #[cfg(feature = "seams")]
        assert!(
            !std::mem::take(&mut self.fold_panic),
            "seam: fold_bell panic"
        );
        let BellDone { w, since, to, out } = d;
        self.watch.fold_bell(w, since, &to, &out, now);
        self.restart_seen(false);
    }

    /// Notified when a doorbell or a quiet check may be due earlier (DB9, quiet-items C2).
    pub fn bell_wake(&self) -> Arc<tokio::sync::Notify> {
        self.watch.bell_wake()
    }

    /// Lane recovery after a panic (DA2): clears every `inflight`.
    pub fn bell_recover(&mut self) {
        self.watch.bell_recover(self.cfg.clock.now());
    }

    /// Test seam (auto-merge-default R3.5): `hook` runs in `command` after `repo.save`, before
    /// `after_write`; `None` removes it.
    #[cfg(feature = "seams")]
    pub fn seam_after_save(&mut self, hook: Option<Box<dyn FnMut() + Send>>) {
        self.after_save_hook = hook;
    }

    /// Test seam (DA2): the next `bell_job` panics.
    #[cfg(feature = "seams")]
    pub fn seam_panic_next_bell_job(&mut self) {
        self.bell_panic = true;
    }

    /// Test seam (faster-tests C8): ring and broadcast capacity `cap`, before any stream opens.
    #[cfg(feature = "seams")]
    pub fn seam_ring_cap(&mut self, cap: usize) {
        self.log.set_cap(cap);
    }

    /// Test seam (R1-F4): the next `fold_bell` panics.
    #[cfg(feature = "seams")]
    pub fn seam_panic_next_fold_bell(&mut self) {
        self.fold_panic = true;
    }

    /// Test seam (migrate D2): from now on every `migrate` request gets one id.
    #[cfg(feature = "seams")]
    pub fn seam_migrate_same_id(&mut self) {
        self.migrate_same_id = true;
    }

    /// Flags of `id` recomputed after its observations changed.
    pub(crate) fn reflag(&mut self, id: ItemId, now: Millis) {
        self.prune_waits(id, now);
        let Ok((_, item)) = self.load(id) else {
            return;
        };
        self.set_flags(&item, now);
        self.mark(id, now);
    }

    /// Recomputes the flags of `item`.
    fn set_flags(&mut self, item: &Item, now: Millis) {
        let id = item.id;
        let Some(ix) = self.index.index(id) else {
            return;
        };
        let o = obs(
            self.index.get(ix),
            &self.live,
            &self.ci,
            item,
            &self.consults,
            &self.waits,
            self.here_of(id).as_ref(),
        );
        let board = IndexBoard {
            index: &self.index,
            matrix: &self.matrix,
            ci: &self.ci,
            in_progress: self.in_progress_for(Some(id)),
            auto_merge_default: self.auto_merge_default(),
            auto_approve_default: self.auto_approve_default(),
            roles: crate::board::RoleDefaults {
                projects: &self.projects,
                global: &self.settings.role_agents,
            },
        };
        let cap = self.limit();
        if let Some(d) = self.derived.get_mut(&id) {
            let f = crate::derived::flag_sets(item, &board, &o, cap, now);
            (d.flags, d.other, d.other_approve, d.other_both) = f;
        }
    }

    /// Drops `id`'s waits of an assignment or expert turn that ended by a command or a merge,
    /// before the next Orca change (R3.2); an open page hears of it.
    /// The foreman's set holds the remaining waits (R9.5).
    fn prune_waits(&mut self, id: ItemId, now: Millis) {
        let open = self.open.iter().find(|o| o.item == id).map(|o| o.dispatch);
        if self.waits.prune(id, open, &self.consults) {
            self.log.item_waits(id, now);
            if self.watch.waits_known() {
                self.foreman_waits(&[id], now);
            }
        }
    }

    /// Hands the current waits of `items` to the foreman's set (D17): a new `wt-` key is one line.
    fn foreman_waits(&mut self, items: &[ItemId], now: Millis) {
        let (waits, boot) = (&self.waits, self.log.boot());
        let frames = items.iter().map(|&id| {
            let v = waits.of(id).iter();
            let v = v.map(|w| crate::watch::wait_frame(boot, id, w.key, &w.wait, now));
            (id, v.collect())
        });
        self.watch.waits(&self.index, frames);
    }

    /// Liveness join (R6, C5) for a publish that `liveness::joins`: one pass over open
    /// assignments, flags recomputed only for items whose observations changed. A dead worker
    /// becomes a durable `attention` note per watcher key (doorbell DB6); a gone terminal also
    /// ends its record as `system` (R6.6 as amended).
    pub fn observe_orca(&mut self, p: &Published) {
        if p.terms.ids().help().fold(p) {
            p.terms.ids().help().save();
        }
        let now = self.cfg.clock.now();
        let changed = self.live.update(p, &self.open, now);
        // Waits per item (wait-permission D8).
        let waited = self.waits.refresh(
            p,
            &self.open,
            &self.live,
            &self.consults,
            &self.cfg.data.0,
            now,
        );
        // An open page rereads the item and board (R1.1, R3.1).
        for &id in &waited {
            self.log.item_waits(id, now);
        }
        // A new `wt-` key: one foreman line (D17). Orca down keeps the last waits (R3.3).
        if crate::orca::up(&p.state) {
            // The foreman's set (and the drop of answered notes, R9.5) waits for a join with
            // workers, runs and agents read. The first set, and the first after a skipped join
            // that changed waits, holds every wait and every item of the last set.
            let ages = p.ages(p.at);
            use pernix_orca::snapshot::Sections;
            let read = [Sections::WORKERS, Sections::RUNS, Sections::AGENTS]
                .iter()
                .all(|s| ages.iter().any(|a| a.0 == *s && a.2.is_some()));
            if read {
                let full = !self.watch.waits_known() || std::mem::take(&mut self.waits_skipped);
                let mut items: Vec<ItemId> = if full {
                    self.waits.items().chain(self.watch.wait_items()).collect()
                } else {
                    waited.clone()
                };
                items.sort_unstable();
                items.dedup();
                self.foreman_waits(&items, now);
            } else if !waited.is_empty() {
                self.waits_skipped = true;
            }
            self.failed_waits(p, &waited, now);
        }
        for &id in changed
            .iter()
            .chain(waited.iter().filter(|w| !changed.contains(w)))
        {
            self.reflag(id, now);
        }
        // Dead worker: one watch line per (dispatch, reason), not history (Q7 a2).
        for (id, reason, d) in self.live.attention_events(&self.open, &changed) {
            if let Some(ix) = self.index.index(id)
                && let Some((m, frame)) =
                    liveness::attention_frame(self.log.boot(), id, reason, &d, now)
            {
                self.watch
                    .notice(&self.index, self.index.get(ix), &m, &frame);
            }
        }
        // A gone terminal ends its record (assignee-start R6.6 as amended, E9).
        for (id, d, reason) in liveness::gone_ends(&self.live, &self.open) {
            let cmd = Command {
                key: liveness::end_key(id, &d),
                kind: pernix_model::CommandKind::EndAssignment {
                    reason,
                    cause: None,
                },
            };
            let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
            if let Err(e) = self.command(
                id,
                cmd,
                &Actor::System,
                Channel::System,
                &mut render,
                &mut Vec::new(),
            ) {
                eprintln!("pernixd: end {id} {d} refused: {e:?}");
            }
        }
        // Who works changed: check those items.
        for ix in 0..self.index.len() {
            let e = self.index.get(ix);
            let id = e.id;
            if e.status.is_active() && e.error.is_none() {
                let seen = self.agents_of(id, now);
                if !self.quiet.saw(id, seen) {
                    self.quiet.mark(id, now);
                }
            }
        }
        self.judge_due(now, None);
    }

    /// Who works on `id` now (quiet-items R2). None: Orca can not be read.
    fn agents_of(&self, id: ItemId, now: Millis) -> Option<(crate::quiet::Agents, Option<Millis>)> {
        let open = self.open.iter().find(|o| o.item == id);
        let p = self.orca_pub.as_ref();
        crate::quiet::agents(p, id, open, &self.live, &self.consults, now)
    }

    /// `id` changed: the quiet rule checks it next.
    fn mark(&mut self, id: ItemId, now: Millis) {
        let active = self
            .index
            .index(id)
            .is_some_and(|ix| self.index.get(ix).status.is_active());
        if active || self.quiet.tracks(id) {
            self.quiet.mark(id, now);
        }
    }

    /// `mark` of every active item.
    fn mark_active(&mut self, now: Millis) {
        let ids: Vec<ItemId> = (0..self.index.len())
            .map(|ix| self.index.get(ix).id)
            .collect();
        for id in ids {
            self.mark(id, now);
        }
    }

    /// Checks every item whose check is due. `told`: the item whose change the pages know already.
    fn judge_due(&mut self, now: Millis, told: Option<ItemId>) {
        while let Some(id) = self.quiet.take_due(now) {
            self.judge(id, now, told == Some(id));
        }
    }

    /// One check of the quiet rule (quiet-items C1, C2). The timers are kept before a line is
    /// written: its command checks the item again.
    fn judge(&mut self, id: ItemId, now: Millis, told: bool) {
        let e = self.index.index(id).map(|ix| self.index.get(ix));
        let Some(e) = e.filter(|e| e.status.is_active() && e.error.is_none()) else {
            self.quiet.forget(id);
            return;
        };
        let project = self.index.project(e);
        let paused = self.project_pause(project.as_str()).map(|c| c.at);
        let seen = self.agents_of(id, now);
        let (agents, until) = seen.map_or((None, None), |(a, until)| (Some(a), until));
        let Ok((_, item)) = self.load(id) else {
            self.quiet.retry(id, now);
            return;
        };
        let here = self.here_of(id);
        if !item.home(here.as_ref()) {
            self.quiet.away(id, agents, until);
            return;
        }
        let Some(ix) = self.index.index(id) else {
            return;
        };
        let o = obs(
            self.index.get(ix),
            &self.live,
            &self.ci,
            &item,
            &self.consults,
            &self.waits,
            here.as_ref(),
        );
        let board = IndexBoard {
            in_progress: self.in_progress_for(Some(id)),
            auto_merge_default: self.auto_merge_default(),
            auto_approve_default: self.auto_approve_default(),
            ..self.role_board()
        };
        let mut flags = Vec::new();
        let mut set = FlagSet::EMPTY;
        pernix_rules::each_flag(&item, &board, &o, self.limit(), now, |f| {
            flags.push(f);
            set.insert(f);
        });
        flags.extend(paused.map(|raised_at| pernix_model::Flag {
            kind: pernix_model::FlagKind::Paused,
            reason: pernix_model::FlagReason::Paused,
            raised_at,
        }));
        let open = self.open.iter().find(|o| o.item == id);
        let (timers, seen) = self.quiet.timers(id);
        let facts = pernix_rules::quiet::Facts {
            stopped: agents.and_then(|a| a.stopped),
            coordinator: agents.and_then(|a| a.coordinator),
            orca_ok: agents.is_some(),
            foreman_runs: self.watch.foreman_wakes(),
            can_wake: open.is_some_and(|o| crate::quiet::can_wake(&o.agent)),
            first: agents.is_some() && !seen,
        };
        let j = pernix_rules::quiet::judge(&item, &board, &flags, &facts, timers, now);
        // A flag that ends by time alone, as `asked` does, has no other change to end it.
        let stale = self.derived.get(&id).is_some_and(|d| d.flags != set);
        if stale {
            self.set_flags(&item, now);
        }
        let line = j.line.clone();
        if (self.quiet.put(id, j, agents, until, now) || stale) && !told {
            self.log.item_waits(id, now);
        }
        if let Some(c) = line {
            self.system(id, c.key, c.kind);
        }
    }

    /// `standing` of a card and an item page (quiet-items C6); None when there is nothing to show.
    fn standing(&self, id: ItemId) -> Option<wire::Standing> {
        use pernix_model::{Flag, FlagKind};
        let s = self.quiet.standing(id)?;
        let w = wire::Standing {
            quiet_since: s.quiet_since,
            wait: s.wait.as_ref().map(|(until, what)| wire::StandingWait {
                until: *until,
                what: what.clone(),
            }),
            foreman_late: s.foreman_late.then_some(true),
            red: s.red.map(|(reason, raised_at)| Flag {
                kind: FlagKind::Attention,
                reason,
                raised_at,
            }),
            decisions: Some(s.decisions.clone()).filter(|d| !d.is_empty()),
        };
        (w != wire::Standing::default()).then_some(w)
    }

    /// Wait-permission D13: a dispatch that turns `failed` while still waiting, or right after
    /// the last observation showed it waiting, gets one start-blocked line. `last_wait` then
    /// keeps only the dispatches still waiting whose worker row is live; an answered wait or a
    /// dispatch that left the worker list is dropped. A dispatch never seen waiting writes nothing.
    fn failed_waits(&mut self, p: &Published, waited: &[ItemId], now: Millis) {
        // Current waits of every item that can hold one, not only the changed ones in `waited`:
        // an unchanged wait stays remembered.
        let mut items: Vec<ItemId> = self.open.iter().map(|o| o.item).collect();
        items.extend(waited.iter().copied());
        items.extend(self.last_wait.values().map(|(id, _)| *id));
        items.sort_unstable();
        items.dedup();
        let mut waiting = HashMap::new();
        for id in items {
            for w in self.waits.of(id) {
                if let Some(d) = w.wait.dispatch {
                    waiting.insert(d, (id, w.wait.clone()));
                }
            }
        }
        let mut seen = std::mem::take(&mut self.last_wait);
        seen.extend(waiting.iter().map(|(d, v)| (*d, v.clone())));
        let mut failed = Vec::new();
        for r in p.snap.workers.rows.iter() {
            let Ok(d) = pernix_model::text::parse_dispatch_id(&r.dispatch_id) else {
                continue;
            };
            let Some((id, w)) = seen.remove(&d) else {
                continue;
            };
            match liveness::dispatch_health(r) {
                // `Failed` means `dispatchStatus` or `outcome` is `failed` (D5), never another word.
                Some(pernix_model::DispatchHealth::Failed) => failed.push((d, id, w)),
                None if r.dispatch_status.as_deref() != Some("completed")
                    && waiting.contains_key(&d) =>
                {
                    self.last_wait.insert(d, (id, w));
                }
                _ => {}
            }
        }
        for (d, id, w) in failed {
            let line = pernix_model::StartBlockedLine {
                key: start_key(id, d.as_str()),
                at: now,
                role: w.role,
                agent: w.agent,
                dispatch: Some(d),
                reason: "failed".into(),
                kind: w.kind,
                terminal: w.terminal,
            };
            // Not written: the next join tries again; the key keeps it to one line (R4.1).
            if self.append_start_blocked(id, line, now) == StartLine::Retry {
                self.last_wait.insert(d, (id, w));
            }
        }
    }

    /// `pernix item start` aborted on a start that failed while it waited (wait-permission D13):
    /// releases the lease, then writes the coordinator's start-blocked line. The agent is the
    /// one the start check picked; no pick left (lease gone) writes no line.
    pub fn abort_blocked_start(
        &mut self,
        id: ItemId,
        lease: &str,
        reason: &str,
        terminal: Handle,
        dispatch: Option<pernix_model::DispatchId>,
    ) {
        let now = self.cfg.clock.now();
        let agent = self.leases.pick(id, lease, now).and_then(|p| p.0);
        self.lease_release(id, LeaseRef::Token(lease));
        let Some(agent) = agent else {
            return;
        };
        let kind = crate::waits::wait_kind(None, Some(reason), false);
        let line = pernix_model::StartBlockedLine {
            key: start_key(id, dispatch.as_ref().map_or(lease, |d| d.as_str())),
            at: now,
            role: wire::WaitRole::Coordinator,
            agent,
            dispatch,
            reason: reason.into(),
            kind,
            terminal,
        };
        self.append_start_blocked(id, line, now);
    }

    /// Appends `line` to `id`'s `starts.jsonl` and sends it as one item event to UI streams and
    /// watchers (D15). A key already there, a sealed item or a refused write sends nothing (R4.5).
    /// `Retry`: not written for an error a later try may not meet.
    fn append_start_blocked(
        &mut self,
        id: ItemId,
        line: pernix_model::StartBlockedLine,
        now: Millis,
    ) -> StartLine {
        let Some(ix) = self.index.index(id) else {
            return StartLine::Settled;
        };
        // The cached lines first: a known key loads nothing (repeated joins of a failed wait).
        let slot = self.src[usize::from(self.index.source(ix))];
        if cached_starts(&mut self.repos, &mut self.start_lines, slot, id)
            .iter()
            .any(|l| l.key == line.key)
        {
            return StartLine::Settled;
        }
        let Ok((slot, mut item)) = load_from(&mut self.repos, &self.index, &self.src, id) else {
            return StartLine::Retry;
        };
        let Some(repo) = self.repos[slot].repo.as_mut() else {
            return StartLine::Retry;
        };
        match repo.append_start_blocked(id, &line, now) {
            Ok(()) => {}
            // Lasting: a newer schema refuses every write until an upgrade (review round 2 DATA-3).
            Err(
                StoreError::Sealed { .. }
                | StoreError::NotOwnItem { .. }
                | StoreError::SchemaTooNew { .. },
            ) => return StartLine::Settled,
            Err(e) => {
                eprintln!("pernixd: start-blocked line of {id} not written: {e:?}");
                return StartLine::Retry;
            }
        }
        fold_start(&mut item, &line);
        self.start_lines.entry(id).or_default().push(line);
        self.append(&item, item.history.len() - 1);
        StartLine::Settled
    }

    /// Derived flags of `id` plus those due by now: no-heartbeat (R6.5), agent-unreachable and
    /// paused (R6.1, its project paused while an agent is open).
    /// The crossing shows on read even when no Orca change arrives.
    fn flags(&self, id: ItemId, d: Option<&Derived>) -> FlagSet {
        let Some(d) = d else {
            return FlagSet::default();
        };
        let mut f = d.flags;
        if let Some(o) = self.open.iter().find(|o| o.item == id) {
            let now = self.cfg.clock.now();
            if let Some(nh) = self.live.no_heartbeat(o, now) {
                f.insert(nh);
            }
            if let Some(raised_at) = self.watch.unreached(&o.handle, now) {
                f.insert(pernix_model::Flag {
                    kind: pernix_model::FlagKind::Attention,
                    reason: pernix_model::FlagReason::AgentUnreachable,
                    raised_at,
                });
            }
            let pause = self
                .index
                .index(id)
                .and_then(|ix| self.project_pause(self.index.project(self.index.get(ix)).as_str()));
            if let Some(c) = pause {
                f.insert(pernix_model::Flag {
                    kind: pernix_model::FlagKind::Paused,
                    reason: pernix_model::FlagReason::Paused,
                    raised_at: c.at,
                });
            }
        }
        self.age_flags(id, f)
    }

    /// `f` with the red reason of the quiet rule, and the foreman's steps with the age that the
    /// limits use (quiet-items C6).
    fn age_flags(&self, id: ItemId, f: FlagSet) -> FlagSet {
        use pernix_model::{Flag, FlagKind as K};
        let steps = self.quiet.steps(id);
        let late = f.get(K::WaitingForeman);
        let aged = late.is_some_and(|l| steps.iter().any(|s| s.reason == l.reason));
        let mut out = FlagSet::EMPTY;
        f.iter()
            .filter(|x| !aged || x.kind != K::WaitingForeman)
            .for_each(|x| out.insert(x));
        if aged {
            for s in steps {
                out.insert(Flag {
                    kind: K::WaitingForeman,
                    reason: s.reason,
                    raised_at: s.timer.since,
                });
            }
        }
        if let Some((reason, raised_at)) = self.quiet.standing(id).and_then(|s| s.red) {
            out.insert(Flag {
                kind: K::Attention,
                reason,
                raised_at,
            });
        }
        out
    }

    /// The agent matrix the rules check against (D14).
    pub fn matrix(&self) -> &Arc<Matrix> {
        &self.matrix
    }

    /// `GET /api/agents`: the matrix with the saved names merged in, read now (custom-models D15).
    pub fn agents_json(&self) -> bytes::Bytes {
        catalog::json_saved(&self.matrix, &self.settings).into()
    }

    /// Rebuilds the matrix on a catalog or Orca up/down change (C14, R12.4); else no allocation.
    pub fn sync_matrix(&mut self, p: &Published) {
        // Every publish passes here first, before `watch_orca` runs the restart view (C9).
        self.orca_pub = Some(p.clone());
        let up = crate::orca::up(&p.state);
        let cat = &p.snap.catalog;
        if let Some((rows, was_up)) = &self.matrix_in
            && Arc::ptr_eq(rows, &cat.rows)
            && *was_up == up
        {
            return;
        }
        self.matrix_in = Some((Arc::clone(&cat.rows), up));
        let (now, mono) = (self.cfg.clock.now(), self.cfg.clock.mono_ms());
        let next = match cat.read_at {
            Some(at) if up => {
                let ago = i64::try_from(mono.saturating_sub(at)).unwrap_or(i64::MAX);
                let (m, log) = catalog::build(&cat.rows, Millis(now.0.saturating_sub(ago)));
                for l in log {
                    eprintln!("pernixd: {l}");
                }
                if m.source == MatrixSource::Orca
                    && m.agents != self.matrix.agents
                    && let Err(e) = catalog::save(&self.cfg.data, &m)
                {
                    eprintln!("pernixd: agent matrix {}: {e}", catalog::FILE);
                }
                m
            }
            _ if up => return,
            _ => match self.matrix.source {
                MatrixSource::Orca | MatrixSource::AgentsOnly => catalog::stale(&self.matrix, now),
                MatrixSource::Stale | MatrixSource::Unavailable => return,
            },
        };
        // Open boards read `startAgent` against the agent list: re-read them when it changes.
        let unavailable = |m: &Matrix| m.source == MatrixSource::Unavailable;
        let names_differ = self
            .matrix
            .agents
            .iter()
            .map(|a| &a.name)
            .ne(next.agents.iter().map(|a| &a.name));
        if unavailable(&self.matrix) != unavailable(&next) || names_differ {
            self.log.resync();
        }
        self.matrix = Arc::new(next);
    }

    /// In-progress item limit (R13.1).
    pub fn limit(&self) -> u16 {
        self.settings.in_progress.unwrap_or(self.cfg.cap)
    }

    /// Count and limit as the views carry them (R13.10).
    pub fn in_progress_view(&self) -> wire::InProgressView {
        wire::InProgressView {
            count: self.in_progress(),
            limit: self.limit(),
        }
    }

    /// In-progress count over the whole daemon (R13.3) plus every live start lease.
    pub fn in_progress(&self) -> u16 {
        self.in_progress_for(None)
    }

    /// Items in Specifying or In Progress with an open agent assignment, plus live start leases
    /// of items other than `except` that are not counted already (D18).
    fn in_progress_for(&self, except: Option<ItemId>) -> u16 {
        let open = self.open.iter().filter(|o| self.counted(o.item)).count();
        let leased = self.lease_only().filter(|&id| Some(id) != except).count();
        u16::try_from(open + leased).unwrap_or(u16::MAX)
    }

    /// Specifying or In Progress with an open agent assignment.
    fn counted(&self, id: ItemId) -> bool {
        self.open.iter().any(|o| o.item == id)
            && self.index.index(id).is_some_and(|ix| {
                matches!(
                    self.index.get(ix).status,
                    pernix_model::Status::Specifying | pernix_model::Status::InProgress
                )
            })
    }

    /// Items with a live start lease that the count does not hold by assignment already.
    fn lease_only(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.leases
            .live_ids(self.cfg.clock.now())
            .filter(|&id| !self.counted(id))
    }

    /// After a lease take or release: when the count crossed the limit, as seen by an item
    /// without a lease (`n >= limit`) or with its own (`n > limit`), Planned items rederive
    /// `blocked (capacity)` (C15). An expiry has no event: it shows at the next rederive.
    fn lease_moved(&mut self, before: u16) {
        let l = self.limit();
        let side = |n: u16| n.clamp(l.saturating_sub(1), l.saturating_add(1));
        if side(before) == side(self.in_progress_for(None)) {
            return;
        }
        let mut ixs = Vec::new();
        self.planned_ixs(&mut ixs);
        let ids: Vec<ItemId> = ixs.into_iter().map(|ix| self.index.get(ix).id).collect();
        self.rederive(&ids, false);
    }

    /// Sets the limit (FD11): H or FM, `1..=99`; written before it applies. Item history is
    /// untouched; the daemon log gets one line.
    pub fn set_limit(&mut self, n: u16, actor: &Actor) -> Result<u16, CoreError> {
        let role = match actor {
            Actor::Human => None,
            Actor::Agent(a) if a.foreman => None,
            Actor::Agent(_) => Some(Role::AG),
            Actor::System => Some(Role::SYS),
        };
        if let Some(role) = role {
            return Err(CoreError::Rule(RuleError::ActorNotAllowed {
                role,
                action: pernix_model::Action::Override,
            }));
        }
        if !settings::LIMIT_RANGE.contains(&n) {
            return Err(CoreError::BadRequest("inProgressLimit"));
        }
        let old = self.limit();
        self.save_settings(Settings {
            in_progress: Some(n),
            ..self.settings.clone()
        })?;
        let by = match actor {
            Actor::Agent(a) => a.handle.as_str(),
            _ => "human",
        };
        eprintln!("pernixd: limit in-progress {old} -> {n} by {by}");
        // `blocked (capacity)` of every Planned item follows the new limit.
        let mut ixs = Vec::new();
        self.planned_ixs(&mut ixs);
        let ids: Vec<ItemId> = ixs.into_iter().map(|ix| self.index.get(ix).id).collect();
        self.rederive(&ids, false);
        Ok(n)
    }

    /// Cards per board column before "Show n more" (cards-per-column C2): stored, else 7.
    pub fn cards_per_column(&self) -> u16 {
        self.settings
            .cards_per_column
            .unwrap_or(settings::DEFAULT_CARDS_PER_COLUMN)
    }

    /// The value with every quoted change as `GET` and `PUT /api/settings/cards-per-column`
    /// serve it (foreman-messages C10).
    pub fn cards_per_column_view(&self) -> wire::CardsPerColumn {
        wire::CardsPerColumn {
            cards_per_column: self.cards_per_column(),
            history: self.settings.cards_changes.clone(),
        }
    }

    /// Sets the cards per column (cards-per-column C2): the human, or the foreman with the human's
    /// quote (foreman-messages C10), `1..=99`, written before it applies. A change with a quote is
    /// kept with actor, time and quote.
    /// No item changes; UI streams get one `resync`, so every open board reads again.
    pub fn set_cards_per_column(
        &mut self,
        n: u16,
        actor: &Actor,
        quote: Option<Box<str>>,
    ) -> Result<u16, CoreError> {
        let by = match actor {
            Actor::Human => "human",
            Actor::Agent(a) if a.foreman => a.handle.as_str(),
            _ => {
                return Err(CoreError::Rule(RuleError::HumanOnly {
                    action: pernix_model::Action::SetCardsPerColumn,
                }));
            }
        };
        if *actor != Actor::Human && quote.is_none() {
            return Err(CoreError::Rule(RuleError::HumanWordRequired));
        }
        if let Some(q) = &quote {
            pernix_model::text::check_quote(q).map_err(|e| CoreError::Rule(RuleError::Text(e)))?;
        }
        if !settings::CARDS_RANGE.contains(&n) {
            return Err(CoreError::BadRequest("cardsPerColumn"));
        }
        let old = self.cards_per_column();
        let mut next = self.settings.clone();
        next.cards_per_column = Some(n);
        // shortcut: no cap, each entry needs the human's word; cap it when settings.json grows.
        next.cards_changes
            .extend(quote.map(|quote| wire::CardsPerColumnSet {
                cards_per_column: n,
                at: self.cfg.clock.now(),
                by: *actor,
                quote,
            }));
        self.save_settings(next)?;
        eprintln!("pernixd: settings cards-per-column {old} -> {n} by {by}");
        self.log.resync();
        Ok(n)
    }

    /// Index positions of every Planned item: the limit is global (FD9).
    fn planned_ixs(&self, ixs: &mut Vec<u32>) {
        ixs.extend(
            (0..self.index.len())
                .filter(|&ix| self.index.get(ix).status == pernix_model::Status::Planned),
        );
    }

    /// Open agent assignments the liveness join reads (R6.9).
    pub fn open_assignments(&self) -> &[Open] {
        &self.open
    }

    /// Earliest due CI round; `None` when nothing is eligible or a round is in flight. O(1).
    pub fn ci_due(&self) -> Option<Millis> {
        self.ci.due()
    }

    /// The next CI round due by `now`, ready to run off the core lock.
    pub fn ci_job(&mut self, now: Millis) -> Option<CiJob> {
        let repos = &self.repos;
        let round = self
            .ci
            .round(now, |slot| repos.get(usize::from(slot))?.remote.as_deref())?;
        Some(CiJob {
            body: ci::map::query(&round.asks),
            round,
            github: Arc::clone(&self.cfg.github),
        })
    }

    /// Folds a finished round: each `Record` goes through `command` as `System` (R3.3);
    /// a refused record is logged once and dropped (R3.4).
    pub fn fold_ci(&mut self, done: CiDone, now: Millis) {
        let CiDone { round, res } = done;
        let mut prs = HashMap::with_capacity(round.asks.len());
        for a in &round.asks {
            if let Ok((_, item)) = self.load(a.id)
                && let Some(pr) = pernix_rules::linked_pr(&item)
            {
                prs.insert(a.id, pr.clone());
            }
        }
        let mut e = [0u8; 2];
        self.cfg.entropy.fill(&mut e);
        let res = res.as_deref().map_err(|f| *f);
        let raised = |ci: &Recorder| (ci.login_auth(&round.login), ci.login_stalled(&round.login));
        let was = raised(&self.ci);
        let decisions = self
            .ci
            .fold(&round, res, now, u16::from_le_bytes(e), |id| prs.get(&id));
        // R5-1, F1: the CI flags are per login: raised or cleared, it changes the flags of every
        // live item of the login, not only those in this round.
        if raised(&self.ci) != was {
            for id in self.ci.live_of(&round.login) {
                self.reflag(id, now);
            }
        }
        let mut out = Vec::new();
        for (id, d) in decisions {
            let (key, kind) = match d {
                Decision::Record { kind, .. } => (self.ci_key(), kind),
                Decision::Merged { number, sha } => (
                    crate::ci::merged_key(id, number, sha),
                    pernix_model::CommandKind::RecordMerged { sha },
                ),
                _ => continue,
            };
            let cmd = Command { key, kind };
            let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
            if let Err(e) = self.command(
                id,
                cmd,
                &Actor::System,
                Channel::System,
                &mut render,
                &mut out,
            ) {
                eprintln!("pernixd: ci {id} record refused: {e:?}");
            }
        }
        // After a restart the wanted list is empty: polled items join it here.
        for a in &round.asks {
            if let Ok((_, item)) = self.load(a.id) {
                self.note_merge(&item, now);
            }
        }
    }

    /// Earliest due lane job: a wanted merge or a CI round. O(merges).
    pub fn gh_due(&self) -> Option<Millis> {
        let merge = (self.merge_flight.is_none() && !self.merge_off)
            .then(|| self.merges.iter().map(|m| m.1).min())
            .flatten();
        merge.into_iter().chain(self.ci.due()).min()
    }

    /// The next lane job due by `now`: merges first (design P3 "Lane").
    pub fn gh_job(&mut self, now: Millis) -> Option<GhJob> {
        if let Some(j) = self.merge_job(now) {
            return Some(GhJob::Merge(j));
        }
        self.ci_job(now).map(GhJob::Ci)
    }

    /// Folds a finished lane job.
    pub fn fold_gh(&mut self, done: GhDone, now: Millis) {
        match done {
            GhDone::Ci(d) => self.fold_ci(d, now),
            GhDone::Merge(d) => self.fold_merge(d, now),
        }
    }

    /// The daemon should merge `item` now: R8.4 conditions hold and no refusal stands.
    fn merge_wanted(&self, item: &Item) -> bool {
        let open = item.pr.as_ref().is_some_and(|p| {
            p.merged.is_none() && p.merge_refused.is_none() && p.merge_request.is_some()
        });
        if self.merge_off || item.status != pernix_model::Status::Pr || !open {
            return false;
        }
        let board = IndexBoard {
            index: &self.index,
            matrix: &self.matrix,
            ci: &self.ci,
            in_progress: self.in_progress_for(Some(item.id)),
            auto_merge_default: self.auto_merge_default(),
            auto_approve_default: self.auto_approve_default(),
            roles: crate::board::RoleDefaults {
                projects: &self.projects,
                global: &self.settings.role_agents,
            },
        };
        pernix_rules::merge_ready(item, &board).is_ok()
    }

    /// Adds `item` to the wanted merges, or drops it when it no longer qualifies.
    fn note_merge(&mut self, item: &Item, now: Millis) {
        if !self.merge_wanted(item) {
            self.merges.retain(|m| m.0 != item.id);
            self.merge_tries.remove(&item.id);
        } else if self.merge_flight != Some(item.id) && !self.merges.iter().any(|m| m.0 == item.id)
        {
            self.merges.push((item.id, now));
        }
    }

    /// Re-notes every `Pr` item: the default or a merge edge they read changed.
    fn note_merges(&mut self, now: Millis) {
        let ids: Vec<ItemId> = (0..self.index.len())
            .map(|ix| self.index.get(ix))
            .filter(|e| e.status == pernix_model::Status::Pr)
            .map(|e| e.id)
            .collect();
        for id in ids {
            if let Ok((_, item)) = self.load(id) {
                self.note_merge(&item, now);
            }
        }
    }

    /// Pops the first wanted merge due by `now` (R8.4). No bound login or a non-GitHub remote
    /// records a refusal instead of a job (R8.8).
    pub fn merge_job(&mut self, now: Millis) -> Option<MergeJob> {
        if self.merge_flight.is_some() || self.merge_off {
            return None;
        }
        while let Some(pos) = self.merges.iter().position(|m| m.1 <= now) {
            let (id, _) = self.merges.remove(pos);
            let Ok((slot, item)) = self.load(id) else {
                continue;
            };
            let Some(pr) = item.pr.as_ref().filter(|_| self.merge_wanted(&item)) else {
                continue;
            };
            // The same login source as `Target.login` for CI.
            let login: Option<Box<str>> = self.index.index(id).and_then(|ix| {
                let l = self.index.name(u32::from(self.index.get(ix).login));
                self.logins.own().iter().find(|o| ***o == *l).cloned()
            });
            let slug = self.repos[slot]
                .remote
                .as_deref()
                .and_then(ci::github_slug)
                .map(|(o, r)| (Box::<str>::from(o), Box::<str>::from(r)));
            let (number, head) = (pr.number, pr.head);
            match (login, slug) {
                (Some(login), Some((owner, repo))) => {
                    self.merge_flight = Some(id);
                    return Some(MergeJob {
                        id,
                        login,
                        owner,
                        repo,
                        number,
                        head,
                        github: Arc::clone(&self.cfg.github),
                    });
                }
                (None, _) => self.refuse_merge(id, head, "no GitHub login is bound to this repo"),
                (_, None) => {
                    self.refuse_merge(id, head, "the repo remote is not github.com/<owner>/<repo>")
                }
            }
        }
        None
    }

    /// Folds a finished merge (design P3 "Engine"): merged -> `RecordMerged` with the poller's key;
    /// refusals -> `RecordMergeRefused`; transient failures -> requeued, no record. A failed `gh`
    /// call that can be brief is tried again after growing pauses, then refused (it_abec27b9b0).
    /// Each try starts with round 1, so a lost merge answer reads the merged PR, never merges twice.
    pub fn fold_merge(&mut self, done: MergeDone, now: Millis) {
        const MIN: i64 = 60_000;
        // Pauses after the 1st to 4th failed try: 15 minutes in all, then the 5th failure refuses.
        const PAUSES: [i64; 4] = [MIN, 2 * MIN, 4 * MIN, 8 * MIN];
        self.merge_flight = None;
        let MergeDone {
            id,
            number,
            head,
            res,
        } = done;
        // Every failed try shows the waiting text from its first failure (goal 5); only
        // `BadOutput` and `Auth` count toward the bound, the other failures stay unbounded.
        if !matches!(res, Ok(_) | Err(Fail::GhMissing | Fail::Cancelled)) {
            let t = self.merge_tries.entry(id).or_insert((head, 0, now));
            if t.0 != head {
                *t = (head, 0, now);
            }
        }
        let retry = match res {
            Ok(Outcome::Merged(sha)) => {
                self.merge_tries.remove(&id);
                let key = ci::merged_key(id, number, sha);
                self.system(id, key, pernix_model::CommandKind::RecordMerged { sha });
                return;
            }
            Ok(Outcome::Refused(m)) => return self.refuse_merge(id, head, &m),
            Ok(Outcome::HeadMoved) => return self.refuse_merge(id, head, "head moved"),
            Ok(Outcome::Bad) => {
                return self.refuse_merge(id, head, "unexpected answer from GitHub");
            }
            // Also a failed token read, before GitHub was asked.
            Err(f @ (Fail::BadOutput | Fail::Auth)) => {
                let t = self.merge_tries.entry(id).or_insert((head, 0, now));
                t.1 += 1;
                let (tries, first) = (t.1, t.2);
                let Some(pause) = PAUSES.get(usize::from(tries) - 1) else {
                    let min = (now.0 - first.0) / MIN;
                    let why = match f {
                        Fail::Auth => "gh could not read a token for the login",
                        _ => "gh failed without a usable answer",
                    };
                    let m = format!("{why}, tried {tries} times in {min} minutes");
                    return self.refuse_merge(id, head, &m);
                };
                Millis(now.0 + pause)
            }
            Err(Fail::GhMissing) => return self.refuse_merge(id, head, "gh not found"),
            Err(Fail::RateLimited { until }) => until.unwrap_or(Millis(now.0 + MIN)),
            Err(Fail::Offline | Fail::TokenStall) => Millis(now.0 + MIN),
            Err(Fail::Cancelled) => now,
        };
        if !self.merges.iter().any(|m| m.0 == id) {
            self.merges.push((id, retry));
        }
    }

    /// Records a refusal of `head` unless the PR moved on since the job started (R8.7).
    fn refuse_merge(&mut self, id: ItemId, head: pernix_model::GitSha, message: &str) {
        self.merge_tries.remove(&id);
        let Ok((_, item)) = self.load(id) else {
            return;
        };
        if item.pr.as_ref().map(|p| p.head) != Some(head) {
            let now = self.cfg.clock.now();
            return self.note_merge(&item, now);
        }
        let message = ci::merge::sanitize(message);
        // R5-3: GitHub refused for conflicts: record the conflict now, not at the next poll.
        // First, since a conflict record clears a standing refusal (R8.7).
        let conflict = message.to_ascii_lowercase().contains("merge conflict");
        if conflict && item.pr.as_ref().is_some_and(|p| !p.conflict) {
            let key = self.ci_key();
            self.system(
                id,
                key,
                pernix_model::CommandKind::RecordConflict { conflict: true },
            );
        }
        let key = self.ci_key();
        self.system(
            id,
            key,
            pernix_model::CommandKind::RecordMergeRefused { head, message },
        );
    }

    /// One command as `System` on the system channel; a refusal is logged and dropped (R3.4).
    fn system(&mut self, id: ItemId, key: IdemKey, kind: pernix_model::CommandKind) {
        let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
        let cmd = Command { key, kind };
        if let Err(e) = self.command(
            id,
            cmd,
            &Actor::System,
            Channel::System,
            &mut render,
            &mut Vec::new(),
        ) {
            eprintln!("pernixd: {id} record refused: {e:?}");
        }
    }

    /// The `pernix-ci` lane is gone: no more rounds, status shows bad-output with no next.
    pub fn ci_off(&mut self) {
        self.ci.off();
        self.merge_off = true;
        self.merges.clear();
        self.merge_tries.clear();
    }

    /// `repo sync` (PF26): every PR/CI poll of slot `ix` is due now; how many, and the wait when
    /// some do not start now.
    pub fn ci_read_now(&mut self, ix: SlotIx) -> (u32, Option<CiWait>) {
        let now = self.cfg.clock.now();
        match self.ci.poke(now, |_, t| t.slot == ix) {
            0 => (0, None),
            n => (n, self.ci.late(ix, now)),
        }
    }

    /// Recorder status of slot `ix`; `None` when it has no eligible item (R5.2).
    pub fn ci_status(&self, ix: SlotIx) -> Option<CiStatus> {
        self.ci.status(ix)
    }

    /// `ci-` + 16 hex, fresh per record (R3.7).
    fn ci_key(&self) -> IdemKey {
        use std::fmt::Write as _;
        let mut b = [0u8; 8];
        self.cfg.entropy.fill(&mut b);
        let mut k = String::with_capacity(19);
        k.push_str("ci-");
        for x in b {
            let _ = write!(k, "{x:02x}");
        }
        // 19 chars of `[a-z0-9-]` always fit the idem key shape.
        pernix_model::text::parse_idem_key(&k).unwrap_or_else(|_| unreachable!())
    }

    /// `record_push` -> slot state.
    pub fn fold_push(&mut self, key: &SlotKey, r: PushResult, now: Millis) {
        let Some(i) = self.slot_at(key) else { return };
        let s = &mut self.repos[i];
        s.flight.push = false;
        let Some(repo) = s.repo.as_mut() else { return };
        match repo.record_push(r, now) {
            Ok(out) => {
                s.last.push = Some(now);
                // A fetch failure stands until a fetch succeeds (design.md: last StoreError).
                if matches!(
                    s.state,
                    RepoState::PushFailing { .. }
                        | RepoState::PushNeedsCredentials { .. }
                        | RepoState::LocalCommitsOnly
                ) {
                    s.state = RepoState::InSync;
                }
                out.reports.into_iter().for_each(|e| s.reports.push(e));
            }
            Err(e) => {
                s.state = match &e {
                    StoreError::CredentialsNeeded { .. } => RepoState::PushNeedsCredentials {
                        command: net_command(repo, "push"),
                    },
                    e => RepoState::PushFailing {
                        reason: store_code(e).into(),
                    },
                };
                s.reports.push(e);
            }
        }
    }

    /// Commits every slot whose commit is due (all slots at shutdown with `force`).
    pub fn commit_due(&mut self, now: Millis, force: bool) {
        for s in &mut self.repos {
            let Some(repo) = s.repo.as_mut() else {
                continue;
            };
            let Some(at) = repo.due().commit else {
                continue;
            };
            if !force && at > now {
                continue;
            }
            match repo.commit(now) {
                Ok(out) => {
                    // Push forbidden by policy (no push scheduled after the commit) with a remote (R15.2).
                    if s.state == RepoState::InSync
                        && repo.due().push.is_none()
                        && repo.fetch_job().is_some()
                    {
                        s.state = RepoState::LocalCommitsOnly;
                    }
                    out.reports.into_iter().for_each(|e| s.reports.push(e));
                }
                Err(e) => s.reports.push(e),
            }
        }
    }

    /// Staging sweep of one slot, `older_than = now - 24 h` (R9.4), and of message uploads.
    pub fn sweep(&mut self, ix: SlotIx, now: Millis) {
        messages::sweep(&self.cfg.data, now);
        let Some(s) = self.repos.get_mut(usize::from(ix)) else {
            return;
        };
        let Some(repo) = s.repo.as_ref() else { return };
        match repo.sweep_staging(millis_time(Millis(now.0.saturating_sub(STAGING_TTL_MS)))) {
            Ok(_) => s.last.sweep = Some(now),
            Err(e) => s.reports.push(e),
        }
    }
}

/// Replaces `item`'s row in the open-assignment index.
fn note_open(open: &mut Vec<Open>, item: &Item, here: Option<&MachineName>) {
    open.retain(|o| o.item != item.id);
    open.extend(open_of(item, here));
}

/// Outcome of [`Core::append_start_blocked`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartLine {
    /// Written, already there, or refused for good.
    Settled,
    /// Not written for an error a later join may not meet.
    Retry,
}

/// A staged upload the hourly sweep removed is `upload-expired`; the client uploads again.
/// `Core::load` over split borrows (watch slices load while `Core.watch` is borrowed).
fn load_from(
    repos: &mut [Slot],
    index: &Index,
    src: &[usize],
    id: ItemId,
) -> Result<(usize, Item), CoreError> {
    let ix = index.index(id).ok_or(CoreError::NotFound(id))?;
    let slot = src[usize::from(index.source(ix))];
    let repo = open_repo_mut(&mut repos[slot])?;
    Ok((slot, repo.load(id).map_err(CoreError::Store)?))
}

/// `id`'s `starts.jsonl` lines as the last read or write left them; read on the first use. An
/// unreadable file shows no lines and is read again next time.
fn cached_starts<'c>(
    repos: &mut [Slot],
    cache: &'c mut HashMap<ItemId, Vec<pernix_model::StartBlockedLine>>,
    slot: usize,
    id: ItemId,
) -> &'c [pernix_model::StartBlockedLine] {
    match cache.entry(id) {
        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        std::collections::hash_map::Entry::Vacant(e) => {
            let Some(lines) = repos[slot]
                .repo
                .as_mut()
                .and_then(|r| r.start_blocked_lines(id).ok())
            else {
                return &[];
            };
            e.insert(lines)
        }
    }
}

/// `sb-` + 16 hex of `fnv(item, id)`; `id` = the dispatch, else the CLI's lease token (D14).
fn start_key(item: ItemId, id: &str) -> IdemKey {
    let mut h = pernix_rules::Fnv::new();
    h.bytes(&item.raw()).bytes(id.as_bytes());
    // 19 chars of `[a-z0-9-]` always fit the idem key shape.
    pernix_model::text::parse_idem_key(&format!("sb-{:016x}", h.finish()))
        .unwrap_or_else(|_| unreachable!())
}

fn start_op(l: &pernix_model::StartBlockedLine) -> Op {
    Op::StartBlocked(Box::new(pernix_model::StartBlockedOp {
        role: l.role,
        agent: l.agent,
        dispatch: l.dispatch,
        reason: l.reason.clone(),
        kind: l.kind,
        terminal: l.terminal,
    }))
}

/// Appends line `l` to a loaded copy of the item as a `system` event (D15), for the watch only.
fn fold_start(item: &mut Item, l: &pernix_model::StartBlockedLine) {
    let op = start_op(l);
    item.history.append(
        l.at,
        pernix_model::ActorRef::System,
        Channel::System,
        l.key,
        0,
        op,
    );
}

/// History row of one start-blocked line (wait-permission D15), actor `system`.
fn start_history(item: ItemId, l: &pernix_model::StartBlockedLine) -> HistoryView<'_> {
    HistoryView {
        id: wire::EventId {
            item,
            key: l.key.as_str(),
            group: 0,
        },
        at: l.at,
        actor: ActorView::System,
        channel: Channel::System,
        op: Cow::Owned(start_op(l)),
    }
}

pub(crate) fn save_error(e: StoreError) -> CoreError {
    match &e {
        StoreError::Io {
            path,
            kind: std::io::ErrorKind::NotFound,
        } if path.parent().is_some_and(|d| d.ends_with("pernix/staging")) => {
            CoreError::BadRequest("upload-expired")
        }
        _ => CoreError::Store(e),
    }
}

/// Owned texts an `ItemView` borrows.
struct Texts {
    description: Arc<str>,
    /// Post html in thread then post order.
    posts: Vec<Arc<str>>,
    /// Html of each note visible to the viewer, in `item.notes` order.
    notes: Vec<Arc<str>>,
    /// Source text of each attachment version a visible note targets.
    files: Vec<(AttachmentId, String)>,
    /// `pernix_rules::moves` for the viewer; views borrow their errors.
    moves: [pernix_rules::MoveOption; 9],
    /// Expert assignment lines, shown in History (it_6ecb454421 D7).
    experts: Vec<pernix_model::ExpertAssignLine>,
    /// `starts.jsonl` lines (wait-permission D15), folded into History.
    starts: Vec<pernix_model::StartBlockedLine>,
    /// Docs that wait for a required expert's answer (required-consult D4).
    missing: Vec<pernix_model::MissingExperts>,
}

/// History row of one assignment line (it_6ecb454421 D7). A record of an approval shows only
/// beside that approval (required-consult D6).
fn expert_history<'a>(
    item: &Item,
    l: &'a pernix_model::ExpertAssignLine,
) -> Option<HistoryView<'a>> {
    use pernix_model::ExpertAssignLine as L;
    let (key, at, by, channel, group, op) = match l {
        L::Assigned {
            key,
            at,
            by,
            channel,
            expert,
            name,
            part,
            required,
            ..
        } => (
            key,
            at,
            by,
            channel,
            0,
            Op::ExpertAssigned {
                expert: *expert,
                name: name.clone(),
                part: *part,
                required: *required,
            },
        ),
        L::Changed {
            key,
            at,
            by,
            channel,
            from,
            from_name,
            expert,
            name,
            part,
            required,
            was_required,
            ..
        } => (
            key,
            at,
            by,
            channel,
            0,
            Op::ExpertChanged {
                from: *from,
                from_name: from_name.clone(),
                expert: *expert,
                name: name.clone(),
                part: *part,
                required: *required,
                was_required: *was_required,
            },
        ),
        L::Unassigned {
            key,
            at,
            by,
            channel,
            expert,
            name,
        } => (
            key,
            at,
            by,
            channel,
            0,
            Op::ExpertUnassigned {
                expert: *expert,
                name: name.clone(),
            },
        ),
        // The approval's events hold the first groups of its key: the record takes the next free
        // one (required-consult D7).
        L::ApprovedWithout {
            key,
            at,
            by,
            channel,
            doc,
            experts,
        } => {
            let h = item.history.as_slice();
            if !h.iter().any(|e| {
                e.key == *key && matches!(e.op, Op::DocApproved { doc: d, .. } if d == *doc)
            }) {
                return None;
            }
            let group = h.iter().filter(|e| e.key == *key).count();
            (
                key,
                at,
                by,
                channel,
                u16::try_from(group).unwrap_or(u16::MAX),
                Op::DocApprovedWithout {
                    doc: *doc,
                    experts: experts.clone(),
                },
            )
        }
    };
    Some(HistoryView {
        id: wire::EventId {
            item: item.id,
            key: key.as_str(),
            group,
        },
        at: *at,
        actor: crate::project::actor_view(by),
        channel: *channel,
        op: Cow::Owned(op),
    })
}

fn viewer_key(a: &Actor) -> Option<ActorKey> {
    match a {
        Actor::Human => Some(ActorKey::Human),
        Actor::System => Some(ActorKey::System),
        Actor::Agent(a) => Some(ActorKey::Agent(a.handle)),
    }
}

/// Notes visible to `viewer` (sent, or own drafts) with their attachment (R10.2).
fn note_views<'a>(
    item: &'a Item,
    viewer: &Actor,
    t: &'a Texts,
) -> Vec<(Option<AttachmentId>, NoteView<'a>)> {
    let me = viewer_key(viewer);
    item.notes
        .iter()
        .filter(|n| n.sent.is_some() || Some(actor_key(item, n.author)) == me)
        .zip(&t.notes)
        .map(|(n, html)| {
            let (file, src) = match n.target {
                Some(at) => (
                    item.attachments
                        .iter()
                        .find(|a| a.id == at)
                        .map_or("", |a| &a.name),
                    t.files
                        .iter()
                        .find(|(a, _)| *a == at)
                        .map_or("", |(_, s)| s.as_str()),
                ),
                None => (note::DESCRIPTION, &*item.description),
            };
            (
                n.target,
                NoteView {
                    id: n.id,
                    number: n.number,
                    file,
                    target: n.target,
                    lines: n.lines,
                    excerpt: note::excerpt(src, n.lines),
                    quote: n.quote.as_deref(),
                    author: actor_view(item, n.author),
                    at: n.at,
                    body: &n.body,
                    body_html: html,
                    state: if n.sent.is_some() {
                        NoteState::Sent
                    } else {
                        NoteState::Draft
                    },
                    submission: n.sent,
                },
            )
        })
        .collect()
}

/// Per-char lowercase fold of `hay` contains `needle` (folded the same way), without allocating.
fn folded_contains(hay: &str, needle: &str) -> bool {
    hay.char_indices().any(|(i, _)| {
        let mut h = hay[i..].chars().flat_map(char::to_lowercase);
        needle.chars().all(|c| h.next() == Some(c))
    })
}

fn needs_view(i: Inputs) -> Needs {
    Needs {
        reason: i.contains(Inputs::REASON),
        quote: i.contains(Inputs::QUOTE),
        override_: i.contains(Inputs::OVERRIDE),
        confirm_drop: i.contains(Inputs::CONFIRM_DROP),
        superseded_by: i.contains(Inputs::SUPERSEDED_BY),
        pr_ref: i.contains(Inputs::PR_REF),
        assignee: i.contains(Inputs::ASSIGNEE).then_some(true),
    }
}

fn move_view(m: &pernix_rules::MoveOption) -> MoveView<'_> {
    MoveView {
        to: m.to,
        verdict: match &m.verdict {
            MoveVerdict::Unreachable => MoveVerdictView::Unreachable,
            MoveVerdict::Allowed { needs } => MoveVerdictView::Allowed {
                needs: needs_view(*needs),
            },
            MoveVerdict::Rejected { error, needs } => MoveVerdictView::Rejected {
                error: Cow::Borrowed(error),
                needs: needs_view(*needs),
            },
        },
    }
}

/// An agent-viewer board read in progress (DS13): `Core::board_begin`, then `Core::board_load`
/// under the lock and `compute` outside it per slice, then `finish`.
pub struct BoardRead {
    /// Entries JSON without moves.
    json: Vec<u8>,
    /// Readable entries in output order: id and offset of the entry's closing `}` in `json`.
    todo: Vec<(ItemId, usize)>,
    /// Next `todo` position to load.
    next: usize,
    /// Items the last slice loaded, with their `todo` position.
    loaded: Vec<(usize, Item)>,
    /// Assembled body: `json[..cursor]` with moves spliced in.
    out: Vec<u8>,
    cursor: usize,
    snap: board::SnapBoard,
    cap: u16,
    viewer: Actor,
}

impl BoardRead {
    /// Outside the lock: moves of each loaded item against the begin-time board, spliced into
    /// its entry; items dropped after.
    pub fn compute(&mut self) {
        for (at, item) in std::mem::take(&mut self.loaded) {
            let end = self.todo[at].1;
            self.snap.view_as(item.id);
            let m = moves(&item, &self.viewer, &self.snap, self.cap);
            self.out.extend_from_slice(&self.json[self.cursor..end]);
            self.out.extend_from_slice(b",\"moves\":");
            let _ = serde_json::to_writer(&mut self.out, &m.each_ref().map(move_view));
            self.cursor = end;
        }
    }

    /// The `wire::Board` body.
    pub fn finish(mut self) -> Vec<u8> {
        self.compute();
        self.out.extend_from_slice(&self.json[self.cursor..]);
        self.out
    }
}

/// Item a store report is about, when it names one (R12.5 `report` events).
fn report_item(e: &StoreError) -> Option<ItemId> {
    match e {
        StoreError::ForeignEdit { item, .. } => *item,
        StoreError::LateForSealed { item, .. } | StoreError::Tampered { item } => Some(*item),
        _ => None,
    }
}

/// `https://github.com/<owner>/<repo>/pull/<n>` when the Orca remote key is `github.com/<owner>/<repo>` (R3.1); no network.
fn pr_url(remote: &str, number: u32) -> Option<Box<str>> {
    let (owner, repo) = ci::github_slug(remote)?;
    Some(format!("https://github.com/{owner}/{repo}/pull/{number}").into_boxed_str())
}

/// The item part of R1.1: live PR not merged, head set, own login; or (E8) no PR yet, a pushed
/// branch in a working stage: find its open PR. The repo part is checked per round.
fn ci_target(item: &Item, login: &str, own: &[Box<str>], slot: usize) -> Option<ci::Target> {
    use pernix_model::Status as S;
    let head = item.head?;
    own.iter().any(|l| **l == *login).then_some(())?;
    // R3-7: a linked open PR is read at any stage from In Progress to PR.
    let (number, branch) = match pernix_rules::linked_pr(item) {
        Some(p) if p.merged.is_none() => (p.number, None),
        None if item.pr.is_none()
            && matches!(item.status, S::InProgress | S::CodeReview | S::Qa) =>
        {
            (0, Some(item.branch.clone()?))
        }
        _ => return None,
    };
    Some(ci::Target {
        login: login.into(),
        slot: SlotIx::try_from(slot).ok()?,
        number,
        head,
        branch,
        pr_stage: item.status == S::Pr,
    })
}

/// Help chats (Help chats 1, R1, R7 to R11). Each change is checked under this lock, written to
/// the chat files first, taken into memory next, then one `chat` event goes out. A retry with a
/// stored `Idempotency-Key` returns the first result and writes nothing (R14.3).
impl Core {
    /// `GET /api/chats`: active chats, or archived ones with `archived`, newest change first.
    pub fn chat_list(&self, archived: bool) -> crate::chats::ChatList {
        crate::chats::ChatList {
            chats: self.chats.listed(archived),
            unreadable: self.chats.unreadable(archived),
        }
    }

    /// One chat's head.
    pub fn chat_head(&self, id: ChatId) -> Result<ChatHead, CoreError> {
        Ok(self.chat(id)?.head())
    }

    /// `GET /api/chats/{id}`: up to `limit` entries numbered below `before`, oldest first.
    pub fn chat_view(
        &self,
        id: ChatId,
        before: Option<u32>,
        limit: usize,
    ) -> Result<ChatView, CoreError> {
        crate::chats::view(&self.cfg.data, &self.chats, self.chat(id)?, before, limit)
            .map_err(|e| chat_io_error(&e))
    }

    /// What a search reads under the lock. `crate::chats::search` reads the files off it (R8.2).
    pub fn chat_search_plan(&self, archived: bool) -> crate::chats::SearchPlan {
        self.chats.plan(&self.cfg.data, archived)
    }

    /// `POST /api/chats`: a new chat with `agent` (checked) or the Help chats entry, and an
    /// optional first question that makes the title (R8.5).
    pub fn chat_new(
        &mut self,
        actor: &Actor,
        agent: Option<RoleAgent>,
        text: Option<&str>,
        key: IdemKey,
    ) -> Result<ChatHead, CoreError> {
        chat_human(actor)?;
        let text = text
            .map(check_message_text)
            .transpose()
            .map_err(chat_text_error)?;
        let fp = chat_fp("new", serde_json::to_string(&(text, &agent)));
        if let Some(rec) = self.replay(None, &key, &fp)? {
            return Ok(self.chat(rec.id)?.head());
        }
        let agent = match agent {
            Some(a) => {
                self.check_chat_agent(&a)?;
                a
            }
            None => self.help_chats_entry(),
        };
        let now = self.cfg.clock.now();
        let id = self.chats.draw(&self.cfg.data, &*self.cfg.entropy)?;
        let file = ChatFile {
            v: 1,
            id,
            title: text.map(crate::chats::first_words).unwrap_or_default(),
            title_by: if text.is_some() { "first-words" } else { "" }.into(),
            opened_by: Author::Human,
            created_at: now,
            archived_at: None,
            agent,
            seen: 0,
            key: key.as_str().into(),
            fp: fp.clone(),
            changed_at: Some(now),
        };
        let first = text.map(|t| {
            EntryFile::Turn(Box::new(crate::chats::question(
                1,
                key.as_str(),
                "",
                now,
                t,
                None,
            )))
        });
        self.chats
            .create(&self.cfg.data, file, first.as_ref())
            .map_err(|e| chat_io_error(&e))?;
        self.chats.keep(key.as_str(), KeyRec { id, n: None, fp });
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Created,
            entry: None,
        });
        if let Some(t) = text {
            self.queue_title(id, t);
        }
        Ok(self.chat(id)?.head())
    }

    /// `POST /api/chats/{id}/messages`: a question as a new turn. Refused while a turn runs.
    pub fn chat_send(
        &mut self,
        actor: &Actor,
        id: ChatId,
        text: &str,
        key: IdemKey,
    ) -> Result<Turn, CoreError> {
        chat_human(actor)?;
        let text = check_message_text(text).map_err(chat_text_error)?;
        let fp = chat_fp("question", serde_json::to_string(text));
        if let Some(rec) = self.replay(Some(id), &key, &fp)? {
            return self.replayed_turn(&rec);
        }
        let chat = self.chat(id)?;
        if chat.running() {
            return Err(refuse_chat(ChatRefusal::TurnRuns));
        }
        let (n, now) = (chat.last() + 1, self.cfg.clock.now());
        let untitled = chat.file().title.is_empty();
        let head = turn_head(chat.file(), text, now);
        let turn = crate::chats::question(n, key.as_str(), &fp, now, text, None);
        let added = self.add_turn(id, &turn, head.as_ref(), now)?;
        if untitled {
            self.queue_title(id, text);
        }
        Ok(added)
    }

    /// `POST /api/chats/{id}/again`: the question of entry `question` again, as a new turn. Only
    /// the newest question, and only after a stop or no answer (R9.7). Agent changes after it do
    /// not count: the new turn runs with the agent chosen now.
    pub fn chat_again(
        &mut self,
        actor: &Actor,
        id: ChatId,
        question: u32,
        key: IdemKey,
    ) -> Result<Turn, CoreError> {
        chat_human(actor)?;
        let fp = chat_fp("again", serde_json::to_string(&question));
        if let Some(rec) = self.replay(Some(id), &key, &fp)? {
            return self.replayed_turn(&rec);
        }
        let chat = self.chat(id)?;
        if chat.running() {
            return Err(refuse_chat(ChatRefusal::TurnRuns));
        }
        let repeatable = chat.newest().is_some_and(|(n, s)| {
            n == question && matches!(s, TurnState::Stopped | TurnState::NoAnswer)
        });
        if !repeatable {
            return Err(refuse_chat(ChatRefusal::NotRepeatable));
        }
        let old = self
            .chats
            .turn(&self.cfg.data, id, question)
            .map_err(|e| chat_io_error(&e))?;
        let (n, now) = (chat.last() + 1, self.cfg.clock.now());
        let head = turn_head(chat.file(), &old.question.text, now);
        let turn = crate::chats::question(
            n,
            key.as_str(),
            &fp,
            now,
            &old.question.text,
            Some(question),
        );
        self.add_turn(id, &turn, head.as_ref(), now)
    }

    /// `POST /api/chats/{id}/stop`: the running turn `question` stops; its question is never sent
    /// if it still waits to start (R10.1, R10.7).
    pub fn chat_stop(
        &mut self,
        actor: &Actor,
        id: ChatId,
        question: u32,
    ) -> Result<Turn, CoreError> {
        chat_human(actor)?;
        let chat = self.chat(id)?;
        if !chat
            .newest()
            .is_some_and(|(n, s)| n == question && crate::chats::running(s))
        {
            return Err(refuse_chat(ChatRefusal::NoTurn));
        }
        let (mut sent, mut trust) = (false, false);
        let turn = self.update_turn(id, question, |t| {
            (sent, trust) = (t.sent.is_some(), t.wait == Some(wire::WaitKind::Trust));
            t.state = TurnState::Stopped;
            (t.wait, t.detail) = (None, None);
        })?;
        // The lane ends the work in the terminal. A question not typed yet needs nothing.
        if trust {
            self.help.stops.insert(id, Stop::Close);
        } else if sent {
            self.help.stops.insert(id, Stop::Escape);
        }
        Ok(turn)
    }

    /// `POST /api/chats/{id}/reply` (CLI only): a note or the answer of a running turn. Refused as
    /// `late` once the turn is over or another question is newer (R9.10, R10.3).
    pub fn chat_reply(
        &mut self,
        id: ChatId,
        req: &ChatReply,
        key: IdemKey,
    ) -> Result<Turn, CoreError> {
        let fp = chat_fp("answer", serde_json::to_string(req));
        if let Some(rec) = self.replay(Some(id), &key, &fp)? {
            return self.replayed_turn(&rec);
        }
        let chat = self.chat(id)?;
        let open = chat.newest().is_some_and(|(n, s)| {
            n == req.question && matches!(s, TurnState::Working | TurnState::WaitingAtComputer)
        });
        if !open {
            return Err(refuse_chat(ChatRefusal::Late));
        }
        let text = if req.note {
            check_message_note(&req.text)
        } else {
            check_message_text(&req.text)
        }
        .map_err(chat_text_error)?;
        let from_sources = req.sources.iter().filter_map(|s| match s {
            ReplySource::Item { id } => Some(*id),
            _ => None,
        });
        if let Some(it) = req
            .items
            .iter()
            .copied()
            .chain(from_sources.clone())
            .find(|it| self.index.index(*it).is_none())
        {
            let reason = format!("Item {it} is not on the board.").into();
            return Err(refuse_chat(ChatRefusal::BadSource { reason }));
        }
        let sources: Vec<ChatSource> = req.sources.iter().map(|s| self.chat_source(s)).collect();
        let (agent, now) = (chat.file().agent, self.cfg.clock.now());
        let text: Box<str> = text.into();
        let (note, items) = (req.note, req.items.clone());
        let reply = ReplyKeyFile {
            key: key.as_str().into(),
            fp: fp.clone(),
        };
        let turn = self.update_turn(id, req.question, move |t| {
            (t.wait, t.detail) = (None, None);
            t.replies.push(reply);
            if note {
                if t.state == TurnState::WaitingAtComputer {
                    t.state = TurnState::Working;
                }
                t.notes.push(ChatNote { at: now, text });
            } else {
                t.state = TurnState::Answered;
                t.answer = Some(ChatAnswer {
                    by: Author::Help,
                    agent,
                    at: now,
                    text,
                    // Filled by the API from the markdown cache at each read and answer.
                    html: "".into(),
                    taken: None,
                    sources,
                    items,
                });
            }
        })?;
        self.chats.keep(
            key.as_str(),
            KeyRec {
                id,
                n: Some(req.question),
                fp,
            },
        );
        Ok(turn)
    }

    /// `POST /api/chats/{id}/archive`: a running turn stops first (R7.10). The stop is a change of
    /// its own: if the archiving then fails, the turn stays stopped.
    pub fn chat_archive(&mut self, actor: &Actor, id: ChatId) -> Result<ChatHead, CoreError> {
        chat_human(actor)?;
        let chat = self.chat(id)?;
        if chat.file().archived_at.is_some() {
            return Ok(chat.head());
        }
        if let Some((n, _)) = chat.newest().filter(|(_, s)| crate::chats::running(*s)) {
            self.chat_stop(actor, id, n)?;
        }
        let now = self.cfg.clock.now();
        let file = ChatFile {
            archived_at: Some(now),
            changed_at: Some(now),
            ..self.chat(id)?.file().clone()
        };
        self.chats
            .write_head(&self.cfg.data, file, Some(now))
            .map_err(|e| chat_io_error(&e))?;
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Archived,
            entry: None,
        });
        Ok(self.chat(id)?.head())
    }

    /// `POST /api/chats/{id}/activate`.
    pub fn chat_activate(&mut self, actor: &Actor, id: ChatId) -> Result<ChatHead, CoreError> {
        chat_human(actor)?;
        let chat = self.chat(id)?;
        if chat.file().archived_at.is_none() {
            return Ok(chat.head());
        }
        let now = self.cfg.clock.now();
        let file = ChatFile {
            archived_at: None,
            changed_at: Some(now),
            ..chat.file().clone()
        };
        self.chats
            .write_head(&self.cfg.data, file, Some(now))
            .map_err(|e| chat_io_error(&e))?;
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Active,
            entry: None,
        });
        Ok(self.chat(id)?.head())
    }

    /// `PUT /api/chats/{id}/agent`: a change of agent as an entry (R11). Refused while a turn runs.
    pub fn chat_set_agent(
        &mut self,
        actor: &Actor,
        id: ChatId,
        agent: RoleAgent,
        key: IdemKey,
    ) -> Result<ChatHead, CoreError> {
        chat_human(actor)?;
        let fp = chat_fp("agent", serde_json::to_string(&agent));
        if let Some(rec) = self.replay(Some(id), &key, &fp)? {
            return Ok(self.chat(rec.id)?.head());
        }
        let chat = self.chat(id)?;
        if chat.running() {
            return Err(refuse_chat(ChatRefusal::TurnRuns));
        }
        self.check_chat_agent(&agent)?;
        let chat = self.chat(id)?;
        if chat.file().agent == agent {
            return Ok(chat.head());
        }
        let (n, now) = (chat.last() + 1, self.cfg.clock.now());
        let head = ChatFile {
            agent,
            changed_at: Some(now),
            ..chat.file().clone()
        };
        let entry = AgentFile {
            v: 1,
            n,
            key: key.as_str().into(),
            fp: fp.clone(),
            at: now,
            from: chat.file().agent,
            to: agent,
        };
        self.chats
            .write_entry(
                &self.cfg.data,
                id,
                n,
                &EntryFile::Agent(entry),
                Some(&head),
                now,
            )
            .map_err(|e| chat_io_error(&e))?;
        self.chats.keep(key.as_str(), KeyRec { id, n: Some(n), fp });
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Agent,
            entry: Some(n),
        });
        Ok(self.chat(id)?.head())
    }

    /// `POST /api/chats/{id}/seen`: the human has seen entries up to `entry` (R13.5). Never lower.
    pub fn chat_seen(&mut self, actor: &Actor, id: ChatId, entry: u32) -> Result<(), CoreError> {
        chat_human(actor)?;
        let chat = self.chat(id)?;
        if entry == 0 || entry > chat.last() {
            return Err(CoreError::BadValue {
                field: "entry",
                reason: "no such entry",
            });
        }
        if entry <= chat.file().seen {
            return Ok(());
        }
        let file = ChatFile {
            seen: entry,
            ..chat.file().clone()
        };
        self.chats
            .write_head(&self.cfg.data, file, None)
            .map_err(|e| chat_io_error(&e))?;
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Seen,
            entry: None,
        });
        Ok(())
    }

    /// `DELETE /api/chats/{id}`: archived chats only (R7.7). An unreadable one that is archived
    /// can be deleted too.
    pub fn chat_delete(&mut self, actor: &Actor, id: ChatId) -> Result<(), CoreError> {
        chat_human(actor)?;
        let archived = match self.chats.get(id) {
            Some(chat) => chat.file().archived_at.is_some(),
            None => self
                .chats
                .unreadable_archived(id)
                .ok_or(CoreError::NoEntry("chat"))?,
        };
        if !archived {
            return Err(refuse_chat(ChatRefusal::NotArchived));
        }
        self.chats
            .remove(&self.cfg.data, id)
            .map_err(|e| chat_io_error(&e))?;
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Deleted,
            entry: None,
        });
        Ok(())
    }

    /// The lane's step of a running turn: its state and what it waits for (R9.8). `wait` is set
    /// exactly while the agent waits at the computer. Turns that ended never move.
    pub fn chat_turn_state(
        &mut self,
        id: ChatId,
        n: u32,
        state: TurnState,
        wait: Option<wire::WaitKind>,
    ) -> Result<Turn, CoreError> {
        if wait.is_some() != (state == TurnState::WaitingAtComputer) {
            return Err(CoreError::BadValue {
                field: "wait",
                reason: "only a turn at the computer waits",
            });
        }
        let chat = self.chat(id)?;
        if !chat
            .newest()
            .is_some_and(|(x, s)| x == n && crate::chats::running(s))
        {
            return Err(refuse_chat(ChatRefusal::NoTurn));
        }
        self.update_turn(id, n, |t| {
            t.state = state;
            t.wait = wait;
        })
    }

    /// The chat `id`. An unreadable chat is `unavailable`, an unknown id `not-found`.
    fn chat(&self, id: ChatId) -> Result<&crate::chats::Chat, CoreError> {
        match self.chats.get(id) {
            Some(chat) => Ok(chat),
            None if self.chats.is_unreadable(id) => Err(CoreError::Unavailable("chats")),
            None => Err(CoreError::NoEntry("chat")),
        }
    }

    /// The first result of a retry: the record of `key` when it was made by the same request
    /// (`fp`) in the same chat (`id`, when given). Another request under the key is a conflict.
    fn replay(
        &self,
        id: Option<ChatId>,
        key: &IdemKey,
        fp: &str,
    ) -> Result<Option<KeyRec>, CoreError> {
        match self.chats.keyed(key.as_str()) {
            None => Ok(None),
            Some(rec) if *rec.fp == *fp && id.is_none_or(|i| i == rec.id) => Ok(Some(rec.clone())),
            Some(_) => Err(CoreError::Rule(RuleError::IdempotencyConflict)),
        }
    }

    /// The turn a retry repeats, as it is now: the entry of `rec`.
    fn replayed_turn(&self, rec: &KeyRec) -> Result<Turn, CoreError> {
        let n = rec
            .n
            .ok_or(CoreError::Rule(RuleError::IdempotencyConflict))?;
        let turn = self
            .chats
            .turn(&self.cfg.data, rec.id, n)
            .map_err(|e| chat_io_error(&e))?;
        Ok(self.chat(rec.id)?.live(crate::chats::turn_of(&turn)))
    }

    /// Stores a new turn entry (and the head when the chat reopens), logs it, returns it.
    fn add_turn(
        &mut self,
        id: ChatId,
        turn: &TurnFile,
        head: Option<&ChatFile>,
        now: Millis,
    ) -> Result<Turn, CoreError> {
        let n = turn.n;
        self.chats
            .write_entry(
                &self.cfg.data,
                id,
                n,
                &EntryFile::Turn(Box::new(turn.clone())),
                head,
                now,
            )
            .map_err(|e| chat_io_error(&e))?;
        self.chats.keep(
            &turn.key,
            KeyRec {
                id,
                n: Some(n),
                fp: turn.fp.clone(),
            },
        );
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Turn,
            entry: Some(n),
        });
        Ok(crate::chats::turn_of(turn))
    }

    /// Changes the stored turn `n` by `change`, writes it, logs it, returns it.
    fn update_turn(
        &mut self,
        id: ChatId,
        n: u32,
        change: impl FnOnce(&mut TurnFile),
    ) -> Result<Turn, CoreError> {
        let mut turn = self
            .chats
            .turn(&self.cfg.data, id, n)
            .map_err(|e| chat_io_error(&e))?;
        let now = self.cfg.clock.now();
        change(&mut turn);
        turn.changed_at = Some(now);
        self.chats
            .write_entry(
                &self.cfg.data,
                id,
                n,
                &EntryFile::Turn(Box::new(turn.clone())),
                None,
                now,
            )
            .map_err(|e| chat_io_error(&e))?;
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Turn,
            entry: Some(n),
        });
        Ok(self.chat(id)?.live(crate::chats::turn_of(&turn)))
    }

    fn chat_source(&self, s: &ReplySource) -> ChatSource {
        match s {
            ReplySource::Page { path } => ChatSource::Page { path: path.clone() },
            ReplySource::Item { id } => ChatSource::Item { id: *id },
            ReplySource::File { path, line } => ChatSource::File {
                path: path.clone(),
                line: *line,
                label: crate::help::label(
                    path,
                    self.repos.iter().map(|s| (&*s.name, s.path.as_path())),
                ),
            },
        }
    }
}

/// Help terminals (Help chats 1, design section 5). The lane asks for one job at a time, does it in
/// Orca off the lock and hands the result back. Nothing here starts, types or closes anything.
impl Core {
    /// `GET /api/help` without the agents, which the API adds.
    pub fn help_view(&self) -> HelpView {
        self.help.view()
    }

    /// Begins a setup with `agent`, or answers the one that runs. The caller has checked who asks
    /// and the agent.
    pub fn help_setup(&mut self, agent: RoleAgent) -> Result<HelpView, CoreError> {
        if !self.help.setup.runs() {
            let next = SetupFile {
                state: HelpState::Starting,
                agent: Some(agent),
                repo: self.help.setup.repo.clone(),
                ..SetupFile::none(None)
            };
            next.save(&self.cfg.data).map_err(|e| {
                eprintln!("pernixd: help setup: {e}");
                CoreError::Unavailable("help")
            })?;
            self.help.setup = next;
            self.help.run += 1;
            // A terminal of the setup before says nothing about this one.
            self.help.retired = true;
            (self.help.unsaved, self.help.folder) = (false, false);
            (self.help.wait, self.help.terminal) = (None, None);
            self.log.help();
        }
        Ok(self.help.view())
    }

    /// Wakes the help lane.
    pub fn help_wake(&self) -> Arc<tokio::sync::Notify> {
        Arc::clone(&self.help_wake)
    }

    /// Wakes the title lane.
    pub fn title_wake(&self) -> Arc<tokio::sync::Notify> {
        Arc::clone(&self.title_wake)
    }

    /// The oldest first question whose title is to be made (section 8).
    pub fn chat_next_title(&mut self) -> Option<crate::chats::TitleJob> {
        self.chats.next_title()
    }

    /// Stores `title` as the title of chat `id` while its title is still `first`, the first
    /// words of its first question. `false` when it is not: the chat is gone or was renamed.
    pub fn chat_set_title(
        &mut self,
        id: ChatId,
        first: &str,
        title: &str,
    ) -> Result<bool, CoreError> {
        let Some(chat) = self.chats.get(id) else {
            return Ok(false);
        };
        if &*chat.file().title != first {
            return Ok(false);
        }
        // The change time stays: a late title is no change of the chat, so the list keeps its order.
        let head = ChatFile {
            title: title.into(),
            title_by: "agent".into(),
            ..chat.file().clone()
        };
        self.chats
            .write_head(&self.cfg.data, head, None)
            .map_err(|e| chat_io_error(&e))?;
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Title,
            entry: None,
        });
        Ok(true)
    }

    /// When the lane must look again without a wake: Orca reads that change nothing wake nobody, but
    /// they decide. `None`: nothing is open or asked for.
    pub fn help_due(&self, c: &HelpCtx<'_>) -> Option<Duration> {
        const SOON: Duration = Duration::from_secs(1);
        /// Between two tries to write a turn that is not on disk yet.
        const HELD_MS: u64 = 5_000;
        let help = c.p.terms.ids().help();
        let entries = help.entries();
        let unswept = help.damaged()
            || !self.help.swept && (!entries.is_empty() || !help.starting().is_empty());
        let idle = |e: &HelpEntry| *e.owner == *UNKNOWN || self.help_idle(e).is_some();
        if unswept
            || self.help.setup.runs()
            || !self.help.jobs.is_empty()
            || !self.help.unclear.is_empty()
            || !self.help.stops.is_empty()
            || !self.chats.waiting().is_empty()
            || !entries.iter().all(idle)
        {
            return Some(SOON);
        }
        // Idle ones: until the first is closed, and now and then whether they still exist.
        let now = self.cfg.clock.mono_ms();
        let left = entries
            .iter()
            .filter_map(|e| Some((self.help_idle(e)? + IDLE_MS).saturating_sub(now)))
            .chain((!entries.is_empty()).then_some(60_000))
            .chain(self.chats.holds().then_some(HELD_MS));
        left.min().map(|ms| Duration::from_millis(ms).max(SOON))
    }

    /// Takes the result of a job and the current Orca view. Views may come while a job is under way:
    /// during a start nothing in the help folder is judged, its terminal may be listed already.
    pub fn fold_help(&mut self, done: Option<HelpResult>, c: &HelpCtx<'_>) {
        self.store_held_turns();
        let before = self.help.view();
        self.help_booted(c);
        if let Some(done) = done {
            self.help_done(done, c);
        }
        let help = c.p.terms.ids().help();
        self.help_retire(help);
        if help.fold(c.p) {
            help.save();
        }
        for e in help.take_gone() {
            self.help_gone(&e, c);
        }
        if up(&c.p.state) {
            self.help_sweep(c);
            for e in help.entries() {
                self.help_look(&e, c);
            }
        }
        if self.help.view() != before {
            self.log.help();
        }
    }

    /// Tries once to write the turns whose last state is not on disk: at each turn of the lane,
    /// and when the service stops.
    pub fn store_held_turns(&mut self) {
        self.chats.store_all_held(&self.cfg.data);
    }

    /// The next thing to do in Orca, `None` while there is none. What it needs on disk is written.
    pub fn help_job(&mut self, c: &HelpCtx<'_>) -> Option<HelpJob> {
        let before = self.help.view();
        self.help_booted(c);
        let job = self.help_next(c);
        if self.help.view() != before {
            self.log.help();
        }
        job
    }

    fn help_next(&mut self, c: &HelpCtx<'_>) -> Option<HelpJob> {
        let help = c.p.terms.ids().help();
        let now = self.cfg.clock.mono_ms();
        self.help_retire(help);
        let entries = help.entries();
        // A stop without a terminal has nothing left to end.
        self.help.stops.retain(|id, _| {
            let owner = id.to_string();
            entries.iter().any(|e| *e.owner == *owner)
        });
        for e in &entries {
            let chat = ChatId::parse(&e.owner).ok();
            let lost = match chat {
                Some(id) => self.chats.get(id).is_none(),
                None => *e.owner != *SETUP || !self.help.setup.runs(),
            };
            let stop = chat.and_then(|id| self.help.stops.get(&id).copied());
            let t = self.help.terms.entry(e.handle).or_default();
            // A terminal a start may have left is closed once its agent shows, one of a damaged
            // list never.
            let lost = lost && *e.owner != *UNKNOWN && (*e.owner != *ORPHAN || t.agent);
            // Typing under way: a stop closes at once (design "Stop").
            t.close |=
                lost || matches!(stop, Some(Stop::Close)) || stop.is_some() && t.typing.is_some();
            let list = read_at(c.p, Sections::TERMINALS).unwrap_or(0);
            let close = t.close && t.closing.is_none_or(|at| list > at);
            // Not listed as itself: its handle may name another terminal, so a list must show it.
            let Some(handle) = help_handle(e, c) else {
                continue;
            };
            if close {
                t.closing = Some(u64::MAX);
                return Some(HelpJob::Close { handle });
            }
            if let Some(id) = chat
                && !t.close
                && matches!(stop, Some(Stop::Escape))
            {
                self.help.stops.insert(id, Stop::Pressing);
                // OpenCode ends its work only at the second Escape.
                let agent = self.chats.get(id).map(|x| x.file().agent.agent);
                let two = agent.is_some_and(|a| a.as_str() == "opencode");
                let times = if two { 2 } else { 1 };
                return Some(HelpJob::Escape { handle, times });
            }
        }
        if !self.help.swept {
            return None;
        }
        if let Some(job) = self.help_setup_job(&entries, c) {
            return Some(job);
        }
        for id in self.chats.waiting() {
            if let Some(job) = self.help_question(id, c) {
                return Some(job);
            }
        }
        // Nobody needs it: closed after the idle time.
        let old = |e: &&HelpEntry| {
            let idle = self.help_idle(e);
            idle.is_some_and(|at| now.saturating_sub(at) >= IDLE_MS)
        };
        let e = entries.iter().find(old)?;
        self.help_close(e, c)
    }

    /// Closes what a setup that is over opened; a newer one doesn't take it for its own.
    fn help_retire(&mut self, help: &crate::help::Help) {
        if !std::mem::take(&mut self.help.retired) {
            return;
        }
        for e in help.entries().iter().filter(|e| *e.owner == *SETUP) {
            self.help.terms.entry(e.handle).or_default().close = true;
            help.retire(e.handle);
            help.save();
        }
    }

    /// Since when no turn runs in the terminal; `None` while one runs, or while it closes.
    fn help_idle(&self, e: &HelpEntry) -> Option<u64> {
        let id = ChatId::parse(&e.owner).ok()?;
        let t = self.help.terms.get(&e.handle).filter(|t| !t.close)?;
        t.idle_since
            .filter(|_| self.chats.get(id).is_some_and(|x| !x.running()))
    }

    /// Closes the terminal, at once when Orca lists it.
    fn help_close(&mut self, e: &HelpEntry, c: &HelpCtx<'_>) -> Option<HelpJob> {
        let t = self.help.terms.entry(e.handle).or_default();
        t.close = true;
        let handle = help_handle(e, c)?;
        t.closing = Some(u64::MAX);
        Some(HelpJob::Close { handle })
    }

    /// The step of setup, if one is due.
    fn help_setup_job(&mut self, entries: &[HelpEntry], c: &HelpCtx<'_>) -> Option<HelpJob> {
        let agent = self.help.setup.agent.filter(|_| self.help.setup.runs())?;
        if self.help.jobs.contains_key(SETUP) || entries.iter().any(|e| *e.owner == *SETUP) {
            return None;
        }
        if !self.help.folder {
            let of = StartOf {
                n: self.help.run,
                agent,
                folders: Vec::new(),
            };
            self.help.jobs.insert(SETUP.into(), of);
            return Some(HelpJob::Setup { agent });
        }
        match self.help_place(SETUP, c) {
            Place::Free => {}
            Place::Close(job) => return Some(job),
            Place::None => return None,
        }
        self.help.setup.tries += 1;
        self.help_store();
        self.help_start(SETUP, self.help.run, agent, c).or_else(|| {
            self.help_setup_failed("Pernix could not write the list of its terminals.");
            None
        })
    }

    /// The step of the running turn of `id`, if one is due.
    fn help_question(&mut self, id: ChatId, c: &HelpCtx<'_>) -> Option<HelpJob> {
        let chat = self.chats.get(id)?;
        let (n, state) = chat.newest()?;
        let (agent, agent_at) = (chat.file().agent, chat.agent_at());
        let owner = id.to_string();
        // A stop of the question before is not through yet.
        if state != TurnState::WaitingToStart
            || self.help.stops.contains_key(&id)
            || self.help.jobs.contains_key(&*owner)
            || self.help.unclear.contains_key(&*owner)
        {
            return None;
        }
        let help = c.p.terms.ids().help();
        if let Some(e) = help.entries().into_iter().find(|e| *e.owner == *owner) {
            let term = self.help.terms.get(&e.handle).copied().unwrap_or_default();
            if term.close || term.typing.is_some() {
                return None;
            }
            let folders = help_folders(&agent, c);
            let stale = agent_at.is_some_and(|at| at >= e.at);
            if stale || folders.iter().any(|f| !e.folders.contains(f)) {
                return self.help_close(&e, c);
            }
            let row = e.now(&c.p.terms)?;
            if !matches!(doing(agent_row(c.p, row)), Doing::Idle(_)) {
                return None;
            }
            return self.help_type(id, n, &e, term, c);
        }
        // Without a readable turn its tries can't be counted: no start.
        let tries = self.chats.turn(&self.cfg.data, id, n).ok()?.tries;
        // Both starts are used up, also when the service ended in them (R2.8).
        if tries >= 2 {
            self.help_end(id, n, NoAnswerReason::CouldNotStart);
            return None;
        }
        match self.help_place(&owner, c) {
            Place::Free => {}
            Place::Close(job) => return Some(job),
            Place::None => {
                self.help_live(id, n, true, None);
                return None;
            }
        }
        self.help_live(id, n, false, None);
        self.help_turn(id, n, |t| t.tries += 1);
        self.help_start(&owner, n, agent, c).or_else(|| {
            self.help_failed(id, n, NoAnswerReason::CouldNotStart);
            None
        })
    }

    /// Writes `sent`, then gives the text to type.
    fn help_type(
        &mut self,
        id: ChatId,
        n: u32,
        e: &HelpEntry,
        term: Term,
        c: &HelpCtx<'_>,
    ) -> Option<HelpJob> {
        let handle = help_handle(e, c)?;
        let data = self.cfg.data.clone();
        // A terminal that answered a question of this chat knows what came before.
        let entries = self.chats.entries(&data, id).ok()?;
        let turn = self.chats.turn(&data, id, n).ok()?;
        let known = entries.iter().any(|x| {
            matches!(x, EntryFile::Turn(t) if t.n < n
                && t.sent.as_ref().is_some_and(|s| s.at >= e.at))
        });
        let mut earlier = Vec::new();
        for x in entries.iter().rev().filter(|_| !known) {
            let EntryFile::Turn(t) = x else { continue };
            if t.n >= n {
                continue;
            }
            if let Some(a) = &t.answer {
                earlier.push(("Help", &*a.text));
            }
            earlier.extend(t.notes.iter().rev().map(|x| ("Help", &*x.text)));
            earlier.push(("Person", &*t.question.text));
        }
        let text = typed_text(id, n, &turn.question.text, earlier.into_iter());
        let at = self.cfg.clock.now();
        let sent = SentFile {
            at,
            handle,
            boot: c.boot.into(),
        };
        let written = self.update_turn(id, n, |t| {
            if term.attempt != Some(n) {
                t.tries += 1;
            }
            t.state = TurnState::Working;
            t.sent = Some(sent);
        });
        if written.is_err() {
            // Without `sent` on disk nothing is typed.
            self.help_turn(id, n, |t| t.tries += u32::from(term.attempt != Some(n)));
            self.help_failed(id, n, NoAnswerReason::CouldNotStart);
            return None;
        }
        let t = self.help.terms.entry(e.handle).or_default();
        (t.typing, t.attempt, t.begin, t.idle_since) = (Some(n), Some(n), None, None);
        Some(HelpJob::Type {
            chat: id,
            n,
            handle,
            text,
        })
    }

    /// Marks the start on disk, then gives the job. `None`: the mark could not be written.
    /// `n`: the question, or the run of setup.
    fn help_start(
        &mut self,
        owner: &str,
        n: u32,
        agent: RoleAgent,
        c: &HelpCtx<'_>,
    ) -> Option<HelpJob> {
        let rows = c.p.snap.terminals.rows.iter();
        let mark = Starting {
            owner: owner.into(),
            before: rows.filter_map(|r| Handle::new(&r.handle)).collect(),
            at: self.cfg.clock.now(),
        };
        if !c.p.terms.ids().help().mark(mark) {
            return None;
        }
        let folders = help_folders(&agent, c);
        let of = StartOf {
            n,
            agent,
            folders: folders.clone(),
        };
        self.help.jobs.insert(owner.into(), of);
        Some(HelpJob::Start {
            owner: owner.into(),
            agent,
            folders,
        })
    }

    /// A place for one more terminal. The one idle longest makes room (R2.7).
    fn help_place(&mut self, owner: &str, c: &HelpCtx<'_>) -> Place {
        let help = c.p.terms.ids().help();
        let (mut entries, marks) = (help.entries(), help.starting());
        entries.retain(|e| *e.owner != *UNKNOWN);
        if marks.iter().any(|m| *m.owner == *owner) {
            return Place::None;
        }
        if entries.len() + marks.len() < MAX_TERMINALS {
            return Place::Free;
        }
        // One that closes now makes room soon.
        let term = |e: &HelpEntry| self.help.terms.get(&e.handle).copied().unwrap_or_default();
        if entries.iter().any(|e| term(e).close) {
            return Place::None;
        }
        let idle = entries
            .iter()
            .filter_map(|e| Some((self.help_idle(e)?, e)))
            .min_by_key(|(at, _)| *at);
        match idle {
            Some((_, e)) => self.help_close(e, c).map_or(Place::None, Place::Close),
            None => Place::None,
        }
    }

    /// Terminals of another boot are gone, and with them every question typed into one (R14.4).
    fn help_booted(&mut self, c: &HelpCtx<'_>) {
        let help = c.p.terms.ids().help();
        let gone = help.booted(c.boot);
        for e in &gone {
            if *e.owner == *SETUP && self.help.setup.runs() {
                self.help_setup_failed("The computer was restarted.");
            }
        }
        if !gone.is_empty() {
            help.save();
        }
        if self.help.swept {
            return;
        }
        for id in self.chats.waiting() {
            let Some((n, _)) = self.chats.get(id).and_then(|x| x.newest()) else {
                continue;
            };
            let Ok(t) = self.chats.turn(&self.cfg.data, id, n) else {
                continue;
            };
            let owner = id.to_string();
            match &t.sent {
                Some(s) if *s.boot != *c.boot => {
                    self.help_end(id, n, NoAnswerReason::ComputerRestarted);
                }
                None if t.wait.is_some() && gone.iter().any(|e| *e.owner == *owner) => {
                    self.help_state(id, n, TurnState::WaitingToStart, None);
                }
                _ => {}
            }
        }
    }

    fn help_done(&mut self, done: HelpResult, c: &HelpCtx<'_>) {
        let help = c.p.terms.ids().help();
        let now = self.cfg.clock.mono_ms();
        match done {
            HelpResult::Setup(result) => {
                // Another setup runs by now: it makes the folder for its own agent.
                let of = self.help.jobs.remove(SETUP);
                if of.is_none_or(|of| of.n != self.help.run) {
                    return;
                }
                match result {
                    Ok(repo) => {
                        self.help.folder = true;
                        self.help.setup.repo = Some(repo);
                        self.help_store();
                    }
                    Err(reason) => self.help_setup_failed(&reason),
                }
            }
            HelpResult::Started { owner, result } => {
                let Some(of) = self.help.jobs.remove(&owner) else {
                    return;
                };
                // A handle of another shape could not be read back from the chat's file.
                let shaped = |h: Handle| parse_handle(h.as_str()).map_err(|_| StartFail::Unclear);
                match result.and_then(shaped) {
                    Ok(handle) => {
                        // The time of the mark: a change of agent since then is newer.
                        let at = help
                            .starting()
                            .iter()
                            .find(|m| m.owner == owner)
                            .map(|m| m.at);
                        help.unmark(&owner);
                        // The terminal of a setup that is over is closed.
                        let over =
                            *owner == *SETUP && (of.n != self.help.run || !self.help.setup.runs());
                        let saved = help.open(
                            HelpEntry {
                                owner: if over { RETIRED.into() } else { owner.clone() },
                                handle,
                                later: Vec::new(),
                                incarnation: None,
                                pane: None,
                                procs: Vec::new(),
                                folders: of.folders.clone(),
                                boot: c.boot.into(),
                                at: at.unwrap_or_else(|| self.cfg.clock.now()),
                            },
                            now,
                        );
                        let term = Term {
                            new: true,
                            attempt: Some(of.n),
                            close: !saved,
                            ..Term::default()
                        };
                        self.help.terms.insert(handle, term);
                        if !saved {
                            self.help_start_failed(&owner, &of, StartFail::Failed, true);
                        }
                    }
                    Err(StartFail::Unclear) => {
                        self.help.unclear.insert(owner, (now, of));
                    }
                    Err(f) => {
                        help.unmark(&owner);
                        help.save();
                        self.help_start_failed(&owner, &of, f, false);
                    }
                }
            }
            HelpResult::Typed { chat, n, result } => {
                // Only the terminal it was typed into: the chat may have another one by now.
                let typed = |e: &HelpEntry| {
                    let t = self.help.terms.get(&e.handle);
                    t.is_some_and(|t| t.typing == Some(n))
                };
                let entry = help_entry(help, chat).filter(typed);
                if let Some(e) = &entry {
                    let t = self.help.terms.entry(e.handle).or_default();
                    t.typing = None;
                    t.begin = Some(TwoReads::since(now));
                }
                // Stopped or answered meanwhile: nothing of it changes.
                let newest = self.chats.get(chat).and_then(|x| x.newest());
                if result != Typed::Failed || newest != Some((n, TurnState::Working)) {
                    return;
                }
                if let Some(e) = &entry {
                    let t = self.help.terms.entry(e.handle).or_default();
                    (t.attempt, t.begin) = (None, None);
                }
                self.help_turn(chat, n, |t| {
                    (t.state, t.sent) = (TurnState::WaitingToStart, None);
                });
                self.help_failed(chat, n, NoAnswerReason::CouldNotStart);
            }
            HelpResult::Escaped { handle } => {
                // Two entries may name one handle: only one of them waits for this.
                for e in help.entries() {
                    if e.names(handle.as_str())
                        && let Ok(id) = ChatId::parse(&e.owner)
                        && let Some(s) = self.help.stops.get_mut(&id)
                        && matches!(s, Stop::Pressing)
                    {
                        *s = Stop::Pressed(TwoReads::since(now));
                    }
                }
            }
            HelpResult::Closed { handle, ok } => {
                let entries = help.entries();
                let asked = |e: &&HelpEntry| {
                    let t = self.help.terms.get(&e.handle);
                    e.names(handle.as_str()) && t.is_some_and(|t| t.closing == Some(u64::MAX))
                };
                let Some(e) = entries.iter().find(asked) else {
                    return;
                };
                if ok {
                    help.drop_entry(e.handle);
                    help.save();
                    self.help_gone(e, c);
                } else if let Some(t) = self.help.terms.get_mut(&e.handle) {
                    t.closing = Some(now);
                }
            }
        }
    }

    /// The first complete list after a start of the service, and the one after an unclear start:
    /// what a start left in the help folder without an entry is recorded, to be closed (R14.6). The
    /// mark of the start is the proof: without one, a terminal there is the person's. The
    /// terminals, the worktrees and the agents must all be read since then.
    fn help_sweep(&mut self, c: &HelpCtx<'_>) {
        let Some(at) = all_read(c.p) else {
            return;
        };
        let help = c.p.terms.ids().help();
        let first = !self.help.swept;
        let over: Vec<Box<str>> = self
            .help
            .unclear
            .iter()
            .filter(|(_, (t, _))| at > *t)
            .map(|(o, _)| o.clone())
            .collect();
        // An agent may show only after the first read: a damaged list takes a second, later one.
        let second = help.damaged() && self.help.first_read.is_some_and(|t| at > t);
        if !first && !second && over.is_empty() {
            return;
        }
        let marks = help.starting();
        // The terminal of a start under way is listed before its result is known.
        let pending = |m: &Starting| {
            self.help.jobs.contains_key(&m.owner) || second && !over.contains(&m.owner)
        };
        if marks.iter().any(pending) {
            return;
        }
        // An Orca that just started shows nothing at first; the second such read counts.
        let snap = &c.p.snap;
        let none = snap.terminals.rows.is_empty() || snap.worktrees.rows.is_empty();
        let due = !marks.is_empty() || help.damaged() || !help.entries().is_empty();
        let empty = self.help.empty.get_or_insert_with(|| TwoReads::since(0));
        if none && due && !empty.saw(at) {
            return;
        }
        self.help.empty = None;
        self.help.swept = true;
        let looked = |m: &&Starting| first || over.contains(&m.owner);
        // Each mark is proof on its own: a later one lists what an earlier start left.
        let left = |h: &Handle| marks.iter().filter(looked).any(|m| !m.before.contains(h));
        // The marks are lost with a damaged list: its terminals count as Help, none is closed.
        let damaged = help.damaged();
        let mut unknown = 0;
        for (h, agent) in in_folder(c) {
            if help.has(h.as_str(), &c.p.terms) {
                continue;
            }
            let owner = if left(&h) {
                ORPHAN
            } else if damaged && agent {
                unknown += 1;
                UNKNOWN
            } else {
                continue;
            };
            help.open(
                HelpEntry {
                    owner: owner.into(),
                    handle: h,
                    later: Vec::new(),
                    incarnation: None,
                    pane: None,
                    procs: Vec::new(),
                    folders: Vec::new(),
                    boot: c.boot.into(),
                    at: self.cfg.clock.now(),
                },
                0,
            );
        }
        if unknown > 0 {
            eprintln!("pernixd: help terminals: {unknown} without a record stay open as Help");
        }
        for m in marks.iter().filter(looked) {
            help.unmark(&m.owner);
        }
        if second {
            help.repaired();
        } else if damaged {
            self.help.first_read.get_or_insert(at);
        }
        help.save();
        for owner in over {
            if let Some((_, of)) = self.help.unclear.remove(&owner) {
                self.help_start_failed(&owner, &of, StartFail::Failed, false);
            }
        }
        let open = help.entries().iter().any(|e| *e.owner == *SETUP);
        if first && self.help.setup.runs() && !open {
            if self.help.setup.tries >= 2 {
                self.help_setup_failed("The agent could not be started.");
            } else {
                self.help.setup.state = HelpState::Starting;
                self.help_store();
            }
        }
    }

    /// What the newest view says about one terminal and its turn.
    fn help_look(&mut self, e: &HelpEntry, c: &HelpCtx<'_>) {
        let help = c.p.terms.ids().help();
        let now = self.cfg.clock.mono_ms();
        let Some(row) = e.now(&c.p.terms).filter(|_| e.listed(c.p)) else {
            // Two newer lists without it. An empty list can be one of an Orca that just started.
            let Some(at) = read_at(c.p, Sections::TERMINALS).filter(|_| complete(c.p)) else {
                return;
            };
            let t = self.help.terms.entry(e.handle).or_default();
            if t.missing
                .get_or_insert_with(|| TwoReads::since(now))
                .saw(at)
            {
                help.drop_entry(e.handle);
                help.save();
                self.help_gone(e, c);
            }
            return;
        };
        let agent = agent_row(c.p, row);
        let does = doing(agent);
        let handle = help_handle(e, c).unwrap_or(e.handle);
        let agents_at = read_at(c.p, Sections::AGENTS).unwrap_or(0);
        let chat = ChatId::parse(&e.owner).ok();
        let running = match chat {
            Some(id) => self.chats.get(id).is_some_and(|x| x.running()),
            None => true,
        };
        let ours = chat.is_some() || *e.owner == *SETUP && self.help.setup.runs();
        let whole = !c.p.snap.agents.partial.is_some_and(|x| x.cut());
        let t = self.help.terms.entry(e.handle).or_default();
        t.missing = None;
        // The first look at a terminal from before this start of the service. Its agent may not be
        // shown yet, as after a restart of Orca: it counts once it was seen.
        let old = !t.new && t.handle.is_none();
        if t.handle.is_some_and(|h| h != handle) {
            // Orca restarted: it may not show the agent again at once.
            (t.agent, t.new, t.left) = (false, false, None);
        }
        if agents_at > 0 {
            t.handle = Some(handle);
        }
        if agent.is_some() {
            (t.agent, t.left) = (true, None);
        }
        t.agent |= *e.owner == *ORPHAN && row.agent_identity.is_some();
        // The agent ended and left its terminal open at a shell.
        let ended = agent.is_none()
            && t.agent
            && ours
            && whole
            && !t.close
            && t.left
                .get_or_insert_with(|| TwoReads::since(now))
                .saw(agents_at);
        t.close |= ended;
        if running {
            t.idle_since = None;
        } else {
            t.idle_since.get_or_insert(now);
            (t.attempt, t.begin, t.worked) = (None, None, None);
        }
        if ended {
            match chat {
                None => self.help_setup_closed(),
                Some(id) if running => {
                    if let Some((n, _)) = self.chats.get(id).and_then(|x| x.newest()) {
                        self.help_end(id, n, NoAnswerReason::Ended);
                    }
                }
                Some(_) => {}
            }
            return;
        }
        let Some(id) = chat else {
            if *e.owner == *SETUP && self.help.setup.runs() {
                self.help_setup_look(does, handle);
            }
            return;
        };
        if let Some(Stop::Pressed(reads)) = self.help.stops.get_mut(&id) {
            let busy = matches!(does, Doing::Works | Doing::Asks(_));
            match (reads.saw(agents_at), busy) {
                (true, true) => {
                    self.help.stops.insert(id, Stop::Close);
                }
                (true, false) => {
                    self.help.stops.remove(&id);
                }
                (false, _) => {}
            }
            return;
        }
        if self.help.stops.contains_key(&id) {
            return;
        }
        let Some((n, state)) = self.chats.get(id).and_then(|x| x.newest()) else {
            return;
        };
        if old && state == TurnState::Stopped && does == Doing::Works {
            // The service ended between the stop and its Escape. Later work is the person's.
            self.help.stops.insert(id, Stop::Escape);
        }
        if !running {
            return;
        }
        let Ok(turn) = self.chats.turn(&self.cfg.data, id, n) else {
            return;
        };
        if turn.sent.is_some() && matches!(does, Doing::Works | Doing::Asks(_)) {
            self.help.terms.entry(e.handle).or_default().worked = Some(n);
        }
        let worked = self.help.terms.get(&e.handle).and_then(|t| t.worked) == Some(n);
        if let Doing::Asks(kind) = does {
            self.help_live(id, n, false, Some(handle));
            self.help_state(id, n, TurnState::WaitingAtComputer, Some(kind));
            return;
        }
        let Some(sent) = turn.sent else {
            if does != Doing::Nothing {
                self.help_state(id, n, TurnState::WaitingToStart, None);
            }
            return;
        };
        match does {
            Doing::Works => {
                if let Some(t) = self.help.terms.get_mut(&e.handle) {
                    t.begin = None;
                }
                self.help_state(id, n, TurnState::Working, None);
            }
            // Seen busy with the question, or idle since a time after `sent`: its turn is over.
            Doing::Idle(since) if worked || since.is_some_and(|at| at > sent.at) => {
                let text = agent.and_then(|a| a.last_assistant_message.as_deref());
                self.help_last_message(id, n, text.unwrap_or("").trim());
            }
            Doing::Idle(_) => {
                let t = self.help.terms.entry(e.handle).or_default();
                let over = t.typing.is_none()
                    && t.begin
                        .get_or_insert_with(|| TwoReads::since(now))
                        .saw(agents_at);
                if over {
                    self.help_end(id, n, NoAnswerReason::CouldNotStart);
                }
            }
            Doing::Nothing | Doing::Asks(_) => {}
        }
    }

    fn help_setup_look(&mut self, does: Doing, handle: Handle) {
        self.help.terminal = Some(handle);
        match does {
            Doing::Asks(kind) => {
                self.help.wait = Some(kind);
                if self.help.setup.state != HelpState::Waiting {
                    self.help.setup.state = HelpState::Waiting;
                    self.help_store();
                }
            }
            // Setup is over: its terminal is closed as one that nobody needs.
            Doing::Idle(_) => {
                self.help.setup.state = HelpState::Ready;
                self.help.retired = true;
                self.help.wait = None;
                self.help_store();
            }
            Doing::Works | Doing::Nothing => {}
        }
        if self.help.unsaved {
            self.help_store();
        }
    }

    /// A terminal is gone: closed by the service, by the person, or ended.
    fn help_gone(&mut self, e: &HelpEntry, c: &HelpCtx<'_>) {
        let term = self.help.terms.remove(&e.handle).unwrap_or_default();
        let Ok(id) = ChatId::parse(&e.owner) else {
            if *e.owner == *SETUP && self.help.setup.runs() && !term.close {
                self.help_setup_closed();
            }
            return;
        };
        self.help.stops.remove(&id);
        let Some((n, state)) = self.chats.get(id).and_then(|x| x.newest()) else {
            return;
        };
        if !crate::chats::running(state) {
            return;
        }
        let Ok(turn) = self.chats.turn(&self.cfg.data, id, n) else {
            return;
        };
        // Closed for a new one, or from before this start of the service: the question, not typed
        // yet, goes into the next terminal.
        let unsent = turn.sent.is_none() && state == TurnState::WaitingToStart;
        if unsent && (term.close || !term.new) {
            return;
        }
        let reason = match turn.sent {
            Some(s) if *s.boot != *c.boot => NoAnswerReason::ComputerRestarted,
            _ if term.left.is_some() || term.new && !term.agent => NoAnswerReason::Ended,
            _ => NoAnswerReason::TerminalClosed,
        };
        self.help_end(id, n, reason);
    }

    /// The start `of` for `owner` failed. `over`: it is not tried again. What it was for may be over:
    /// then nothing changes.
    fn help_start_failed(&mut self, owner: &str, of: &StartOf, f: StartFail, over: bool) {
        let Ok(id) = ChatId::parse(owner) else {
            if of.n != self.help.run || !self.help.setup.runs() {
                return;
            }
            let reason = match f {
                StartFail::Missing => "The agent is not installed.",
                StartFail::SignedOut => "The agent is not signed in.",
                StartFail::Unreachable => "Pernix can't reach Orca.",
                StartFail::Folder => "Orca doesn't know the folder of Help.",
                StartFail::Failed | StartFail::Unclear => "The agent could not be started.",
            };
            let again = matches!(f, StartFail::Failed | StartFail::Unreachable);
            if over || !again || self.help.setup.tries >= 2 {
                self.help_setup_failed(reason);
            }
            return;
        };
        let Some(chat) = self.chats.get(id) else {
            return;
        };
        let n = of.n;
        if chat.newest() != Some((n, TurnState::WaitingToStart))
            || chat.file().agent.agent != of.agent.agent
        {
            return;
        }
        match f {
            StartFail::Missing => self.help_end(id, n, NoAnswerReason::AgentMissing),
            StartFail::SignedOut => self.help_end(id, n, NoAnswerReason::NotSignedIn),
            StartFail::Folder => {
                // A setup that runs makes the folder itself.
                if !self.help.setup.runs() {
                    self.help_setup_failed("Orca doesn't know the folder of Help.");
                }
                self.help_end(id, n, NoAnswerReason::HelpNotReady);
            }
            StartFail::Unreachable => self.help_failed(id, n, NoAnswerReason::OrcaUnreachable),
            _ if over => self.help_end(id, n, NoAnswerReason::CouldNotStart),
            _ => self.help_failed(id, n, NoAnswerReason::CouldNotStart),
        }
    }

    /// An attempt failed for sure: the second one ends the turn (R2.8).
    fn help_failed(&mut self, id: ChatId, n: u32, reason: NoAnswerReason) {
        let turn = self.chats.turn(&self.cfg.data, id, n);
        if turn.is_ok_and(|t| t.tries >= 2) {
            self.help_end(id, n, reason);
        }
    }

    fn help_setup_closed(&mut self) {
        let name = self.help.view().agent;
        let name = name
            .as_ref()
            .map_or("The agent", |a| agent_name(a.as_str()));
        self.help_setup_failed(&format!("{name} was closed before it was ready."));
    }

    /// Setup ends without a ready agent; its terminal, if any, is closed.
    fn help_setup_failed(&mut self, reason: &str) {
        let f = &mut self.help.setup;
        (f.state, f.reason) = (HelpState::NotSetUp, Some(reason.into()));
        (self.help.wait, self.help.terminal) = (None, None);
        self.help.retired = true;
        self.help_store();
    }

    /// Writes the state of setup. A failure leaves it in memory for the next change.
    fn help_store(&mut self) {
        let done = self.help.setup.save(&self.cfg.data);
        if let Err(e) = &done
            && !self.help.unsaved
        {
            eprintln!("pernixd: help setup: {e}");
        }
        self.help.unsaved = done.is_err();
    }

    /// No answer: the sentence for the person follows `reason`.
    fn help_end(&mut self, id: ChatId, n: u32, reason: NoAnswerReason) {
        let agent = self.chats.get(id).map(|x| x.file().agent.agent);
        let agent = agent.as_ref().map_or("", |a| a.as_str());
        let detail = no_answer_text(agent, reason);
        self.help_turn(id, n, |t| {
            (t.state, t.wait) = (TurnState::NoAnswer, None);
            (t.reason, t.detail) = (Some(reason), Some(detail));
        });
        // It could not start here, so the next question gets a new terminal.
        if reason == NoAnswerReason::CouldNotStart {
            self.help.stops.insert(id, Stop::Close);
        }
    }

    /// The agent is idle and sent no answer: its last message is the answer (R9.3, R9.4).
    fn help_last_message(&mut self, id: ChatId, n: u32, text: &str) {
        if text.is_empty() {
            return self.help_end(id, n, NoAnswerReason::NoText);
        }
        let Some(agent) = self.chats.get(id).map(|x| x.file().agent) else {
            return;
        };
        let cut = text.chars().count() >= ORCA_MESSAGE_MAX;
        let answer = ChatAnswer {
            by: Author::Help,
            agent,
            at: self.cfg.clock.now(),
            text: text.into(),
            html: "".into(),
            taken: Some(if cut {
                Taken::LastMessageCut
            } else {
                Taken::LastMessage
            }),
            sources: Vec::new(),
            items: Vec::new(),
        };
        self.help_turn(id, n, |t| {
            (t.state, t.wait, t.detail) = (TurnState::Answered, None, None);
            t.answer = Some(answer);
        });
    }

    /// Moves a running turn when its state or wait is another one.
    fn help_state(&mut self, id: ChatId, n: u32, state: TurnState, wait: Option<wire::WaitKind>) {
        let Ok(old) = self.chats.turn(&self.cfg.data, id, n) else {
            return;
        };
        if (old.state, old.wait) == (state, wait) {
            return;
        }
        let agent = self.chats.get(id).map(|x| x.file().agent.agent);
        let agent = agent.as_ref().map_or("", |a| a.as_str());
        let detail = wait.map(|k| wait_text(agent, k));
        self.help_turn(id, n, |t| {
            (t.state, t.wait, t.detail) = (state, wait, detail);
        });
    }

    /// Notes what only memory knows of a turn; a change is an event.
    fn help_live(&mut self, id: ChatId, n: u32, queued: bool, terminal: Option<Handle>) {
        if self.chats.set_live(id, queued, terminal) {
            self.chat_turn_event(id, n);
        }
    }

    /// Changes a running turn. Unlike a change by a person, a failed write doesn't undo it: memory
    /// keeps it until `store_held_turns` or the next change writes it (design "Error handling").
    fn help_turn(&mut self, id: ChatId, n: u32, change: impl FnOnce(&mut TurnFile)) {
        let Ok(mut turn) = self.chats.turn(&self.cfg.data, id, n) else {
            return;
        };
        let now = self.cfg.clock.now();
        change(&mut turn);
        turn.changed_at = Some(now);
        let e = EntryFile::Turn(Box::new(turn.clone()));
        if let Err(e) = self.chats.write_entry(&self.cfg.data, id, n, &e, None, now) {
            eprintln!("pernixd: chats: {e}");
            self.chats.hold(id, turn, now);
        }
        self.chat_turn_event(id, n);
    }

    fn chat_turn_event(&mut self, id: ChatId, n: u32) {
        self.log.chat(&ChatEvent {
            chat: id,
            change: ChatChange::Turn,
            entry: Some(n),
        });
    }
}

/// Whether one more help terminal may open.
enum Place {
    Free,
    /// After this close.
    Close(HelpJob),
    None,
}

/// The handle Orca knows the terminal by now; `None` while no row is its own.
fn help_handle(e: &HelpEntry, c: &HelpCtx<'_>) -> Option<Handle> {
    parse_handle(&e.now(&c.p.terms)?.handle).ok()
}

fn help_entry(help: &crate::help::Help, id: ChatId) -> Option<HelpEntry> {
    let owner = id.to_string();
    help.entries().into_iter().find(|e| *e.owner == *owner)
}

/// The folders Antigravity must be told at its start: every repo Orca knows (R4.2).
fn help_folders(agent: &RoleAgent, c: &HelpCtx<'_>) -> Vec<PathBuf> {
    if agent.agent.as_str() != "antigravity" {
        return Vec::new();
    }
    let help = crate::help::spellings(c.folder);
    let repos = c.p.snap.repos.rows.iter();
    repos
        .map(|r| PathBuf::from(&*r.path))
        .filter(|p| !help.contains(p))
        .collect()
}

impl Core {
    /// A first question queues its title run and wakes the title lane (section 8). The answer
    /// does not wait for it.
    fn queue_title(&mut self, id: ChatId, text: &str) {
        self.chats.queue_title(crate::chats::TitleJob {
            chat: id,
            first: crate::chats::first_words(text),
            question: text.into(),
        });
        self.title_wake.notify_one();
    }
}

/// The head a question writes: the first question makes the title (R8.5), and a question to an
/// archived chat takes the archiving back (R7.6). `None` when the head stays as it is.
fn turn_head(file: &ChatFile, text: &str, now: Millis) -> Option<ChatFile> {
    let untitled = file.title.is_empty();
    if !untitled && file.archived_at.is_none() {
        return None;
    }
    Some(ChatFile {
        archived_at: None,
        title: if untitled {
            crate::chats::first_words(text)
        } else {
            file.title.clone()
        },
        title_by: if untitled {
            "first-words".into()
        } else {
            file.title_by.clone()
        },
        changed_at: Some(now),
        ..file.clone()
    })
}

/// The fingerprint of a request: its kind and its JSON (see `chats::fingerprint`).
fn chat_fp(kind: &str, json: serde_json::Result<String>) -> Box<str> {
    crate::chats::fingerprint(kind, &json.unwrap_or_default())
}

/// Only the person writes chats; Help and its workers get `read-only` (R6, R7.5).
fn chat_human(actor: &Actor) -> Result<(), CoreError> {
    match actor {
        Actor::Human => Ok(()),
        _ => Err(refuse_chat(ChatRefusal::ReadOnly)),
    }
}

fn refuse_chat(code: ChatRefusal) -> CoreError {
    CoreError::Rule(RuleError::Chat(Box::new(code)))
}

fn chat_text_error(e: TextError) -> CoreError {
    CoreError::Rule(RuleError::Text(e))
}

/// A failed chat file write or read: logged, and `unavailable` to the caller (R1.6).
fn chat_io_error(e: &std::io::Error) -> CoreError {
    eprintln!("pernixd: chats: {e}");
    CoreError::Unavailable("chats")
}

/// The Help chats agents the gate lets through (R12.3): `HELP_CHAT_AGENTS` without Codex while
/// `codex_gate()` refuses it.
fn help_chat_agents() -> Vec<&'static str> {
    HELP_CHAT_AGENTS
        .into_iter()
        .filter(|a| *a != "codex" || pernix_rules::help::codex_gate().is_ok())
        .collect()
}

/// A Help chats entry refused for its agent, with the gate's or the list's reason.
fn help_chat_agent_refusal(reason: &str) -> CoreError {
    CoreError::Rule(RuleError::Chat(Box::new(ChatRefusal::AgentUnusable {
        reason: reason.into(),
    })))
}

/// The two agent settings that share one code path: `aiHelp` (Form help) and `helpChats`.
#[derive(Clone, Copy)]
enum HelpSetting {
    FormHelp,
    HelpChats,
}

impl HelpSetting {
    fn key(self) -> &'static str {
        match self {
            Self::FormHelp => "aiHelp",
            Self::HelpChats => "helpChats",
        }
    }

    fn builtin(self) -> RoleAgent {
        match self {
            Self::FormHelp => RoleAgent::ai_help_builtin(),
            Self::HelpChats => RoleAgent::builtin(),
        }
    }
}

#[cfg(test)]
mod tests {
    /// API-1 (review round 1): the header reason is cut to 200 chars at a char boundary, then
    /// "...", control chars become spaces; a short reason and none stay whole.
    #[test]
    fn paused_line_cuts_long_reason() {
        let long = format!("Grün\nstop {}", "x".repeat(4096));
        let want = format!("Grün stop {}", "x".repeat(190));
        assert_eq!(
            &*super::paused_line("proj", Some(&long)),
            format!("Agents are paused in proj: {want}.... Wait for resume.")
        );
        assert_eq!(
            &*super::paused_line("proj", Some("Orca Restart")),
            "Agents are paused in proj: Orca Restart. Wait for resume."
        );
        assert_eq!(
            &*super::paused_line("proj", None),
            "Agents are paused in proj. Wait for resume."
        );
    }

    #[test]
    fn owner_login_needs_exactly_one_match() {
        let own = |l: &[&str]| l.iter().map(|&s| s.into()).collect::<Vec<Box<str>>>();
        let key = "github.com/Alice/r";
        assert_eq!(
            super::owner_login(&own(&["alice", "bob"]), key),
            Some("alice")
        );
        assert_eq!(super::owner_login(&own(&["bob"]), key), None);
        assert_eq!(super::owner_login(&own(&["alice", "ALICE"]), key), None);
        assert_eq!(
            super::owner_login(&own(&["alice"]), "gitlab.com/alice/r"),
            None
        );
    }
}
