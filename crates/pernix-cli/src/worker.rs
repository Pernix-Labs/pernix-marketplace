//! `pernix worker dispose | sweep | rm-worktree` (C11): port of claude-marketplace
//! `dispose-worker.sh` at `b4650fd`. Orca and git only: no daemon call, no item change (R12.7).
//!
//! `terminal list` is ground truth; the release receipt is advisory, but release runs first
//! because it archives worker output. Never closed: the caller's own terminal
//! (`ORCA_TERMINAL_HANDLE`, or the live row of `ORCA_PANE_KEY`) or one an unsettled dispatch still
//! holds. Only a worktree the dispatch created (`created*`) gets the occupancy check, the reminder
//! and rm-worktree.

use std::collections::{BTreeSet, HashMap};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, thread};

use pernix_model::{AgentRole, ItemId};

use crate::cli::{Global, Worker as Cmd};
use crate::exit::Worker as Code;
use crate::orca_worker::{self as orca, Live, Row, settled};
use crate::spawn::{self, Prog};
use crate::start::scrub;
use crate::{Env, conn, orca_write};

/// Per git call: diffs and patches of a large worktree take longer than `Prog::Git`'s 5 s.
const GIT_KILL: Duration = Duration::from_secs(60);
const SETTLE_POLL_S: u64 = 2;
/// The runtime drops a closed handle from `terminal list` a beat after the close returns.
const CLOSE_RECHECKS: u32 = 5;

#[derive(Clone, Default)]
struct Wt {
    /// `<repo>::<path>`.
    id: Option<Box<str>>,
    action: Option<Box<str>>,
}

impl Wt {
    fn created(&self) -> bool {
        self.action
            .as_deref()
            .is_some_and(|a| a.starts_with("created"))
    }
    /// `<path>` of `<repo>::<path>`.
    fn path(&self) -> &str {
        let id = self.id.as_deref().unwrap_or_default();
        id.split_once("::").map_or(id, |(_, p)| p)
    }
}

struct Git {
    top: PathBuf,
    branch: String,
    common: PathBuf,
}

struct Ctx<'a> {
    exe: PathBuf,
    env: &'a Env,
    data: Option<PathBuf>,
    me: Option<String>,
    /// `ORCA_PANE_KEY`, the pane this process runs in.
    pane: Option<String>,
    dry: bool,
    abandoned: bool,
    live: Live,
    workers: Vec<Row>,
    wts: HashMap<Box<str>, Wt>,
    /// Last release receipt per dispatch.
    releases: HashMap<Box<str>, orca::Release>,
    git: Option<Git>,
    worst: Code,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

/// Runs one worker command; returns the worst exit code.
pub fn run(cmd: &Cmd, global: &Global, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let Some(exe) = orca_write::orca_source(cfg!(feature = "fake"), env).filter(|p| p.is_file())
    else {
        let _ = writeln!(err, "pernix worker: orca CLI not found");
        return Code::Usage.code();
    };
    let (dry, abandoned) = match cmd {
        Cmd::Dispose { dry_run, .. } | Cmd::Sweep { dry_run, .. } => (*dry_run, false),
        Cmd::RmWorktree {
            dry_run, abandoned, ..
        } => (*dry_run, *abandoned),
    };
    let mut c = Ctx {
        exe,
        env,
        data: conn::data_dir(global.data_dir.as_deref(), env),
        me: env
            .orca_terminal_handle
            .as_deref()
            .map(|h| h.to_string_lossy().into_owned())
            .filter(|h| !h.is_empty()),
        pane: env
            .orca_pane_key
            .as_deref()
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|p| !p.is_empty()),
        dry,
        abandoned,
        live: Live::default(),
        workers: Vec::new(),
        wts: HashMap::new(),
        releases: HashMap::new(),
        git: None,
        worst: Code::Done,
        out,
        err,
    };
    let done = match cmd {
        Cmd::Dispose {
            dispatch,
            wait_settle,
            ..
        } => c.dispose(dispatch.as_str(), *wait_settle),
        Cmd::Sweep { run, worktrees, .. } => c.sweep(run.as_deref(), *worktrees),
        Cmd::RmWorktree { dispatch, .. } => {
            c.refresh_live();
            c.list(None).and_then(|()| c.rm_worktree(dispatch.as_str()))
        }
    };
    if let Err(code) = done {
        c.worst = c.worst.max(code);
    }
    c.worst.code()
}

impl Ctx<'_> {
    fn say(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}");
    }

    fn note(&mut self, code: Code, line: &str) {
        self.worst = self.worst.max(code);
        self.say(line);
    }

    fn refresh_live(&mut self) {
        self.live = orca::terminal_list(&self.exe);
        if self.live.truncated {
            let _ = writeln!(
                self.err,
                "pernix worker: warning: terminal list truncated, a leak may be missed"
            );
        }
    }

    /// Loads `workers`; a failed list stops the command (exit 2) before any destructive step.
    fn list(&mut self, run: Option<&str>) -> Result<(), Code> {
        match orca::worker_list(&self.exe, run) {
            Some(rows) => {
                self.workers = rows;
                Ok(())
            }
            None => {
                let _ = writeln!(
                    self.err,
                    "pernix worker: worker-list failed; nothing changed"
                );
                Err(Code::Usage)
            }
        }
    }

    /// The terminal of this process: its environment handle, or the live row of its pane (C5).
    /// No daemon call: a guard that refuses more is safe without proof.
    fn mine(&self, h: &str) -> bool {
        self.me.as_deref() == Some(h)
            || self
                .pane
                .as_deref()
                .is_some_and(|p| self.live.panes.iter().any(|(k, x)| &**k == p && &**x == h))
    }

    /// R12.5 default scope: the run of the caller's own dispatch (the latest unsettled row on
    /// this terminal, else its latest row) in the unscoped `workers`.
    fn bound_run(&self) -> Option<Box<str>> {
        let rows: Vec<&Row> = self
            .workers
            .iter()
            .filter(|r| r.handle.as_deref().is_some_and(|h| self.mine(h)))
            .collect();
        let own = rows
            .iter()
            .rev()
            .find(|r| !settled(&r.status))
            .or_else(|| rows.last())?;
        orca::worker_show(&self.exe, &own.dispatch)?.run
    }

    fn is_live(&self, h: &str) -> bool {
        self.live.handles.contains(h)
    }

    fn status(&self, d: &str) -> Box<str> {
        orca::worker_show(&self.exe, d).map_or_else(|| "unknown".into(), |s| s.status)
    }

    /// `worker-show` is authoritative; `worker-list` covers a show that fails.
    fn handle_of(&self, d: &str) -> Option<Box<str>> {
        orca::worker_show(&self.exe, d)
            .and_then(|s| s.handle)
            .or_else(|| {
                self.workers
                    .iter()
                    .find(|r| &*r.dispatch == d)
                    .and_then(|r| r.handle.clone())
            })
    }

    fn worktree(&mut self, d: &str) -> Wt {
        self.show_wt(d).unwrap_or_default()
    }

    /// `None` when `worker-show` fails; only a successful show is cached.
    fn show_wt(&mut self, d: &str) -> Option<Wt> {
        if let Some(w) = self.wts.get(d) {
            return Some(w.clone());
        }
        let mut w = orca::worker_show(&self.exe, d).map(|s| Wt {
            id: s.worktree,
            action: s.action,
        })?;
        // A role start's worktree, which Orca reports as reused: created only when this start
        // recorded that very id.
        let recorded = self
            .data
            .as_ref()
            .and_then(|p| fs::read_to_string(created_record(p, d)).ok());
        if !w.created() && w.id.is_some() && recorded.as_deref() == w.id.as_deref() {
            w.action = Some("created_by_start".into());
        }
        self.wts.insert(d.into(), w.clone());
        Some(w)
    }

    /// Other unsettled dispatches in worktree `id`, as `d(status) …`; one whose show fails
    /// counts as `d(unknown)`, so a failed read refuses the removal.
    fn occupants(&mut self, d: &str, id: &str) -> String {
        let rows: Vec<Row> = self.workers.clone();
        let mut out = Vec::new();
        for r in rows
            .iter()
            .filter(|r| &*r.dispatch != d && !settled(&r.status))
        {
            match self.show_wt(&r.dispatch) {
                None => out.push(format!("{}(unknown)", r.dispatch)),
                Some(w) if w.id.as_deref() == Some(id) => {
                    out.push(format!("{}({})", r.dispatch, scrub(&r.status)));
                }
                Some(_) => {}
            }
        }
        out.join(" ")
    }

    fn rows_for(&self, h: &str) -> Vec<Row> {
        self.workers
            .iter()
            .filter(|r| r.handle.as_deref() == Some(h))
            .cloned()
            .collect()
    }

    fn release(&mut self, d: &str) {
        if let Some(r) = orca::worker_release(&self.exe, d) {
            self.releases.insert(d.into(), r);
        }
    }

    /// Releases every dispatch of one terminal, before its close; returns the owner, if a
    /// `worker-show` names one. The dispatches then share one session: only the owner's release
    /// archives it, and only the owner can be read.
    fn release_all(&mut self, ids: &[Box<str>]) -> Option<Box<str>> {
        let owner = ids
            .iter()
            .find(|d| {
                ids.len() > 1
                    && orca::worker_show(&self.exe, d).is_some_and(|s| s.owner.as_ref() == Some(*d))
            })
            .cloned();
        if let Some(o) = &owner {
            self.release(o);
        }
        for d in ids.iter().filter(|d| Some(*d) != owner.as_ref()) {
            self.release(d);
        }
        owner
    }

    /// `owner`: the dispatch that holds the archive of `d`'s session; `None`: `d` itself.
    fn report_archive(&mut self, d: &str, owner: Option<&str>) {
        let owner = owner.unwrap_or(d);
        let a = self.releases.get(owner).map_or("none", |r| &*r.archive);
        let line = if a == "none" || a.starts_with("none:") {
            format!("  {d}  archive: none — no transcript kept")
        } else {
            format!(
                "  {d}  archive: {}  read: orca orchestration worker-read --dispatch {owner}",
                scrub(a)
            )
        };
        self.say(&line);
    }

    /// The worktree this dispatch created outlives its terminal.
    fn report_worktree(&mut self, d: &str) {
        let w = self.worktree(d);
        if w.created() {
            let id = scrub(w.id.as_deref().unwrap_or_default());
            self.say(&format!(
                "  {d}  worktree still alive: {} — remove when no longer needed: orca worktree rm --worktree \"id:{id}\"",
                scrub(w.path())
            ));
        }
    }

    /// Guards, force close, confirm against `terminal list`. True when closed.
    fn close(&mut self, h: &str, label: &str) -> bool {
        let hs = scrub(h);
        if self.mine(h) {
            self.note(
                Code::OwnTerminal,
                &format!("{label}  {hs}  REFUSED: coordinator's own terminal"),
            );
            return false;
        }
        let blockers = unsettled(&self.rows_for(h));
        if !blockers.is_empty() {
            self.note(
                Code::LiveDispatch,
                &format!("{label}  {hs}  REFUSED: live dispatch on this terminal: {blockers}"),
            );
            return false;
        }
        if self.dry {
            self.say(&format!("{label}  {hs}  would close"));
            return false;
        }
        orca::terminal_close(&self.exe, h, orca::ORCA_CALL_KILL);
        self.refresh_live();
        for _ in 0..CLOSE_RECHECKS {
            if !self.is_live(h) {
                break;
            }
            thread::sleep(Duration::from_secs(1));
            self.refresh_live();
        }
        if self.is_live(h) {
            self.note(
                Code::StillAlive,
                &format!(
                    "{label}  {hs}  STILL ALIVE after close — report this handle (thread, or ask your foreman)"
                ),
            );
            return false;
        }
        self.say(&format!("{label}  {hs}  closed"));
        true
    }

    fn dispose(&mut self, d: &str, wait: u64) -> Result<(), Code> {
        self.refresh_live();
        self.list(None)?;
        // Settlement lags the worker_done mail by seconds.
        let mut waited = 0;
        loop {
            let s = self.status(d);
            if settled(&s) {
                break;
            }
            if waited >= wait {
                let _ = writeln!(
                    self.err,
                    "{d}  not settled after {wait}s (status: {}) — still running; not disposed",
                    scrub(&s)
                );
                return Err(Code::LiveDispatch);
            }
            thread::sleep(Duration::from_secs(SETTLE_POLL_S));
            waited += SETTLE_POLL_S;
        }
        self.list(None)?; // the first snapshot predates settlement
        let w = self.worktree(d);
        if let Some(id) = w.id.as_deref().filter(|_| w.created()) {
            let occ = self.occupants(d, id);
            if !occ.is_empty() {
                let _ = writeln!(
                    self.err,
                    "{d}  REFUSED: worktree still occupied — dispose these first: {occ}\n  worktree: {}",
                    scrub(w.path())
                );
                return Err(Code::Occupied);
            }
        }
        let handle = self.handle_of(d);
        // A revision reuses its author's terminal: every dispatch that ran there goes with it.
        let mut ran: Vec<Box<str>> = vec![d.into()];
        let rows = handle.as_deref().map_or(Vec::new(), |h| self.rows_for(h));
        if unsettled(&rows).is_empty() {
            ran.extend(rows.into_iter().map(|r| r.dispatch).filter(|r| **r != *d));
        }
        let (owner, state) = if self.dry {
            (None, "dry-run")
        } else {
            let owner = self.release_all(&ran);
            (
                owner,
                self.releases.get(d).map_or("cli_error", |r| &*r.state),
            )
        };
        let state = scrub(state);
        let done = match &handle {
            Some(h) if self.is_live(h) => self.close(h, d),
            h => {
                let at = h
                    .as_ref()
                    .map_or_else(|| "(no terminal)".into(), |h| format!("{}  gone", scrub(h)));
                self.say(&format!("{d}  {at}  released={state}"));
                true
            }
        };
        for r in &ran {
            if done && !self.dry {
                self.report_archive(r, owner.as_deref());
            }
            if done || self.dry {
                self.report_worktree(r);
            }
        }
        Ok(())
    }

    /// By live terminal, not by worker row: a run accumulates many long-dead rows.
    /// A terminal Orca marks as kept open stays open, unreleased: started with `--keep-open` (a doc
    /// author) or in a new worktree (a coordinator, a task worker, a reviewer). So does the terminal
    /// of a `pernix role start`, which Orca calls external and never marks.
    fn sweep(&mut self, run: Option<&str>, worktrees: bool) -> Result<(), Code> {
        self.refresh_live();
        self.list(run)?;
        if run.is_none()
            && let Some(bound) = self.bound_run()
        {
            self.list(Some(&bound))?;
        }
        let queue: BTreeSet<Box<str>> = self.live.handles.iter().cloned().collect();
        let mut found = 0;
        for h in &queue {
            if self.mine(h) {
                continue;
            }
            let rows = self.rows_for(h);
            if rows.is_empty() {
                continue; // not a worker terminal (or not in this run)
            }
            let keep = unsettled(&rows);
            if !keep.is_empty() {
                self.say(&format!("skip  {}  live dispatch: {keep}", scrub(h)));
                continue;
            }
            found += 1;
            let ids: Vec<Box<str>> = rows.into_iter().map(|r| r.dispatch).collect();
            let label = ids.join(",");
            let role = self
                .data
                .as_ref()
                .is_some_and(|p| role_record(p, h).is_file());
            // Per terminal: after a revision only the newest dispatch carries Orca's mark.
            if let Some(marked) = ids
                .iter()
                .find(|d| role || orca::worker_show(&self.exe, d).is_some_and(|s| s.kept))
            {
                self.say(&format!(
                    "{label}  {}  kept open — close it with: pernix worker dispose {marked}",
                    scrub(h)
                ));
                continue;
            }
            let owner = if self.dry {
                None
            } else {
                self.release_all(&ids)
            };
            let closed = self.close(h, &label);
            if closed || self.dry {
                for d in &ids {
                    if !self.dry {
                        self.report_archive(d, owner.as_deref());
                    }
                    self.report_worktree(d);
                }
            }
        }
        if found == 0 {
            self.say("sweep clean — no leaked worker terminals");
        }
        if !worktrees {
            return Ok(());
        }
        // Closeout: no worktree created by this run's dispatches may remain.
        let rows: BTreeSet<(Box<str>, Box<str>)> = self
            .workers
            .iter()
            .map(|r| (r.dispatch.clone(), r.status.clone()))
            .collect();
        let mut left = 0;
        for (d, s) in &rows {
            let w = self.worktree(d);
            if !w.created() || w.id.is_none() || !Path::new(w.path()).is_dir() {
                continue;
            }
            left += 1;
            if !settled(s) {
                self.note(
                    Code::LiveDispatch,
                    &format!(
                        "skip  worktree {}  live dispatch: {d}({})",
                        scrub(w.path()),
                        scrub(s)
                    ),
                );
                continue;
            }
            self.rm_worktree(d)?;
        }
        if left == 0 {
            self.say("worktrees clean — none left by this run");
        }
        Ok(())
    }

    /// Removes the worktree `d` created and its local branch; archives first, never discards.
    /// `Err` only when the cwd is no git checkout (stops a sweep).
    fn rm_worktree(&mut self, d: &str) -> Result<(), Code> {
        let w = self.worktree(d);
        if !w.created() {
            self.say(&format!(
                "{d}  no worktree created by this dispatch — nothing to remove"
            ));
            return Ok(());
        }
        let (id, p) = (w.id.clone().unwrap_or_default(), PathBuf::from(w.path()));
        let ps = scrub(&p.to_string_lossy());
        if !p.is_dir() {
            self.say(&format!("{d}  worktree already gone: {ps}"));
            return Ok(());
        }
        let s = self.status(d);
        if !settled(&s) {
            let line = format!(
                "{d}  REFUSED: dispatch not settled ({}) — dispose it first",
                scrub(&s)
            );
            self.note(Code::LiveDispatch, &line);
            return Ok(());
        }
        if let Some(h) = self.handle_of(d).filter(|h| self.is_live(h)) {
            let line = format!(
                "{d}  REFUSED: its terminal {} is still open — dispose it first",
                scrub(&h)
            );
            self.note(Code::LiveDispatch, &line);
            return Ok(());
        }
        let occ = self.occupants(d, &id);
        if !occ.is_empty() {
            self.note(
                Code::Occupied,
                &format!("{d}  REFUSED: worktree still occupied — dispose these first: {occ}"),
            );
            return Ok(());
        }
        if self.git.is_none() {
            match self.git_ctx() {
                Ok(g) => self.git = Some(g),
                Err(e) => {
                    let _ = writeln!(
                        self.err,
                        "pernix worker: rm-worktree runs from the spec branch checkout ({e})"
                    );
                    return Err(Code::Usage);
                }
            }
        }
        if let Err(e) = self.rm_checked(d, &id, &p, &ps) {
            self.note(
                Code::Usage,
                &format!("{d}  REFUSED: {e} — worktree kept: {ps}"),
            );
        }
        Ok(())
    }

    /// rm-worktree after the Orca guards. `Err`: a git or archive step failed, nothing deleted.
    fn rm_checked(&mut self, d: &str, id: &str, p: &Path, ps: &str) -> Result<(), String> {
        let (top, branch, common) = {
            let g = self.git.as_ref().ok_or("no git checkout")?;
            (g.top.clone(), g.branch.clone(), g.common.clone())
        };
        if self.common_dir(p)? != common {
            return Err(format!(
                "{ps} is not a worktree of {}; run from the spec branch checkout",
                top.display()
            ));
        }
        let br = self.git_line(p, &["branch", "--show-current"])?;
        let sha = self.git_line(p, &["rev-parse", "HEAD"])?;
        let head = self.git_line(&top, &["rev-parse", "HEAD"])?;
        let merged = self
            .git(&top, &["merge-base", "--is-ancestor", &sha, &head])?
            .status
            .success();
        if !merged && !self.abandoned {
            let br_s = if br.is_empty() { &sha } else { &br };
            let into = if branch.is_empty() { "HEAD" } else { &branch };
            self.note(
                Code::NotMerged,
                &format!(
                    "{d}  REFUSED: {br_s} is not merged into {into} — worktree kept: {ps}. Merge it, or abandon it: pernix worker rm-worktree {d} --abandoned"
                ),
            );
            return Ok(());
        }
        // --no-optional-locks: status must not rewrite the index (ruling b: as found).
        let dirty = !self
            .git_ok(p, &["--no-optional-locks", "status", "--porcelain"])?
            .is_empty();
        let b = if br.is_empty() { "-" } else { &br };
        if self.dry {
            self.say(&format!(
                "{d}  would remove worktree {ps} and branch {b} (merged={} dirty={})",
                u8::from(merged),
                u8::from(dirty)
            ));
            return Ok(());
        }
        let (saved, index) = self.archive(d, p, dirty, (!merged).then_some((&*head, &*sha)))?;
        let archived = if saved.is_empty() {
            String::new()
        } else {
            let files: Vec<String> = saved.iter().map(|f| f.display().to_string()).collect();
            format!("  archived: {}", files.join(" "))
        };
        orca::worktree_rm(&self.exe, id, dirty, orca::ORCA_CALL_KILL);
        if p.is_dir() {
            // Ruling (b): the worktree stays, so its index goes back to as found.
            let line = restore(
                index.as_ref(),
                format!(
                    "{d}  worktree STILL PRESENT after orca worktree rm: {ps} — report it (thread, or ask your foreman){archived}"
                ),
            );
            self.note(Code::StillAlive, &line);
            return Ok(());
        }
        let mut rnote = String::new();
        let local = format!("refs/heads/{br}");
        if !br.is_empty()
            && self
                .git(&top, &["show-ref", "--verify", "--quiet", &local])?
                .status
                .success()
        {
            let remote = self
                .git_line(&top, &["config", &format!("branch.{br}.remote")])
                .ok()
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| "origin".into());
            if self.git_ok(&top, &["branch", "-D", &br]).is_err() {
                self.note(
                    Code::Usage,
                    &format!(
                        "{d}  worktree removed: {ps}, but branch delete failed: {br}{archived}"
                    ),
                );
                return Ok(());
            }
            let rref = format!("refs/remotes/{remote}/{br}");
            if self
                .git(&top, &["show-ref", "--verify", "--quiet", &rref])?
                .status
                .success()
            {
                // RG5: the remote delete stays a caller choice.
                rnote = format!("; remote branch kept: git push {remote} --delete {br}");
            }
        }
        self.say(&format!(
            "{d}  worktree removed: {ps}  branch deleted: {b}{rnote}{archived}"
        ));
        Ok(())
    }

    /// Archives uncommitted edits (diff) and, given `(head, sha)`, unmerged commits (patch) to
    /// `<data>/archives/<d>/`, owner-only. Ruling (b): the index is saved before `add -A` and put
    /// back when any step fails; working files are never touched. Returns the files and the
    /// saved index (path, bytes before `add -A`).
    fn archive(
        &self,
        d: &str,
        p: &Path,
        dirty: bool,
        unmerged: Option<(&str, &str)>,
    ) -> Result<(Vec<PathBuf>, Option<Index>), String> {
        if !dirty && unmerged.is_none() {
            return Ok((Vec::new(), None));
        }
        let data = self.data.as_ref().ok_or("could not archive: no data dir")?;
        let dir = data.join("archives").join(d);
        owner_dir(&dir).map_err(|e| format!("could not archive to {}: {e}", dir.display()))?;
        let name = p
            .file_name()
            .map_or_else(|| "worktree".into(), |n| n.to_string_lossy().into_owned());
        let mut saved = Vec::new();
        let mut index = None;
        if dirty {
            let path = PathBuf::from(self.git_line(
                p,
                &["rev-parse", "--path-format=absolute", "--git-path", "index"],
            )?);
            // Only a missing index means "none"; any other read error refuses before `add -A`.
            let before = match fs::read(&path) {
                Ok(b) => Some(b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("could not save index {}: {e}", path.display())),
            };
            let file = dir.join(format!("{name}-uncommitted.diff"));
            let r = self.git_ok(p, &["add", "-A"]).and_then(|_| {
                let diff = self.git_ok(p, &["diff", "--cached", "--binary", "HEAD"])?;
                owner_file(&file, &diff).map_err(|e| format!("{}: {e}", file.display()))
            });
            index = Some((path, before));
            if let Err(e) = r {
                return Err(restore(
                    index.as_ref(),
                    format!("could not archive uncommitted edits: {e}"),
                ));
            }
            saved.push(file);
        }
        if let Some((head, sha)) = unmerged {
            let file = dir.join(format!("{name}-commits.patch"));
            let r = self
                .git_ok(p, &["format-patch", "--stdout", &format!("{head}..{sha}")])
                .and_then(|patch| {
                    owner_file(&file, &patch).map_err(|e| format!("{}: {e}", file.display()))
                });
            if let Err(e) = r {
                return Err(restore(
                    index.as_ref(),
                    format!("could not archive unmerged commits: {e}"),
                ));
            }
            saved.push(file);
        }
        Ok((saved, index))
    }

    fn git_ctx(&self) -> Result<Git, String> {
        let top = PathBuf::from(
            self.git_line(Path::new("."), &["rev-parse", "--show-toplevel"])
                .map_err(|_| "cwd is not a git repo".to_owned())?,
        );
        Ok(Git {
            branch: self.git_line(&top, &["branch", "--show-current"])?,
            common: self.common_dir(&top)?,
            top,
        })
    }

    fn common_dir(&self, dir: &Path) -> Result<PathBuf, String> {
        let c = self.git_line(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        fs::canonicalize(&c).map_err(|e| format!("{c}: {e}"))
    }

    fn git(&self, dir: &Path, args: &[&str]) -> Result<spawn::Output, String> {
        let mut a: Vec<&OsStr> = vec![OsStr::new("-C"), dir.as_os_str()];
        a.extend(args.iter().map(OsStr::new));
        spawn::run(Prog::Git, &a, &[], GIT_KILL, self.env)
            .map_err(|e| format!("git {}: {e}", args.join(" ")))
    }

    /// Stdout of a successful git call, else its stderr as the error.
    fn git_ok(&self, dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
        let o = self.git(dir, args)?;
        if o.status.success() {
            return Ok(o.stdout);
        }
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(o.stderr.trim_ascii())
        ))
    }

    fn git_line(&self, dir: &Path, args: &[&str]) -> Result<String, String> {
        let o = self.git_ok(dir, args)?;
        Ok(String::from_utf8_lossy(o.trim_ascii()).into_owned())
    }
}

/// Ids of the dispatches in `rows` still holding the terminal, as `d(status) …`.
fn unsettled(rows: &[Row]) -> String {
    rows.iter()
        .filter(|r| !settled(&r.status))
        .map(|r| format!("{}({})", r.dispatch, scrub(&r.status)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A saved git index: its path and bytes (`None`: there was none).
type Index = (PathBuf, Option<Vec<u8>>);

/// Puts the saved index back (`None` bytes: there was none); returns `err`, extended on failure.
fn restore(index: Option<&Index>, err: String) -> String {
    let r = match index {
        Some((p, Some(b))) => fs::write(p, b),
        Some((p, None)) => fs::remove_file(p).or_else(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(e)
            }
        }),
        None => Ok(()),
    };
    match r {
        Ok(()) => err,
        Err(e) => format!("{err}; index restore failed: {e}"),
    }
}

/// `<data>/created-worktrees/<d>`: the Orca id of the worktree a role start created for `d`.
fn created_record(data: &Path, d: &str) -> PathBuf {
    data.join("created-worktrees").join(d)
}

/// Records, owner-only, that the start of dispatch `d` created worktree `id`.
pub fn record_created(data: &Path, d: &str, id: &str) -> std::io::Result<()> {
    let p = created_record(data, d);
    owner_dir(p.parent().unwrap_or(data))?;
    owner_file(&p, id.as_bytes())
}

/// `<data>/role-starts/<h>`: `pernix role start` opened terminal `h`, one line `<item> <role>`.
pub fn role_record(data: &Path, h: &str) -> PathBuf {
    data.join("role-starts").join(h)
}

/// Records, owner-only, that terminal `h` is a role start of `item` in `role`: a sweep keeps it,
/// and a run worker that waits reads its role from it (wait-permission D7).
pub fn record_role(data: &Path, h: &str, item: ItemId, role: AgentRole) -> std::io::Result<()> {
    let p = role_record(data, h);
    owner_dir(p.parent().unwrap_or(data))?;
    owner_file(&p, format!("{item} {}\n", role.as_str()).as_bytes())
}

fn owner_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)?;
    #[cfg(unix)]
    fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

fn owner_file(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(file)?.write_all(bytes)?;
    #[cfg(unix)]
    fs::set_permissions(file, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wt_path_and_created() {
        let w = Wt {
            id: Some("r1::/s/wt::x".into()),
            action: Some("created_child".into()),
        };
        assert_eq!(w.path(), "/s/wt::x");
        assert!(w.created());
        let r = Wt {
            id: None,
            action: Some("reused".into()),
        };
        assert_eq!(r.path(), "");
        assert!(!r.created());
    }

    #[test]
    fn unsettled_lists_live_rows() {
        let row = |d: &str, s: &str| Row {
            dispatch: d.into(),
            status: s.into(),
            handle: None,
        };
        assert_eq!(
            unsettled(&[row("a", "completed"), row("b", "dispatched"), row("c", "x")]),
            "b(dispatched) c(x)"
        );
        assert_eq!(unsettled(&[]), "");
    }
}
