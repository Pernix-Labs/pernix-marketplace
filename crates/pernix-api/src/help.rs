//! The help lane (ADR 0001, Help chats 1, design section 5): takes the jobs of `Core::help_job`, does
//! each on a thread of its own off the core lock, and folds the result back with the newest Orca
//! view. Core gives a terminal its next job only after the one before, except a close: that one
//! may overtake a question still being typed. The only caller of `pernix_orca::help`.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use std::{fs, io};

use pernix_engine::help::{HelpCtx, HelpJob, HelpResult, StartFail, Typed, spellings};
use pernix_engine::orca::{Published, Shared, up};
use pernix_engine::pernix_orca::{Config, ErrorKind, Focus, Sections, help as orca};
use pernix_engine::{Clock, Core};
use pernix_model::chat::HelpState;
use pernix_model::{Handle, HelpAgent, RoleAgent};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::assist::Assist;
use crate::{pool, published, sleep_or_never};

/// Lane restart delay after a panic: 1 s doubling to 60 s, reset after a good turn.
const FIRST: Duration = Duration::from_secs(1);
const CAP: Duration = Duration::from_secs(60);
/// While a question or a setup runs Orca is read this often at least.
const READ_EVERY: Duration = Duration::from_secs(5);
/// Jobs taken in one turn of the lane; more follow in the next one.
const JOBS_MAX: usize = 8;
/// OpenCode is listed idle before its input box takes text (`settle` in `pernix-cli/src/role.rs`).
const OPENCODE_SETTLE: Duration = Duration::from_secs(2);
/// Longest wait for a fresh repo list after a refused start.
const REPOS_WAIT: Duration = Duration::from_secs(5);

const TITLE: &str = "Pernix Help";
const NO_ORCA: &str = "Pernix can't reach Orca.";

/// The manual in the help folder: the files of this version.
const MANUAL: [(&str, &str); 5] = [
    ("pernix.md", include_str!("../../../README.md")),
    (
        "commands.md",
        include_str!("../../../pernix/skills/pernix/SKILL.md"),
    ),
    (
        "experts.md",
        include_str!("../../../pernix/skills/pernix/experts.md"),
    ),
    (
        "foreman.md",
        include_str!("../../../pernix/agents/pernix-foreman.md"),
    ),
    (
        "coordinator.md",
        include_str!("../../../pernix/skills/pernix-coordinator/SKILL.md"),
    ),
];

/// What the lane works with.
pub(crate) struct Parts {
    pub core: Arc<Mutex<Core>>,
    pub shared: Arc<Shared>,
    pub clock: Arc<dyn Clock>,
    pub orca: Config,
    pub assist: Arc<Assist>,
    pub text: &'static str,
    pub folder: PathBuf,
    pub progress: Arc<Progress>,
}

/// How far the lane is, for tests that wait for it.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    /// Odd while a turn runs.
    pub turn: AtomicU64,
    /// Jobs given whose result was not taken yet.
    pub jobs: AtomicU64,
}

/// The result of a job, and whether it opened an OpenCode terminal.
type Done = (HelpResult, bool);

/// What the threads work with.
struct Tools {
    shared: Arc<Shared>,
    clock: Arc<dyn Clock>,
    orca: Config,
    text: &'static str,
    folder: PathBuf,
}

/// The current view with read times of its own. The published ones are shared by all views, so
/// those of a newer read could stand beside older rows.
pub(crate) fn steady(shared: &Shared) -> Published {
    loop {
        let p = published(shared);
        let fresh = std::array::from_fn(|i| AtomicU64::new(p.fresh[i].load(Ordering::Acquire)));
        // A read swaps its rows in first and stamps them then: still the same view, still its stamps.
        if Arc::ptr_eq(&p, &published(shared)) {
            return Published {
                fresh: Arc::new(fresh),
                ..(*p).clone()
            };
        }
    }
}

/// Asks the Orca thread for one read.
pub(crate) fn read_orca(shared: &Shared) {
    shared.read_now.store(true, Ordering::Release);
    shared.thread.unpark();
}

/// Runs until aborted (with `serve`).
pub(crate) async fn lane(l: Parts) {
    let boot = boot_id();
    let tools = Arc::new(Tools {
        shared: Arc::clone(&l.shared),
        clock: l.clock,
        orca: l.orca,
        text: l.text,
        folder: l.folder,
    });
    let (tx, mut rx) = mpsc::unbounded_channel::<Done>();
    let mut backoff = FIRST;
    let wake = loop {
        match pool(&l.core, |c| c.help_wake()).await {
            Some(w) => break w,
            None => failed(&mut backoff).await,
        }
    };
    let mut done: Option<HelpResult> = None;
    let mut again = false;
    let mut read = Instant::now();
    // OpenCode terminals nothing was typed into yet.
    let mut fresh: HashSet<Handle> = HashSet::new();
    let mut state = None;
    loop {
        // Outside the closure: jobs that core gave away before a panic are still done.
        let jobs = Arc::new(Mutex::new(Vec::new()));
        l.progress.turn.fetch_add(1, Ordering::AcqRel);
        let turn = pool(&l.core, {
            let (jobs, tools) = (Arc::clone(&jobs), Arc::clone(&tools));
            let (boot, done) = (boot.clone(), done.clone());
            move |c| {
                let p = steady(&tools.shared);
                let ctx = HelpCtx {
                    p: &p,
                    boot: &boot,
                    folder: &tools.folder,
                };
                c.fold_help(done, &ctx);
                for _ in 0..JOBS_MAX {
                    let Some(j) = c.help_job(&ctx) else { break };
                    lock(&jobs).push(j);
                }
                (c.help_due(&ctx), c.help_view().state, up(&p.state))
            }
        })
        .await;
        let reachable = turn.as_ref().is_some_and(|t| t.2);
        for job in std::mem::take(&mut *lock(&jobs)) {
            let settle = match &job {
                HelpJob::Type { handle, .. } if fresh.remove(handle) => OPENCODE_SETTLE,
                _ => Duration::ZERO,
            };
            l.progress.jobs.fetch_add(1, Ordering::AcqRel);
            give(&l.core, &l.assist, &tools, &tx, job, reachable, settle);
        }
        l.progress.turn.fetch_add(1, Ordering::AcqRel);
        let Some((due, now, _)) = turn else {
            // The result is taken once more, then dropped: it may be what fails.
            if std::mem::replace(&mut again, true) {
                (done, again) = (None, false);
            }
            failed(&mut backoff).await;
            continue;
        };
        (done, again, backoff) = (None, false, FIRST);
        if state.replace(now).is_some_and(|s| s != now)
            && now == HelpState::Ready
            && orca::HIDE_ENTRY
        {
            let tools = Arc::clone(&tools);
            let hide = move || {
                let folder = tools.folder.to_string_lossy();
                if let Err(e) = orca::hide_entry(&mut orca::cli(&tools.orca), &folder) {
                    eprintln!("pernixd: help folder stays visible in Orca: {e:?}");
                }
            };
            let _ = std::thread::Builder::new().spawn(hide);
        }
        if due.is_some_and(|d| d <= FIRST) && read.elapsed() >= READ_EVERY {
            read = Instant::now();
            read_orca(&l.shared);
        }
        tokio::select! {
            r = rx.recv() => {
                if let Some((HelpResult::Started { result: Ok(h), .. }, true)) = &r {
                    fresh.insert(*h);
                }
                done = r.map(|(d, _)| d);
                l.progress.jobs.fetch_sub(1, Ordering::AcqRel);
                read = Instant::now();
                read_orca(&l.shared);
            }
            () = wake.notified() => {}
            () = sleep_or_never(due) => {}
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn failed(backoff: &mut Duration) {
    let d = *backoff;
    *backoff = (d * 2).min(CAP);
    eprintln!("pernixd: help lane panicked; retry in {} s", d.as_secs());
    tokio::time::sleep(d).await;
}

/// Does `job`. Its result always comes back: core waits for it.
fn give(
    core: &Arc<Mutex<Core>>,
    assist: &Arc<Assist>,
    tools: &Arc<Tools>,
    tx: &mpsc::UnboundedSender<Done>,
    job: HelpJob,
    reachable: bool,
    settle: Duration,
) {
    // Without Orca surely nothing was done.
    if !reachable {
        let _ = tx.send((undone(&job, StartFail::Unreachable), false));
        return;
    }
    let (tools, tx) = (Arc::clone(tools), tx.clone());
    let HelpJob::Start { agent, .. } = &job else {
        return thread(tools, tx, job, settle);
    };
    let (agent, core, assist) = (*agent, Arc::clone(core), Arc::clone(assist));
    tokio::spawn(async move {
        match unusable(&core, &assist, &agent).await {
            Some(f) => drop(tx.send((undone(&job, f), false))),
            None => thread(tools, tx, job, settle),
        }
    });
}

/// Why `agent` surely can't run now (R4.3): the reasons of `GET /api/help/agents`.
async fn unusable(
    core: &Arc<Mutex<Core>>,
    assist: &Assist,
    agent: &RoleAgent,
) -> Option<StartFail> {
    let m = pool(core, |c| Arc::clone(c.matrix())).await?;
    let row = assist.help_agent(&m, agent.agent.as_str()).await?;
    match row {
        HelpAgent {
            usable: false,
            reason: Some(r),
            ..
        } if &*r == "Not signed in" => Some(StartFail::SignedOut),
        HelpAgent { usable: false, .. } => Some(StartFail::Missing),
        _ => None,
    }
}

/// The result of a job that surely did nothing; a start failed for `f`.
fn undone(job: &HelpJob, f: StartFail) -> HelpResult {
    match job {
        HelpJob::Setup { .. } => HelpResult::Setup(Err(NO_ORCA.into())),
        HelpJob::Start { owner, .. } => HelpResult::Started {
            owner: owner.clone(),
            result: Err(f),
        },
        HelpJob::Type { chat, n, .. } => HelpResult::Typed {
            chat: *chat,
            n: *n,
            result: Typed::Failed,
        },
        // The next reads show whether the agent stopped; if not, its terminal is closed.
        HelpJob::Escape { handle, .. } => HelpResult::Escaped { handle: *handle },
        HelpJob::Close { handle } => HelpResult::Closed {
            handle: *handle,
            ok: false,
        },
    }
}

/// The result of a job that ended nobody knows where.
fn unclear(job: &HelpJob) -> HelpResult {
    match job {
        HelpJob::Setup { .. } => HelpResult::Setup(Err("The folder of Help can't be made.".into())),
        HelpJob::Type { chat, n, .. } => HelpResult::Typed {
            chat: *chat,
            n: *n,
            result: Typed::Unclear,
        },
        _ => undone(job, StartFail::Unclear),
    }
}

fn thread(tools: Arc<Tools>, tx: mpsc::UnboundedSender<Done>, job: HelpJob, settle: Duration) {
    let (again, back) = (job.clone(), tx.clone());
    let work = move || {
        let opencode =
            matches!(&job, HelpJob::Start { agent, .. } if agent.agent.as_str() == "opencode");
        std::thread::sleep(settle);
        let _ = tx.send((run(&job, |j| tools.work(j)), opencode));
    };
    let started = std::thread::Builder::new()
        .name("pernix-help".into())
        .spawn(work);
    if started.is_err() {
        let _ = back.send((undone(&again, StartFail::Failed), false));
    }
}

/// A job that panics ended nobody knows where.
fn run(job: &HelpJob, work: impl FnOnce(&HelpJob) -> HelpResult) -> HelpResult {
    catch_unwind(AssertUnwindSafe(|| work(job))).unwrap_or_else(|_| {
        eprintln!("pernixd: a help job panicked");
        unclear(job)
    })
}

impl Tools {
    fn work(&self, job: &HelpJob) -> HelpResult {
        match job {
            HelpJob::Setup { .. } => HelpResult::Setup(self.setup()),
            HelpJob::Start {
                owner,
                agent,
                folders,
            } => HelpResult::Started {
                owner: owner.clone(),
                result: self.start(agent, folders),
            },
            HelpJob::Type {
                chat,
                n,
                handle,
                text,
            } => {
                let sent = orca::send(&mut orca::cli(&self.orca), handle.as_str(), text);
                HelpResult::Typed {
                    chat: *chat,
                    n: *n,
                    result: match sent {
                        Ok(()) => Typed::Done,
                        Err(e) if orca::nothing_done(&e) => Typed::Failed,
                        Err(_) => Typed::Unclear,
                    },
                }
            }
            HelpJob::Escape { handle, times } => {
                let mut cli = orca::cli(&self.orca);
                for _ in 0..*times {
                    if let Err(e) = orca::escape(&mut cli, handle.as_str()) {
                        eprintln!("pernixd: help: Escape: {e:?}");
                    }
                }
                HelpResult::Escaped { handle: *handle }
            }
            HelpJob::Close { handle } => {
                let closed = Focus::new(&self.orca).close(handle.as_str());
                let ok = match &closed {
                    Ok(()) => true,
                    Err(ErrorKind::Remote { code, .. }) => &**code == "terminal_not_found",
                    Err(_) => false,
                };
                HelpResult::Closed {
                    handle: *handle,
                    ok,
                }
            }
        }
    }

    /// The folder with its files, and its entry in Orca.
    fn setup(&self) -> Result<Box<str>, Box<str>> {
        if self.in_git() {
            return Err("The folder of Help lies in a git repository.".into());
        }
        self.files()
            .map_err(|_| "The folder of Help can't be made.")?;
        let folder = self.folder.to_string_lossy();
        let mut cli = orca::cli(&self.orca);
        if let Some(id) = self.entry() {
            // Orca's list doesn't say whether a person hid it. Shown already: nothing changes.
            let _ = orca::unhide_entry(&mut cli, &folder);
            return Ok(id);
        }
        match orca::add_entry(&mut cli, &folder) {
            Ok(()) => Ok(self
                .entry()
                .unwrap_or_else(|| format!("path:{folder}").into())),
            Err(ErrorKind::Remote { message, .. }) => {
                Err(format!("Orca refused the folder of Help: {message}").into())
            }
            Err(_) => Err(NO_ORCA.into()),
        }
    }

    /// Whether the folder lies in a git repository, as written or behind links.
    fn in_git(&self) -> bool {
        let git = |d: &Path| d.join(".git").exists();
        spellings(&self.folder)
            .iter()
            .any(|f| f.ancestors().any(git))
    }

    /// The folder as Orca lists it, else as written: a terminal opens in the path Orca knows.
    fn listed(&self) -> String {
        let p = published(&self.shared);
        let folder = spellings(&self.folder);
        p.snap
            .repos
            .rows
            .iter()
            .find(|r| folder.iter().any(|f| f == Path::new(&*r.path)))
            .map_or_else(
                || self.folder.to_string_lossy().into_owned(),
                |r| r.path.to_string(),
            )
    }

    /// Orca's id of the folder's entry.
    fn entry(&self) -> Option<Box<str>> {
        let p = published(&self.shared);
        let folder = spellings(&self.folder);
        let mut repos = p.snap.repos.rows.iter();
        let r = repos.find(|r| folder.iter().any(|f| f == Path::new(&*r.path)))?;
        Some(r.id.clone())
    }

    fn start(&self, agent: &RoleAgent, folders: &[PathBuf]) -> Result<Handle, StartFail> {
        let folders: Vec<&str> = folders.iter().filter_map(|f| f.to_str()).collect();
        let command = pernix_engine::rules::help::help_command(
            agent.agent.as_str(),
            agent.model.as_ref().map(|m| m.as_str()),
            agent.effort.as_ref().map(|e| e.as_str()),
            &folders,
        )
        .map_err(|_| StartFail::Failed)?;
        if self.in_git() {
            eprintln!("pernixd: help folder lies in a git repository");
            return Err(StartFail::Failed);
        }
        // At each start: an update of Pernix needs no new setup (R3.10).
        self.files().map_err(|e| {
            eprintln!("pernixd: help folder: {e}");
            StartFail::Failed
        })?;
        let folder = self.listed();
        match orca::create(&mut orca::cli(&self.orca), &folder, TITLE, &command) {
            Ok(h) => Handle::new(&h).ok_or(StartFail::Unclear),
            Err(ErrorKind::CliNotFound) => Err(StartFail::Unreachable),
            Err(e) => {
                eprintln!("pernixd: help: start: {e:?}");
                // Orca opens nothing in a folder it doesn't know.
                if matches!(e, ErrorKind::Remote { .. }) && self.folder_unknown() {
                    Err(StartFail::Folder)
                } else if orca::nothing_done(&e) {
                    Err(StartFail::Failed)
                } else {
                    Err(StartFail::Unclear)
                }
            }
        }
    }

    /// Whether a repo list read from now on lacks the folder.
    fn folder_unknown(&self) -> bool {
        let (from, t0) = (self.clock.mono_ms(), std::time::Instant::now());
        read_orca(&self.shared);
        while t0.elapsed() < REPOS_WAIT {
            let p = steady(&self.shared);
            let fresh = p.ages(from).iter().any(|a| {
                let (section, _, age) = a;
                *section == Sections::REPOS && *age == Some(0)
            });
            if fresh {
                return up(&p.state) && self.entry().is_none();
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    /// Writes what differs: the instructions under both names agents look for, and the manual.
    /// A link at the folder or in it is refused before anything is written.
    fn files(&self) -> io::Result<()> {
        let manual = self.folder.join("manual");
        let text = ["AGENTS.md", "CLAUDE.md"].map(|f| (self.folder.join(f), self.text));
        let pages = MANUAL.map(|(f, s)| (manual.join(f), s));
        let files = || text.iter().chain(&pages);
        for d in [&self.folder, &manual] {
            plain(d, fs::Metadata::is_dir)?;
        }
        for (path, _) in files() {
            plain(path, fs::Metadata::is_file)?;
        }
        fs::create_dir_all(&manual)?;
        for (path, s) in files() {
            if fs::read(path).ok().as_deref() != Some(s.as_bytes()) {
                write_plain(path, s)?;
            }
        }
        Ok(())
    }
}

/// Refuses `path` unless it is missing or is itself what `is` wants, no link to it.
fn plain(path: &Path, is: fn(&fs::Metadata) -> bool) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if is(&m) => Ok(()),
        Ok(_) => Err(io::Error::other(format!(
            "{} is in the way",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Writes a file, never through a link that took its place meanwhile.
fn write_plain(path: &Path, s: &str) -> io::Result<()> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut o, libc::O_NOFOLLOW);
    io::Write::write_all(&mut o.open(path)?, s.as_bytes())
}

/// Id of this boot of the computer.
#[cfg(target_os = "macos")]
#[allow(unsafe_code, reason = "libc FFI: sysctlbyname")]
fn boot_id() -> Box<str> {
    let mut buf = [0u8; 64];
    let mut len = buf.len();
    // SAFETY: the name is NUL-terminated, `len` is the size of `buf`, and nothing is set.
    let got = unsafe {
        libc::sysctlbyname(
            c"kern.bootsessionuuid".as_ptr(),
            buf.as_mut_ptr().cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    let id = buf.get(..len).filter(|_| got == 0).unwrap_or_default();
    String::from_utf8_lossy(id).trim_end_matches('\0').into()
}

/// Id of this boot of the computer; empty where the system gives none.
#[cfg(not(target_os = "macos"))]
fn boot_id() -> Box<str> {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .unwrap_or_default()
        .trim()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::chat::ChatId;

    /// A job that panics comes back, and never as "nothing was done".
    #[test]
    fn a_panicking_job_is_unclear() {
        let chat = ChatId::parse("ch_0a1b2c3d4e").expect("id");
        let handle = Handle::new("term_a1").expect("handle");
        let job = HelpJob::Type {
            chat,
            n: 1,
            handle,
            text: "q".into(),
        };
        let got = run(&job, |_| panic!("injected"));
        let want = HelpResult::Typed {
            chat,
            n: 1,
            result: Typed::Unclear,
        };
        assert_eq!(got, want);
    }

    /// The instructions name each file of the manual, and no other.
    #[test]
    fn the_text_names_the_manual() {
        let text = include_str!("../../../src/pernix/help/AGENTS.md");
        let named: HashSet<&str> = text
            .split('`')
            .filter_map(|s| s.strip_prefix("manual/"))
            .collect();
        assert_eq!(named, MANUAL.iter().map(|(f, _)| *f).collect());
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn the_boot_id_stays() {
        assert!(!boot_id().is_empty());
        assert_eq!(boot_id(), boot_id());
    }
}
