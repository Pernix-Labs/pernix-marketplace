//! The doorbell lane (watch-doorbell DB1, DB9, DB10, DA2): one due ring at a time from
//! `Core::bell_job`, sent on the `pernix-bell` thread off the core lock, folded back with
//! `Core::fold_bell`. The only caller of `bell_job` and of `pernix_orca::bell::ring` (C4).
//! `bell_job` also runs the due checks of the quiet rule (quiet-items C2), not only the sends.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pernix_engine::core::BellDone;
use pernix_engine::pernix_orca::Config;
use pernix_engine::pernix_orca::bell::{self, Code, Outcome, Ring};
use pernix_engine::{Clock, Core};
use pernix_model::Millis;
use tokio::sync::oneshot;

use crate::{pool, sleep_or_never};

/// Lane restart delay after a panic: 1 s doubling to 60 s, reset after a completed ring (DA2).
const FIRST: Duration = Duration::from_secs(1);
const CAP: Duration = Duration::from_secs(60);
/// A due time past and the last job empty: ask again after this, never sleep unbounded (B1).
const RETRY: Duration = Duration::from_secs(1);
/// At most one stuck-lane log line per reason per this many ms of the lane clock (B1).
const QUIET_MS: i64 = 60_000;

/// One ring for the thread: the ring, the cwd-guard roots, where the outcome goes.
type Job = (Ring, Vec<Box<str>>, oneshot::Sender<Outcome>);

/// The production ring: a doorbell `Cli` over the Orca config, owned by the `pernix-bell` thread.
pub fn orca_ring(cfg: &Config) -> impl FnMut(&Ring, &[&str]) -> Outcome + Send + 'static {
    let mut cli = bell::cli(cfg);
    move |r, roots| bell::ring(&mut cli, r, roots)
}

/// Runs until aborted (with `serve`): wait for the earliest due time or a wake, take one job,
/// ring it on the thread, await the outcome, fold it. One job in flight at a time.
pub async fn lane<F>(core: Arc<Mutex<Core>>, clock: Arc<dyn Clock>, ring: F)
where
    F: FnMut(&Ring, &[&str]) -> Outcome + Send + 'static,
{
    let ring = Arc::new(Mutex::new(ring));
    let mut backoff = Backoff(FIRST);
    let wake = loop {
        match pool(&core, |c| c.bell_wake()).await {
            Some(w) => break w,
            None => backoff.fail(&core).await,
        }
    };
    let mut thread: Option<Sender<Job>> = None;
    // When the last job came back empty, and why (`Watch::bell_idle`).
    let mut empty_at = None;
    let mut why = ("other", None);
    let mut quiet = Quiet::default();
    loop {
        let now = clock.now();
        let Some(due) = pool(&core, |c| c.bell_due()).await else {
            backoff.fail(&core).await;
            continue;
        };
        let wait = wait(due, now, empty_at);
        if wait == Some(RETRY) && due.is_some_and(|d| d <= now) && quiet.ok(why.0, now) {
            let w = why.1.map(|w| format!(" w{w}")).unwrap_or_default();
            eprintln!(
                "pernixd: doorbell: ring due but none taken ({}){w}; retry in 1 s",
                why.0
            );
        }
        if wait != Some(Duration::ZERO) {
            tokio::select! {
                () = sleep_or_never(wait) => {}
                () = wake.notified() => {}
            }
        }
        let now = clock.now();
        let job = match pool(&core, move |c| {
            c.bell_job(now).ok_or_else(|| c.watch().bell_idle())
        })
        .await
        {
            None => {
                backoff.fail(&core).await;
                continue;
            }
            Some(Err(idle)) => {
                (empty_at, why) = (Some(now), idle);
                continue;
            }
            Some(Ok(j)) => j,
        };
        empty_at = None;
        let (w, since, to) = (job.w, job.since, job.ring.to.clone());
        let roots = job.roots().into_iter().map(Box::from).collect();
        let tx = thread.get_or_insert_with(|| spawn(&ring));
        let (done, out) = oneshot::channel();
        let out = match tx.send((job.ring, roots, done)) {
            Ok(()) => out.await.ok(),
            Err(_) => None,
        };
        let Some(out) = out else {
            // The thread is gone: respawn it on the next job, after the backoff.
            thread = None;
            backoff.fail(&core).await;
            continue;
        };
        let now = clock.now();
        if pool(&core, move |c| {
            c.fold_bell(BellDone { w, since, to, out }, now)
        })
        .await
        .is_none()
        {
            backoff.fail(&core).await;
            continue;
        }
        backoff.0 = FIRST;
    }
}

/// How long the lane sleeps before its next job; `None` = until a wake, only with no due time.
/// A due time already past when a job came back empty asks again after `RETRY`: no busy loop,
/// and no ring left owed if a wake is missed (B1).
fn wait(due: Option<Millis>, now: Millis, empty_at: Option<Millis>) -> Option<Duration> {
    match due {
        Some(d) if d > now => Some(Duration::from_millis(
            u64::try_from(d.0 - now.0).unwrap_or(0),
        )),
        Some(d) if empty_at.is_none_or(|t| d > t) => Some(Duration::ZERO),
        Some(_) => Some(RETRY),
        None => None,
    }
}

/// Last stuck-lane log time per reason (B1).
#[derive(Default)]
struct Quiet(Vec<(&'static str, Millis)>);

impl Quiet {
    /// Whether to log `why` at `now`: its first time, or `QUIET_MS` after its last line.
    fn ok(&mut self, why: &'static str, now: Millis) -> bool {
        match self.0.iter_mut().find(|e| e.0 == why) {
            Some(e) if now.0.saturating_sub(e.1.0) < QUIET_MS => false,
            Some(e) => {
                e.1 = now;
                true
            }
            None => {
                self.0.push((why, now));
                true
            }
        }
    }
}

/// The `pernix-bell` thread: runs `ring` per job; a panicking ring answers `Failed(panic)` and
/// the thread lives on. Ends when the lane drops its sender. A failed spawn yields a closed
/// sender, which the lane treats as a gone thread.
fn spawn<F>(ring: &Arc<Mutex<F>>) -> Sender<Job>
where
    F: FnMut(&Ring, &[&str]) -> Outcome + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel::<Job>();
    let ring = Arc::clone(ring);
    let _ = std::thread::Builder::new()
        .name("pernix-bell".into())
        .spawn(move || {
            for (r, roots, done) in rx {
                let roots: Vec<&str> = roots.iter().map(|s| &**s).collect();
                let mut f = ring.lock().unwrap_or_else(PoisonError::into_inner);
                let out =
                    catch_unwind(AssertUnwindSafe(|| (*f)(&r, &roots))).unwrap_or_else(|_| {
                        eprintln!("pernixd: doorbell ring panicked");
                        Outcome::Failed(Code::Panic)
                    });
                drop(f);
                if done.send(out).is_err() {
                    break;
                }
            }
        });
    tx
}

/// Lane restart delay (DA2).
struct Backoff(Duration);

impl Backoff {
    /// The delay to wait now; the next one doubles, capped at 60 s.
    fn step(&mut self) -> Duration {
        let d = self.0;
        self.0 = (d * 2).min(CAP);
        d
    }

    /// A lane step panicked or the thread is gone: one log line, clear `inflight`, wait.
    async fn fail(&mut self, core: &Arc<Mutex<Core>>) {
        let d = self.step();
        eprintln!(
            "pernixd: doorbell lane panicked; retry in {} s",
            d.as_secs()
        );
        pool(core, Core::bell_recover).await;
        tokio::time::sleep(d).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_engine::pernix_orca::bell::Mailbox;

    fn ring(n: u32) -> Ring {
        Ring {
            to: Mailbox::term("term_0").expect("mailbox"),
            events: n,
        }
    }

    fn send(tx: &Sender<Job>, n: u32) -> Outcome {
        let (done, out) = oneshot::channel();
        tx.send((ring(n), vec!["/r".into()], done))
            .expect("thread alive");
        out.blocking_recv().expect("outcome")
    }

    #[test]
    fn lane_survives_ring_panic() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let f = Arc::new(Mutex::new(move |r: &Ring, roots: &[&str]| {
            assert_ne!(r.events, 1, "injected ring panic");
            log.lock().unwrap().push((r.events, roots.join(",")));
            Outcome::Accepted
        }));
        let tx = spawn(&f);
        assert_eq!(send(&tx, 1), Outcome::Failed(Code::Panic));
        // Same thread, next job sent.
        assert_eq!(send(&tx, 2), Outcome::Accepted);
        assert_eq!(*seen.lock().unwrap(), [(2, "/r".to_owned())]);
    }

    #[test]
    fn due_passed_after_empty_job_rings() {
        let t = |ms| Millis(ms);
        // Woken early at 1 000 for a ring due at 2 000; the clock passes 2 000 before the lane
        // reads the due again: ring now, not wait for a wake that may never come.
        assert_eq!(
            wait(Some(t(2_000)), t(2_500), Some(t(1_000))),
            Some(Duration::ZERO)
        );
        // Due was already past at the empty job: ask again in 1 s, never sleep unbounded while
        // a ring is owed (B1); no busy loop either.
        assert_eq!(
            wait(Some(t(2_000)), t(2_500), Some(t(2_000))),
            Some(Duration::from_secs(1))
        );
        assert_eq!(wait(Some(t(2_000)), t(2_500), None), Some(Duration::ZERO));
        assert_eq!(
            wait(Some(t(2_000)), t(500), Some(t(400))),
            Some(Duration::from_millis(1_500))
        );
        assert_eq!(wait(None, t(500), None), None);
    }

    #[test]
    fn stuck_log_once_per_reason_per_minute() {
        let mut q = Quiet::default();
        let got: Vec<bool> = [
            ("spacing", 0),
            ("spacing", 59_999),
            ("other", 1),
            ("spacing", 60_000),
        ]
        .into_iter()
        .map(|(why, at)| q.ok(why, Millis(at)))
        .collect();
        assert_eq!(got, [true, false, true, true]);
    }

    #[tokio::test(start_paused = true)]
    async fn backoff_capped_at_60s() {
        let mut b = Backoff(FIRST);
        let mut waits = Vec::new();
        for _ in 0..9 {
            let t0 = tokio::time::Instant::now();
            tokio::time::sleep(b.step()).await;
            waits.push(t0.elapsed().as_secs());
        }
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        b.0 = FIRST;
        assert_eq!(b.step(), FIRST);
    }
}

/// Nobody works on an item (quiet-items C2): the lane itself checks it, on the real way from an
/// Orca change. tokio's paused clock is the injected clock: no real time passes.
#[cfg(test)]
mod quiet_tests {
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::{OnceLock, RwLock};

    use pernix_engine::core::RepoState;
    use pernix_engine::meter::{MIN_GAP_MS, Meter};
    use pernix_engine::orca::{Published, Shared};
    use pernix_engine::roots::Root;
    use pernix_engine::verify::TermIndex;
    use pernix_engine::watch::{BoardArg, CHANNEL, KeyRef, SLICE, WatchArgs};
    use pernix_engine::{Config, DataDir, Entropy};
    use pernix_model::text::{
        parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_project_key,
        parse_repo_key, parse_task_id,
    };
    use pernix_model::wire::{EventIdent, WatchAck};
    use pernix_model::{
        Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, CreateItem, ItemId,
        ItemType, StartArgs, StartAssignee, Status,
    };
    use pernix_orca::snapshot::Run;
    use pernix_orca::{Agent, OrcaState, Path as ReadPath, Sections, Snapshot, Terminal};
    use tokio::sync::Notify;
    use tokio::time::Instant;

    use super::*;
    use crate::store_testutil::Scratch;

    const T0: i64 = 100_000_000;
    const SEC: i64 = 1_000;
    const MIN: i64 = 60 * SEC;
    /// Soon after the start: a longer silence changes the heartbeat flag, which wakes the lane.
    const STOP: i64 = T0 + MIN;
    const A: &str = "term_00000000-0000-4000-8000-00000000000a";
    const F: &str = "term_00000000-0000-4000-8000-00000000000f";

    /// tokio's clock as wall time; counts its readers, the lane is one on every turn.
    struct Virtual(Instant, AtomicUsize);
    impl Clock for Virtual {
        fn now(&self) -> Millis {
            self.1.fetch_add(1, Ordering::Relaxed);
            Millis(T0 + i64::try_from(self.0.elapsed().as_millis()).unwrap())
        }
        fn mono_ms(&self) -> u64 {
            1
        }
    }

    #[derive(Default)]
    struct Counter(AtomicU64);
    impl Entropy for Counter {
        fn fill(&self, buf: &mut [u8]) {
            for chunk in buf.chunks_mut(5) {
                let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
                chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x5b][..chunk.len()]);
            }
        }
    }

    struct NoGitHub;
    impl pernix_engine::ci::port::GitHub for NoGitHub {
        fn round(
            &self,
            _login: &str,
            _body: &[u8],
            _cancel: &AtomicBool,
        ) -> Result<Vec<u8>, pernix_engine::ci::port::Fail> {
            Err(pernix_engine::ci::port::Fail::Offline)
        }
    }

    fn coordinator() -> AgentActor {
        AgentActor {
            handle: parse_handle(A).unwrap(),
            agent: parse_agent_name("claude").unwrap(),
            model: None,
            foreman: false,
        }
    }

    fn foreman() -> AgentActor {
        AgentActor {
            handle: parse_handle(F).unwrap(),
            foreman: true,
            ..coordinator()
        }
    }

    /// A core with one In Progress task whose coordinator runs on terminal `A`.
    fn world(s: &Scratch, clock: Arc<dyn Clock>) -> (Core, ItemId) {
        let data = s.root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let mut cfg = Config {
            data: DataDir(data),
            cap: 2,
            git: Default::default(),
            orca: Default::default(),
            orca_install_dir: None,
            clock,
            entropy: Arc::new(Counter::default()),
            github: Arc::new(NoGitHub),
        };
        (cfg.git.clear, cfg.git.set) = s.env();
        let root = Root {
            orca_id: "pernix".into(),
            name: "".into(),
            path: s.repo("r"),
            folder: false,
            remote: None,
        };
        let mut c = Core::open(cfg, &[root], 7);
        if c.slots()[0].state == RepoState::NeedsLogin {
            c.bind_login("pernix", "alice", None).unwrap();
        }
        let item = CreateItem {
            priority: None,
            size: None,
            category: None,
            ty: ItemType::Task,
            needs_qa: Some(true),
            status: Status::Planned,
            title: "it".into(),
            description: "Body".into(),
            project: parse_project_key("proj").unwrap(),
            repo: parse_repo_key("pernix").unwrap(),
            agent: parse_agent_name("claude").ok(),
            model: None,
            effort: None,
            auto_approve: None,
            auto_merge: None,
            relates_to: Box::new([]),
            quote: None,
            deps: None,
            skips: None,
            skips_reason: None,
        };
        let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
        let (by, ch) = (&Actor::Human, Channel::Ui);
        let key = parse_idem_key("new").unwrap();
        let id = c
            .create(item, key, by, ch, &mut render, &mut Vec::new())
            .unwrap();
        let start = Command {
            key: parse_idem_key("st").unwrap(),
            kind: CommandKind::Start(StartArgs {
                assignee: StartAssignee::Agent(AssignmentStart {
                    dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
                    task: parse_task_id("task_000000000001").unwrap(),
                    worktree: "/tmp/wt".into(),
                    actor: coordinator(),
                    once: None,
                }),
                capacity_override: None,
                quote: None,
            }),
        };
        c.command(id, start, by, ch, &mut render, &mut Vec::new())
            .unwrap();
        (c, id)
    }

    /// `who` read the news of the start: with unread news the coordinator's `done` wakes the lane.
    /// The foreman watches the board.
    fn drain(c: &mut Core, p: &Published, who: AgentActor) {
        let (pane, pty, board) = if who.foreman {
            ("panef", "ptyf", BoardArg::Set(Default::default()))
        } else {
            ("pane", "pty", BoardArg::Keep)
        };
        let who = Actor::Agent(who);
        let k = KeyRef {
            actor: &who,
            pane: Some(pane),
            pty: Some(pty),
            wt: Some("wt1"),
        };
        let a = WatchArgs {
            drain: true,
            board,
            ..WatchArgs::default()
        };
        let (tx, _rx) = tokio::sync::mpsc::channel(CHANNEL);
        let armed = c.watch_arm_begin(k, &a, &p.snap, &p.terms, tx);
        let sid = armed.unwrap().sid;
        while c.watch_arm_slice(sid, SLICE) {}
        let frames = c.watch_arm_finish(sid);
        let events = frames.iter().filter_map(|f| {
            let f = std::str::from_utf8(f).unwrap();
            let data = f.lines().find_map(|l| l.strip_prefix("data: "))?;
            let v: serde_json::Value = serde_json::from_str(data).unwrap();
            let id = f.contains("event: ev\n").then(|| &v["id"])?;
            Some(EventIdent {
                item: ItemId::parse(id["item"].as_str()?).unwrap(),
                key: parse_idem_key(id["key"].as_str()?).unwrap(),
                group: u16::try_from(id["group"].as_u64()?).unwrap(),
            })
        });
        let ack = WatchAck {
            watch: sid,
            events: events.collect(),
            caught_up: true,
        };
        c.watch_ack(k, &ack, Millis(T0)).unwrap();
        assert_eq!(c.watch().bell_due(), None, "nothing unread");
    }

    /// What Orca shows: the coordinator's terminal with its last output, and its agent row if any.
    fn shows(out: i64, state: Option<(&str, i64)>) -> Published {
        let mut snap = Snapshot::empty();
        snap.terminals.rows = Arc::from(vec![Terminal {
            handle: A.into(),
            tab_id: "tab".into(),
            leaf_id: "leaf".into(),
            pane_key: "pane".into(),
            pty_id: Some("pty".into()),
            recorded_pane_key: None,
            worktree_id: "wt1".into(),
            agent_identity: None,
            connected: true,
            writable: true,
            orphaned: false,
            last_output_at: Some(out),
            incarnation: None,
        }]);
        let agents = state.map(|(state, at)| Agent {
            worktree_id: "wt1".into(),
            pane_key: "pane".into(),
            parent_pane_key: None,
            state: state.into(),
            agent_type: Some("claude".into()),
            blocked: None,
            blocked_source: None,
            address: None,
            state_started_at: Some(at),
            last_assistant_message: None,
            program_kind: None,
            program_message: None,
            wait_source: None,
            wait_reason: None,
            wait_since: None,
        });
        snap.agents.rows = agents.into_iter().collect();
        let (t, r, w) = (&snap.terminals.rows, &snap.runs.rows, &snap.workers.rows);
        let terms = Arc::new(TermIndex::build(t, r, w));
        const ORDER: [Sections; 9] = [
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
        Published {
            snap: Arc::new(snap),
            state: OrcaState::Connected {
                app_version: "1.4.278".into(),
                runtime_id: "rt".into(),
                protocol: Some(1),
                unread_hosts: 0,
                last_read: 1,
            },
            paths: std::array::from_fn(|i| (ORDER[i], ReadPath::Socket)),
            fresh: Arc::new(std::array::from_fn(|_| AtomicU64::new(1))),
            terms,
            at: 1,
            endpoint: None,
        }
    }

    /// `p` with an idle foreman on terminal `F`, coordinator of his own run.
    fn with_foreman(p: Published) -> Published {
        let mut snap = (*p.snap).clone();
        let t = Terminal {
            handle: F.into(),
            tab_id: "tabf".into(),
            leaf_id: "leaff".into(),
            pane_key: "panef".into(),
            pty_id: Some("ptyf".into()),
            last_output_at: Some(T0),
            ..snap.terminals.rows[0].clone()
        };
        let a = Agent {
            pane_key: "panef".into(),
            state: "done".into(),
            state_started_at: Some(T0),
            ..snap.agents.rows[0].clone()
        };
        snap.terminals.rows = snap.terminals.rows.iter().cloned().chain([t]).collect();
        snap.agents.rows = snap.agents.rows.iter().cloned().chain([a]).collect();
        let run = Run {
            id: "run_00000000000f".into(),
            coordinator_handle: Some(F.into()),
        };
        snap.runs.rows = [run].into_iter().collect();
        let (t, r, w) = (&snap.terminals.rows, &snap.runs.rows, &snap.workers.rows);
        let terms = Arc::new(TermIndex::build(t, r, w));
        Published {
            snap: Arc::new(snap),
            terms,
            ..p
        }
    }

    /// Lets the clock run to `end`, a second at a time. The ring thread runs in real time: with
    /// one long sleep tokio would move the clock to `end` while a ring is in flight.
    async fn run_to(core: &Mutex<Core>, end: Instant) {
        let rings = || {
            let c = core.lock().unwrap();
            c.watch().state().keys.values().any(|k| k.bell.inflight)
        };
        while Instant::now() < end {
            tokio::time::sleep(Duration::from_secs(1)).await;
            while rings() {
                tokio::task::yield_now().await;
            }
        }
    }

    /// When Pernix woke the coordinator, up to 17 minutes after `STOP`.
    async fn woken(first: Published, change: impl FnOnce(&Shared)) -> Vec<i64> {
        let (got, _) = nudges(first, change, 17 * MIN).await;
        times(&got, "coordinator", "quiet")
    }

    fn times(got: &[(serde_json::Value, i64)], to: &str, why: &str) -> Vec<i64> {
        let of = got.iter().filter(|(n, _)| n["to"] == to && n["why"] == why);
        of.map(|(_, at)| *at).collect()
    }

    /// The lane and the Orca task run as in pernixd. At `STOP` `change` happens; then nothing:
    /// no command, no drain, no other wake. Returns every wake-up and message with its time, and
    /// the mailboxes rung, both up to `end` after `STOP`.
    async fn nudges(
        first: Published,
        change: impl FnOnce(&Shared),
        end: i64,
    ) -> (Vec<(serde_json::Value, i64)>, Vec<Box<str>>) {
        let s = Scratch::new();
        let clock = Arc::new(Virtual(Instant::now(), AtomicUsize::new(0)));
        let (mut core, id) = world(&s, Arc::clone(&clock) as Arc<dyn Clock>);
        drain(&mut core, &first, coordinator());
        if first.terms.is_foreman(F) {
            drain(&mut core, &first, foreman());
        }
        let core = Arc::new(Mutex::new(core));
        let shared = Arc::new(Shared {
            cur: RwLock::new(Arc::new(first)),
            watched: AtomicBool::new(false),
            read_now: AtomicBool::new(false),
            thread: std::thread::current(),
            orca_changed: Notify::new(),
            meter: Mutex::new(Meter::new(MIN_GAP_MS).view()),
            scans: OnceLock::new(),
            consults_open: OnceLock::new(),
        });
        let task = crate::watch::orca_changes(Arc::clone(&core), Arc::clone(&shared));
        let orca = tokio::spawn(task);
        let rung = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&rung);
        let ring = move |r: &Ring, _: &[&str]| {
            log.lock().unwrap().push(r.to.as_str().into());
            Outcome::Accepted
        };
        let lane = tokio::spawn(lane(
            Arc::clone(&core),
            Arc::clone(&clock) as Arc<dyn Clock>,
            ring,
        ));
        let until = |t: i64| Duration::from_millis(u64::try_from(t - T0).unwrap());
        run_to(&core, clock.0 + until(STOP)).await;
        change(&shared);
        run_to(&core, clock.0 + until(STOP + end)).await;
        // Two readings a turn, a turn or two a check, a check every 30 s: no busy loop.
        let turns = clock.1.load(Ordering::Relaxed);
        let max = until(STOP + end).as_secs() / 2;
        assert!((turns as u64) < max, "the lane spins: {turns}");
        orca.abort();
        lane.abort();
        let mut out = Vec::new();
        let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
        let mut c = core.lock().unwrap();
        c.item(id, &Actor::Human, Channel::Ui, &mut render, &mut out)
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        let h = v["history"].as_array().unwrap().iter();
        let got = h
            .filter(|e| e["op"]["nudge"].is_object())
            .map(|e| (e["op"]["nudge"].clone(), e["at"].as_i64().unwrap() - STOP))
            .collect();
        let rung = std::mem::take(&mut *rung.lock().unwrap());
        (got, rung)
    }

    fn publish(p: Published) -> impl FnOnce(&Shared) {
        move |s| {
            *s.cur.write().unwrap() = Arc::new(p);
            s.orca_changed.notify_one();
        }
    }

    /// One wake-up, at `due` after `STOP` or at the next check.
    fn one_at(got: &[i64], due: i64) {
        assert!(
            matches!(got, [at] if (due..=due + 31 * SEC).contains(at)),
            "woken at {got:?} ms after the stop, expected once at {due}"
        );
    }

    /// The standstill of 2026-12-29: the coordinator is done and nothing else happens.
    #[tokio::test(start_paused = true)]
    async fn a_stop_alone_starts_the_checks() {
        let done = shows(STOP, Some(("done", STOP)));
        let got = woken(shows(T0, Some(("working", T0))), publish(done)).await;
        one_at(&got, 15 * MIN);
    }

    /// The woken coordinator does nothing: the foreman gets one message, and then it is quiet.
    #[tokio::test(start_paused = true)]
    async fn a_stop_alone_reaches_the_foreman() {
        let works = with_foreman(shows(T0, Some(("working", T0))));
        let done = with_foreman(shows(STOP, Some(("done", STOP))));
        let (got, rung) = nudges(works, publish(done), 60 * MIN).await;
        one_at(&times(&got, "coordinator", "quiet"), 15 * MIN);
        one_at(&times(&got, "foreman", "agent-stopped"), 30 * MIN);
        assert_eq!(got.len(), 2, "nothing more: {got:?}");
        // Later rings repeat an unread one.
        assert_eq!(rung[..2], [A.into(), "run:run_00000000000f".into()]);
    }

    /// His agent row goes: he counts as working until 60 s after his last output, then he stopped.
    /// Orca publishes nothing at that time.
    #[tokio::test(start_paused = true)]
    async fn a_lost_agent_row_starts_the_checks() {
        let gone = shows(STOP - 10 * SEC, None);
        let got = woken(shows(T0, Some(("working", T0))), publish(gone)).await;
        one_at(&got, 50 * SEC + 15 * MIN);
    }

    /// Orca reads its last section and it is empty, as before: `orca::step` publishes nothing.
    #[tokio::test(start_paused = true)]
    async fn orca_readable_again_starts_the_checks() {
        let p = shows(T0, None);
        let fresh = Arc::clone(&p.fresh);
        fresh[4].store(u64::MAX, Ordering::Relaxed); // never read
        let got = woken(p, |_| fresh[4].store(1, Ordering::Relaxed)).await;
        one_at(&got, 15 * MIN);
    }
}
