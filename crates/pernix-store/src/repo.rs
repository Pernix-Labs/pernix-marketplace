//! `Repo`: open, store lock, intents, recovery, foreign scan, save, commit, due times,
//! fetch/merge/push folding (R6-R13, D2, D3, D11, D15, D16).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use pernix_model::models;
use pernix_model::text::{ModelName, parse_machine_name};
use pernix_model::wire::{SealChanges, SealPathView};
use pernix_model::{
    AttachmentId, ConsultLine, ContentHash, ExpertAssignLine, GitSha, Item, ItemId, MachineName,
    MediaType, Millis, ProjectEvent, ProjectOp, SealCheck, StartBlockedLine, TextError, TextField,
};

use crate::attach::{self, io_err};
use crate::crash::{self, CrashPoint};
use crate::error::{Corruption, GitOp, StoreError};
use crate::frontmatter;
use crate::git::{Git, GitEnv};
use crate::item_io::{self, Machine, Persisted};
use crate::layout::{
    self, ATTACHMENT_DIR, ITEM_MD, ITEMS_DIR, QUARANTINE_DIR, QUARANTINE_MANIFEST, SEAL,
    TMP_PREFIX, item_dir, validate_login,
};
use crate::merge;
use crate::project;
use crate::quarantine::{self, Why};
use crate::rejoin;
use crate::remote::{
    FetchJob, FetchResult, ORIGIN, PushFail, PushJob, PushPolicy, PushResult, RemoteInfo,
    host_owner,
};
use crate::seal;
use crate::text::{TimeText, parse_status};
use crate::worktree::{self, BRANCH, Paths, REMOTE_BRANCH};

/// How to open one repo.
pub struct RepoOpts<'a> {
    /// Any path inside any worktree of the repo.
    pub path: &'a Path,
    /// Used only when `pernix.user` is unset (R7.2).
    pub login: Option<&'a str>,
    /// DC3; `pernix.user` is always added.
    pub own_logins: &'a [&'a str],
    pub policy: &'a dyn PushPolicy,
    /// Env overrides; tests inject scratch HOME etc.
    pub git: GitEnv,
    /// Test fault injection: abort at this point.
    #[doc(hidden)]
    pub crash_at: Option<CrashPoint>,
}

/// One opened repo; holds the store lock for its lifetime (D11).
#[derive(Debug)]
pub struct Repo {
    git: Git,
    paths: Paths,
    login: Box<str>,
    /// Validated, lowercased own logins; `login` included (R7.6).
    own: Vec<Box<str>>,
    /// `SchemaTooNew`: every write refused, reads served (R1.6).
    too_new: Option<StoreError>,
    crash: Option<CrashPoint>,
    /// Held for the lifetime; the OS drops it when the process dies (R8.4).
    lock: StoreLock,
    /// Tip of `refs/heads/pernix`.
    head: String,
    /// Index ≠ HEAD (D3).
    pending: bool,
    /// Items saved since the last commit, for the commit summary.
    dirty: Vec<ItemId>,
    due: Due,
    /// `origin` is configured (D15).
    origin: bool,
    /// Push policy verdict for the current `pernix.push` (D15); `false` without `origin`.
    push_ok: bool,
    /// Verdicts at open for `pernix.push` unset / true, so `set_push` applies at once.
    push_verdicts: [bool; 2],
    /// `pernix.bind` is `auto` (2026-12-05 ruling).
    auto: bool,
    /// Auto-bound and `pernix.push` unset: no push until a trigger (2026-12-05 ruling).
    held: bool,
    /// Last known tip of the remote data branch (`refs/remotes/origin/pernix`).
    remote_tip: Option<String>,
    /// Commits on the data branch not on `remote_tip`, recounted when either moves (R15.1).
    ahead: u32,
    /// What the store last wrote per item, with the login dir holding it (D6).
    persisted: HashMap<ItemId, (Box<str>, Persisted)>,
    buf: Vec<u8>,
    /// Scan reports not yet returned; drained into the next `Ok` outcome.
    reports: Vec<StoreError>,
    /// `pernix.machine`, written into every `item.md` write (DS11, F3a).
    machine: Machine,
    /// `pernix.machine` is set (valid or not), so `ensure_machine` leaves it alone.
    machine_set: bool,
    /// `pernix.machineBy=default`: Pernix's pick, not yet used by a write, so the uniqueness
    /// check may still replace it (2026-12-05 ruling O1).
    machine_open: bool,
    /// The remote tip `check_machine` last read, so an unmoved tip is not read again.
    checked_tip: Option<String>,
}

/// Attachment bytes staged by `Repo::stage`; feeds `NewAttachment`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub size: u64,
    pub hash: ContentHash,
    pub lines: Option<u32>,
}

/// When the caller should run each operation next (R9.1, R10.1, R11.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Due {
    pub commit: Option<Millis>,
    pub push: Option<Millis>,
    pub fetch: Millis,
}

/// Result of a commit, merge or push: changed items and reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub changed: Vec<ItemId>,
    pub reports: Vec<StoreError>,
}

/// What `Repo::begin` produced.
#[derive(Debug)]
pub enum Begin {
    /// Opened as `Repo::open` would; reports beside it.
    Open(Repo, Vec<StoreError>),
    /// Needs its first fetch: run `job` off the lock, then `finish`.
    Fetch(Opening),
}

/// A repo waiting for its first fetch; holds the store lock, so a second process still
/// gets `LockHeld` (fetch-off-core-lock C2).
#[derive(Debug)]
pub struct Opening {
    git: Git,
    paths: Paths,
    lock: StoreLock,
    prep: worktree::Prep,
    crash: Option<CrashPoint>,
    machine: Option<MachineName>,
    /// `pernix.machine` is set (valid or not), so `ensure_machine` leaves it alone.
    machine_set: bool,
}

impl Opening {
    /// Its store lock, still held, for a reopen of the same repo (`Repo::begin_held`).
    pub fn into_lock(self) -> StoreLock {
        self.lock
    }

    /// The first fetch, owned; runs on any thread.
    pub fn job(&self) -> FetchJob {
        FetchJob {
            git: self.git.clone(),
            dir: self.paths.main.clone(),
        }
    }

    /// Lowercased `pernix.user` (already written by `begin`).
    pub fn login(&self) -> &str {
        &self.prep.login
    }

    /// `pernix.machine` of this clone; `None` when unset or invalid (DS11).
    pub fn machine(&self) -> Option<MachineName> {
        self.machine
    }

    /// As `Repo::ensure_machine`, so a pending clone reports its default before the fold (R5.5).
    pub fn ensure_machine(&mut self, seed: [u8; 2]) -> Result<(), StoreError> {
        if self.machine_set {
            return Ok(());
        }
        let m = default_machine(seed)?;
        write_machine(&self.git, &self.paths.main, &m, BY_DEFAULT)?;
        (self.machine, self.machine_set) = (Some(m), true);
        Ok(())
    }

    /// Sets `pernix.machine`, as `Repo::set_machine` (R5.3).
    pub fn set_machine(&mut self, m: &MachineName) -> Result<(), StoreError> {
        write_machine(&self.git, &self.paths.main, m, BY_HUMAN)?;
        (self.machine, self.machine_set) = (Some(*m), true);
        Ok(())
    }

    /// Folds the first fetch with local git only: adopt or create, then the rest of `open`.
    /// Third field: the fetch error, if the fetch failed (R4.1); an `Err` carries it too (R4.4).
    #[allow(clippy::type_complexity)]
    pub fn finish(
        self,
        r: FetchResult,
        own_logins: &[&str],
        policy: &dyn PushPolicy,
        now: Millis,
    ) -> Result<(Repo, Vec<StoreError>, Option<StoreError>), (StoreError, Option<StoreError>)> {
        let (tip, fetch_err) = match r.0 {
            Ok(tip) => (tip, None),
            Err(e) => (None, Some(e)),
        };
        match self.finish_tip(tip, own_logins, policy, now) {
            Ok((mut repo, mut reports)) => {
                if let Err(e) = repo.check_machine() {
                    reports.push(e);
                }
                Ok((repo, reports, fetch_err))
            }
            Err(e) => Err((e, fetch_err)),
        }
    }

    fn finish_tip(
        self,
        tip: Option<String>,
        own_logins: &[&str],
        policy: &dyn PushPolicy,
        now: Millis,
    ) -> Result<(Repo, Vec<StoreError>), StoreError> {
        let own = own_logins_valid(own_logins)?;
        let Self {
            git,
            mut paths,
            lock,
            prep,
            crash,
            machine: _,
            machine_set: _,
        } = self;
        let boot = worktree::complete(&git, &mut paths, prep, tip, crash)?;
        Repo::assemble(git, paths, lock, boot, own, policy, crash, now)
    }
}

/// Validated, lowercased own logins (DC3).
fn own_logins_valid(logins: &[&str]) -> Result<Vec<Box<str>>, StoreError> {
    logins.iter().map(|l| validate_login(l)).collect()
}

const COMMIT_DELAY: i64 = 2_000;
const PUSH_DELAY: i64 = 60_000;
const FETCH_DELAY: i64 = 300_000;
/// Push attempts of one `sync` before `PushRaced` (R11.4).
const PUSH_TRIES: u8 = 3;

impl Repo {
    /// R6, R7, D16, in the D16 order. Runs the first fetch inline; the daemon uses `begin`.
    pub fn open(o: &RepoOpts<'_>, now: Millis) -> Result<(Self, Vec<StoreError>), StoreError> {
        match Self::begin(o, now)? {
            Begin::Open(repo, reports) => Ok((repo, reports)),
            Begin::Fetch(op) => {
                let r = op.job().run();
                let (repo, reports, _) = op
                    .finish(r, o.own_logins, o.policy, now)
                    .map_err(|(e, _)| e)?;
                Ok((repo, reports))
            }
        }
    }

    /// The refusals of `begin` and nothing else: writes nothing, so a new try leaves a repo that
    /// must stay closed as it is (it_432d0be173).
    pub fn check(o: &RepoOpts<'_>) -> Result<(), StoreError> {
        let git = Git::resolve(&o.git, None)?;
        let paths = worktree::locate(&git, o.path)?;
        worktree::prepare(&git, &paths, o.login).map(drop)
    }

    /// `open` up to the first fetch, local git only: an open repo, or an `Opening` whose
    /// `job` the caller runs off its lock (fetch-off-core-lock C2).
    pub fn begin(o: &RepoOpts<'_>, now: Millis) -> Result<Begin, StoreError> {
        Self::begin_held(o, None, now)
    }

    /// `begin` that keeps `held`, the store lock of this repo from an earlier open in this
    /// process, so the reopen never releases it (it_031bc6caa3).
    pub fn begin_held(
        o: &RepoOpts<'_>,
        held: Option<StoreLock>,
        now: Millis,
    ) -> Result<Begin, StoreError> {
        let probe = Git::resolve(&o.git, None)?;
        let mut paths = worktree::locate(&probe, o.path)?;
        let path = lock_path(&paths.common);
        let lock = match held.filter(|l| l.path == path) {
            Some(l) => l,
            None => take_lock(&paths.common, now)?,
        };
        let git = Git::resolve(&o.git, Some(&paths.common))?;
        let own = own_logins_valid(o.own_logins)?;
        let mut prep = worktree::prepare(&git, &paths, o.login)?;
        if !prep.needs_fetch() {
            let boot = worktree::complete(&git, &mut paths, prep, None, o.crash_at)?;
            let (repo, reports) =
                Self::assemble(git, paths, lock, boot, own, o.policy, o.crash_at, now)?;
            return Ok(Begin::Open(repo, reports));
        }
        if prep.config.user.is_none() {
            // The binding survives a restart before the fetch lands (R5.3, D2).
            let args = ["config", "--local", "pernix.user", &prep.login];
            git.run(GitOp::Config, &paths.main, &args)?;
            prep.config.user = Some(prep.login.clone());
        }
        // Invalid-value reports come from the fold's `assemble` read (R5.12).
        let (machine, machine_set) = read_machine(&git, &paths.main, &mut Vec::new())?;
        Ok(Begin::Fetch(Opening {
            git,
            paths,
            lock,
            prep,
            crash: o.crash_at,
            machine: machine.0,
            machine_set,
        }))
    }

    /// `open` after bootstrap (D16 order).
    #[allow(clippy::too_many_arguments)] // `open`'s locals at the split; a struct would only rename them
    fn assemble(
        mut git: Git,
        paths: Paths,
        lock: StoreLock,
        boot: worktree::Boot,
        mut own: Vec<Box<str>>,
        policy: &dyn PushPolicy,
        crash: Option<CrashPoint>,
        now: Millis,
    ) -> Result<(Self, Vec<StoreError>), StoreError> {
        intern_dictionaries(&paths.data);
        git.data_wt = paths
            .data_admin
            .as_ref()
            .and_then(|a| a.file_name())
            .map(Into::into);
        if !own.contains(&boot.login) {
            own.push(boot.login.clone());
        }
        let mut reports = boot.reports;
        reports.extend(worktree::mend_index(&git, &paths)?);
        let redo = merge::finish_intent(&git, &paths)?;
        let head = text(&git.run(GitOp::Bootstrap, &paths.data, &["rev-parse", BRANCH])?);
        let origin = boot.config.origin.is_some();
        let push_verdicts = if origin {
            // `get-url` applies `insteadOf` (D15).
            let url = text(&git.run(GitOp::Config, &paths.data, &["remote", "get-url", ORIGIN])?);
            let (host, owner) = host_owner(&url);
            [false, true].map(|push_flag| {
                policy.allows(&RemoteInfo {
                    url: &url,
                    host,
                    owner,
                    login: &boot.login,
                    push_flag,
                })
            })
        } else {
            [false; 2]
        };
        // `pernix.push=false` always wins; an automatic bind pushes only after a trigger
        // sets `pernix.push=true` (2026-12-05 ruling).
        let auto = boot.config.bind.as_deref() == Some("auto");
        let held = auto && !matches!(boot.config.push.as_deref(), Some("true" | "false"));
        let push_ok = match boot.config.push.as_deref() {
            Some("true") => push_verdicts[1],
            Some("false") => false,
            _ => !held && push_verdicts[0],
        };
        let remote_tip = if origin {
            rev(&git, &paths.data, REMOTE_BRANCH)?
        } else {
            None
        };
        let (machine, machine_set) = read_machine(&git, &paths.main, &mut reports)?;
        let machine_open = machine_set && read_machine_by(&git, &paths.main)? == BY_DEFAULT;
        let mut repo = Self {
            git,
            paths,
            login: boot.login,
            own,
            too_new: boot.too_new,
            crash,
            lock,
            head,
            pending: false,
            dirty: Vec::new(),
            due: Due {
                commit: None,
                push: None,
                fetch: now,
            },
            origin,
            push_ok,
            push_verdicts,
            auto,
            held,
            remote_tip,
            ahead: 0,
            persisted: HashMap::new(),
            buf: Vec::new(),
            reports: Vec::new(),
            machine,
            machine_set,
            machine_open,
            checked_tip: None,
        };
        repo.count_ahead();
        if repo.ahead > 0 {
            repo.push_soon(now); // commits left unpushed by a reopen or restart (R12.3)
        }
        // Same 24 h window as the engine's hourly sweep: reopening keeps fresh uploads (A5).
        let ttl = std::time::Duration::from_secs(24 * 3600);
        attach::sweep(&repo.staging(), SystemTime::now() - ttl)?;
        if let Err(e) = repo.finish_restore() {
            // Never leave an intent that fails every open; the scan then reports the dir Tampered.
            remove(&repo.intent())?;
            repo.reports.push(e);
        }
        // Save intent completion, `.~px*` cleanup and foreign scan share one `status`.
        repo.scan(now)?;
        if let Some(new) = redo {
            // Hand edits are quarantined now; land the interrupted merge (review 2 F1).
            let mut out = repo.merge_in(&new, now)?;
            repo.reports.append(&mut out.reports);
        }
        reports.append(&mut repo.reports);
        let diff = repo.git.run(
            GitOp::Bootstrap,
            &repo.paths.data,
            &["diff-index", "--cached", "--name-only", "-z", "HEAD"],
        )?;
        if !diff.is_empty() {
            repo.pending = true;
            repo.due.commit = Some(now);
        }
        Ok((repo, reports))
    }

    pub fn login(&self) -> &str {
        &self.login
    }

    /// `pernix.machine` of this clone; `None` when unset or invalid (DS11).
    pub fn machine(&self) -> Option<MachineName> {
        self.machine.0
    }

    /// Writes the default `<os>-<4 hex>` name from `seed` when `pernix.machine` is unset
    /// (R5.5), then checks it against the local copy of the remote data branch. Never reads
    /// hostname, user name or home path.
    pub fn ensure_machine(&mut self, seed: [u8; 2]) -> Result<(), StoreError> {
        if self.machine_set {
            return Ok(());
        }
        let m = default_machine(seed)?;
        write_machine(&self.git, &self.paths.main, &m, BY_DEFAULT)?;
        (self.machine, self.machine_set, self.machine_open) = (Machine(Some(m)), true, true);
        self.check_machine()
    }

    /// Sets `pernix.machine` as the human's choice, never replaced; later writes carry it
    /// (R5.6). Earlier writes keep theirs.
    pub fn set_machine(&mut self, m: &MachineName) -> Result<(), StoreError> {
        write_machine(&self.git, &self.paths.main, m, BY_HUMAN)?;
        (self.machine, self.machine_set, self.machine_open) = (Machine(Some(*m)), true, false);
        Ok(())
    }

    /// Replaces an unchecked default name that the local copy of the remote data branch
    /// already records (R5.5, 2026-12-05 ruling O1). Local git only.
    fn check_machine(&mut self) -> Result<(), StoreError> {
        let (true, Some(m)) = (self.machine_open, self.machine.0) else {
            return Ok(());
        };
        let Some(tip) = self.remote_tip.as_deref() else {
            return Ok(()); // no remote data branch known: every name is free
        };
        if self.checked_tip.as_deref() == Some(tip) {
            return Ok(()); // the name was free at this tip, or was replaced by a free one
        }
        let taken = taken_machines(&self.git, &self.paths.data, tip)?;
        self.checked_tip = Some(tip.to_owned());
        if !taken.contains(m.as_str()) {
            return Ok(());
        }
        let s = RandomState::new();
        let mut n = 0u64;
        let new = free_machine(&taken, || {
            n += 1;
            s.hash_one(n)
        })?;
        write_machine(&self.git, &self.paths.main, &new, BY_DEFAULT)?;
        self.machine = Machine(Some(new));
        Ok(())
    }

    /// Before an `item.md` write: a last check of an unchecked default, then it is kept for
    /// good. No network: an unreadable remote leaves the name as it is (2026-12-05 ruling O1).
    fn keep_machine(&mut self) -> Result<(), StoreError> {
        if !self.machine_open {
            return Ok(());
        }
        if let Err(e) = self.check_machine() {
            self.reports.push(e);
        }
        let args = ["config", "--local", MACHINE_BY, BY_KEPT];
        self.git.run(GitOp::Config, &self.paths.main, &args)?;
        self.machine_open = false;
        Ok(())
    }

    /// `<main checkout>/.pernix`.
    pub fn data_dir(&self) -> &Path {
        &self.paths.data
    }

    /// The dir of `id` in whichever login dir holds it.
    pub fn item_dir(&self, id: ItemId) -> Option<PathBuf> {
        self.holder(id).map(|(_, dir)| dir)
    }

    /// R5; fills the `Persisted` cache.
    pub fn load(&mut self, id: ItemId) -> Result<Item, StoreError> {
        let (login, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        let (item, p) = item_io::load_dir(&dir, &mut self.buf)?;
        self.persisted.insert(id, (login, p));
        Ok(item)
    }

    /// R4.1-4.2.
    pub fn stage(&mut self, bytes: &[u8], media: &MediaType) -> Result<Staged, StoreError> {
        attach::stage(&self.staging(), bytes, media)
    }

    /// `stage` without writing: what a staged upload of `bytes` would record, or its refusal.
    pub fn measure(&self, bytes: &[u8], media: &MediaType) -> Result<Staged, StoreError> {
        attach::measure(bytes, media)
    }

    /// The checks `create` runs before writing (`writable`, `check_md`); writes nothing.
    pub fn check_create(&mut self, item: &Item) -> Result<(), StoreError> {
        self.writable()?;
        models::stored(|| item_io::check_md(item, &mut self.buf))
    }

    /// Start of a new review range (R2-10): `from` when it is an ancestor of `to`, else the
    /// merge-base of `to` with the default branch (`origin/HEAD`), as after a rebase. `from`
    /// when git cannot tell (an object or `origin/HEAD` missing).
    pub fn review_base(&self, from: GitSha, to: GitSha) -> GitSha {
        let (f, t) = (from.to_string(), to.to_string());
        let git = |args: &[&str]| self.git.run(GitOp::Merge, &self.paths.main, args);
        let known = |s: &str| git(&["cat-file", "-e", &format!("{s}^{{commit}}")]).is_ok();
        if !known(&f) || !known(&t) || git(&["merge-base", "--is-ancestor", &f, &t]).is_ok() {
            return from;
        }
        git(&["merge-base", &t, "origin/HEAD"])
            .ok()
            .and_then(|o| GitSha::parse(text(&o).trim()).ok())
            .unwrap_or(from)
    }

    /// Media, size and lines recorded by `stage` for `hash`; `None` if unreadable.
    pub fn staged(&self, hash: &ContentHash) -> Result<Option<(MediaType, Staged)>, StoreError> {
        attach::staged(&self.staging(), hash)
    }

    /// The bytes staged for `hash`.
    pub fn staged_bytes(&self, hash: &ContentHash) -> Result<Vec<u8>, StoreError> {
        let p = attach::staged_path(&self.staging(), hash);
        fs::read(&p).map_err(io_err(&p))
    }

    /// Deletes staged uploads last modified before `older_than` (R9.4 periodic sweep).
    pub fn sweep_staging(&self, older_than: SystemTime) -> Result<usize, StoreError> {
        attach::sweep(&self.staging(), older_than)
    }

    /// Writes a new item under the own dir (R7.4).
    pub fn create(&mut self, item: &Item, now: Millis) -> Result<(), StoreError> {
        self.writable()?;
        models::stored(|| item_io::check_md(item, &mut self.buf))?;
        self.keep_machine()?;
        let rel = item_dir(&self.login, item.id);
        let dir = self.paths.data.join(&rel);
        let staging = self.staging();
        let (crash, machine) = (self.crash, self.machine);
        let p = self.journal(&[&rel], now, Some(item.id), |buf, touched| {
            item_io::create_dir(&dir, item, &staging, now, buf, crash, machine, touched)
        })?;
        self.persisted.insert(item.id, (self.login.clone(), p));
        Ok(())
    }

    /// R7.5, R8, R12.3: writes in the dir of the holding login, which must be an own login.
    pub fn save(&mut self, item: &Item, now: Millis) -> Result<(), StoreError> {
        self.writable()?;
        let (login, dir) = self
            .holder(item.id)
            .ok_or(StoreError::NotFound { item: item.id })?;
        if !self.own.contains(&login) {
            return Err(StoreError::NotOwnItem { login });
        }
        if fs::symlink_metadata(dir.join(SEAL)).is_ok() {
            return Err(StoreError::Sealed { item: item.id }); // before the intent (R12.3)
        }
        models::stored(|| item_io::check_md(item, &mut self.buf))?;
        self.keep_machine()?;
        let cached = match self.persisted.remove(&item.id) {
            Some((l, p)) if l == login => Some(p),
            _ => None,
        };
        // Hand edits go to quarantine before an append copies them, and every foreign file
        // before a seal hashes the dir (D6, D9); then one load.
        let mut p = match cached {
            Some(p) if !item.status.is_terminal() && item_io::verify(&dir, &p)? => p,
            _ => {
                self.scan(now)?;
                item_io::load_dir(&dir, &mut self.buf)?.1
            }
        };
        let rel = item_dir(&login, item.id);
        let staging = self.staging();
        let (crash, machine) = (self.crash, self.machine);
        // On error `p` is dropped, so the next save rebuilds it from disk.
        self.journal(&[&rel], now, Some(item.id), |buf, touched| {
            item_io::save_into(
                &dir, item, &mut p, &staging, now, buf, crash, machine, touched,
            )
        })?;
        self.persisted.insert(item.id, (login, p));
        Ok(())
    }

    /// Lines of `id`'s `consultations.jsonl`, file order (experts D11).
    pub fn consults(&mut self, id: ItemId) -> Result<Vec<ConsultLine>, StoreError> {
        let (_, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        item_io::load_consults(&dir, &mut self.buf)
    }

    /// Appends one consultation line under a save intent, as `save` writes (experts D4): own
    /// login, not sealed, the cached hash carried over the append so the next save needs no scan.
    pub fn append_consult(
        &mut self,
        id: ItemId,
        line: &ConsultLine,
        now: Millis,
    ) -> Result<(), StoreError> {
        self.writable()?;
        let (login, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        if !self.own.contains(&login) {
            return Err(StoreError::NotOwnItem { login });
        }
        if fs::symlink_metadata(dir.join(SEAL)).is_ok() {
            return Err(StoreError::Sealed { item: id });
        }
        self.keep_machine()?;
        let cached = match self.persisted.remove(&id) {
            Some((l, p)) if l == login => Some(p),
            _ => None,
        };
        let mut p = match cached {
            Some(p) if item_io::verify(&dir, &p)? => p,
            _ => {
                self.scan(now)?;
                item_io::load_dir(&dir, &mut self.buf)?.1
            }
        };
        let rel = item_dir(&login, id);
        let crash = self.crash;
        self.journal(&[&rel], now, Some(id), |buf, touched| {
            let t = item_io::append_consult(&dir, id, &mut p, line, buf, crash)?;
            touched.extend(t.paths);
            Ok(())
        })?;
        self.persisted.insert(id, (login, p));
        Ok(())
    }

    /// Lines of `id`'s `experts.jsonl`, file order (it_6ecb454421 D2).
    pub fn expert_assigns(&mut self, id: ItemId) -> Result<Vec<ExpertAssignLine>, StoreError> {
        let (_, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        item_io::load_expert_assigns(&dir, &mut self.buf)
    }

    /// Appends one expert assignment line under a save intent, as `save` writes (it_6ecb454421 D1): own
    /// login, not sealed, the cached hash carried over the append so the next save needs no scan.
    pub fn append_expert_assign(
        &mut self,
        id: ItemId,
        line: &ExpertAssignLine,
        now: Millis,
    ) -> Result<(), StoreError> {
        self.writable()?;
        let (login, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        if !self.own.contains(&login) {
            return Err(StoreError::NotOwnItem { login });
        }
        if fs::symlink_metadata(dir.join(SEAL)).is_ok() {
            return Err(StoreError::Sealed { item: id });
        }
        self.keep_machine()?;
        let cached = match self.persisted.remove(&id) {
            Some((l, p)) if l == login => Some(p),
            _ => None,
        };
        let mut p = match cached {
            Some(p) if item_io::verify(&dir, &p)? => p,
            _ => {
                self.scan(now)?;
                item_io::load_dir(&dir, &mut self.buf)?.1
            }
        };
        let rel = item_dir(&login, id);
        let crash = self.crash;
        self.journal(&[&rel], now, Some(id), |buf, touched| {
            let t = item_io::append_expert_assign(&dir, id, &mut p, line, buf, crash)?;
            touched.extend(t.paths);
            Ok(())
        })?;
        self.persisted.insert(id, (login, p));
        Ok(())
    }

    /// Lines of `id`'s `starts.jsonl`, file order (wait-permission D14).
    pub fn start_blocked_lines(&mut self, id: ItemId) -> Result<Vec<StartBlockedLine>, StoreError> {
        let (_, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        item_io::load_start_blocked_lines(&dir, &mut self.buf)
    }

    /// Appends one start-blocked line under a save intent, as `append_expert_assign` does
    /// (wait-permission D14): own login, not sealed. A repeated key writes nothing (R4.5).
    pub fn append_start_blocked(
        &mut self,
        id: ItemId,
        line: &StartBlockedLine,
        now: Millis,
    ) -> Result<(), StoreError> {
        self.writable()?;
        let (login, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        if !self.own.contains(&login) {
            return Err(StoreError::NotOwnItem { login });
        }
        if fs::symlink_metadata(dir.join(SEAL)).is_ok() {
            return Err(StoreError::Sealed { item: id });
        }
        self.keep_machine()?;
        let cached = match self.persisted.remove(&id) {
            Some((l, p)) if l == login => Some(p),
            _ => None,
        };
        let mut p = match cached {
            Some(p) if item_io::verify(&dir, &p)? => p,
            _ => {
                self.scan(now)?;
                item_io::load_dir(&dir, &mut self.buf)?.1
            }
        };
        let rel = item_dir(&login, id);
        let crash = self.crash;
        self.journal(&[&rel], now, Some(id), |buf, touched| {
            let t = item_io::append_start_blocked(&dir, id, &mut p, line, buf, crash)?;
            touched.extend(t.paths);
            Ok(())
        })?;
        self.persisted.insert(id, (login, p));
        Ok(())
    }

    /// R4.6: the open file, streamed by the caller.
    pub fn open_attachment(&self, item: ItemId, at: AttachmentId) -> Result<File, StoreError> {
        let dir = self
            .item_dir(item)
            .ok_or(StoreError::NotFound { item })?
            .join(ATTACHMENT_DIR);
        let stem = format!("{at}.");
        let found = fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&stem))
            })
            .ok_or(StoreError::NotFound { item })?;
        File::open(&found).map_err(io_err(&found))
    }

    /// D9 check of the item's dir as it stands, with the check time.
    pub fn seal_check(&self, id: ItemId, now: Millis) -> Result<(SealCheck, Millis), StoreError> {
        let dir = self.item_dir(id).ok_or(StoreError::NotFound { item: id })?;
        let mut buf = Vec::new();
        let terminal = File::open(dir.join(ITEM_MD))
            .and_then(|mut f| frontmatter::scan_head(&mut f, &mut buf))
            .is_ok()
            && frontmatter::split(&buf).is_ok_and(|(fm, _)| {
                fm.split(|&b| b == b'\n')
                    .filter_map(|l| l.strip_prefix(b"status: "))
                    .filter_map(|s| std::str::from_utf8(s).ok())
                    .any(|s| parse_status(s).is_some_and(|s| s.is_terminal()))
            });
        Ok((seal::check(&dir, terminal, &mut buf)?, now))
    }

    /// DS6/DS7: paths of a sealed item differing from the tree that sealed it.
    pub fn seal_paths(&self, id: ItemId) -> Result<Vec<SealPathView<'static>>, StoreError> {
        let (rel, sealed) = self.seal_source(id)?;
        let diffs = seal::paths(&self.git, &self.paths.data, &rel, &sealed)?;
        Ok(diffs.iter().map(seal::Diff::view).collect())
    }

    /// DS8 show changes of a sealed item.
    pub fn seal_changes(&self, id: ItemId) -> Result<SealChanges, StoreError> {
        if self.seal_check(id, Millis(0))?.0 == SealCheck::Match {
            return Err(StoreError::NotTampered { item: id });
        }
        let (rel, sealed) = self.seal_source(id)?;
        let data = &self.paths.data;
        let diffs = seal::paths(&self.git, data, &rel, &sealed)?;
        let sealed_commit =
            GitSha::parse(&sealed).map_err(|_| StoreError::SealSourceMissing { item: id })?;
        Ok(SealChanges {
            item: id,
            sealed_commit,
            paths: seal::diff(&self.git, data, &rel, &sealed, &diffs)?,
        })
    }

    /// DS9 restore: writes the sealed bytes of every differing path back through the journal,
    /// deletes added files, then requires `Match`. Commit by the normal due (R4.4-R4.9).
    pub fn restore_sealed(
        &mut self,
        id: ItemId,
        now: Millis,
    ) -> Result<Vec<SealPathView<'static>>, StoreError> {
        self.writable()?;
        let (login, dir) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        if !self.own.contains(&login) {
            return Err(StoreError::NotOwnItem { login });
        }
        if self.seal_check(id, now)?.0 == SealCheck::Match {
            return Err(StoreError::NotTampered { item: id });
        }
        let rel = item_dir(&login, id);
        let unclean = self.unclean(&rel)?;
        if !unclean.is_empty() || self.dirty.contains(&id) {
            return Err(StoreError::Unclean {
                item: id,
                paths: unclean.iter().map(PathBuf::from).collect(),
            });
        }
        let (_, sealed) = self.seal_source(id)?;
        let diffs = seal::paths(&self.git, &self.paths.data, &rel, &sealed)?;
        let blobs = seal::blobs(&self.git, &self.paths.data, &diffs)?;
        let crash = self.crash;
        // The tag lets a reopen finish a killed restore (R4.9).
        let tag = format!("{RESTORE_TAG}{sealed}");
        let written = self.journal(&[&rel, &tag], now, Some(id), |_, touched| {
            write_sealed(&dir, &diffs, &blobs, crash, touched)
        });
        if let Err(e) = written {
            // The dir was clean, so every change in it is this restore's own (review 2 F4).
            if self.reset_dir(&rel).is_ok() {
                remove(&self.intent())?;
            }
            return Err(e);
        }
        self.persisted.remove(&id);
        if self.seal_check(id, now)?.0 != SealCheck::Match {
            return Err(StoreError::RestoreIncomplete { item: id });
        }
        Ok(diffs.iter().map(seal::Diff::view).collect())
    }

    /// R4.9: a restore intent left by a killed restore is finished before the scan stages its
    /// dir, so the next commit holds exactly the sealed bytes, never a mix.
    fn finish_restore(&mut self) -> Result<(), StoreError> {
        let body = match fs::read(self.intent()) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io_err(&self.intent())(e)),
        };
        let mut recs = body.split(|&b| b == 0);
        let (Some(rel), Some(tag)) = (recs.next(), recs.next()) else {
            return Ok(());
        };
        // A torn tag means the restore never started writing.
        let Some(sealed) = tag
            .strip_prefix(RESTORE_TAG.as_bytes())
            .and_then(|s| std::str::from_utf8(s).ok())
            .filter(|s| GitSha::parse(s).is_ok())
        else {
            return Ok(());
        };
        let rel = String::from_utf8_lossy(rel);
        let data = &self.paths.data;
        let diffs = seal::paths(&self.git, data, &rel, sealed)?;
        // The killed restore left its paths either untouched or sealed. A path that differs from
        // both the index and the sealed tree was edited after the kill: keep it (review 2 F5).
        let foreign: Box<[PathBuf]> = self
            .unclean(&rel)?
            .into_iter()
            .filter(|u| !u.rsplit('/').next().unwrap_or(u).starts_with(TMP_PREFIX))
            .filter(|u| {
                let dir = u.ends_with('/');
                diffs
                    .iter()
                    .any(|d| d.path == *u || (dir && d.path.starts_with(u.as_str())))
            })
            .map(PathBuf::from)
            .collect();
        if !foreign.is_empty() {
            let id = rel.rsplit('/').next().unwrap_or_default();
            let item = ItemId::parse(id).map_err(|e| StoreError::Corrupt {
                path: self.intent(),
                line: 1,
                reason: Corruption::Id(e),
            })?;
            return Err(StoreError::Unclean {
                item,
                paths: foreign,
            });
        }
        let blobs = seal::blobs(&self.git, data, &diffs)?;
        let dir = data.join(&*rel);
        if let Err(e) = write_sealed(&dir, &diffs, &blobs, self.crash, &mut Vec::new()) {
            self.reset_dir(&rel)?;
            return Err(e);
        }
        Ok(())
    }

    /// Item-relative paths under `rel/` that differ between worktree, index and HEAD. Ignored
    /// files count: restore deletes every file the sealed tree lacks, and an ignored one has no
    /// copy in git. An ignored dir is listed once, with a trailing `/`.
    fn unclean(&self, rel: &str) -> Result<Vec<String>, StoreError> {
        let prefix = format!("{rel}/");
        let args = [
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--ignored=matching",
            "--",
            &prefix,
        ];
        let out = self.git.run(GitOp::Commit, &self.paths.data, &args)?;
        Ok(out
            .split(|&b| b == 0)
            .filter(|r| r.len() > 3)
            .map(|r| {
                let p = String::from_utf8_lossy(&r[3..]);
                p.strip_prefix(&prefix).unwrap_or(&p).to_owned()
            })
            .collect())
    }

    /// Puts `rel/` back to the index after a failed restore write: new files deleted, changed
    /// and deleted ones checked out. Callers first make sure no other edit is in the dir.
    fn reset_dir(&self, rel: &str) -> Result<(), StoreError> {
        let prefix = format!("{rel}/");
        let data = &self.paths.data;
        // No exclude rules given, so ignored files are listed too.
        let new = self.git.run(
            GitOp::Save,
            data,
            &["ls-files", "-z", "--others", "--", &prefix],
        )?;
        for p in new.split(|&b| b == 0).filter(|p| !p.is_empty()) {
            remove(&data.join(os_path(p)))?;
        }
        self.git
            .run(GitOp::Save, data, &["checkout", "-q", "--", &prefix])?;
        Ok(())
    }

    /// Item dir (worktree-relative) and the store commit that sealed it (R4.3). No source and
    /// the seal check `Match` (never sealed): `NotTampered`.
    fn seal_source(&self, id: ItemId) -> Result<(String, String), StoreError> {
        let (login, _) = self.holder(id).ok_or(StoreError::NotFound { item: id })?;
        let rel = item_dir(&login, id);
        let Some(sealed) = seal::source(&self.git, &self.paths.data, &rel)? else {
            return Err(if self.seal_check(id, Millis(0))?.0 == SealCheck::Match {
                StoreError::NotTampered { item: id }
            } else {
                StoreError::SealSourceMissing { item: id }
            });
        };
        Ok((rel, sealed))
    }

    pub fn due(&self) -> Due {
        self.due
    }

    /// R9: one commit of every pending store write; no process and no file touched when
    /// nothing is pending (R9.6).
    pub fn commit(&mut self, now: Millis) -> Result<Outcome, StoreError> {
        self.commit_pending(now)?;
        Ok(Outcome {
            changed: Vec::new(),
            reports: std::mem::take(&mut self.reports),
        })
    }

    /// `commit` without draining the buffered reports.
    fn commit_pending(&mut self, now: Millis) -> Result<(), StoreError> {
        if !self.pending {
            return Ok(());
        }
        self.scan(now)?;
        let data = self.paths.data.clone();
        let tree = text(&self.git.run(GitOp::Commit, &data, &["write-tree"])?);
        let msg = format!("pernix: {} [skip ci]", self.summary());
        let args = [
            "commit-tree",
            "--no-gpg-sign",
            "-p",
            &self.head,
            "-m",
            &msg,
            "-m",
            "Pernix-Store: 1",
            &tree,
        ];
        let new = match self.git.run(GitOp::Commit, &data, &args) {
            Err(StoreError::Git { stderr, .. }) if no_identity(&stderr) => {
                return Err(StoreError::IdentityUnset);
            }
            r => text(&r?),
        };
        crash::hit(self.crash, CrashPoint::AfterCommitTree);
        self.git.run(
            GitOp::Commit,
            &data,
            &["update-ref", BRANCH, &new, &self.head],
        )?;
        self.head = new;
        self.pending = false;
        self.dirty.clear();
        self.due.commit = None;
        self.push_soon(now);
        self.count_ahead();
        Ok(())
    }

    /// `None`: no `origin` (R10.11).
    pub fn fetch_job(&self) -> Option<FetchJob> {
        self.origin.then(|| FetchJob {
            git: self.git.clone(),
            dir: self.paths.data.clone(),
        })
    }

    /// Folds a fetch back (D4): commit pending, foreign scan, store-side merge, worktree
    /// fast-forward. Fetch is due again at `now + 5 min`, failed or not (R10.1, R10.12).
    pub fn merge_fetched(&mut self, r: FetchResult, now: Millis) -> Result<Outcome, StoreError> {
        self.due.fetch = Millis(now.0.saturating_add(FETCH_DELAY));
        let Some(theirs) = r.0? else {
            return Ok(Outcome::default());
        };
        self.writable()?;
        self.remote_tip = Some(theirs.clone());
        let mut out = self.merge_in(&theirs, now)?;
        if let Err(e) = self.check_machine() {
            out.reports.push(e);
        }
        Ok(out)
    }

    /// Commit pending, foreign scan, store-side merge of `theirs`, worktree fast-forward.
    fn merge_in(&mut self, theirs: &str, now: Millis) -> Result<Outcome, StoreError> {
        if self.pending {
            self.commit_pending(now)?;
        } else {
            self.scan(now)?;
        }
        if self.pending {
            self.commit_pending(now)?; // quarantine written by the scan
        }
        let ours = self.head.clone();
        let mut out = merge::apply(
            &self.git,
            &self.paths,
            &self.login,
            &ours,
            theirs,
            now,
            self.crash,
        )?;
        self.head = text(
            &self
                .git
                .run(GitOp::Merge, &self.paths.data, &["rev-parse", BRANCH])?,
        );
        if self.head != ours {
            // Names of tokens the merge brought, before any item is read again (D6).
            intern_dictionaries(&self.paths.data);
            // Files under the cache changed on disk; the next save reloads (D6).
            self.persisted.clear();
            if self.head != theirs {
                self.push_soon(now);
            }
        }
        self.count_ahead();
        // The merge may bring a newer schema marker (R1.6); a broken one stops writes too.
        self.too_new = worktree::too_new(&self.paths.data).unwrap_or_else(Some);
        let mut reports = std::mem::take(&mut self.reports);
        reports.append(&mut out.reports);
        out.reports = reports;
        Ok(out)
    }

    /// Commits waiting to push, also when policy forbids or there is no `origin` (R15.1).
    pub fn ahead(&self) -> u32 {
        self.ahead
    }

    /// `None`: policy forbids (R11.6), no `origin`, or the remote already has our tip.
    pub fn push_job(&self) -> Option<PushJob> {
        (self.push_ok && self.remote_tip.as_deref() != Some(&self.head)).then(|| PushJob {
            git: self.git.clone(),
            dir: self.paths.data.clone(),
            tip: self.head.clone(),
            crash: self.crash,
        })
    }

    /// Folds a push back. Non-fast-forward → `PushRaced { tries: 1 }` with fetch due now; any
    /// other failure keeps the commits and the next push interval (R11.5).
    pub fn record_push(&mut self, r: PushResult, now: Millis) -> Result<Outcome, StoreError> {
        match r.r {
            Ok(()) => {
                self.due.push = None;
                if r.tip != self.head {
                    self.push_soon(now); // committed while the push ran
                }
                self.remote_tip = Some(r.tip);
                self.count_ahead();
                Ok(Outcome {
                    changed: Vec::new(),
                    reports: std::mem::take(&mut self.reports),
                })
            }
            Err(fail) => {
                self.due.push = Some(Millis(now.0.saturating_add(PUSH_DELAY)));
                Err(match fail {
                    PushFail::NonFastForward => {
                        self.due.fetch = now;
                        StoreError::PushRaced { tries: 1 }
                    }
                    PushFail::Other(e) => e,
                })
            }
        }
    }

    /// Commit, fetch, merge, push; a non-fast-forward push fetches, merges and retries, at most
    /// 3 pushes, then `PushRaced` (R11.4).
    pub fn sync(&mut self, now: Millis) -> Result<Outcome, StoreError> {
        let mut out = self.commit(now)?;
        let Some(fetch) = self.fetch_job() else {
            return Ok(out);
        };
        for tries in 1..=PUSH_TRIES {
            let mut merged = self.merge_fetched(fetch.run(), now)?;
            out.changed.append(&mut merged.changed);
            out.reports.append(&mut merged.reports);
            let Some(push) = self.push_job() else {
                break;
            };
            match self.record_push(push.run(), now) {
                Ok(_) => break,
                Err(StoreError::PushRaced { .. }) if tries < PUSH_TRIES => {}
                Err(StoreError::PushRaced { .. }) => {
                    return Err(StoreError::PushRaced { tries });
                }
                Err(e) => return Err(e),
            }
        }
        out.changed.sort_unstable();
        out.changed.dedup();
        Ok(out)
    }

    /// Whether the push policy allows pushing now (R6.3 effective policy).
    pub fn push_ok(&self) -> bool {
        self.push_ok
    }

    /// `pernix.user` was bound by owner match, not by `pernix repo login` (2026-12-05 ruling).
    pub fn auto_bound(&self) -> bool {
        self.auto
    }

    /// Auto-bound and `pernix.push` unset: no push until `repo login`, `repo push on` or the
    /// first item created (2026-12-05 ruling).
    pub fn push_held(&self) -> bool {
        self.held
    }

    /// Records how the clone at `path` is bound, before the open that binds it (2026-12-05
    /// ruling). `None`: an automatic bind. `Some(login)`: `pernix repo login`, which also
    /// replaces an automatically bound `pernix.user` with `login`.
    pub fn mark_bind(env: &GitEnv, path: &Path, manual: Option<&str>) -> Result<(), StoreError> {
        let git = Git::resolve(env, None)?;
        if let Some(login) = manual {
            let was = match git.run(GitOp::Config, path, &["config", "--local", "pernix.bind"]) {
                Err(StoreError::Git { code: Some(1), .. }) => Vec::new(),
                r => r?,
            };
            if text(&was) == "auto" {
                git.run(
                    GitOp::Config,
                    path,
                    &["config", "--local", "pernix.user", login],
                )?;
            }
        }
        let how = if manual.is_some() { "manual" } else { "auto" };
        git.run(
            GitOp::Config,
            path,
            &["config", "--local", "pernix.bind", how],
        )?;
        Ok(())
    }

    /// Ends an automatic bind's push hold without the explicit opt-in: `pernix.bind=manual`,
    /// so the clone follows the owner match on `origin` like a manual `repo login` (2026-12-05
    /// ruling). `pernix repo push on` stays the opt-in for any other remote.
    pub fn release_hold(&mut self) -> Result<(), StoreError> {
        let args = ["config", "--local", "pernix.bind", "manual"];
        self.git.run(GitOp::Config, &self.paths.main, &args)?;
        (self.auto, self.held) = (false, false);
        self.push_ok = self.push_verdicts[0];
        Ok(())
    }

    /// Its store lock, still held, for a reopen of the same repo (`Repo::begin_held`).
    pub fn into_lock(self) -> StoreLock {
        self.lock
    }

    /// Test seam: a second handle on the store lock's open file, to hand to a child process.
    #[cfg(feature = "seams")]
    #[doc(hidden)]
    pub fn seam_lock_clone(&self) -> io::Result<File> {
        self.lock.file.try_clone()
    }

    /// Events of every own-login `project/events.jsonl` and `project/experts.jsonl` in this
    /// repo, file by file in file order (project-store D2, experts D4). One bad line fails the
    /// repo as `Corrupt` (D16).
    pub fn project_events(&self) -> Result<Vec<ProjectEvent>, StoreError> {
        let mut out = Vec::new();
        for login in &self.own {
            for rel in [
                layout::project_events(login),
                layout::project_experts(login),
            ] {
                let path = self.project_path(&rel)?;
                match fs::read(&path) {
                    Ok(b) => out.extend(project::read_file(&path, &b)?),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(io_err(&path)(e)),
                }
            }
        }
        Ok(out)
    }

    /// Appends `evs` to the own login's `project/events.jsonl`, expert events to
    /// `project/experts.jsonl` (experts D10), in one journal write (D2).
    pub fn append_project(&mut self, evs: &[ProjectEvent], now: Millis) -> Result<(), StoreError> {
        self.writable()?;
        let login = self.login.clone();
        let rels = [
            layout::project_events(&login),
            layout::project_experts(&login),
        ];
        let paths = [self.project_path(&rels[0])?, self.project_path(&rels[1])?];
        let mut lines = [Vec::new(), Vec::new()];
        for ev in evs {
            let f = usize::from(matches!(ev.op, ProjectOp::Expert { .. }));
            let corrupt = |reason| StoreError::Corrupt {
                path: paths[f].clone(),
                line: 0,
                reason,
            };
            let out = &mut lines[f];
            let start = out.len();
            models::stored(|| project::write_event(ev, out)).map_err(corrupt)?;
            // A line the reader refuses or reads back differently would fail the whole file (D16).
            match project::read_event(&out[start..out.len() - 1]) {
                Ok(back) if back == *ev => {}
                Ok(_) => {
                    return Err(corrupt(Corruption::Value(TextError::Shape {
                        field: TextField::Body,
                    })));
                }
                Err(reason) => return Err(corrupt(reason)),
            }
        }
        let used: Vec<usize> = (0..2).filter(|&f| !lines[f].is_empty()).collect();
        if used.is_empty() {
            return Ok(());
        }
        let names: Vec<&str> = used.iter().map(|&f| rels[f].as_str()).collect();
        self.journal(&names, now, None, |_, touched| {
            for &f in &used {
                append_file(&paths[f], &lines[f])?;
                touched.push(paths[f].clone());
            }
            Ok(())
        })
    }

    /// Full path of `rel`, a `<login>/project/` file; a symlink on the way is `UnsafePath`, so
    /// reads and writes never leave the data worktree.
    fn project_path(&self, rel: &str) -> Result<PathBuf, StoreError> {
        safe_path(&self.paths.data, rel)
    }

    /// Writes `pernix.push` to local git config (DC2) and applies the policy verdict for it.
    pub fn set_push(&mut self, on: bool) -> Result<(), StoreError> {
        let v = if on { "true" } else { "false" };
        let args = ["config", "--local", "pernix.push", v];
        self.git.run(GitOp::Config, &self.paths.main, &args)?;
        self.push_ok = on && self.push_verdicts[1];
        self.held = false;
        if !self.push_ok {
            self.due.push = None;
        }
        Ok(())
    }

    // ------------------------------------------------------------ internals

    /// Recounts `ahead` from git; run where `head` or `remote_tip` moves, never on read.
    /// Status counter only (A4): runs after the write landed, so a failure keeps the last
    /// value and becomes a report instead of failing the write.
    fn count_ahead(&mut self) {
        let not = self.remote_tip.as_ref().map(|t| format!("^{t}"));
        let mut args = vec!["rev-list", "--count", BRANCH];
        args.extend(not.as_deref());
        match self.git.run(GitOp::Commit, &self.paths.data, &args) {
            Ok(out) => self.ahead = text(&out).parse().unwrap_or(u32::MAX),
            Err(e) => self.reports.push(e),
        }
    }

    /// Push due `now + 60 s` unless due earlier (R11.1); never for a commit-only remote.
    fn push_soon(&mut self, now: Millis) {
        if self.push_ok {
            let at = Millis(now.0.saturating_add(PUSH_DELAY));
            self.due.push = Some(self.due.push.map_or(at, |p| p.min(at)));
        }
    }

    fn staging(&self) -> PathBuf {
        self.paths.common.join("pernix").join("staging")
    }

    fn intent(&self) -> PathBuf {
        self.paths.common.join("pernix").join("intent")
    }

    /// No newer schema marker: writes allowed (R1.6).
    pub fn is_writable(&self) -> bool {
        self.writable().is_ok()
    }

    /// `SchemaTooNew` (or a broken marker) when writes are refused.
    pub fn writable(&self) -> Result<(), StoreError> {
        self.too_new.clone().map_or(Ok(()), Err)
    }

    /// Login dir holding `id`: own login first, then every login dir (R7.7).
    fn holder(&self, id: ItemId) -> Option<(Box<str>, PathBuf)> {
        let at = |login: &str| self.paths.data.join(item_dir(login, id));
        // Every step a real dir: a symlink never leads reads or writes out of the worktree.
        let real = |login: &str| {
            let mut p = self.paths.data.clone();
            item_dir(login, id).split('/').all(|c| {
                p.push(c);
                fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir())
            })
        };
        if real(&self.login) {
            return Some((self.login.clone(), at(&self.login)));
        }
        fs::read_dir(&self.paths.data)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .find(|l| validate_login(l).as_deref() == Ok(l.as_str()) && real(l))
            .map(|l| (l.as_str().into(), at(&l)))
    }

    /// D3 write: save intent naming `rels` → `write` (recording each file it renames) →
    /// `update-index` → intent removed; commit due `now + 2 s`. A `write` failing after a
    /// rename leaves the intent, so the next scan completes it; failing before any rename
    /// removes it, so it never stages hand edits.
    fn journal<T>(
        &mut self,
        rels: &[&str],
        now: Millis,
        id: Option<ItemId>,
        write: impl FnOnce(&mut Vec<u8>, &mut Vec<PathBuf>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        // A failed save left its intent, which this one would replace.
        self.mending(Self::finish_save)?;
        let intent = self.intent();
        let body: Vec<u8> = rels
            .iter()
            .flat_map(|r| [r.as_bytes(), b"\0"])
            .flatten()
            .copied()
            .collect();
        if let Some(d) = intent.parent() {
            fs::create_dir_all(d).map_err(io_err(d))?;
        }
        fs::write(&intent, &body).map_err(io_err(&intent))?;
        let mut buf = std::mem::take(&mut self.buf);
        let mut touched = Vec::new();
        DICT.set(Some(Dict {
            intent: intent.clone(),
            body,
            data: self.paths.data.clone(),
            rel: layout::project_models(&self.login),
            have: None,
            path: None,
        }));
        // Stored form: a wide model name goes to the files as its token (custom-models D5).
        let r = models::stored(|| write(&mut buf, &mut touched));
        // An appended dictionary is staged with the write, also when the write failed after it.
        if let Some(path) = DICT.take().and_then(|d| d.path) {
            touched.push(path);
        }
        self.buf = buf;
        let out = match r {
            Ok(out) => out,
            Err(e) => {
                if touched.is_empty() {
                    remove(&intent)?;
                }
                return Err(e);
            }
        };
        if !touched.is_empty() {
            let mut input = Vec::new();
            for p in &touched {
                input.extend(rel_bytes(&self.paths.data, p));
                input.push(0);
            }
            self.git.run_input(
                GitOp::Save,
                &self.paths.data,
                &["update-index", "--add", "--remove", "-z", "--stdin"],
                &input,
            )?;
            crash::hit(self.crash, CrashPoint::AfterUpdateIndex);
            self.pending = true;
            if let Some(id) = id.filter(|id| !self.dirty.contains(id)) {
                self.dirty.push(id);
            }
            self.due.commit = Some(Millis(now.0.saturating_add(COMMIT_DELAY)));
        }
        fs::remove_file(&intent).map_err(io_err(&intent))?;
        Ok(out)
    }

    /// One `status` of the data worktree (D3, D16, R13): paths under a save intent are completed
    /// writes (`update-index`), `.~px*` temp files are deleted, sealed item paths are left alone
    /// (`Tampered`), every other foreign path goes to quarantine and is then restored from the
    /// index (or deleted when untracked) with a `ForeignEdit` report. Reports land in
    /// `self.reports`. Before that, an index behind the branch is joined with it, so neither this
    /// scan nor the next commit takes its gaps for deletions. A sealed item that a join touched is
    /// made equal to the index like any other.
    fn scan(&mut self, now: Millis) -> Result<(), StoreError> {
        self.mending(|repo| repo.scan_once(now))
    }

    /// Runs `step`, once more when it failed because the index broke while the repo is open.
    fn mending(
        &mut self,
        step: impl Fn(&mut Self) -> Result<(), StoreError>,
    ) -> Result<(), StoreError> {
        let r = step(self);
        if matches!(r, Err(StoreError::Git { .. }))
            && let Some(e) = worktree::mend_index(&self.git, &self.paths)?
        {
            self.reports.push(e);
            return step(self);
        }
        r
    }

    fn scan_once(&mut self, now: Millis) -> Result<(), StoreError> {
        self.finish_save()?;
        if let Some(j) = rejoin::run(&self.git, &self.paths, &self.login, &self.head, now)? {
            self.persisted.clear();
            self.reports.extend(j.reports);
            self.too_new = worktree::too_new(&self.paths.data).unwrap_or_else(Some);
            if j.pending {
                self.pending = true;
                self.due.commit = Some(now);
            }
        }
        let data = self.paths.data.clone();
        let out = self.status()?;
        let unsettled = rejoin::unsettled(&self.paths)?;
        let mut foreign: Vec<Foreign> = Vec::new();
        let mut tampered: Vec<ItemId> = Vec::new();
        for rec in out.split(|&b| b == 0).filter(|r| r.len() > 3) {
            let (x, y, rel) = (rec[0], rec[1], &rec[3..]);
            let untracked = x == b'?';
            if !untracked && y == b' ' {
                continue; // staged store write
            }
            let full = data.join(os_path(rel));
            let name = rel.rsplit(|&b| b == b'/').next().unwrap_or(rel);
            if untracked && name.starts_with(TMP_PREFIX.as_bytes()) {
                remove(&full)?;
                continue;
            }
            let settle = merge::item_dir(rel).is_some_and(|(d, _)| unsettled.contains(d));
            let rel = String::from_utf8_lossy(rel).into_owned();
            let item = item_of(&rel);
            if !settle && let Some((id, dir)) = item.and_then(|id| Some((id, sealed_dir(&rel)?))) {
                let seal_gone = y == b'D' && rel == format!("{dir}/{SEAL}");
                if data.join(dir).join(SEAL).exists() || seal_gone {
                    if !tampered.contains(&id) {
                        tampered.push(id);
                    }
                    continue;
                }
            }
            let bytes = match fs::symlink_metadata(&full) {
                Ok(m) if m.is_file() => Some(fs::read(&full).map_err(io_err(&full))?),
                _ => None,
            };
            foreign.push(Foreign {
                item,
                rel,
                bytes,
                untracked,
            });
        }
        if !foreign.is_empty() {
            let q = format!("{}/{QUARANTINE_DIR}", self.login);
            let m = format!("{}/{QUARANTINE_MANIFEST}", self.login);
            // The quarantine rewrites its manifest, so foreign bytes there leave first, once their
            // own blob is written; everything else stays on disk until its quarantine copy landed.
            let (man, rest): (Vec<&Foreign>, Vec<&Foreign>) =
                foreign.iter().partition(|f| f.rel == m);
            let login = self.login.clone();
            for b in man.iter().filter_map(|f| f.bytes.as_ref()) {
                quarantine::keep(&data, &login, b)?;
            }
            self.undo(&man)?;
            self.journal(&[&q, &m], now, None, |_, touched| {
                for f in &foreign {
                    if let Some(b) = &f.bytes {
                        let (why, src) = (Why::ForeignEdit, "worktree");
                        let paths =
                            quarantine::add(&data, &login, why, f.item, &f.rel, b, src, now)?;
                        touched.extend(paths.into_iter().map(|p| data.join(p)));
                    }
                }
                touched.sort();
                touched.dedup();
                Ok(())
            })?;
            // A blob of a cut quarantine write is at its own address: it stays.
            let elsewhere = |f: &&Foreign| {
                let blob =
                    |b: &Vec<u8>| layout::quarantine_blob(&self.login, &quarantine::address(b));
                f.bytes.as_ref().is_none_or(|b| f.rel != blob(b))
            };
            self.undo(&rest.into_iter().filter(elsewhere).collect::<Vec<_>>())?;
            let mut items: Vec<Option<ItemId>> = Vec::new();
            for f in &foreign {
                if !items.contains(&f.item) {
                    items.push(f.item);
                }
            }
            for item in items {
                let of: Vec<&Foreign> = foreign.iter().filter(|f| f.item == item).collect();
                let md = |dir| data.join(dir).join(ITEM_MD);
                self.reports.push(StoreError::ForeignEdit {
                    item,
                    paths: of.iter().map(|f| PathBuf::from(&f.rel)).collect(),
                    kept: of
                        .iter()
                        .any(|f| f.bytes.is_some())
                        .then(|| data.join(&q).into()),
                    off_board: item.is_some()
                        && of
                            .iter()
                            .filter_map(|f| sealed_dir(&f.rel))
                            .all(|dir| !md(dir).exists()),
                });
            }
        }
        if !unsettled.is_empty() {
            rejoin::settled(&self.paths)?;
        }
        self.reports.extend(
            tampered
                .into_iter()
                .map(|item| StoreError::Tampered { item }),
        );
        Ok(())
    }

    /// Finishes a save that was cut: stages the files under its intent. This comes before a join,
    /// because a join that is cut leaves older files on disk than in the index.
    fn finish_save(&mut self) -> Result<(), StoreError> {
        let path = self.intent();
        let intent = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io_err(&path)(e)),
        };
        let recs = || intent.split(|&b| b == 0).filter(|r| !r.is_empty());
        let restoring = recs().any(|r| r.starts_with(RESTORE_TAG.as_bytes()));
        let mut found: Vec<Vec<u8>> = Vec::new();
        let mut changed: Vec<Vec<u8>> = Vec::new();
        for rec in self.status()?.split(|&b| b == 0).filter(|r| r.len() > 3) {
            let (x, y, rel) = (rec[0], rec[1], &rec[3..]);
            let name = rel.rsplit(|&b| b == b'/').next().unwrap_or(rel);
            let temp = x == b'?' && name.starts_with(TMP_PREFIX.as_bytes());
            // Only a restore deletes. Any other missing file is one that a cut join has yet to write.
            let write = match y {
                b' ' => false,
                b'D' => restoring,
                _ => !temp,
            };
            let listed = |r: &[u8]| {
                rel.strip_prefix(r)
                    .is_some_and(|t| matches!(t.first(), None | Some(b'/')))
            };
            if write && recs().any(listed) {
                if x != b'?' && !restoring && !rel.contains(&b'\n') {
                    changed.push(rel.to_vec());
                }
                found.push(rel.to_vec());
            }
        }
        // An old intent, or older files put back: an item with a file that is no write on top of
        // the index is left to the scan, which quarantines it.
        let unit = |p: &[u8]| merge::item_dir(p).map_or(p, |(d, _)| d).to_vec();
        let mut old: HashSet<Vec<u8>> = HashSet::new();
        if !changed.is_empty() {
            let names: Vec<String> = changed
                .iter()
                .map(|p| format!(":{}", String::from_utf8_lossy(p)))
                .collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let index = self.git.cat_batch(GitOp::Save, &self.paths.data, &names)?;
            for (p, (_, index)) in changed.iter().zip(&index) {
                let full = self.paths.data.join(os_path(p));
                // No file: something else stands there, and git takes that as before.
                if fs::read(&full).is_ok_and(|disk| !rejoin::on_top(p, index, &disk)) {
                    old.insert(unit(p));
                }
            }
        }
        let complete: Vec<u8> = found
            .iter()
            .filter(|p| !old.contains(&unit(p)))
            .flat_map(|p| [&p[..], b"\0"].concat())
            .collect();
        if !complete.is_empty() {
            let args = ["update-index", "--add", "--remove", "-z", "--stdin"];
            let data = &self.paths.data;
            self.git.run_input(GitOp::Save, data, &args, &complete)?;
            self.pending = true;
        }
        remove(&path)
    }

    fn status(&self) -> Result<Vec<u8>, StoreError> {
        let args = [
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--ignored=no",
        ];
        self.git.run(GitOp::Commit, &self.paths.data, &args)
    }

    /// Deletes untracked foreign files and restores tracked ones from the index. An item folder that
    /// is empty after that goes too, or the board lists it as an unreadable item.
    fn undo(&self, found: &[&Foreign]) -> Result<(), StoreError> {
        let mut restore: Vec<u8> = Vec::new();
        for f in found {
            if f.untracked {
                let full = self.paths.data.join(&f.rel);
                remove(&full)?;
                if let Some(dir) = f.item.and_then(|_| sealed_dir(&f.rel)) {
                    let dir = self.paths.data.join(dir);
                    // Stops at the first folder that still holds something.
                    let _ = full
                        .ancestors()
                        .skip(1)
                        .take_while(|p| p.starts_with(&dir))
                        .try_for_each(fs::remove_dir);
                }
            } else {
                restore.extend_from_slice(f.rel.as_bytes());
                restore.push(0);
            }
        }
        if !restore.is_empty() {
            self.git.run_input(
                GitOp::Commit,
                &self.paths.data,
                &["checkout-index", "-f", "-z", "--stdin"],
                &restore,
            )?;
        }
        Ok(())
    }

    fn summary(&self) -> String {
        match self.dirty.len() {
            0 => "recover pending writes".into(),
            1 => format!("save {}", self.dirty[0]),
            n => format!("save {} and {} more", self.dirty[0], n - 1),
        }
    }
}

/// One foreign path found by `scan`; `bytes` is `None` when it is gone or not a file.
struct Foreign {
    item: Option<ItemId>,
    rel: String,
    bytes: Option<Vec<u8>>,
    untracked: bool,
}

#[cfg(feature = "seams")]
thread_local! {
    /// Runs once when `take_lock` on this thread first finds the lock held by its own process.
    static LOCK_WAIT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}

/// Test seam: `f` runs on this thread when a store lock is next found held by a copy of this
/// process's own lock handle, so a test releases its child at that moment.
#[cfg(feature = "seams")]
#[doc(hidden)]
pub fn seam_on_lock_wait(f: impl FnOnce() + 'static) {
    LOCK_WAIT.with(|w| *w.borrow_mut() = Some(Box::new(f)));
}

/// The store lock of one repo (D11), held until dropped.
#[derive(Debug)]
pub struct StoreLock {
    file: File,
    path: PathBuf,
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        held().retain(|p| *p != self.path);
    }
}

/// Lock paths a live `StoreLock` of this process holds.
static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn held() -> MutexGuard<'static, Vec<PathBuf>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits of `take_lock` for a copy of its own lock in a child, 1 ms each.
const OWN_COPY_TRIES: u32 = 5_000;

fn lock_path(common: &Path) -> PathBuf {
    common.join("pernix").join("lock")
}

/// Takes `<common>/pernix/lock` (D11); `Locked { holder }` when another live handle has it.
/// Deviation from D11: the `pid= at=` text lives in the sidecar `lock.holder`, because
/// Windows `LockFileEx` blocks reading the locked file through a second handle.
/// A holder with this process's pid and no `StoreLock` of it here is a copy of a released
/// lock in a child of another thread before its exec (it_031bc6caa3): that is waited for.
fn take_lock(common: &Path, now: Millis) -> Result<StoreLock, StoreError> {
    let dir = common.join("pernix");
    fs::create_dir_all(&dir).map_err(io_err(&dir))?;
    let path = lock_path(common);
    let holder_path = dir.join("lock.holder");
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(io_err(&path))?;
    let own = format!("pid={} ", std::process::id());
    let mut tries = 0;
    loop {
        match f.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                let holder = fs::read_to_string(&holder_path).unwrap_or_default();
                let own_copy = holder.starts_with(&own) && !held().contains(&path);
                if !own_copy || tries == OWN_COPY_TRIES {
                    return Err(StoreError::Locked {
                        holder: holder.trim().into(),
                    });
                }
                #[cfg(feature = "seams")]
                if let Some(hook) = LOCK_WAIT.with(|w| w.borrow_mut().take()) {
                    hook();
                }
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(TryLockError::Error(e)) => return Err(io_err(&path)(e)),
        }
    }
    held().push(path.clone());
    let lock = StoreLock { file: f, path };
    let text = format!("pid={} at={}", std::process::id(), TimeText(now));
    fs::write(&holder_path, text).map_err(io_err(&holder_path))?;
    Ok(lock)
}

/// `<login>/items/<id>/...` → the item id.
fn item_of(rel: &str) -> Option<ItemId> {
    let mut parts = rel.split('/');
    let (_, items, id) = (parts.next()?, parts.next()?, parts.next()?);
    (items == ITEMS_DIR && parts.next().is_some())
        .then(|| ItemId::parse(id).ok())
        .flatten()
}

/// `<login>/items/<id>` prefix of an item path.
fn sealed_dir(rel: &str) -> Option<&str> {
    let end = rel.match_indices('/').nth(2)?.0;
    Some(&rel[..end])
}

/// `update-index` path: relative to the data worktree, `/` separators.
fn rel_bytes(data: &Path, full: &Path) -> Vec<u8> {
    let rel = full.strip_prefix(data).unwrap_or(full);
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/").into_bytes()
}

fn no_identity(stderr: &str) -> bool {
    [
        "tell me who you are",
        "auto-detection is disabled",
        "empty ident",
    ]
    .iter()
    .any(|m| stderr.contains(m))
}

/// Second intent record of a restore: `:restore <sealed commit>` (no path starts with `:`).
const RESTORE_TAG: &str = ":restore ";

/// DS9 writes: deletions first (an added file or symlink may stand where a sealed dir goes),
/// then each sealed blob via tmp + rename, after removing a dir standing in its place.
/// Idempotent, so a reopen can rerun it.
fn write_sealed(
    dir: &Path,
    diffs: &[seal::Diff],
    blobs: &HashMap<String, Vec<u8>>,
    crash: Option<CrashPoint>,
    touched: &mut Vec<PathBuf>,
) -> Result<(), StoreError> {
    for d in diffs.iter().filter(|d| d.sealed.is_none()) {
        let p = dir.join(&d.path);
        remove(&p)?;
        touched.push(p);
    }
    for d in diffs {
        let Some(oid) = &d.sealed else { continue };
        let p = dir.join(&d.path);
        // A dir standing where a sealed file goes holds only added paths, deleted above.
        if fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
            fs::remove_dir_all(&p).map_err(io_err(&p))?;
        }
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(io_err(parent))?;
        }
        let mut name = std::ffi::OsString::from(TMP_PREFIX);
        name.push(p.file_name().unwrap_or_default());
        let tmp = p.with_file_name(name);
        fs::write(&tmp, &blobs[oid.as_str()]).map_err(io_err(&tmp))?;
        crash::hit(crash, CrashPoint::AfterTmpWrite);
        fs::rename(&tmp, &p).map_err(io_err(&p))?;
        crash::hit(crash, CrashPoint::AfterRename);
        touched.push(p);
    }
    Ok(())
}

/// One `<login>/project/models.jsonl` line (custom-models D6).
#[derive(serde::Deserialize)]
struct DictLine {
    name: String,
}

/// Names of the dictionary lines in `bytes`; a line that does not parse is skipped (D6).
fn dictionary_names(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes
        .split(|&b| b == b'\n')
        .filter_map(|l| serde_json::from_slice::<DictLine>(l).ok())
        .map(|d| d.name)
}

/// D6: interns every name of every `<login>/project/models.jsonl` under `data`, before any item is
/// read. A missing or unreadable dictionary leaves its tokens shown as codes.
fn intern_dictionaries(data: &Path) {
    let Ok(dirs) = fs::read_dir(data) else { return };
    for dir in dirs.filter_map(Result::ok) {
        if !dir.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Some(login) = dir.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(bytes) = fs::read(data.join(layout::project_models(&login))) else {
            continue;
        };
        for name in dictionary_names(&bytes) {
            // The check interns a wide name; a name that does not parse is skipped.
            ModelName::new(&name);
        }
    }
}

/// One `journal` write's dictionary state (custom-models D6).
struct Dict {
    intent: PathBuf,
    body: Vec<u8>,
    data: PathBuf,
    rel: String,
    /// Names in this login's dictionary, read at the first new token.
    have: Option<HashSet<String>>,
    /// Set once a line was appended: the intent names the dictionary from then on.
    path: Option<PathBuf>,
}

thread_local! {
    static DICT: RefCell<Option<Dict>> = const { RefCell::new(None) };
}

/// D6, called with the bytes of a file before it lands: every known token in them that this
/// login's dictionary lacks gets its line first, under an intent that names the dictionary. So a
/// crash never leaves a token without its name, and no written file is read again.
pub(crate) fn land_dictionary(bytes: &[u8]) -> Result<(), StoreError> {
    let names = models::tokens_in(bytes);
    if names.is_empty() {
        return Ok(());
    }
    DICT.with_borrow_mut(|d| {
        let Some(d) = d else { return Ok(()) };
        let path = safe_path(&d.data, &d.rel)?;
        let have = match &mut d.have {
            Some(h) => h,
            None => d.have.insert(match fs::read(&path) {
                Ok(b) => dictionary_names(&b).collect(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => HashSet::new(),
                Err(e) => return Err(io_err(&path)(e)),
            }),
        };
        let mut lines = Vec::new();
        for name in names {
            if have.insert(name.to_owned()) {
                let line = format!("{{\"name\":{}}}\n", serde_json::Value::from(name));
                lines.extend_from_slice(line.as_bytes());
            }
        }
        if lines.is_empty() {
            return Ok(());
        }
        if d.path.is_none() {
            let body = [&d.body[..], d.rel.as_bytes(), b"\0"].concat();
            fs::write(&d.intent, body).map_err(io_err(&d.intent))?;
        }
        append_raw(&path, &lines)?;
        d.path = Some(path);
        Ok(())
    })
}

/// A `<login>/project/` path under `data`; a symlink on the way is `UnsafePath`.
fn safe_path(data: &Path, rel: &str) -> Result<PathBuf, StoreError> {
    let mut p = data.to_path_buf();
    for c in rel.split('/') {
        p.push(c);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(StoreError::Corrupt {
                path: p,
                line: 0,
                reason: Corruption::UnsafePath,
            });
        }
    }
    Ok(p)
}

/// JSONL append: copy to a `.~px` temp file, append, rename, so the file is replaced atomically.
fn append_file(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    land_dictionary(bytes)?;
    append_raw(path, bytes)
}

fn append_raw(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let mut name = std::ffi::OsString::from(TMP_PREFIX);
    name.push(path.file_name().unwrap_or_default());
    let tmp = path.with_file_name(name);
    let mut f = match fs::copy(path, &tmp) {
        Ok(_) => OpenOptions::new().append(true).open(&tmp),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(d) = path.parent() {
                fs::create_dir_all(d).map_err(io_err(d))?;
            }
            File::create(&tmp)
        }
        Err(e) => Err(e),
    }
    .map_err(io_err(&tmp))?;
    io::Write::write_all(&mut f, bytes).map_err(io_err(&tmp))?;
    drop(f);
    fs::rename(&tmp, path).map_err(io_err(path))
}

fn remove(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io_err(path)(e)),
        _ => Ok(()),
    }
}

/// `Some(oid)` of `r`, `None` when it does not exist.
fn rev(git: &Git, dir: &Path, r: &str) -> Result<Option<String>, StoreError> {
    match git.run(GitOp::Bootstrap, dir, &["rev-parse", "-q", "--verify", r]) {
        Ok(out) => Ok(Some(text(&out))),
        Err(StoreError::Git { code: Some(1), .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out.trim_ascii_end()).into_owned()
}

fn os_path(b: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(b).into_owned())
}

/// `pernix.machineBy`: how `pernix.machine` was chosen (2026-12-05 ruling O1). Unset on
/// clones from before the ruling, which may have written: treated as kept.
const MACHINE_BY: &str = "pernix.machineBy";
/// Pernix's default, not yet used by a write: the uniqueness check may replace it.
const BY_DEFAULT: &str = "default";
/// Pernix's default, used by a write: never changes.
const BY_KEPT: &str = "kept";
/// Set by the human (`pernix repo login --machine`): never changes.
const BY_HUMAN: &str = "human";
/// 4-hex tries before the 8-hex suffix, and 8-hex tries before giving up (R5.5).
const NAME_TRIES: u64 = 8;

fn os_short() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(target_os = "windows") {
        "win"
    } else {
        "linux"
    }
}

/// Default `<os>-<4 hex>` machine name from `seed` (R5.5).
fn default_machine(seed: [u8; 2]) -> Result<MachineName, StoreError> {
    let name = format!("{}-{:02x}{:02x}", os_short(), seed[0], seed[1]);
    parse_machine_name(&name).map_err(|_| StoreError::MachineInvalid)
}

/// A random default name not in `taken`: 8 tries of `<os>-<4 hex>`, then 8 of `<os>-<8 hex>`.
fn free_machine(
    taken: &HashSet<String>,
    mut rand: impl FnMut() -> u64,
) -> Result<MachineName, StoreError> {
    (0..2 * NAME_TRIES)
        .map(|i| match i < NAME_TRIES {
            true => format!("{}-{:04x}", os_short(), rand() as u16),
            false => format!("{}-{:08x}", os_short(), rand() as u32),
        })
        .find(|n| !taken.contains(n))
        .and_then(|n| parse_machine_name(&n).ok())
        .ok_or(StoreError::MachineInvalid)
}

/// Machine names recorded at `tip`: the `machine` frontmatter key of each `item.md` (DS12
/// LWW unit marker) and `wonOn`/`lostOn` of each `history.jsonl` LWW line. One `git grep`.
fn taken_machines(git: &Git, data: &Path, tip: &str) -> Result<HashSet<String>, StoreError> {
    let args = [
        "grep",
        "-n",
        "-o",
        "-I",
        "-E",
        "-e",
        "^---$",
        "-e",
        "^machine: .*",
        "-e",
        r#""(won|lost)On":"[^"]*""#,
        tip,
        "--",
        "*item.md",
        "*history.jsonl",
    ];
    let out = match git.run(GitOp::Config, data, &args) {
        Err(StoreError::Git { code: Some(1), .. }) => return Ok(HashSet::new()),
        r => r?,
    };
    let (mut taken, mut file, mut fences) = (HashSet::new(), "", 0);
    let out = String::from_utf8_lossy(&out);
    // `<tip>:<path>:<line>:<match>`; paths are `<login>/items/<id>/...`, never with a colon.
    for l in out.lines() {
        let mut f = l.splitn(4, ':').skip(1);
        let (Some(path), Some(_), Some(m)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        if path != file {
            (file, fences) = (path, 0);
        }
        if path.ends_with("history.jsonl") {
            let name = m.rsplit_once(":\"").map(|(_, n)| n.trim_end_matches('"'));
            taken.extend(name.map(str::to_owned));
        } else if m == "---" {
            fences += 1;
        } else if let Some(n) = m.strip_prefix("machine: ").filter(|_| fences == 1) {
            taken.insert(n.trim_end().to_owned()); // inside the frontmatter only
        }
    }
    Ok(taken)
}

/// Writes `pernix.machine` and how it was chosen.
fn write_machine(git: &Git, dir: &Path, m: &MachineName, by: &str) -> Result<(), StoreError> {
    // The marker first: a crash between the two never leaves a human's name marked `default`.
    git.run(GitOp::Config, dir, &["config", "--local", MACHINE_BY, by])?;
    git.run(
        GitOp::Config,
        dir,
        &["config", "--local", "pernix.machine", m.as_str()],
    )?;
    Ok(())
}

/// `pernix.machineBy`, empty when unset.
fn read_machine_by(git: &Git, dir: &Path) -> Result<String, StoreError> {
    match git.run(
        GitOp::Config,
        dir,
        &["config", "--local", "--get", MACHINE_BY],
    ) {
        Err(StoreError::Git { code: Some(1), .. }) => Ok(String::new()),
        r => Ok(text(&r?)),
    }
}

/// `git config --local pernix.machine` -> (name, set). Invalid -> `None` + `MachineInvalid`
/// report (R5.12); unset -> `(None, false)`.
fn read_machine(
    git: &Git,
    dir: &Path,
    reports: &mut Vec<StoreError>,
) -> Result<(Machine, bool), StoreError> {
    let args = ["config", "--local", "--get", "pernix.machine"];
    let out = match git.run(GitOp::Config, dir, &args) {
        Err(StoreError::Git { code: Some(1), .. }) => return Ok((Machine(None), false)),
        r => r?,
    };
    let v = std::str::from_utf8(&out)
        .ok()
        .and_then(|s| s.strip_suffix('\n'));
    let m = v.and_then(|s| parse_machine_name(s).ok());
    if m.is_none() {
        reports.push(StoreError::MachineInvalid);
    }
    Ok((Machine(m), true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::RemoteInfo;
    use crate::testutil::Scratch;

    struct Never;
    impl PushPolicy for Never {
        fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
            false
        }
    }

    fn env(s: &Scratch) -> GitEnv {
        let (clear, set) = s.env();
        GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        }
    }

    fn opts<'a>(s: &Scratch, dir: &'a Path, login: Option<&'a str>) -> RepoOpts<'a> {
        RepoOpts {
            path: dir,
            login,
            own_logins: &[],
            policy: &Never,
            git: env(s),
            crash_at: None,
        }
    }

    fn fetching(b: Begin) -> Opening {
        match b {
            Begin::Fetch(op) => op,
            Begin::Open(..) => panic!("expected Begin::Fetch"),
        }
    }

    /// `rev-parse` of `r` in `dir`; `None` when the ref is missing.
    fn tip(s: &Scratch, dir: &Path, r: &str) -> Option<String> {
        let out = s.git(dir, &["rev-parse", "-q", "--verify", r]);
        out.status
            .success()
            .then(|| String::from_utf8_lossy(out.stdout.trim_ascii()).into_owned())
    }

    #[test]
    fn begin_with_local_branch_opens_with_open_spawns() {
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let dir = s.clone(&bare, "c");
        drop(Repo::open(&opts(&s, &dir, Some("alice")), Millis(1)).unwrap()); // local `pernix` now
        let before = crate::git::thread_spawns();
        drop(Repo::open(&opts(&s, &dir, None), Millis(2)).unwrap());
        let by_open = crate::git::thread_spawns() - before;
        let before = crate::git::thread_spawns();
        let b = Repo::begin(&opts(&s, &dir, None), Millis(2)).unwrap();
        let by_begin = crate::git::thread_spawns() - before;
        assert!(matches!(b, Begin::Open(..)), "{b:?}");
        assert_eq!(by_begin, by_open);
    }

    #[test]
    fn begin_needing_fetch_fetches_nothing_and_binds() {
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let dir = s.clone(&bare, "c");
        let op = fetching(Repo::begin(&opts(&s, &dir, Some("Alice")), Millis(1)).unwrap());
        assert_eq!(op.login(), "alice");
        assert_eq!(tip(&s, &dir, REMOTE_BRANCH), None, "no fetch ran");
        assert_eq!(tip(&s, &dir, BRANCH), None);
        assert_eq!(s.ok(&dir, &["config", "--local", "pernix.user"]), "alice\n");
    }

    #[test]
    fn finish_adopts_remote_branch() {
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let seed = s.clone(&bare, "seed");
        drop(Repo::open(&opts(&s, &seed, Some("alice")), Millis(1)).unwrap());
        s.ok(&seed, &["push", "-q", "origin", "pernix"]);
        let remote = tip(&s, &bare, BRANCH).unwrap();

        let dir = s.clone(&bare, "c");
        let op = fetching(Repo::begin(&opts(&s, &dir, Some("bob")), Millis(2)).unwrap());
        let r = op.job().run();
        let (repo, _, err) = op.finish(r, &[], &Never, Millis(3)).unwrap();
        assert_eq!(err, None);
        assert_eq!(repo.head, remote, "no new commit locally");
        assert_eq!(tip(&s, &dir, BRANCH).as_ref(), Some(&remote));
        assert_eq!(
            tip(&s, &bare, BRANCH).as_ref(),
            Some(&remote),
            "remote unchanged"
        );
    }

    #[test]
    fn finish_after_failed_fetch_creates() {
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let dir = s.clone(&bare, "c");
        let op = fetching(Repo::begin(&opts(&s, &dir, Some("alice")), Millis(1)).unwrap());
        fs::remove_dir_all(&bare).unwrap();
        let r = op.job().run();
        let (repo, _, err) = op.finish(r, &[], &Never, Millis(2)).unwrap();
        assert!(err.is_some(), "the fetch error comes back");
        assert_eq!(tip(&s, &dir, BRANCH).as_ref(), Some(&repo.head));
        assert_eq!(s.ok(&dir, &["rev-list", "--count", "pernix"]), "1\n");
        assert!(repo.data_dir().join(layout::SCHEMA_FILE).is_file());
    }

    #[test]
    fn begin_refuses_as_open() {
        let s = Scratch::new();
        let occupied = s.repo("occupied");
        fs::create_dir(occupied.join(worktree::DATA_DIR)).unwrap();
        let elsewhere = s.repo("elsewhere");
        let other = s.root.join("other").to_string_lossy().into_owned();
        s.ok(
            &elsewhere,
            &["worktree", "add", "-q", "-b", "pernix", &other],
        );
        for (dir, occupied) in [(&occupied, true), (&elsewhere, false)] {
            let o = opts(&s, dir, Some("alice"));
            let by_begin = Repo::begin(&o, Millis(1)).unwrap_err();
            if occupied {
                assert!(
                    matches!(by_begin, StoreError::PathOccupied { .. }),
                    "{by_begin:?}"
                );
            } else {
                let e = &by_begin;
                assert!(
                    matches!(e, StoreError::BranchCheckedOutElsewhere { .. }),
                    "{e:?}"
                );
            }
            assert_eq!(Repo::open(&o, Millis(1)).unwrap_err(), by_begin);
        }
    }

    #[test]
    fn commit_with_nothing_pending_spawns_nothing() {
        let s = Scratch::new();
        let dir = s.repo("r");
        let (clear, set) = s.env();
        let o = RepoOpts {
            path: &dir,
            login: Some("alice"),
            own_logins: &[],
            policy: &Never,
            git: GitEnv {
                clear,
                set,
                remove: Vec::new(),
                credential_filter: false,
            },
            crash_at: None,
        };
        let (mut repo, _) = Repo::open(&o, Millis(1)).unwrap();
        // Any spawn would now fail with `GitMissing`; the global counter races with other tests.
        repo.git.bin = s.root.join("no-such-git");
        let data = repo.data_dir().to_path_buf();
        let before = fs::read_dir(&data).unwrap().count();
        assert_eq!(repo.commit(Millis(2)), Ok(Outcome::default()));
        assert_eq!(fs::read_dir(&data).unwrap().count(), before);
        assert_eq!(
            item_of("a/items/it_0000000001/item.md"),
            ItemId::parse("it_0000000001").ok()
        );
        assert_eq!(item_of("a/quarantine.jsonl"), None);
        assert_eq!(
            sealed_dir("a/items/it_0000000001/x/y"),
            Some("a/items/it_0000000001")
        );
    }

    #[test]
    fn count_failure_after_commit_is_a_report() {
        let s = Scratch::new();
        let dir = s.repo("r");
        let (clear, set) = s.env();
        let o = RepoOpts {
            path: &dir,
            login: Some("alice"),
            own_logins: &[],
            policy: &Never,
            git: GitEnv {
                clear,
                set,
                remove: Vec::new(),
                credential_filter: false,
            },
            crash_at: None,
        };
        let (mut repo, _) = Repo::open(&o, Millis(1)).unwrap();
        repo.pending = true;
        // `rev-list` fails on an unknown remote tip, after `update-ref` landed.
        repo.remote_tip = Some("1".repeat(40));
        let before = repo.head.clone();
        let out = repo.commit(Millis(2)).unwrap();
        assert_ne!(repo.head, before);
        assert!(!repo.pending);
        assert_eq!(out.reports.len(), 1, "{out:?}");
    }

    /// Review F2, F3: the `machine` frontmatter key and the `history.jsonl` LWW machines count;
    /// a `machine:` line in the body does not. Review F4: the grep is labelled `config`.
    #[test]
    fn taken_machines_reads_frontmatter_and_history_only() {
        let s = Scratch::new();
        let dir = s.repo("r");
        let item = dir.join("alice/items/it_0000000001");
        fs::create_dir_all(&item).unwrap();
        let md = "---\nid: it_0000000001\nmachine: mac-0001\n---\nbody\nmachine: mac-0002\n";
        fs::write(item.join("item.md"), md).unwrap();
        let line = r#"{"op":"lww","itemMd":"---\nmachine: mac-0005\n---\n","wonOn":"mac-0003","lostOn":"linux-0004"}"#;
        fs::write(item.join("history.jsonl"), format!("{line}\n")).unwrap();
        s.ok(&dir, &["add", "."]);
        s.ok(&dir, &["commit", "-q", "-m", "items"]);
        let git = Git::resolve(&env(&s), None).unwrap();
        let mut got: Vec<String> = taken_machines(&git, &dir, "HEAD")
            .unwrap()
            .into_iter()
            .collect();
        got.sort();
        assert_eq!(got, ["linux-0004", "mac-0001", "mac-0003"]);
        let bad = taken_machines(&git, &dir, &"1".repeat(40));
        assert!(
            matches!(
                bad,
                Err(StoreError::Git {
                    op: GitOp::Config,
                    ..
                })
            ),
            "{bad:?}"
        );
    }

    /// 8 taken 4-hex picks, then the longer `<os>-<8 hex>` suffix (2026-12-05 ruling O1).
    #[test]
    fn free_machine_tries_short_names_then_a_longer_suffix() {
        let os = os_short();
        let taken: HashSet<String> = [format!("{os}-0001")].into();
        let mut calls = 0;
        let n = free_machine(&taken, || {
            calls += 1;
            1
        })
        .unwrap();
        assert_eq!(n.as_str(), format!("{os}-00000001"));
        assert_eq!(calls, NAME_TRIES + 1);
        let free = free_machine(&taken, || 0xbeef).unwrap();
        assert_eq!(free.as_str(), format!("{os}-beef"));
    }
}
