//! Pernix HTTP API: server, auth, SSE, embedded SPA.

pub mod auth;
pub mod errors;
pub mod headers;
pub mod listen;
pub mod markdown;
pub mod peer;
pub mod routes;
pub mod sse;
pub mod upload;

use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use pernix_engine::orca::{Published, Shared, step};
use pernix_engine::pernix_orca::{OrcaState, Reader, Sections};
use pernix_engine::roots::{self, Root};
use pernix_engine::sched::{Op, SWEEP_EVERY_MS, SlotIx};
use pernix_engine::{Clock, Core, DataDir, Entropy};
use pernix_model::Millis;
use pernix_model::wire::UiState;
use tokio::sync::{Notify, mpsc, oneshot};

use crate::auth::{CliToken, OpenTokens, Sessions};
use crate::markdown::Cache;
use crate::routes::App;

/// Bumped when a route, field or meaning is removed or changed (R7.2).
pub const PROTOCOL: u32 = 1;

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
}

/// A started daemon: own thread, `current_thread` runtime, blocking pool of 2.
#[derive(Debug)]
pub struct Running {
    /// Bound UI address (the real port when `ui_addr` had port 0).
    pub ui_addr: SocketAddr,
    /// Unix socket path or pipe name.
    pub cli: PathBuf,
    pub boot: u64,
    minter: routes::Minter,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<io::Result<()>>>,
}

/// Net thread job: runs outside the core lock, returns the fold to apply under it (P3 D2).
type Fold = Box<dyn FnOnce(&mut Core, Millis) + Send>;
type NetJob = Box<dyn FnOnce() -> Fold + Send>;

/// Start order of design "Daemon": data dir, tokens, Orca thread, repos, index, warm pass,
/// listeners, `verify_seals`, scheduler. Returns once the listeners answer.
pub fn start(opts: Opts) -> io::Result<Running> {
    let Opts {
        engine: cfg,
        ui_addr,
        signals,
        procs,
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

    let orca_stop = Arc::new(AtomicBool::new(false));
    let repos_changed = Arc::new(Notify::new());
    let shared = orca_thread(
        cfg.orca.clone(),
        Arc::clone(&clock),
        Arc::clone(&orca_stop),
        Arc::clone(&repos_changed),
    )?;
    let minter = routes::Minter {
        tokens: Arc::new(Mutex::new(OpenTokens::default())),
        clock: Arc::clone(&clock),
        entropy: Arc::clone(&entropy),
    };
    let roots = first_roots(&shared, &data);
    let core = Arc::new(Mutex::new(Core::open(cfg, &roots, boot)));

    let (wake_tx, sync_rx) = mpsc::unbounded_channel();
    let parts = Parts {
        core,
        shared,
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
    cli_token: CliToken,
    sessions: Sessions,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    boot: u64,
    me: u32,
    procs: Option<Arc<dyn peer::ProcInfo + Send + Sync>>,
    install_dir: Option<PathBuf>,
    sync: mpsc::UnboundedSender<SlotIx>,
    minter: routes::Minter,
}

/// Owns the `Reader`: `park_timeout(next_due - now) -> step`, publishes only on change (R14.1).
fn orca_thread(
    cfg: pernix_engine::pernix_orca::Config,
    clock: Arc<dyn Clock>,
    stop: Arc<AtomicBool>,
    repos_changed: Arc<Notify>,
) -> io::Result<Arc<Shared>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("pernix-orca".into())
        .spawn(move || {
            let mut reader = Reader::new(cfg);
            let now = clock.mono_ms();
            let shared = Arc::new(Shared {
                cur: RwLock::new(Arc::new(Published::of(&reader, Sections::ALL, None, now))),
                watched: AtomicBool::new(false),
                read_now: AtomicBool::new(false),
                thread: std::thread::current(),
            });
            if tx.send(Arc::clone(&shared)).is_err() {
                return;
            }
            while !stop.load(Ordering::Acquire) {
                let before = repos_rows(&shared);
                let now = clock.mono_ms();
                let due = step(&mut reader, &shared, now);
                if !Arc::ptr_eq(&before, &repos_rows(&shared)) {
                    repos_changed.notify_one();
                }
                std::thread::park_timeout(Duration::from_millis(due.saturating_sub(now).max(1)));
            }
        })?;
    rx.recv()
        .map_err(|_| io::Error::other("orca thread ended at start"))
}

fn published(shared: &Shared) -> Arc<Published> {
    Arc::clone(&shared.cur.read().unwrap_or_else(PoisonError::into_inner))
}

fn repos_rows(shared: &Shared) -> Arc<[pernix_engine::pernix_orca::Repo]> {
    Arc::clone(&published(shared).snap.repos.rows)
}

fn roots_of(p: &Published) -> Vec<Root> {
    p.snap
        .repos
        .rows
        .iter()
        .map(|r| Root {
            orca_id: r.id.clone(),
            path: PathBuf::from(&*r.path),
            // Older Orca sends no kind: git.
            folder: r.kind.as_deref().is_some_and(|k| k != "git"),
        })
        .collect()
}

/// Repo set from the first `repos` section within 2 s, else `<data>/repos` (R12.2).
fn first_roots(shared: &Shared, data: &DataDir) -> Vec<Root> {
    let initial = published(shared);
    let t0 = Instant::now();
    loop {
        let p = published(shared);
        if p.snap.repos.read_at.is_some() {
            return roots_of(&p);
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

fn ui_state(e: &io::Error) -> UiState {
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
    sync_rx: mpsc::UnboundedReceiver<SlotIx>,
    repos_changed: Arc<Notify>,
    stop_rx: oneshot::Receiver<()>,
    ready: std::sync::mpsc::Sender<io::Result<(SocketAddr, PathBuf)>>,
) -> io::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(2)
        .build()?;
    let r = rt.block_on(serve(
        p,
        ui_addr,
        data,
        signals,
        sync_rx,
        repos_changed,
        stop_rx,
        ready,
    ));
    // Connections, SSE forwarders and the scheduler end here; net jobs are abandoned (P3 D16).
    rt.shutdown_timeout(Duration::from_secs(1));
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
    sync_rx: mpsc::UnboundedReceiver<SlotIx>,
    repos_changed: Arc<Notify>,
    stop_rx: oneshot::Receiver<()>,
    ready: std::sync::mpsc::Sender<io::Result<(SocketAddr, PathBuf)>>,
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
        watchers: AtomicUsize::new(0),
        wake: Arc::clone(&wake),
        sync: p.sync,
    });
    let router = routes::router();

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

    let core = Arc::clone(&p.core);
    // After listeners answer (P3 NFR).
    let seals = tokio::task::spawn_blocking(move || lock(&core).verify_seals());
    let sched = tokio::spawn(scheduler(
        Arc::clone(&p.core),
        Arc::clone(&p.clock),
        p.shared,
        repos_changed,
        wake,
        sync_rx,
    ));

    tokio::select! {
        _ = stop_rx => {}
        () = signal(signals) => {}
    }
    // Stop accept: dropping the accept futures closes both listeners.
    ui_task.abort();
    cli_task.abort();
    sched.abort();
    app.stopping.store(true, Ordering::SeqCst);
    let t0 = Instant::now();
    while app.inflight.load(Ordering::SeqCst) > 0 && t0.elapsed() < DRAIN {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let _ = seals.await;
    let (core, clock) = (p.core, p.clock);
    tokio::task::spawn_blocking(move || lock(&core).commit_due(clock.now(), true))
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

/// Earliest due operation, skipping `parked` ones (a no-job or failed op at an unchanged due time).
fn next_op(
    core: &Core,
    now: Millis,
    parked: &[(Millis, SlotIx, Op)],
) -> Option<(Millis, SlotIx, Op)> {
    (0..)
        .zip(core.slots())
        .filter_map(|(ix, s)| Some((ix, s, core.due(ix)?)))
        .flat_map(|(ix, s, due)| {
            let sweep = s
                .last
                .sweep
                .map_or(now, |t| Millis(t.0.saturating_add(SWEEP_EVERY_MS)));
            [
                due.commit.map(|t| (t, Op::Commit)),
                due.push.filter(|_| !s.flight.push).map(|t| (t, Op::Push)),
                (!s.flight.fetch).then_some((due.fetch, Op::Fetch)),
                Some((sweep, Op::Sweep)),
            ]
            .into_iter()
            .flatten()
            .map(move |(t, op)| (t, ix, op))
        })
        .filter(|e| !parked.contains(e))
        .min_by_key(|&(t, ix, _)| (t, ix))
}

/// Sleeps until the earliest `Repo::due` or sweep (R12.3, R12.6); net jobs on the net thread.
async fn scheduler(
    core: Arc<Mutex<Core>>,
    clock: Arc<dyn Clock>,
    shared: Arc<Shared>,
    repos_changed: Arc<Notify>,
    wake: Arc<Notify>,
    mut sync_rx: mpsc::UnboundedReceiver<SlotIx>,
) {
    let (job_tx, job_rx) = std::sync::mpsc::channel::<NetJob>();
    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<Fold>();
    // Ends when `job_tx` drops (scheduler gone); a job in flight is abandoned.
    let net = std::thread::Builder::new()
        .name("pernix-net".into())
        .spawn(move || {
            for job in job_rx {
                if done_tx.send(job()).is_err() {
                    break;
                }
            }
        });
    if net.is_err() {
        return;
    }
    let mut parked: Vec<(Millis, SlotIx, Op)> = Vec::new();
    loop {
        let now = clock.now();
        let pk = parked.clone();
        let Some(next) = pool(&core, move |c| next_op(c, now, &pk)).await else {
            return;
        };
        let sleep = next.map(|(at, _, _)| {
            Duration::from_millis(u64::try_from(at.0.saturating_sub(now.0)).unwrap_or(0))
        });
        tokio::select! {
            () = sleep_or_never(sleep) => {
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
            }
            Some(ix) = sync_rx.recv() => {
                let now = clock.now();
                let job = pool(&core, move |c| -> Option<NetJob> {
                    c.commit_due(now, true);
                    c.fetch_job(ix).map(|(j, k)| -> NetJob {
                        Box::new(move || { let r = j.run(); Box::new(move |c: &mut Core, now| c.fold_fetch(&k, r, now)) })
                    })
                }).await.flatten();
                if let Some(j) = job && job_tx.send(j).is_err() {
                    return;
                }
                parked.clear();
            }
            () = repos_changed.notified() => {
                let roots = roots_of(&published(&shared));
                pool(&core, move |c| c.set_roots(&roots)).await;
                parked.clear();
            }
            () = wake.notified() => {}
        }
    }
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
}
