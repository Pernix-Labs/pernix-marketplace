//! Orca thread state: the reader's snapshot published on change only (R14).

use std::path::Path as FsPath;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::thread::Thread;

use pernix_orca::{OrcaState, Path, Project, Reader, Reason, Sections, Snapshot};
use tokio::sync::Notify;

use crate::help::spellings;
use crate::verify::TermIndex;

/// What the runtime side reads; replaced as a whole on change.
#[derive(Clone, Debug)]
pub struct Published {
    pub snap: Arc<Snapshot>,
    pub state: OrcaState,
    /// Per section: its bit and read path at publish.
    pub paths: [(Sections, Path); 9],
    /// Monotonic ms of each section's last good read (`NEVER` = never read). One array shared by
    /// every publish and written by every `step` after its swap, so unchanged reads advance it
    /// (R14.5) and a read's stamps never land before its rows are current.
    pub fresh: Arc<[AtomicU64; 9]>,
    /// Rebuilt when the terminals, runs or workers section changes.
    pub terms: Arc<TermIndex>,
    /// Monotonic ms of the publish.
    pub at: u64,
    /// `Reader::endpoint_text` at publish.
    pub endpoint: Option<Arc<str>>,
}

impl Published {
    /// The reader's current view; `prev` lends its `TermIndex` when no input section changed.
    pub fn of(reader: &Reader, changed: Sections, prev: Option<&Published>, now: u64) -> Published {
        let mut snap = Arc::clone(reader.snapshot());
        let inputs = [Sections::TERMINALS, Sections::RUNS, Sections::WORKERS];
        let terms = match prev {
            Some(p) if !inputs.iter().any(|&s| changed.contains(s)) => Arc::clone(&p.terms),
            _ => {
                let mut t =
                    TermIndex::build(&snap.terminals.rows, &snap.runs.rows, &snap.workers.rows);
                if let Some(p) = prev {
                    t.set_ids(Arc::clone(p.terms.ids()));
                    t.set_assignees(Arc::clone(p.terms.assignees()));
                }
                Arc::new(t)
            }
        };
        if let Some(rows) = own_projects(&snap, changed, prev, terms.ids().help().folder()) {
            Arc::make_mut(&mut snap).projects.rows = rows;
        }
        // The shared array is stamped by `step` after the swap, not here: `prev` still serves it.
        let fresh = prev.map_or_else(
            || {
                let f = Arc::new(std::array::from_fn(|_| AtomicU64::new(NEVER)));
                record(&f, reader, now);
                f
            },
            |p| Arc::clone(&p.fresh),
        );
        Published {
            state: reader.state().clone(),
            paths: reader.ages(now).map(|(s, path, _)| (s, path)),
            fresh,
            terms,
            at: now,
            snap,
            endpoint: reader.endpoint_text().map(Arc::from),
        }
    }
}

/// The projects without the one of the help folder, which is no project of the person; `None`
/// when there is none. A project with another repo stays whole. Equal rows keep the `Arc` of
/// `prev`: a new one tells the core that the projects changed.
fn own_projects(
    snap: &Snapshot,
    changed: Sections,
    prev: Option<&Published>,
    folder: Option<&FsPath>,
) -> Option<Arc<[Project]>> {
    let folder = folder?;
    let same = |s| !changed.contains(s);
    if let Some(p) = prev
        && same(Sections::REPOS)
        && same(Sections::PROJECTS)
    {
        let rows = &p.snap.projects.rows;
        return (!Arc::ptr_eq(rows, &snap.projects.rows)).then(|| Arc::clone(rows));
    }
    let folder = spellings(folder);
    let help: Vec<&str> = (snap.repos.rows.iter())
        .filter(|r| folder.iter().any(|f| f == FsPath::new(&*r.path)))
        .map(|r| &*r.id)
        .collect();
    let is_help =
        |p: &Project| !p.repo_ids.is_empty() && p.repo_ids.iter().all(|id| help.contains(&&**id));
    if !snap.projects.rows.iter().any(is_help) {
        return None;
    }
    let own = snap.projects.rows.iter().filter(|p| !is_help(p));
    let own: Arc<[Project]> = own.cloned().collect();
    Some(match prev {
        Some(p) if p.snap.projects.rows == own => Arc::clone(&p.snap.projects.rows),
        _ => own,
    })
}

impl Published {
    /// Per section: its bit, path and age in ms of its last good read at `now` (`None` = never).
    pub fn ages(&self, now: u64) -> [(Sections, Path, Option<u64>); 9] {
        std::array::from_fn(|i| {
            let (s, path) = self.paths[i];
            let t = self.fresh[i].load(Ordering::Acquire);
            (s, path, (t != NEVER).then(|| now.saturating_sub(t)))
        })
    }
}

pub fn up(s: &OrcaState) -> bool {
    !matches!(
        s,
        OrcaState::Unavailable { .. } | OrcaState::Unsupported { .. }
    )
}

/// `Published::fresh` value of a never-read section.
pub const NEVER: u64 = u64::MAX;

/// Stores the reader's last-good-read times into `fresh`. No allocation.
fn record(fresh: &[AtomicU64; 9], reader: &Reader, now: u64) {
    for (f, (_, _, age)) in fresh.iter().zip(reader.ages(now)) {
        f.store(
            age.map_or(NEVER, |a| now.saturating_sub(a)),
            Ordering::Release,
        );
    }
}

/// Shared between the Orca thread and the runtime.
#[derive(Debug)]
pub struct Shared {
    pub cur: RwLock<Arc<Published>>,
    /// SSE subscriber count > 0 (R14.2).
    pub watched: AtomicBool,
    pub read_now: AtomicBool,
    /// The Orca thread, unparked on `read_now` or `watched` changes.
    pub thread: Thread,
    /// Notified when watched sections changed or Orca went up/down (doorbell mailbox refresh, matrix C14).
    pub orca_changed: Notify,
    /// Latest meter view, written by the Orca thread per sample (D3).
    pub meter: Mutex<crate::meter::View>,
    /// `Core::scans`, set once after `Core::open`; unset means start hold only.
    pub scans: OnceLock<Arc<AtomicU32>>,
    /// `Core::consults_open`, set once after `Core::open`: an open expert turn on this machine
    /// keeps T1 at 10 s (experts D6a 3).
    pub consults_open: OnceLock<Arc<AtomicBool>>,
}

/// One loop turn: apply `watched` / `read_now`, tick, publish on change; returns the next wake (ms).
pub fn step(reader: &mut Reader, shared: &Shared, now: u64) -> u64 {
    reader.set_watched(shared.watched.load(Ordering::Acquire));
    reader.set_consults_open(
        shared
            .consults_open
            .get()
            .is_some_and(|e| e.load(Ordering::Acquire)),
    );
    if shared.read_now.swap(false, Ordering::AcqRel) {
        reader.read_now(now);
    }
    let was = reader.stats().recent_failing;
    let t = reader.tick(now);
    if let Some(l) = recent_line(was, reader.stats().recent_failing) {
        eprintln!("pernixd: {l}");
    }
    let mut notify = false;
    if !t.changed.is_empty() || t.state_changed {
        // A poisoned lock still holds a whole `Arc`: keep publishing.
        let prev = Arc::clone(&*shared.cur.read().unwrap_or_else(|e| e.into_inner()));
        let next = Arc::new(Published::of(reader, t.changed, Some(&prev), now));
        let flipped = up(&prev.state) != up(&next.state);
        *shared.cur.write().unwrap_or_else(|e| e.into_inner()) = next;
        let watched = [
            Sections::TERMINALS,
            Sections::INBOX,
            Sections::RUNS,
            Sections::WORKERS,
            Sections::AGENTS,
            Sections::REPOS,
            Sections::PROJECTS,
            Sections::CATALOG,
        ];
        notify = flipped || watched.iter().any(|&s| t.changed.contains(s));
    }
    // After the swap (M1): a request that sees this read's stamps also sees its rows. Unchanged
    // reads do not republish but still refresh the ages.
    record(
        &shared.cur.read().unwrap_or_else(|e| e.into_inner()).fresh,
        reader,
        now,
    );
    if notify {
        shared.orca_changed.notify_one();
    }
    reader.next_due(now)
}

/// One log line when the recent `workerList` read starts failing, changes reason or recovers.
fn recent_line(was: Option<Reason>, is: Option<Reason>) -> Option<String> {
    if was == is {
        return None;
    }
    Some(match is {
        Some(r) => format!("orca workerList recent read failing: {r}"),
        None => "orca workerList recent read ok".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_orca::fake::{FakeRuntime, Script};
    use pernix_orca::{CliEnv, Config, Method, Timeouts};
    use std::time::Duration;

    fn setup() -> (FakeRuntime, Reader, Shared) {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/orca/1.4.259");
        let fake = FakeRuntime::start(&fixtures);
        let reader = Reader::new(Config {
            user_data_dir: Some(fake.user_data_dir().to_owned()),
            // Missing CLI: the socket path only, nothing spawned.
            orca_cli: Some(fake.user_data_dir().join("no-orca")),
            cli_env: CliEnv::default(),
            timeouts: Timeouts {
                socket: Duration::from_secs(2),
                worker_list: Duration::from_secs(2),
                cli: Duration::from_secs(2),
            },
        });
        let shared = Shared {
            cur: RwLock::new(Arc::new(Published::of(&reader, Sections::EMPTY, None, 0))),
            watched: AtomicBool::new(false),
            read_now: AtomicBool::new(false),
            thread: std::thread::current(),
            orca_changed: Notify::new(),
            meter: Mutex::new(crate::meter::Meter::new(crate::meter::MIN_GAP_MS).view()),
            scans: OnceLock::new(),
            consults_open: OnceLock::new(),
        };
        (fake, reader, shared)
    }

    #[test]
    fn recent_read_logs_once_per_state_change() {
        let (f, r) = (Some(Reason::Remote), Some(Reason::Timeout));
        assert_eq!(recent_line(None, None), None);
        assert_eq!(recent_line(f, f), None);
        assert_eq!(
            recent_line(None, f).as_deref(),
            Some("orca workerList recent read failing: remote error")
        );
        assert!(recent_line(f, r).is_some());
        assert_eq!(
            recent_line(f, None).as_deref(),
            Some("orca workerList recent read ok")
        );
    }

    /// M1: building the next publish does not stamp the shared array the served one reads, so a
    /// request never sees a read's stamps with the rows it replaced; `step` stamps after the swap.
    #[test]
    fn stamps_land_after_the_swap() {
        let (_fake, mut reader, shared) = setup();
        let served = Arc::clone(&*shared.cur.read().unwrap());
        let terms = |p: &Published| p.ages(1_000)[1];
        assert_eq!(terms(&served).2, None);

        reader.read_now(1_000);
        let t = reader.tick(1_000);
        assert!(t.changed.contains(Sections::TERMINALS));
        let next = Published::of(&reader, t.changed, Some(&served), 1_000);
        assert!(!next.snap.terminals.rows.is_empty());
        assert_eq!(
            terms(&served).2,
            None,
            "old rows not stamped by the new read"
        );
        assert!(served.snap.terminals.rows.is_empty());

        let (_fake, mut reader, shared) = setup();
        step(&mut reader, &shared, 1_000);
        let cur = Arc::clone(&*shared.cur.read().unwrap());
        assert!(!cur.snap.terminals.rows.is_empty());
        assert_eq!(
            terms(&cur).2,
            Some(0),
            "stamped once the new rows are served"
        );
    }

    #[test]
    fn step_publishes_only_on_change() {
        let (fake, mut reader, shared) = setup();
        let cur = || Arc::clone(&*shared.cur.read().unwrap());

        let before = cur();
        let next = step(&mut reader, &shared, 1_000);
        let first = cur();
        assert!(!Arc::ptr_eq(&before, &first), "first read publishes");
        // The recorded fixtures omit an SSH host only: partial sections, nothing cut, Connected.
        assert!(
            matches!(
                first.state,
                OrcaState::Connected {
                    unread_hosts: 1,
                    ..
                }
            ),
            "{:?}",
            first.state
        );
        assert_eq!(first.at, 1_000);
        assert!(next > 1_000);
        let rows = &first.snap.terminals.rows;
        assert!(!rows.is_empty());
        assert!(first.terms.row(&rows[0].handle).is_some());

        // Nothing due: no tick work, no publish.
        step(&mut reader, &shared, 1_001);
        assert!(Arc::ptr_eq(&first, &cur()));

        // Forced re-read of identical data: unchanged, no publish.
        shared.read_now.store(true, Ordering::Release);
        step(&mut reader, &shared, 1_002);
        assert!(!shared.read_now.load(Ordering::Acquire));
        assert!(Arc::ptr_eq(&first, &cur()));
        // ...but its ages restart from that read.
        let terms = |p: &Published, now| p.ages(now)[1];
        assert_eq!(terms(&first, 1_002).0, Sections::TERMINALS);
        assert_eq!(terms(&first, 1_002).2, Some(0));
        assert_eq!(terms(&first, 5_002).2, Some(4_000));

        // Orca goes away: state change publishes, terminal index reused.
        fake.stop();
        let mut now = 1_002;
        while Arc::ptr_eq(&first, &cur()) && now < 600_000 {
            now = step(&mut reader, &shared, now).max(now + 1);
        }
        let down = cur();
        assert!(!Arc::ptr_eq(&first, &down));
        assert!(Arc::ptr_eq(&first.terms, &down.terms));
    }

    /// Takes a pending `orca_changed` wakeup, if any, without waiting.
    fn notified(shared: &Shared) -> bool {
        let mut n = std::pin::pin!(shared.orca_changed.notified());
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        n.as_mut().poll(&mut cx).is_ready()
    }

    /// Replaces fixture `name` in the fake with `edit` applied, served by the next call of `m`.
    fn script_edited(
        fake: &FakeRuntime,
        m: Method,
        name: &str,
        edit: impl Fn(&mut serde_json::Value),
    ) {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/orca/1.4.259")
            .join(name);
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(fixture).expect("fixture")).expect("json");
        edit(&mut v);
        let moved = fake.user_data_dir().join(format!("moved-{name}"));
        std::fs::write(&moved, v.to_string()).expect("moved fixture");
        fake.script(m, Script::Fixture(moved));
    }

    /// Scripts the next project list read: `repo-id-2` moves from project-1 to project-2.
    fn move_repo_two(fake: &FakeRuntime) {
        script_edited(fake, Method::ProjectList, "project.list.json", |v| {
            v["projects"][0]["sourceRepoIds"] = serde_json::json!([]);
            v["projects"][1]["sourceRepoIds"] = serde_json::json!(["repo-id-2"]);
        });
    }

    /// A repo moves between Orca projects, or a repo row changes, with no other change: the new
    /// rows are published and `orca_changed` fires, so the core sees them (it_844b2842c7).
    #[test]
    fn project_and_repo_list_changes_notify() {
        let (fake, mut reader, shared) = setup();
        let cur = || Arc::clone(&*shared.cur.read().unwrap());
        step(&mut reader, &shared, 1_000);
        assert!(notified(&shared), "first read");

        move_repo_two(&fake);
        let before = cur();
        shared.read_now.store(true, Ordering::Release);
        step(&mut reader, &shared, 10_000);
        assert!(
            !Arc::ptr_eq(&before.snap.projects.rows, &cur().snap.projects.rows),
            "the moved list is published"
        );
        assert!(notified(&shared), "orca_changed for a project-only change");

        // One scripted reply per call: the project list must stay moved for this read too.
        move_repo_two(&fake);
        script_edited(&fake, Method::RepoList, "repo.list.json", |v| {
            v["repos"][0]["displayName"] = serde_json::json!("renamed");
        });
        let before = cur();
        shared.read_now.store(true, Ordering::Release);
        step(&mut reader, &shared, 20_000);
        assert!(
            !Arc::ptr_eq(&before.snap.repos.rows, &cur().snap.repos.rows),
            "the renamed repo is published"
        );
        assert!(notified(&shared), "orca_changed for a repo-only change");
    }
}
