//! Pernix HTTP API: server, auth, SSE, embedded SPA.

pub mod added;
pub mod alloc_count;
pub mod assist;
pub mod auth;
mod bell;
pub mod chats;
mod consult;
pub mod dag;
pub mod errors;
pub mod headers;
mod help;
mod item_experts;
pub mod limit;
pub mod listen;
pub mod markdown;
mod messages;
pub mod meter_os;
mod migrate;
pub mod netif;
mod own_models;
pub mod peer;
mod project;
pub mod qr;
mod role_agents;
pub mod routes;
pub mod sse;
pub mod start;
mod title;
pub mod upload;
pub mod watch;
pub mod web;

pub use routes::{On, ROUTES, RouteSpec};

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use pernix_engine::core::{CiDone, GhDone, GhJob};
use pernix_engine::identity::{self, Identities};
use pernix_engine::meter::{self, Meter, Sample};
use pernix_engine::model::wire::CiRecState;
use pernix_engine::orca::{Published, Shared, step};
use pernix_engine::pernix_orca::{OrcaState, Reader, Sections};
use pernix_engine::roots::{self, Root};
use pernix_engine::sched::{self, Op, SlotIx};
use pernix_engine::{Clock, Core, DataDir, Entropy};
use pernix_model::Millis;
use pernix_model::wire::{StartsAtLogin, UiState};
use tokio::sync::{Notify, mpsc, oneshot};

use crate::auth::{CliToken, OpenTokens, Sessions};
use crate::markdown::Cache;
use crate::routes::App;

/// Bumped when a route, field or meaning is removed or changed (R7.2).
pub const PROTOCOL: u32 = 19;

/// How long start waits for Orca's first `repos` section before using `<data>/repos` (R12.2).
pub const REPOS_WAIT: Duration = Duration::from_secs(2);
/// Shutdown drain cap for in-flight requests.
pub const DRAIN: Duration = Duration::from_secs(5);

/// Everything `start` needs; `pernixd run` builds it from flags, tests from a scratch dir.
pub struct Opts {
    pub engine: pernix_engine::Config,
    /// `--ui-addr` (default `127.0.0.1:4417`; tests `127.0.0.1:0`).
    pub ui_addr: SocketAddr,
    /// SIGINT/SIGTERM (Windows ctrl handler) trigger shutdown; off for in-process tests.
    pub signals: bool,
    /// Test seam: scripted process table for CLI peer classification; `None` reads the OS.
    #[doc(hidden)]
    pub procs: Option<Arc<dyn peer::ProcInfo + Send + Sync>>,
    /// Test seam: runs after a watch ack is journaled, before its 204 (gate C3); `None` in production.
    #[doc(hidden)]
    pub ack_hook: Option<watch::AckHook>,
    /// Test seam: replaces `meter_os::sample` on the Orca thread (C4); `None` in production.
    #[doc(hidden)]
    pub meter_source: Option<MeterSource>,
    /// Test seam: meter sample gap in ms; `None` is `meter::MIN_GAP_MS`.
    #[doc(hidden)]
    pub meter_gap_ms: Option<u64>,
    /// Test seam: watch stall bound; `None` = `sse::STALL`.
    #[doc(hidden)]
    pub stall: Option<Duration>,
    /// `alloc_count::CountAlloc` is the global allocator: serve `idleTickAllocs` (R1.9).
    /// `false` leaves the field absent, never a false 0.
    pub counts_allocs: bool,
    pub starts_at_login: Option<StartsAtLogin>,
    /// `&web::EMBEDDED` in production; tests pass a fixture.
    pub web: &'static web::Site,
    /// Machine host name, read once by the daemon at start (project-store D12).
    pub host: Option<Box<str>>,
    /// Test seam: interface list and binds for added listeners (`netif::FakeNet`); `None` = OS.
    #[doc(hidden)]
    pub net: Option<Arc<dyn netif::Net>>,
    /// Test seam: added-listener poll period; `None` = `added::EVERY` (10 s).
    #[doc(hidden)]
    pub listen_every: Option<Duration>,
    /// Test seam: added-listener limits; `None` = `listen::ADDED_LIMITS`.
    #[doc(hidden)]
    pub listen_limits: Option<listen::Limits>,
    /// Help's instructions; `None` refuses setup and questions (Help chats 1, task 10).
    pub help_text: Option<&'static str>,
    /// Help's folder; `None` refuses setup like a folder that can't be made (task 10).
    pub help_folder: Option<PathBuf>,
    /// Help doesn't work here (R4.6). `pernixd` passes `cfg!(windows)`; no route reads `cfg!`.
    pub help_windows: bool,
    /// Test seam: the agents a run may start, set before any lane or route runs
    /// (`Running::assist_hook` replaces it later); `None` finds them on `PATH` and under `HOME`.
    #[doc(hidden)]
    pub assist_hook: Option<assist::Hook>,
}

/// Sample source: `(mono_ms, wall) -> Sample`.
pub type MeterSource = Arc<dyn Fn(u64, Millis) -> Sample + Send + Sync>;

/// A started daemon: own thread, `current_thread` runtime, blocking pool of 2.
#[derive(Debug)]
pub struct Running {
    /// Bound UI address (the real port when `ui_addr` had port 0).
    pub ui_addr: SocketAddr,
    /// Unix socket path or pipe name.
    pub cli: PathBuf,
    pub boot: u64,
    minter: routes::Minter,
    listen: Arc<added::Listen>,
    assist: Arc<assist::Assist>,
    loaded: tokio::sync::watch::Receiver<bool>,
    core: std::sync::Weak<Mutex<Core>>,
    orca: Arc<Shared>,
    help: Arc<help::Progress>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<io::Result<()>>>,
}

/// Net thread job: runs outside the core lock, returns the fold to apply under it (P3 D2).
type Fold = Box<dyn FnOnce(&mut Core, Millis) + Send>;
type NetJob = Box<dyn FnOnce() -> Fold + Send>;

/// Scheduler end of the `pernix-ci` thread: CI rounds and merges go out on `tx`, finished jobs
/// come back on `done`.
struct CiLane {
    tx: std::sync::mpsc::Sender<GhJob>,
    done: mpsc::UnboundedReceiver<GhDone>,
}

/// Start order: data dir, tokens, Orca thread, listeners, then repos, index, warm pass,
/// `verify_seals`, scheduler. Returns once the listeners answer: the repos may still be opening
/// (a slow git must not delay `/healthz`, it_da5f77d088).
pub fn start(opts: Opts) -> io::Result<Running> {
    let Opts {
        engine: cfg,
        ui_addr,
        signals,
        procs,
        ack_hook,
        meter_source,
        meter_gap_ms,
        stall,
        counts_allocs,
        starts_at_login,
        web,
        host,
        net,
        listen_every,
        listen_limits,
        help_text,
        help_folder,
        help_windows,
        assist_hook,
    } = opts;
    let data = cfg.data.clone();
    data.create()?;
    // Before any secret or state file is written (task 8 contract).
    listen::owner_only_dir(&data.0)?;
    let clock = Arc::clone(&cfg.clock);
    let entropy = Arc::clone(&cfg.entropy);
    let cli_token = CliToken::load_or_create(&data, &*entropy)?;
    let sessions = Sessions::load(&data, &*entropy, clock.now())?;
    let mut b = [0u8; 8];
    entropy.fill(&mut b);
    let boot = u64::from_le_bytes(b);
    #[allow(clippy::default_constructed_unit_structs)] // `Os` carries a snapshot cache on Windows.
    let me = peer::ProcInfo::uid(&peer::Os::default(), std::process::id())?;
    let install_dir = peer::install_dir(
        cfg.orca_install_dir.as_deref(),
        cfg.orca.orca_cli.as_deref(),
        std::env::var_os("PATH").as_deref(),
        &peer::known_dirs(|k| std::env::var_os(k)),
    );

    let orca = cfg.orca.clone();
    let orca_stop = Arc::new(AtomicBool::new(false));
    let progress: Arc<help::Progress> = Arc::default();
    let repos_changed = Arc::new(Notify::new());
    let ids = Arc::new(identity::load(&data, clock.now(), start_of(procs.clone())));
    if let Some(f) = &help_folder {
        ids.help().set_folder(f.clone());
    }
    let assignees = pernix_engine::verify::Assignees::default();
    let shared = orca_thread(
        cfg.orca.clone(),
        Arc::clone(&clock),
        Arc::clone(&orca_stop),
        Arc::clone(&repos_changed),
        meter_source,
        meter_gap_ms.unwrap_or(meter::MIN_GAP_MS),
        counts_allocs,
        ids,
        Arc::clone(&assignees),
    )?;
    let minter = routes::Minter {
        tokens: Arc::new(Mutex::new(OpenTokens::default())),
        clock: Arc::clone(&clock),
        entropy: Arc::clone(&entropy),
    };
    let listen = Arc::new(added::Listen::new(
        net.unwrap_or_else(|| Arc::new(netif::OsNet)),
        listen_every.unwrap_or(added::EVERY),
        listen_limits.unwrap_or(listen::ADDED_LIMITS),
    ));
    let mut core = Core::new(cfg, boot);
    core.set_assignees(assignees);
    let start = start_of(procs.clone());
    // Gone as identity's own check: no such pid. Any other read error keeps its folder.
    core.set_pid_alive(Arc::new(move |pid| match start(pid) {
        Ok(_) => true,
        Err(e) => {
            !(e.kind() == io::ErrorKind::NotFound || (cfg!(unix) && e.raw_os_error() == Some(3)))
        }
    }));
    let _ = shared.scans.set(core.scans());
    let _ = shared.consults_open.set(core.consults_open());
    let core = Arc::new(Mutex::new(core));

    let (wake_tx, sync_rx) = mpsc::unbounded_channel();
    let (loaded_tx, loaded) = tokio::sync::watch::channel(false);
    let assist = Arc::new(assist::Assist::new(
        data.0.clone(),
        start_of(procs.clone()),
        Arc::clone(&clock),
    ));
    if let Some(h) = assist_hook {
        assist.set_hook(h);
    }
    let parts = Parts {
        core: Arc::clone(&core),
        shared: Arc::clone(&shared),
        orca,
        cli_token,
        sessions,
        clock,
        entropy,
        boot,
        me,
        procs,
        install_dir,
        sync: wake_tx,
        minter: minter.clone(),
        ack_hook,
        stall: stall.unwrap_or(sse::STALL),
        starts_at_login,
        web,
        host,
        listen: Arc::clone(&listen),
        assist: Arc::clone(&assist),
        loaded: loaded_tx,
        help: chats::HelpOpts {
            text: help_text,
            folder: help_folder,
            windows: help_windows,
            last: Arc::default(),
            progress: Arc::clone(&progress),
        },
    };
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = oneshot::channel();
    let stop_orca = Arc::clone(&orca_stop);
    let thread = std::thread::Builder::new()
        .name("pernixd".into())
        .spawn(move || {
            let r = run(
                parts,
                ui_addr,
                &data,
                signals,
                sync_rx,
                repos_changed,
                stop_rx,
                ready_tx,
            );
            stop_orca.store(true, Ordering::Release);
            r
        })?;
    match ready_rx.recv() {
        Ok(Ok((ui_addr, cli))) => Ok(Running {
            ui_addr,
            cli,
            boot,
            minter,
            listen,
            assist,
            loaded,
            core: Arc::downgrade(&core),
            orca: shared,
            help: progress,
            stop: Some(stop_tx),
            thread: Some(thread),
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => match thread.join() {
            Ok(Err(e)) => Err(e),
            _ => Err(io::Error::other("daemon thread ended before listening")),
        },
    }
}

impl Running {
    /// Test hook: issues an open token through the mint route's code path, in process only.
    #[doc(hidden)]
    pub fn issue_open_token(&self) -> Box<str> {
        self.minter.issue()
    }

    /// Test hook: runs one added-listener pass now and waits for it (5 s cap); no-op while no
    /// address is configured.
    #[doc(hidden)]
    pub fn listen_kick(&self) {
        if self.listen.view().is_empty() {
            return;
        }
        let n = self.listen.passes();
        self.listen.kick();
        let t0 = Instant::now();
        while self.listen.passes() == n && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Test hook: the fake agents `POST /api/experts/draft` runs, the run limit, and where each
    /// run's deleted temp dir is reported once it is reaped and the slot is free.
    #[doc(hidden)]
    pub fn assist_hook(&self, hook: assist::Hook) {
        self.assist.set_hook(hook);
    }

    /// Test hook: blocks until the repos are open, or the daemon ended before that.
    #[doc(hidden)]
    pub fn wait_loaded(&self) {
        while !*self.loaded.borrow() && self.loaded.has_changed().is_ok() {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Test hook: added-listener entries as of the last pass.
    #[doc(hidden)]
    pub fn listen_view(&self) -> Vec<pernix_model::wire::ListenEntry> {
        self.listen.view()
    }

    /// Test hook: the daemon's core, for engine `seams` (doorbell DA2 injected panics).
    #[doc(hidden)]
    pub fn core(&self) -> Option<Arc<Mutex<Core>>> {
        self.core.upgrade()
    }

    /// Test hook: wakes the Orca thread for one step at the clock's current time (no forced read).
    #[doc(hidden)]
    pub fn wake_orca(&self) {
        self.orca.thread.unpark();
    }

    /// Test hook: whether the last read reached Orca.
    #[doc(hidden)]
    pub fn orca_up(&self) -> bool {
        pernix_engine::orca::up(&published(&self.orca).state)
    }

    /// Test hook: whether terminals, worktrees and agents were read at `ms` of the clock or later.
    #[doc(hidden)]
    pub fn orca_read_since(&self, ms: u64) -> bool {
        use pernix_engine::pernix_orca::Sections;
        let p = help::steady(&self.orca);
        let ages = p.ages(ms);
        let new = |s| ages.iter().any(|a| a.0 == s && a.2 == Some(0));
        [Sections::TERMINALS, Sections::WORKTREES, Sections::AGENTS]
            .into_iter()
            .all(new)
    }

    /// Test hook: turns of the help lane, counted at begin and end, and its jobs under way.
    #[doc(hidden)]
    pub fn help_progress(&self) -> (u64, u64) {
        let p = &self.help;
        (
            p.turn.load(Ordering::Acquire),
            p.jobs.load(Ordering::Acquire),
        )
    }

    /// Test hook: Orca is read and the help lane looks at it now, as it does by itself after a while.
    #[doc(hidden)]
    pub fn help_kick(&self) {
        help::read_orca(&self.orca);
        if let Some(core) = self.core() {
            lock(&core).help_wake().notify_one();
        }
    }

    /// Blocks until the daemon exits (signal or `shutdown`).
    pub fn wait(mut self) -> io::Result<()> {
        self.join()
    }

    /// Stop accept, drain in-flight (5 s cap), commit each slot once, exit.
    pub fn shutdown(mut self) -> io::Result<()> {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
        self.join()
    }

    fn join(&mut self) -> io::Result<()> {
        match self.thread.take().map(std::thread::JoinHandle::join) {
            None => Ok(()),
            Some(Ok(r)) => r,
            Some(Err(_)) => Err(io::Error::other("daemon thread panicked")),
        }
    }
}

/// State built before the runtime starts.
struct Parts {
    core: Arc<Mutex<Core>>,
    shared: Arc<Shared>,
    /// Orca config of the doorbell lane's own `Cli` (DB5).
    orca: pernix_engine::pernix_orca::Config,
    cli_token: CliToken,
    sessions: Sessions,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    boot: u64,
    me: u32,
    procs: Option<Arc<dyn peer::ProcInfo + Send + Sync>>,
    install_dir: Option<PathBuf>,
    sync: mpsc::UnboundedSender<Box<str>>,
    minter: routes::Minter,
    ack_hook: Option<watch::AckHook>,
    stall: Duration,
    starts_at_login: Option<StartsAtLogin>,
    web: &'static web::Site,
    host: Option<Box<str>>,
    listen: Arc<added::Listen>,
    assist: Arc<assist::Assist>,
    loaded: tokio::sync::watch::Sender<bool>,
    help: chats::HelpOpts,
}

/// Start time of a pid: the test process table when given, else the OS (identity records).
#[allow(clippy::default_constructed_unit_structs)] // `Os` carries a snapshot cache on Windows.
fn start_of(procs: Option<Arc<dyn peer::ProcInfo + Send + Sync>>) -> identity::StartOf {
    Arc::new(move |pid| match &procs {
        Some(p) => p.start(pid),
        None => peer::ProcInfo::start(&peer::Os::default(), pid),
    })
}

/// Owns the `Reader`: `park_timeout(next_due - now) -> step`, publishes only on change (R14.1).
#[allow(clippy::too_many_arguments)]
fn orca_thread(
    cfg: pernix_engine::pernix_orca::Config,
    clock: Arc<dyn Clock>,
    stop: Arc<AtomicBool>,
    repos_changed: Arc<Notify>,
    source: Option<MeterSource>,
    gap_ms: u64,
    counts_allocs: bool,
    ids: Arc<Identities>,
    assignees: pernix_engine::verify::Assignees,
) -> io::Result<Arc<Shared>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("pernix-orca".into())
        .spawn(move || {
            let mut reader = Reader::new(cfg);
            let mut meter = Meter::new(gap_ms);
            let now = clock.mono_ms();
            let mut first = Published::of(&reader, Sections::ALL, None, now);
            // Later views copy the records through `Published::of`.
            let t = Arc::get_mut(&mut first.terms).expect("first view is not shared yet");
            t.set_ids(ids);
            t.set_assignees(assignees);
            let shared = Arc::new(Shared {
                cur: RwLock::new(Arc::new(first)),
                watched: AtomicBool::new(false),
                read_now: AtomicBool::new(false),
                thread: std::thread::current(),
                orca_changed: Notify::new(),
                meter: Mutex::new(meter.view()),
                scans: std::sync::OnceLock::new(),
                consults_open: std::sync::OnceLock::new(),
            });
            if tx.send(Arc::clone(&shared)).is_err() {
                return;
            }
            while !stop.load(Ordering::Acquire) {
                let before = repos_rows(&shared);
                let now = clock.mono_ms();
                let a0 = alloc_count::thread_allocs();
                let cur = published(&shared);
                let mut due = step(&mut reader, &shared, now);
                if counts_allocs && Arc::ptr_eq(&cur, &published(&shared)) {
                    let n = alloc_count::thread_allocs() - a0;
                    meter.set_idle_allocs(u32::try_from(n).unwrap_or(u32::MAX));
                }
                drop(cur);
                if !Arc::ptr_eq(&before, &repos_rows(&shared)) {
                    repos_changed.notify_one();
                }
                // Stamp at the OS read, not before the step (R1.5 `sampleAgeMs`).
                let at = clock.mono_ms();
                if meter.due(at) {
                    let wall = clock.now();
                    let s = source
                        .as_ref()
                        .map_or_else(|| meter_os::sample(at, wall), |f| f(at, wall));
                    let scans = shared.scans.get().map_or(0, |n| n.load(Ordering::Acquire));
                    let st = meter.push(s, scans);
                    let view = meter.view();
                    if st.changed {
                        reader.set_slow(st.offset);
                        // The new cadence applies to this park.
                        due = reader.next_due(now);
                    }
                    for e in st.events.into_iter().flatten() {
                        eprintln!("{}", FootprintLine(e, &view));
                    }
                    *shared.meter.lock().unwrap_or_else(PoisonError::into_inner) = view;
                }
                std::thread::park_timeout(Duration::from_millis(due.saturating_sub(now).max(1)));
            }
        })?;
    rx.recv()
        .map_err(|_| io::Error::other("orca thread ended at start"))
}

/// One stderr line per watchdog transition (R3.5); formats without allocating.
#[doc(hidden)]
pub struct FootprintLine<'a>(pub meter::Event, pub &'a meter::View);

impl std::fmt::Display for FootprintLine<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use meter::{Event, Limit};
        let v = self.1;
        let pct = |ppm: u64| (ppm / 10_000, ppm / 100 % 100);
        let mib = |b: u64| b >> 20;
        f.write_str("pernixd: footprint ")?;
        match self.0 {
            Event::BreachStart(Limit::Cpu) => {
                let (a, b) = pct(v.cpu.peak.unwrap_or(0));
                let (la, lb) = pct(u64::from(v.limits.cpu_ppm));
                write!(
                    f,
                    "CPU over target: {a}.{b:02} % of a core, target under {la}.{lb:02} %"
                )
            }
            Event::BreachStart(Limit::Rss) => write!(
                f,
                "memory over target: {} MB, target under {} MB",
                mib(v.rss.peak.unwrap_or(0)),
                mib(v.limits.rss_bytes)
            ),
            Event::BreachEnd(Limit::Cpu) => {
                let (a, b) = pct(v.cpu.last.map_or(0, |l| l.peak));
                write!(f, "CPU back under target (peak {a}.{b:02} % of a core)")
            }
            Event::BreachEnd(Limit::Rss) => write!(
                f,
                "memory back under target (peak {} MB)",
                mib(v.rss.last.map_or(0, |l| l.peak))
            ),
            Event::SlowDown(k) => write!(f, "reading Orca less often ({k} of 5 rungs slower)"),
            Event::SlowUp(0) => f.write_str("normal rate restored"),
            Event::SlowUp(k) => write!(f, "one rung restored ({k} of 5 rungs slower)"),
        }
    }
}

fn published(shared: &Shared) -> Arc<Published> {
    Arc::clone(&shared.cur.read().unwrap_or_else(PoisonError::into_inner))
}

fn repos_rows(shared: &Shared) -> Arc<[pernix_engine::pernix_orca::Repo]> {
    Arc::clone(&published(shared).snap.repos.rows)
}

/// The repos of Orca without the folder of Help, which is no project.
fn roots_of(p: &Published, help: Option<&Path>) -> Vec<Root> {
    let help = help.map(pernix_engine::help::spellings);
    let is_help = |r: &str| help.iter().flatten().any(|f| f == Path::new(r));
    p.snap
        .repos
        .rows
        .iter()
        .filter(|r| !is_help(&r.path))
        .map(|r| Root {
            orca_id: r.id.clone(),
            name: r.name.clone(),
            path: PathBuf::from(&*r.path),
            // Older Orca sends no kind: git.
            folder: r.kind.as_deref().is_some_and(|k| k != "git"),
            remote: r.remote.clone(),
        })
        .collect()
}

/// Repo set from the first `repos` section within 2 s, else `<data>/repos` (R12.2).
fn first_roots(shared: &Shared, data: &DataDir, help: Option<&Path>) -> Vec<Root> {
    let initial = published(shared);
    let t0 = Instant::now();
    loop {
        let p = published(shared);
        if p.snap.repos.read_at.is_some() {
            return roots_of(&p, help);
        }
        let ticked = !Arc::ptr_eq(&initial, &p);
        if t0.elapsed() >= REPOS_WAIT
            || (ticked && matches!(p.state, OrcaState::Unavailable { .. }))
        {
            return roots::load(data).unwrap_or_default();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub(crate) fn ui_state(e: &io::Error) -> UiState {
    match e.kind() {
        io::ErrorKind::AddrInUse => UiState::AddrInUse,
        io::ErrorKind::PermissionDenied => UiState::PermissionDenied,
        _ => UiState::BindFailed,
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "one call site; the thread owns each piece"
)]
fn run(
    p: Parts,
    ui_addr: SocketAddr,
    data: &DataDir,
    signals: bool,
    sync_rx: mpsc::UnboundedReceiver<Box<str>>,
    repos_changed: Arc<Notify>,
    stop_rx: oneshot::Receiver<()>,
    ready: std::sync::mpsc::Sender<io::Result<(SocketAddr, PathBuf)>>,
) -> io::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(2)
        .build()?;
    // Own thread so a slow `gh` never delays push/fetch (R5.1); ends when the scheduler drops `tx`.
    let cancel = Arc::new(AtomicBool::new(false));
    let (ci_tx, ci_rx) = std::sync::mpsc::channel::<GhJob>();
    let (ci_done_tx, ci_done) = mpsc::unbounded_channel::<GhDone>();
    let ci = std::thread::Builder::new()
        .name("pernix-ci".into())
        .spawn({
            let cancel = Arc::clone(&cancel);
            move || {
                let mut panicked = false;
                for job in ci_rx {
                    // What a panicking job folds as: bad-output (backoff, flight cleared; a merge
                    // records a refusal) and the lane stays up, so a later good job self-heals (G3, R5.2).
                    let bad = pernix_engine::ci::Fail::BadOutput;
                    let (failed, run): (GhDone, Box<dyn FnOnce() -> GhDone>) = match job {
                        GhJob::Ci(j) => (
                            GhDone::Ci(CiDone {
                                round: j.round.clone(),
                                res: Err(bad),
                            }),
                            Box::new(|| GhDone::Ci(j.run(&cancel))),
                        ),
                        GhJob::Merge(j) => (
                            GhDone::Merge(j.done(Err(bad))),
                            Box::new(|| GhDone::Merge(j.run(&cancel))),
                        ),
                    };
                    let done = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
                        Ok(done) => {
                            panicked = false;
                            done
                        }
                        Err(_) => {
                            if !std::mem::replace(&mut panicked, true) {
                                eprintln!("pernixd: ci lane job panicked");
                            }
                            failed
                        }
                    };
                    if ci_done_tx.send(done).is_err() {
                        break;
                    }
                }
            }
        })?;
    let r = rt.block_on(serve(
        p,
        ui_addr,
        data,
        signals,
        sync_rx,
        repos_changed,
        stop_rx,
        ready,
        CiLane {
            tx: ci_tx,
            done: ci_done,
        },
    ));
    // A `gh` child in flight is killed and reaped within one poll (R5.1); its fold is discarded.
    cancel.store(true, Ordering::Release);
    // Connections, SSE forwarders and the scheduler end here; net jobs are abandoned (P3 D16).
    rt.shutdown_timeout(Duration::from_secs(1));
    let t0 = Instant::now();
    while !ci.is_finished() && t0.elapsed() < Duration::from_secs(1) {
        std::thread::sleep(Duration::from_millis(10));
    }
    if ci.is_finished() {
        let _ = ci.join();
    }
    r
}

#[allow(
    clippy::too_many_arguments,
    reason = "one call site; the thread owns each piece"
)]
async fn serve(
    p: Parts,
    ui_addr: SocketAddr,
    data: &DataDir,
    signals: bool,
    sync_rx: mpsc::UnboundedReceiver<Box<str>>,
    repos_changed: Arc<Notify>,
    stop_rx: oneshot::Receiver<()>,
    ready: std::sync::mpsc::Sender<io::Result<(SocketAddr, PathBuf)>>,
    ci: CiLane,
) -> io::Result<()> {
    let cli = match listen::bind_cli(data) {
        Ok(l) => l,
        Err(e) => {
            let _ = ready.send(Err(e));
            return Ok(());
        }
    };
    let cli_path = cli.path();
    let (ui, ui0) = match listen::bind_ui(ui_addr) {
        Ok(l) => (Some(l), UiState::Ok),
        // Non-loopback is refused outright (R5.1).
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => {
            let _ = ready.send(Err(e));
            return Ok(());
        }
        Err(e) => (None, ui_state(&e)),
    };
    let bound = ui
        .as_ref()
        .and_then(|l| l.local_addr().ok())
        .unwrap_or(ui_addr);
    let wake = Arc::new(Notify::new());
    let (paused_lines, help_wake) = {
        let core = lock(&p.core);
        (core.paused_lines(), core.help_wake())
    };
    let app = Arc::new(App {
        core: Arc::clone(&p.core),
        orca: Arc::clone(&p.shared),
        cli_token: p.cli_token,
        open: p.minter,
        sessions: Mutex::new(p.sessions),
        markdown: Cache::default(),
        health: Mutex::new(routes::health(p.boot, ui0)),
        ui: Mutex::new(ui0),
        ui_port: bound.port(),
        ui_addr: bound.to_string().into(),
        cli_path: cli_path.to_string_lossy().into(),
        install_dir: p.install_dir,
        started: p.clock.mono_ms(),
        clock: Arc::clone(&p.clock),
        entropy: p.entropy,
        boot: p.boot,
        me: p.me,
        procs: p.procs,
        inflight: AtomicUsize::new(0),
        stopping: AtomicBool::new(false),
        loaded: p.loaded.subscribe(),
        watchers: AtomicUsize::new(0),
        wake: Arc::clone(&wake),
        sync: p.sync,
        ack_hook: p.ack_hook,
        stall: p.stall,
        starts_at_login: p.starts_at_login,
        web: p.web,
        host: p.host,
        stop: Notify::new(),
        focus: Arc::new(Mutex::new(pernix_engine::pernix_orca::Focus::new(&p.orca))),
        listen: p.listen,
        assist: p.assist,
        paused_lines,
        help_wake,
        help: p.help,
    });
    let router = routes::router();
    // Loopback first, then the stored addresses, before `ready` (R2.1).
    added::Listen::start(&app, router.clone()).await;

    let ui_task = tokio::spawn({
        let (app, router) = (Arc::clone(&app), router.clone());
        async move {
            let l = match ui {
                Some(l) => l,
                None if ui0 == UiState::AddrInUse => {
                    let l = listen::rebind_ui(ui_addr).await?;
                    app.set_ui(UiState::Ok);
                    l
                }
                // Other bind errors stay reported; the CLI listener keeps serving (R5.2).
                None => return Ok(()),
            };
            listen::serve_ui(l, router, app).await
        }
    });
    let cli_task = tokio::spawn(listen::serve_cli(cli, router, Arc::clone(&app)));
    let _ = ready.send(Ok((bound, cli_path)));

    let stopped = async {
        tokio::select! {
            _ = stop_rx => {}
            () = signal(signals) => {}
            () = app.stop.notified() => {}
        }
    };
    tokio::pin!(stopped);
    let mut load = tokio::task::spawn_blocking({
        let (core, shared, data) = (Arc::clone(&p.core), Arc::clone(&p.shared), data.clone());
        let help = app.help.folder.clone();
        move || {
            let roots = first_roots(&shared, &data, help.as_deref());
            lock(&core).open_roots(&roots);
        }
    });
    let loaded = tokio::select! {
        r = &mut load => {
            r.map_err(|_| io::Error::other("opening the repos panicked"))?;
            true
        }
        () = &mut stopped => false,
    };
    let mut work = None;
    if loaded {
        let _ = p.loaded.send(true);
        let core = Arc::clone(&p.core);
        // After listeners answer (P3 NFR).
        let seals = tokio::task::spawn_blocking(move || lock(&core).verify_seals());
        let orca_task = tokio::spawn(watch::orca_changes(
            Arc::clone(&p.core),
            Arc::clone(&p.shared),
        ));
        let bell_task = tokio::spawn(bell::lane(
            Arc::clone(&p.core),
            Arc::clone(&p.clock),
            bell::orca_ring(&p.orca),
        ));
        let sched = tokio::spawn(scheduler(
            Arc::clone(&p.core),
            Arc::clone(&p.clock),
            p.shared,
            repos_changed,
            wake,
            sync_rx,
            ci,
            app.help.folder.clone(),
        ));
        let help_task = match (&app.help.folder, app.help.text) {
            (Some(folder), Some(text)) if !app.help.windows => {
                Some(tokio::spawn(help::lane(help::Parts {
                    core: Arc::clone(&p.core),
                    shared: Arc::clone(&app.orca),
                    clock: Arc::clone(&p.clock),
                    orca: p.orca,
                    assist: Arc::clone(&app.assist),
                    text,
                    folder: folder.clone(),
                    progress: Arc::clone(&app.help.progress),
                })))
            }
            _ => None,
        };
        // Detached: a title run is ended by `assist.close()` below, which waits for its reap.
        tokio::spawn(title::lane(title::Parts {
            core: Arc::clone(&p.core),
            assist: Arc::clone(&app.assist),
            wake: lock(&p.core).title_wake(),
        }));
        work = Some((seals, orca_task, bell_task, sched, help_task));
        stopped.await;
    }
    // Stop accept: dropping the accept futures closes both listeners.
    ui_task.abort();
    cli_task.abort();
    app.listen.stop_all().await;
    if let Some((_, orca_task, bell_task, sched, help_task)) = &work {
        sched.abort();
        orca_task.abort();
        bell_task.abort();
        if let Some(t) = help_task {
            t.abort();
        }
    }
    app.stopping.store(true, Ordering::SeqCst);
    // Requests that wait in `Gate` for the repos get their 503 within the drain.
    drop(p.loaded);
    let t0 = Instant::now();
    while app.inflight.load(Ordering::SeqCst) > 0 && t0.elapsed() < DRAIN {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // No run outlives pernixd (R3.9): cancelled and reaped before exit.
    app.assist.close().await;
    // Stopped while the repos open: no write was accepted, so there is nothing to commit, and the
    // open holds the core.
    let Some((seals, ..)) = work else {
        return Ok(());
    };
    let _ = seals.await;
    let (core, clock) = (p.core, p.clock);
    let last = move || {
        let mut core = lock(&core);
        core.store_held_turns();
        core.commit_due(clock.now(), true);
    };
    tokio::task::spawn_blocking(last)
        .await
        .map_err(|_| io::Error::other("final commit panicked"))
}

fn lock(core: &Mutex<Core>) -> std::sync::MutexGuard<'_, Core> {
    core.lock().unwrap_or_else(PoisonError::into_inner)
}

/// SIGINT / SIGTERM (Windows: ctrl handler); never resolves when `on` is false.
async fn signal(on: bool) {
    if !on {
        return std::future::pending().await;
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut term) = signal(SignalKind::terminate()) else {
            let _ = tokio::signal::ctrl_c().await;
            return;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Runs `f` under the core lock on the blocking pool.
async fn pool<R: Send + 'static>(
    core: &Arc<Mutex<Core>>,
    f: impl FnOnce(&mut Core) -> R + Send + 'static,
) -> Option<R> {
    let core = Arc::clone(core);
    tokio::task::spawn_blocking(move || f(&mut lock(&core)))
        .await
        .ok()
}

/// Sleeps until the earliest `Repo::due`, sweep or CI round (R12.3, R12.6); net jobs on the net
/// thread, CI rounds on `pernix-ci`.
#[allow(
    clippy::too_many_arguments,
    reason = "one call site; the task owns each piece"
)]
async fn scheduler(
    core: Arc<Mutex<Core>>,
    clock: Arc<dyn Clock>,
    shared: Arc<Shared>,
    repos_changed: Arc<Notify>,
    wake: Arc<Notify>,
    mut sync_rx: mpsc::UnboundedReceiver<Box<str>>,
    ci: CiLane,
    help: Option<PathBuf>,
) {
    let CiLane {
        tx,
        done: mut ci_done,
    } = ci;
    // `None` once `pernix-ci` is gone: CI is off, sync goes on (G3).
    let mut ci_tx = Some(tx);
    let (job_tx, job_rx) = std::sync::mpsc::channel::<NetJob>();
    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<Fold>();
    // Ends when `job_tx` drops (scheduler gone); a job in flight is abandoned.
    let net_done = done_tx.clone();
    let net = std::thread::Builder::new()
        .name("pernix-net".into())
        .spawn(move || {
            for job in job_rx {
                if net_done.send(job()).is_err() {
                    break;
                }
            }
        });
    if net.is_err() {
        return;
    }
    let mut parked: Vec<(Millis, SlotIx, Op)> = Vec::new();
    // CI due time that yielded no round; skipped until something moves.
    let mut ci_parked: Option<Millis> = None;
    let mut ci_log: Vec<(Box<str>, CiRecState)> = Vec::new();
    loop {
        let now = clock.now();
        let pk = parked.clone();
        let Some((next, ci_due, first, (opens, mut open_at))) = pool(&core, move |c| {
            let next = sched::next(c.slots(), now, &pk);
            (next, c.gh_due(), c.first_jobs(), c.open_jobs(now))
        })
        .await
        else {
            return;
        };
        // First fetches of pending slots (fetch-off-core-lock C6), folded like `Op::Fetch`.
        for (j, k) in first {
            let job: NetJob = Box::new(move || {
                let r = j.run();
                Box::new(move |c: &mut Core, now| c.fold_first(&k, r, now))
            });
            if job_tx.send(job).is_err() {
                return;
            }
        }
        // One thread per open, so a git that hangs holds up no other repo (it_432d0be173).
        for j in opens {
            let (key, id, tx) = (j.key.clone(), j.id, done_tx.clone());
            let spawned = std::thread::Builder::new()
                .name("pernix-open".into())
                .spawn(move || {
                    let r = j.run();
                    let _ = tx.send(Box::new(move |c: &mut Core, now| {
                        c.fold_open(&j.key, j.id, r, now);
                    }));
                });
            if spawned.is_err() {
                pool(&core, move |c| c.open_lost(&key, id, now)).await;
                open_at = Some(now); // read the new due time at once
            }
        }
        let until = |at: Millis| {
            Duration::from_millis(u64::try_from(at.0.saturating_sub(now.0)).unwrap_or(0))
        };
        let ci_due = ci_due.filter(|d| Some(*d) != ci_parked && ci_tx.is_some());
        let ci_first = ci_due.is_some_and(|d| next.is_none_or(|(at, _, _)| d < at));
        let at = if ci_first {
            ci_due
        } else {
            next.map(|(at, _, _)| at)
        };
        tokio::select! {
            // The next pass starts the open.
            () = sleep_or_never(open_at.map(until)) => {}
            () = sleep_or_never(at.map(until)) => {
                if ci_first {
                    let now = clock.now();
                    match pool(&core, move |c| c.gh_job(now)).await.flatten() {
                        Some(j) => {
                            let Some(Err(e)) = ci_tx.as_ref().map(|tx| tx.send(j)) else { continue };
                            // Lane gone: clear the flight this job set, then turn CI and merges off for good.
                            ci_tx = None;
                            let res = pernix_engine::ci::Fail::Cancelled;
                            let done = match e.0 {
                                GhJob::Ci(j) => GhDone::Ci(CiDone { round: j.round, res: Err(res) }),
                                GhJob::Merge(j) => GhDone::Merge(j.done(Err(res))),
                            };
                            pool(&core, move |c| { c.fold_gh(done, now); c.ci_off(); }).await;
                        }
                        None => ci_parked = ci_due,
                    }
                    continue;
                }
                let Some(e @ (_, ix, op)) = next else { continue };
                let now = clock.now();
                let job: Option<NetJob> = pool(&core, move |c| -> Option<NetJob> {
                    match op {
                        Op::Commit => { c.commit_due(now, false); None }
                        Op::Sweep => { c.sweep(ix, now); None }
                        Op::Fetch => c.fetch_job(ix).map(|(j, k)| -> NetJob {
                            Box::new(move || { let r = j.run(); Box::new(move |c: &mut Core, now| c.fold_fetch(&k, r, now)) })
                        }),
                        Op::Push => c.push_job(ix).map(|(j, k)| -> NetJob {
                            Box::new(move || { let r = j.run(); Box::new(move |c: &mut Core, now| c.fold_push(&k, r, now)) })
                        }),
                    }
                }).await.flatten();
                match job {
                    Some(j) => { if job_tx.send(j).is_err() { return; } }
                    // Unchanged due time after the op: skip it until something moves.
                    None => parked.push(e),
                }
            }
            Some(fold) = done_rx.recv() => {
                let now = clock.now();
                pool(&core, move |c| fold(c, now)).await;
                parked.clear();
                ci_parked = None;
            }
            Some(done) = ci_done.recv() => {
                let now = clock.now();
                let Some(states) = pool(&core, move |c| {
                    c.fold_gh(done, now);
                    ci_states(c)
                }).await else { return };
                log_ci_changes(&mut ci_log, states);
                parked.clear();
                ci_parked = None;
            }
            Some(repo) = sync_rx.recv() => {
                let now = clock.now();
                let job = pool(&core, move |c| -> Option<NetJob> {
                    c.sync_job(&repo, now).map(|(j, k)| -> NetJob {
                        Box::new(move || { let r = j.run(); Box::new(move |c: &mut Core, now| c.fold_fetch(&k, r, now)) })
                    })
                }).await.flatten();
                if let Some(j) = job && job_tx.send(j).is_err() {
                    return;
                }
                parked.clear();
                ci_parked = None;
            }
            () = repos_changed.notified() => {
                let roots = roots_of(&published(&shared), help.as_deref());
                pool(&core, move |c| c.set_roots(&roots)).await;
                parked.clear();
                ci_parked = None;
            }
            () = wake.notified() => { ci_parked = None; }
        }
    }
}

/// Recorder state per repo with eligible items, after a fold.
fn ci_states(c: &Core) -> Vec<(Box<str>, CiRecState)> {
    c.slots()
        .iter()
        .enumerate()
        .filter_map(|(ix, s)| {
            let st = c.ci_status(SlotIx::try_from(ix).ok()?)?;
            Some((s.orca_id.clone(), st.state))
        })
        .collect()
}

/// One log line per repo state change (R5.4): repo id and state only, never token, body or query.
fn log_ci_changes(last: &mut Vec<(Box<str>, CiRecState)>, now: Vec<(Box<str>, CiRecState)>) {
    for (repo, state) in &now {
        if !last.iter().any(|(r, s)| r == repo && s == state) {
            let name = serde_json::to_value(state)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            eprintln!("pernixd: ci {repo} {name}");
        }
    }
    *last = now;
}

async fn sleep_or_never(d: Option<Duration>) {
    match d {
        Some(d) => tokio::time::sleep(d).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-api");
    }

    #[test]
    fn protocol_is_pinned() {
        assert_eq!(super::PROTOCOL, 19);
    }

    /// R3.5: one `pernixd: footprint ...` line per transition.
    #[test]
    fn footprint_lines() {
        use pernix_engine::meter::{Event, LIMIT_RSS, Limit, Meter, Sample};
        use pernix_model::Millis;
        let mut m = Meter::new(0);
        for i in 0..4u64 {
            m.push(
                Sample {
                    mono_ms: i,
                    wall: Millis(i64::try_from(i).unwrap() * 60_000),
                    cpu_ns: Some(i * 200_000_000),
                    rss: Some(LIMIT_RSS + (3 << 20)),
                },
                0,
            );
        }
        let v = m.view();
        let line = |e| super::FootprintLine(e, &v).to_string();
        assert_eq!(
            line(Event::BreachStart(Limit::Cpu)),
            "pernixd: footprint CPU over target: 0.33 % of a core, target under 0.20 %"
        );
        assert_eq!(
            line(Event::BreachStart(Limit::Rss)),
            "pernixd: footprint memory over target: 43 MB, target under 40 MB"
        );
        assert_eq!(
            line(Event::SlowDown(2)),
            "pernixd: footprint reading Orca less often (2 of 5 rungs slower)"
        );
        assert_eq!(
            line(Event::SlowUp(1)),
            "pernixd: footprint one rung restored (1 of 5 rungs slower)"
        );
        assert_eq!(
            line(Event::SlowUp(0)),
            "pernixd: footprint normal rate restored"
        );
        assert!(line(Event::BreachEnd(Limit::Cpu)).starts_with("pernixd: footprint CPU back"));
        assert!(line(Event::BreachEnd(Limit::Rss)).starts_with("pernixd: footprint memory back"));
    }
}

#[cfg(test)]
mod testutil;

/// Scratch git repos for tests that open a `Core` (`consult.rs`).
#[cfg(test)]
#[path = "../../pernix-store/src/testutil.rs"]
mod store_testutil;
