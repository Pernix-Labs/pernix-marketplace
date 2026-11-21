//! `Core`: open repos, the index, derived data, event log, logins, config. Every write =
//! verify actor -> channel table -> load -> rules -> save -> index -> events (design "Overview").
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use pernix_model::wire::{BoardQuery, Staged};
use pernix_model::{
    Actor, AttachmentId, Channel, Command, CreateItem, IdemKey, ItemId, MediaType, Millis,
    RuleError,
};
use pernix_store::{
    Due, FetchJob, FetchResult, GitEnv, Index, PushJob, PushResult, Repo, StoreError,
};

use crate::channels::ChannelNotAllowed;
use crate::clock::{Clock, Entropy};
use crate::derived::Derived;
use crate::events::EventLog;
use crate::logins::Logins;
use crate::roots::Root;
use crate::sched::{Flight, SlotIx};

/// The daemon data dir (`$HOME/.pernix`, `%USERPROFILE%\.pernix`); P8 may move it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataDir(pub PathBuf);

impl DataDir {
    /// `$HOME/.pernix` (`%USERPROFILE%\.pernix`).
    pub fn from_home() -> Option<DataDir> {
        todo!()
    }

    /// Creates the dir owner-only (0700; owner-only DACL on Windows).
    pub fn create(&self) -> std::io::Result<()> {
        todo!()
    }
}

/// Engine configuration; tests inject clock, entropy, git env and the Orca reader config.
pub struct Config {
    pub data: DataDir,
    /// Running cap per repo (default 2).
    pub cap: u16,
    /// `credential_filter` on (DE10).
    pub git: GitEnv,
    pub orca: pernix_orca::Config,
    /// `--orca-install-dir`.
    pub orca_install_dir: Option<PathBuf>,
    pub clock: Arc<dyn Clock>,
    pub entropy: Arc<dyn Entropy>,
}

/// Fixed-capacity ring, oldest dropped.
#[derive(Debug)]
pub struct Ring<T, const N: usize> {
    buf: std::collections::VecDeque<T>,
}

impl<T, const N: usize> Ring<T, N> {
    pub fn new() -> Self {
        todo!()
    }

    pub fn push(&mut self, v: T) {
        todo!()
    }

    pub fn last(&self) -> Option<&T> {
        todo!()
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
    pub path: PathBuf,
    pub state: RepoState,
    pub last: LastOps,
    pub reports: Ring<StoreError, 16>,
    pub flight: Flight,
}

/// Errors of the command and read paths; `pernix-api` maps them to `wire::Error`.
#[derive(Debug)]
pub enum CoreError {
    Rule(RuleError),
    Store(StoreError),
    ChannelNotAllowed(ChannelNotAllowed),
    /// Field name (`via`, `upload-expired`, ...).
    BadRequest(&'static str),
    NotFound(ItemId),
    /// Repo id of a route body that names no slot.
    NoRepo(Box<str>),
    Unavailable(&'static str),
}

pub struct Core {
    repos: Vec<Slot>,
    index: Index,
    derived: HashMap<ItemId, Derived>,
    /// Key of each item's `Created` event (DE3, R1.6).
    creates: HashMap<IdemKey, ItemId>,
    log: EventLog,
    logins: Logins,
    cfg: Config,
}

/// Renders markdown for views (`pernix-api` markdown cache); engine stays renderer-free.
pub type Render<'r> = &'r mut dyn FnMut(&str, ItemId) -> Arc<str>;

impl Core {
    /// Opens every root, scans the index and runs the warm pass (DE3). Open and scan errors land in slots.
    pub fn open(cfg: Config, roots: &[Root], boot: u64) -> Core {
        todo!()
    }

    /// Replaces the repo set after an Orca repos-section change: open/close slots, rescan, warm new items.
    pub fn set_roots(&mut self, roots: &[Root]) {
        todo!()
    }

    pub fn slots(&self) -> &[Slot] {
        todo!()
    }

    pub fn index(&self) -> &Index {
        todo!()
    }

    pub fn log(&self) -> &EventLog {
        todo!()
    }

    pub fn own_logins(&self) -> &[Box<str>] {
        todo!()
    }

    pub fn cfg(&self) -> &Config {
        todo!()
    }

    /// `verify_seals` after listeners are up (P3 NFR).
    pub fn verify_seals(&mut self) {
        todo!()
    }

    /// Writes `wire::Applied` JSON into `out`.
    pub fn command(
        &mut self,
        id: ItemId,
        cmd: Command,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        todo!()
    }

    /// `IdCollision` retried 4 times (R1.2); a known key replays (R1.6). Writes `wire::Applied` JSON.
    pub fn create(
        &mut self,
        cmd: CreateItem,
        key: IdemKey,
        actor: &Actor,
        channel: Channel,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<ItemId, CoreError> {
        todo!()
    }

    /// Writes `wire::Board` JSON from the index (R2.5, R2.6).
    pub fn board(&self, q: &BoardQuery, out: &mut Vec<u8>) -> Result<(), CoreError> {
        todo!()
    }

    /// Writes `wire::ItemView` JSON; notes filtered for `viewer` (R6.2).
    pub fn item(
        &mut self,
        id: ItemId,
        viewer: &Actor,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        todo!()
    }

    /// Writes `wire::Notes` JSON for one attachment version; drafts only to their author (R10.2).
    pub fn notes(
        &mut self,
        id: ItemId,
        at: AttachmentId,
        viewer: &Actor,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        todo!()
    }

    /// Stages upload bytes in the item's repo (R9.1, R9.2).
    pub fn stage(
        &mut self,
        id: ItemId,
        bytes: &[u8],
        media: &MediaType,
    ) -> Result<Staged, CoreError> {
        todo!()
    }

    /// Attachment bytes and media type (R9.6).
    pub fn attachment(&self, id: ItemId, at: AttachmentId) -> Result<(File, MediaType), CoreError> {
        todo!()
    }

    /// Binds an unbound clone to `login` (R6.7).
    pub fn bind_login(&mut self, repo: &str, login: &str) -> Result<(), CoreError> {
        todo!()
    }

    /// Replaces `<data>/logins` (R6.7).
    pub fn set_logins(&mut self, logins: &[Box<str>]) -> Result<(), CoreError> {
        todo!()
    }

    /// `Repo::set_push` (R6.3); returns the effective push state.
    pub fn set_push(&mut self, repo: &str, on: bool) -> Result<bool, CoreError> {
        todo!()
    }

    pub fn slot_ix(&self, repo: &str) -> Option<SlotIx> {
        todo!()
    }

    pub fn due(&self, ix: SlotIx) -> Option<Due> {
        todo!()
    }

    /// Marks the slot's fetch in flight.
    pub fn fetch_job(&mut self, ix: SlotIx) -> Option<FetchJob> {
        todo!()
    }

    /// Marks the slot's push in flight.
    pub fn push_job(&mut self, ix: SlotIx) -> Option<PushJob> {
        todo!()
    }

    /// `merge_fetched` -> index refresh -> derived + events (DE5) -> slot state.
    pub fn fold_fetch(&mut self, ix: SlotIx, r: FetchResult, now: Millis) {
        todo!()
    }

    /// `record_push` -> slot state.
    pub fn fold_push(&mut self, ix: SlotIx, r: PushResult, now: Millis) {
        todo!()
    }

    /// Commits every slot whose commit is due (all slots at shutdown with `force`).
    pub fn commit_due(&mut self, now: Millis, force: bool) {
        todo!()
    }

    /// Staging sweep of one slot, `older_than = now - 24 h` (R9.4).
    pub fn sweep(&mut self, ix: SlotIx, now: Millis) {
        todo!()
    }
}
