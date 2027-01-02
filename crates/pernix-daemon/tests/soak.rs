//! R4 soak (design C9): a real `pernixd` child over scratch state (scratch HOME and data dir,
//! loopback ephemeral ports, `FakeRuntime` + `fake-orca`, `fake-gh` with one open PR) under the
//! Q6 scripted load, measured from outside every 5 s.
//!
//! Short run (`PERNIX_SOAK_SECS` default 40, wall at most 60 s): ignored by `cargo test
//! --workspace`; it runs once per CI job in its own serial step, which asserts memory always and
//! CPU with `PERNIX_SOAK_CPU=1` (DQ3 (b), amendment-soak-once.md):
//! `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --include-ignored --test-threads=1`.
//!
//! Long run (R4.7), 30 min, release (`fake-orca` and `fake-gh` built `--release` first, as
//! `.github/workflows/perf.yml` and `cargo xtask perf` do):
//! `PERNIX_SOAK_SECS=1800 PERNIX_SOAK_CPU=1 cargo test --release -p pernix-daemon --test soak -- --include-ignored --nocapture`
//! Any run over 2 min needs the human's evidence slot (RL5, RL8): ask "evidence slot?" first.
//!
//! The report (samples, bounds, verdict, OS, profile, duration, breaches, step-downs) goes to
//! `PERNIX_SOAK_REPORT`, else `<scratch>/soak-report.txt`, and to stdout, pass or fail. The
//! scratch dir is removed on pass and kept on fail.
//!
//! Bounds (DQ2 O1, DQ5; human ruling O1), from 5 short release and 5 short debug runs on
//! macOS aarch64, AC power, no other cargo/rustc (release run 1 overlapped and is excluded):
//! - Load CPU, release steady mean: 0.185 % of a core (spread 0.167-0.198 %); debug 0.39-0.49 %.
//!   Bound 0.37 % release (mean x 2), 3.7 % debug (x 10, Q8).
//! - RSS: release about 12.1 MiB, debug about 19.7 MiB; bound 40 MiB both (D9; debug under it).
//! - RSS growth after warm-up: at most 0.19 MiB measured; bound max(x 2, 1 MiB) = 1 MiB short,
//!   4 MiB on a longer run (Q6). Linux release short run (evidence F1, foreman ruling O1): its
//!   own bound by the same rule, from every recorded run, see `GROWTH_SHORT_LINUX_RELEASE`.
//! - CPU growth: last 30 s steady window at most 1.5 x the first + 0.01 % (Q6; 10x in debug).
//!   A 40 s run has one steady window, so this check bites only on longer runs.
//!
//! Warm-up (evidence F1, human rulings O3 and O1): it ends at the later of 20 % of the run (at
//! least 10 s) and the first sample taken after the first item edit (15 s) completed. The RSS
//! step at the first write is one-time, not growth. RSS growth and every CPU steady window
//! start there. A 40 s run starts them at the 20 s sample, so the judged window holds the
//! 30 s edit and post. A short run fails unless that window is at least 15 s and holds a write.
//!
//! Windows: compiles and skips with a printed reason (no outside measurement host, R4.5).

mod support;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
#[test]
fn soak() {
    println!("soak skipped: outside measurement exists for macOS and Linux only (R4.5)");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "runs in its own serial step: PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak -- --include-ignored --test-threads=1"]
fn soak() {
    run::soak();
}

/// R4.4 / EH7: the child dies mid-run; the report is still written, with its exit status.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "runs in its own serial step: PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak -- --include-ignored --test-threads=1"]
fn soak_reports_child_death() {
    run::child_death();
}

/// R4.4 / EH7: the child dies in the start phase (debug `PERNIXD_TEST_PANIC`); the report is
/// still written, with exit status and stderr tail.
#[cfg(all(debug_assertions, any(target_os = "macos", target_os = "linux")))]
#[test]
#[ignore = "runs in its own serial step: PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak -- --include-ignored --test-threads=1"]
fn soak_reports_start_death() {
    run::start_death();
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod run {
    use std::collections::BTreeMap;
    use std::ffi::OsStr;
    use std::fmt::Write as _;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::panic::AssertUnwindSafe;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use pernix_store::testing;
    use serde_json::{Value, json};

    use crate::support::usage::try_usage;
    use crate::support::world::{self, REPO, RepoRow};
    use crate::support::{self, Client, Daemon, Proc, Target};

    const MIB: u64 = 1 << 20;
    /// D9 resident bound, every sample, release and debug (DQ5).
    const RSS_MAX: u64 = 40 * MIB;
    /// Short-run RSS growth bound, warm-up end to end: max(measured growth x 2, 1 MiB) (DQ2 O1).
    const GROWTH_SHORT: u64 = MIB;
    /// Linux release short-run growth bound: max(largest recorded growth x 2, 1 MiB) (DQ2 rule,
    /// F1 O1), ubuntu:24.04 aarch64 container. Largest: 2 908 160 B (2.77 MiB), evidence F1
    /// "post off" run (step 52; scratch patch only removed the thread post). Also recorded:
    /// 1.51 MiB (13eca50 release 1) and 10 runs at 13eca50 in bytes: 53 248, 81 920, 53 248,
    /// 49 152, 57 344, 61 440, 1 347 584, 69 632, 49 152, 32 768. Growth is one-time RSS steps;
    /// 2 diagnostic runs with MALLOC_ARENA_MAX=1 showed none (glibc arenas).
    const GROWTH_SHORT_LINUX_RELEASE: u64 = 2 * 2_908_160;
    /// RSS growth bound of a run longer than the short one (Q6: 4 MiB in 30 min).
    const GROWTH_LONG: u64 = 4 * MIB;
    /// Steady-part CPU mean bound, ppm of one core, release: measured steady mean x 2 (DQ2 O1).
    const CPU_MEAN_PPM: u64 = 3700;
    /// Debug CPU bounds are 10x (Q8); the only allowed widening (RL10).
    const DEBUG_FACTOR: u64 = 10;
    /// CPU windows span one full load period (edit 15 s, post 30 s, terminal 10 s, system 5 s),
    /// so each window carries the same scripted work.
    const WINDOW: Duration = Duration::from_secs(30);
    const POLL: Duration = Duration::from_secs(5);
    const ITEMS: usize = 300;
    /// Writes before the warm-up may end: the first item edit, at 15 s (O1).
    const FIRST_EDIT: u32 = 1;
    /// Shortest judged window (warm-up end to last sample) of a short run (O1).
    const JUDGED_MIN: Duration = Duration::from_secs(15);

    /// A reported breach's end and peak.
    type Ended = (Option<u64>, Option<u64>);

    /// One outside reading of the child.
    #[derive(Clone, Copy, Default)]
    struct Reading {
        at: Duration,
        wall_ms: u64,
        cpu_ns: u64,
        rss: u64,
        peak: u64,
    }

    /// One daemon self-sample as `footprint` served it.
    #[derive(Clone, Copy, Default)]
    struct Own {
        /// Stamp from `sampleAgeMs`, as wall ms.
        wall_ms: u64,
        rss: Option<u64>,
        cpu_ppm15: Option<u64>,
        cpu_span_ms: Option<u64>,
        /// The OS read lies in `[from, seen]`: the daemon stamps `mono` at the read, and `at`
        /// is that stamp seen from the reply, so `from` is the stamp less the request time and
        /// `seen` the reply that first served it.
        from: u64,
        seen: u64,
    }

    /// `GET /api/system` `footprint`; a self-sample not seen before goes to `own`.
    fn system(
        rt: &tokio::runtime::Runtime,
        h: &Client,
        own: &mut Vec<Own>,
    ) -> Result<Value, String> {
        let asked = wall_ms();
        let sys = rt.block_on(h.get("/api/system"));
        let seen = wall_ms();
        if sys.status != 200 {
            return Err(format!("/api/system {}: {}", sys.status, world::text(&sys)));
        }
        let f = sys.json()["footprint"].clone();
        if let Some(age) = f["sampleAgeMs"].as_u64() {
            let at = seen - age;
            if own.last().is_none_or(|o| at.abs_diff(o.wall_ms) > 1000) {
                own.push(Own {
                    wall_ms: at,
                    rss: f["rssBytes"].as_u64(),
                    cpu_ppm15: f["cpuPpm15"].as_u64(),
                    cpu_span_ms: f["cpuSpanMs"].as_u64(),
                    from: at - (seen - asked),
                    seen,
                });
            }
        }
        Ok(f)
    }

    /// The child's exit status and stderr tail once it has exited.
    fn exited(p: &mut Proc, log: &Path) -> Option<String> {
        let status = match p.child.try_wait() {
            Ok(Some(s)) => s.to_string(),
            Ok(None) => return None,
            Err(e) => format!("try_wait: {e}"),
        };
        let err = std::fs::read_to_string(log).unwrap_or_default();
        let lines: Vec<&str> = err.lines().collect();
        let tail = lines[lines.len().saturating_sub(40)..].join("\n    ");
        Some(format!(
            "pernixd exited mid-run: {status}; stderr tail (last 40 lines):\n    {tail}"
        ))
    }

    fn panic_text(e: &(dyn std::any::Any + Send)) -> String {
        e.downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| e.downcast_ref::<String>().cloned())
            .unwrap_or_default()
    }

    fn wall_ms() -> u64 {
        u64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("wall")
                .as_millis(),
        )
        .expect("ms")
    }

    fn env_u64(k: &str) -> Option<u64> {
        std::env::var(k).ok().and_then(|v| v.parse().ok())
    }

    fn mib(b: u64) -> String {
        format!("{:.2} MiB", b as f64 / MIB as f64)
    }

    fn pct(ppm: u64) -> String {
        format!("{:.3} %", ppm as f64 / 10_000.0)
    }

    /// 300 Task items over repos `r1` and `r2` (both bound to `alice`) through an in-process
    /// `Core` on the daemon's data dir, committed, then dropped (C9 setup).
    fn seed(d: &Daemon) -> (PathBuf, PathBuf) {
        use pernix_engine::core::RepoState;
        use pernix_engine::model::text::{parse_idem_key, parse_project_key, parse_repo_key};
        use pernix_engine::model::{Actor, Channel, CreateItem, ItemType, Status};
        use pernix_engine::pernix_orca::{CliEnv, Timeouts};
        use pernix_engine::roots::Root;
        use pernix_engine::{Clock, Config, Core, DataDir, Entropy};

        let s = &d.scratch;
        let mut roots = Vec::new();
        for (id, name) in [(REPO, "main1"), ("r2", "main2")] {
            let bare = s.bare(&format!("{name}.git"));
            let main = s.clone(&bare, name);
            s.ok(&main, &["config", "--local", "pernix.user", "alice"]);
            roots.push(Root {
                orca_id: id.into(),
                name: "".into(),
                path: main,
                folder: false,
                remote: None,
            });
        }
        let paths = (roots[0].path.clone(), roots[1].path.clone());
        let clock = Arc::new(support::TestClock::new());
        let cfg = Config {
            data: DataDir(d.data.clone()),
            cap: 2,
            git: s.git_env(),
            orca: pernix_orca::Config {
                user_data_dir: Some(s.root.join("no-orca")),
                orca_cli: None,
                cli_env: CliEnv(Box::new([])),
                timeouts: Timeouts::default(),
            },
            orca_install_dir: None,
            clock: Arc::clone(&clock) as Arc<dyn Clock>,
            entropy: Arc::new(support::SeqEntropy::new(0x50a4)) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        };
        let mut core = Core::open(cfg, &roots, 7);
        for (i, r) in [REPO, "r2"].iter().enumerate() {
            if core.slots()[i].state == RepoState::NeedsLogin {
                core.bind_login(r, "alice", None).expect("bind login");
            }
        }
        // First fetch inline, as `pernix-net` would (fetch-off-core-lock).
        let now = core.cfg().clock.now();
        for (job, key) in core.first_jobs() {
            core.fold_first(&key, job.run(), now);
        }
        let html: Arc<str> = Arc::from("<p>x</p>");
        let mut render = move |_: &str, _| Arc::clone(&html);
        let mut out = Vec::new();
        for i in 0..ITEMS {
            let c = CreateItem {
                priority: None,
                size: None,
                category: None,
                ty: ItemType::Task,
                status: Status::Draft,
                title: format!("Item {i}: soak fixture").into(),
                description: "lorem ipsum dolor sit amet ".repeat(5 + i % 40).into(),
                project: parse_project_key("proj").expect("project"),
                repo: parse_repo_key(if i % 2 == 0 { REPO } else { "r2" }).expect("repo"),
                agent: None,
                model: None,
                effort: None,
                auto_approve: None,
                auto_merge: None,
                relates_to: Box::new([]),
                quote: None,
                deps: None,
                skips: None,
                skips_reason: None,
                needs_qa: None,
            };
            let key = parse_idem_key(&format!("s{i}")).expect("key");
            core.create(c, key, &Actor::Human, Channel::Ui, &mut render, &mut out)
                .expect("create");
            clock.advance(1);
        }
        core.commit_due(clock.now(), true);
        paths
    }

    /// Fake Orca: terminal `a1` with a working agent (T0 hot), repos `r1` (remote
    /// `github.com/o/r`, so the recorder polls `fake-gh`) and `r2`.
    fn orca(d: &Daemon, r1: &Path, r2: &Path) {
        let rows = [
            RepoRow {
                id: REPO,
                path: r1,
                kind: "git",
            },
            RepoRow {
                id: "r2",
                path: r2,
                kind: "git",
            },
        ];
        world::orca_world(d, &["a1"], &rows);
        let path = d.fixtures.join("repo.list.json");
        let mut rl: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("repos")).expect("json");
        rl["repos"][0]["gitRemoteIdentity"]["canonicalKey"] = "github.com/o/r".into();
        std::fs::write(&path, rl.to_string()).expect("repos");
        let path = d.fixtures.join("worktree.ps.json");
        let mut ps: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("ps")).expect("json");
        for wt in ps["worktrees"].as_array_mut().expect("worktrees") {
            for a in wt["agents"].as_array_mut().into_iter().flatten() {
                a["mainAgent"]["state"] = "working".into();
            }
        }
        std::fs::write(&path, ps.to_string()).expect("ps");
    }

    /// A UI session on the real clock (the child runs on wall time, not `Daemon::clock`).
    fn session(d: &Daemon) -> String {
        use pernix_engine::Clock as _;
        let clock = pernix_engine::clock::SystemClock::new();
        pernix_api::listen::owner_only_dir(&d.data).expect("data dir");
        let data = pernix_engine::DataDir(d.data.clone());
        let mut s =
            pernix_api::auth::Sessions::load(&data, &*d.entropy, clock.now()).expect("sessions");
        s.create(
            clock.now(),
            &*d.entropy,
            pernix_api::auth::SessionKind::Loopback,
        )
        .expect("session")
        .into()
    }

    /// Terminal rows change every 10 s: `lastOutputAt` moves to now.
    fn terminals(fixtures: &Path, stop: &AtomicBool) {
        let path = fixtures.join("terminal.list.json");
        while !stop.load(Ordering::Relaxed) {
            let mut v: Value =
                serde_json::from_slice(&std::fs::read(&path).expect("terms")).expect("json");
            for t in v["terminals"].as_array_mut().expect("terminals") {
                t["lastOutputAt"] = json!(wall_ms());
            }
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, v.to_string()).expect("terms");
            std::fs::rename(&tmp, &path).expect("terms");
            pause(stop, Duration::from_secs(10));
        }
    }

    fn pause(stop: &AtomicBool, d: Duration) {
        let end = Instant::now() + d;
        while !stop.load(Ordering::Relaxed) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// One UI SSE client (watched), read and dropped until stop.
    fn sse(addr: SocketAddr, session: &str, stop: &AtomicBool) {
        let mut s = TcpStream::connect(addr).expect("connect sse");
        let port = addr.port();
        write!(
            s,
            "GET /api/events HTTP/1.1\r\nHost: {addr}\r\nCookie: pernix_session_{port}={session}\r\n\r\n"
        )
        .expect("sse request");
        s.set_read_timeout(Some(Duration::from_millis(500)))
            .expect("timeout");
        let mut buf = [0u8; 4096];
        while !stop.load(Ordering::Relaxed) {
            match s.read(&mut buf) {
                Ok(0) => return,
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => return,
            }
        }
    }

    /// `claim`: the env of agent `a1` in fake terminal `a1` (writes need a claim wherever the
    /// suite runs; unclaimed calls from inside an Orca terminal are refused).
    fn cli_env(home: &Path, claim: bool) -> pernix_cli::Env {
        let env = pernix_cli::Env {
            home: Some(home.into()),
            userprofile: Some(home.into()),
            path: Some(support::child_path()),
            ..pernix_cli::Env::default()
        };
        if !claim {
            return env;
        }
        pernix_cli::Env {
            orca_terminal_handle: Some(world::handle("a1").into()),
            orca_pane_key: Some("tab-a1:leaf-a1".into()),
            orca_worktree_id: Some("wt-a1".into()),
            pernix_agent: Some("claude".into()),
            pernix_model: Some("opus-5".into()),
            ..env
        }
    }

    /// `pernix --data-dir <data> <args>` in process: (exit code, stderr).
    fn pernix(env: &pernix_cli::Env, data: &Path, args: &[&str]) -> (u8, String) {
        let argv = [
            OsStr::new("pernix"),
            OsStr::new("--data-dir"),
            data.as_os_str(),
        ]
        .into_iter()
        .map(Into::into)
        .chain(args.iter().map(Into::into));
        let mut err = Vec::new();
        let code = pernix_cli::run(argv, env, &mut std::io::sink(), &mut err);
        (code, String::from_utf8_lossy(&err).into_owned())
    }

    /// Item edit per 15 s (title of `mine`, the item `a1` is assignee of: agents edit only as
    /// assignee), thread post per 30 s on `ids`, via in-process `pernix`. Errors are counted.
    fn writes(
        env: &pernix_cli::Env,
        data: &Path,
        mine: &str,
        ids: &[String],
        stop: &AtomicBool,
        bad: &Writes,
    ) {
        let mut n = 0usize;
        while !stop.load(Ordering::Relaxed) {
            pause(stop, Duration::from_secs(15));
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let id = &ids[n % ids.len()];
            let title = format!("Soak edit {n}");
            let r = pernix(env, data, &["item", "edit", mine, "--title", &title]);
            bad.note("item edit", r);
            if n % 2 == 1 {
                let body = format!("soak post {n}");
                let r = pernix(
                    env,
                    data,
                    &["thread", "open", id, "--body", &body, "--no-reply"],
                );
                bad.note("thread open", r);
            }
            n += 1;
        }
    }

    /// Load errors seen by the load threads.
    #[derive(Default)]
    struct Writes(std::sync::Mutex<Vec<String>>, AtomicU32);

    impl Writes {
        fn note(&self, what: &str, (code, err): (u8, String)) {
            self.1.fetch_add(1, Ordering::Relaxed);
            if code != 0 {
                self.0
                    .lock()
                    .expect("errors")
                    .push(format!("{what}: exit {code}: {}", err.trim()));
            }
        }
    }

    fn free_port() -> SocketAddr {
        TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("addr")
    }

    fn nearest(rs: &[Reading], wall: u64) -> Reading {
        *rs.iter()
            .min_by_key(|r| r.wall_ms.abs_diff(wall))
            .expect("readings")
    }

    /// Lowest and highest outside RSS from the reading before `o.from` to the reading after
    /// `o.seen`, the span the daemon's OS read lies in.
    fn bracket(rs: &[Reading], o: &Own) -> (u64, u64) {
        let lo = rs.iter().rposition(|r| r.wall_ms <= o.from).unwrap_or(0);
        let hi = rs
            .iter()
            .position(|r| r.wall_ms >= o.seen)
            .unwrap_or(rs.len() - 1);
        let span = &rs[lo..=hi.max(lo)];
        (
            span.iter().map(|r| r.rss).min().expect("readings"),
            span.iter().map(|r| r.rss).max().expect("readings"),
        )
    }

    /// Outside CPU ppm over `[wall - span, wall]`.
    fn outside_ppm(rs: &[Reading], wall: u64, span: u64) -> u64 {
        let (a, b) = (nearest(rs, wall.saturating_sub(span)), nearest(rs, wall));
        let dt = b.wall_ms.saturating_sub(a.wall_ms).max(1);
        (b.cpu_ns - a.cpu_ns) / dt
    }

    fn cpu_ppm(a: &Reading, b: &Reading) -> u64 {
        let dt = u64::try_from((b.at - a.at).as_nanos()).expect("ns").max(1);
        (b.cpu_ns - a.cpu_ns) * 1_000_000 / dt
    }

    struct Opts {
        secs: u64,
        cpu_on: bool,
        report: Option<PathBuf>,
        /// Test only: kill the child when this many polls are in.
        kill_after: Option<usize>,
        /// Test only: `PERNIXD_TEST_PANIC` makes a debug pernixd panic at start.
        panic_at_start: bool,
    }

    pub fn soak() {
        let (_, fails, d) = soak_run(Opts {
            secs: env_u64("PERNIX_SOAK_SECS").unwrap_or(40),
            cpu_on: std::env::var("PERNIX_SOAK_CPU").is_ok_and(|v| v == "1"),
            report: std::env::var_os("PERNIX_SOAK_REPORT").map(PathBuf::from),
            kill_after: None,
            panic_at_start: false,
        });
        if !fails.is_empty() {
            // Keep the scratch dir (and report) on fail (R4.4).
            let root = d.scratch.root.clone();
            std::mem::forget(d);
            panic!("soak failed, scratch kept at {}: {fails:?}", root.display());
        }
    }

    pub fn child_death() {
        let (out, fails, d) = soak_run(Opts {
            secs: 40,
            cpu_on: false,
            report: None,
            kill_after: Some(1),
            panic_at_start: false,
        });
        let rep = std::fs::read_to_string(&out).expect("report written");
        assert!(rep.starts_with("pernix soak report: FAIL"), "{rep}");
        assert!(rep.contains(", cut short of 40 s"), "{rep}");
        assert!(
            rep.contains("fail: pernixd exited mid-run: signal: 9") && rep.contains("stderr tail"),
            "{rep}"
        );
        assert!(
            fails.iter().any(|f| f.contains("exited mid-run")),
            "{fails:?}"
        );
        drop(d);
    }

    #[cfg(debug_assertions)]
    pub fn start_death() {
        let t = Instant::now();
        let (out, fails, d) = soak_run(Opts {
            secs: 40,
            cpu_on: false,
            report: None,
            kill_after: None,
            panic_at_start: true,
        });
        let rep = std::fs::read_to_string(&out).expect("report written");
        assert!(rep.starts_with("pernix soak report: FAIL"), "{rep}");
        assert!(
            rep.contains("fail: start phase: ")
                && rep.contains("fail: pernixd exited mid-run: exit status: 101")
                && rep.contains("stderr tail"),
            "{rep}"
        );
        // F13: the tail holds what pernixd wrote to stderr.
        assert!(
            rep.contains("stderr tail (last 40 lines):\n")
                && rep.contains("\n    PERNIXD_TEST_PANIC set\n"),
            "{rep}"
        );
        assert!(t.elapsed() < Duration::from_secs(60), "{:?}", t.elapsed());
        assert!(!fails.is_empty());
        drop(d);
    }

    /// The soak: (report path, failures, daemon whose scratch holds the run).
    fn soak_run(o: Opts) -> (PathBuf, Vec<String>, Daemon) {
        let Opts {
            secs,
            cpu_on,
            report,
            kill_after,
            panic_at_start,
        } = o;
        let debug = cfg!(debug_assertions);
        let factor = if debug { DEBUG_FACTOR } else { 1 };
        let run = Duration::from_secs(secs);
        let warm = (run / 5).max(Duration::from_secs(10));
        let short = if cfg!(all(target_os = "linux", not(debug_assertions))) {
            GROWTH_SHORT_LINUX_RELEASE
        } else {
            GROWTH_SHORT
        };
        let growth_max = if secs > 60 { GROWTH_LONG } else { short };
        let cpu_max = CPU_MEAN_PPM * factor;
        let started = Instant::now();

        let mut d = Daemon::new("soak");
        let (r1, r2) = seed(&d);
        orca(&d, &r1, &r2);
        let session = session(&d);
        let gh_dir = d.scratch.root.join("gh-soak");
        let gh_cfg = support::fake_gh_cfg(&gh_dir, &support::gh_ok("green.json", 0));
        d.allow_gh();
        let addr = free_port();
        let ui = format!("{addr}");
        let log = d.scratch.root.join("pernixd.stderr");
        let mut env = vec![("FAKE_GH_CFG", gh_cfg.to_str().expect("utf-8 path"))];
        if panic_at_start {
            env.push(("PERNIXD_TEST_PANIC", "1"));
        }
        let mut p = Proc::spawn_err(
            &d.scratch,
            &d.data,
            &[OsStr::new("--ui-addr"), OsStr::new(&ui)],
            &env,
            Some(d.fake.user_data_dir()),
            std::fs::File::create(&log).expect("stderr log").into(),
        );
        let pid = p.pid();
        let try_read = |t0: Instant| {
            let u = try_usage(pid)?;
            Ok::<_, String>(Reading {
                at: t0.elapsed(),
                wall_ms: wall_ms(),
                cpu_ns: u64::try_from(u.cpu.as_nanos()).map_err(|e| format!("ns: {e}"))?,
                rss: u.rss,
                peak: u.peak,
            })
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let h = Client {
            target: Target::Tcp(addr),
            headers: vec![
                ("host".into(), ui),
                (
                    "cookie".into(),
                    format!("pernix_session_{}={session}", addr.port()),
                ),
            ],
        };
        let mut own: Vec<Own> = Vec::new();
        let t0 = Instant::now();
        let mut early = Vec::new();
        // Start phase: spawn to cold scan and PR item. A failure here, panics in the client
        // helpers included, skips load and measure and goes to the report (EH7).
        let start = std::panic::catch_unwind(AssertUnwindSafe(|| {
            // Outside readings and `/api/system` every 20 ms until the load starts: they
            // bracket the daemon's start sample tightly (RSS climbs fast at start).
            early.push(try_read(t0)?);
            let end = Instant::now() + support::PROC_WAIT;
            while !pernix_svc::InstanceRec::read(&d.data).is_some_and(|r| r.pid == pid) {
                if exited(&mut p, &log).is_some() {
                    return Err("pernixd exited before it was up".to_owned());
                }
                if Instant::now() >= end {
                    return Err("pernixd not up in time".to_owned());
                }
                std::thread::sleep(Duration::from_millis(20));
                early.push(try_read(t0)?);
                if TcpStream::connect(addr).is_ok() {
                    system(&rt, &h, &mut own)?;
                    early.push(try_read(t0)?);
                }
            }
            let token = std::fs::read_to_string(d.data.join("cli.token"))
                .map_err(|e| format!("cli.token: {e}"))?;
            let a = Client {
                target: Target::Unix(pernix_svc::paths::cli_socket(&d.data)),
                headers: vec![
                    ("host".into(), "localhost".into()),
                    ("x-pernix-token".into(), token.trim().into()),
                    (
                        "x-pernix-terminal".into(),
                        format!("{} tab-a1:leaf-a1 wt-a1", world::handle("a1")),
                    ),
                    ("x-pernix-agent".into(), "claude opus-5".into()),
                ],
            };
            // Wait for the cold scan: the board serves all seeded items.
            let end = Instant::now() + support::PROC_WAIT;
            let ids: Vec<String> = loop {
                if exited(&mut p, &log).is_some() {
                    return Err("pernixd exited before the cold scan".to_owned());
                }
                system(&rt, &h, &mut own)?;
                early.push(try_read(t0)?);
                let r = rt.block_on(h.get("/api/board"));
                let ids: Vec<String> = if r.status == 200 {
                    r.json()["entries"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e["id"].as_str().map(str::to_owned))
                        .collect()
                } else {
                    Vec::new()
                };
                if ids.len() >= ITEMS {
                    break ids;
                }
                if Instant::now() >= end {
                    return Err(format!(
                        "board never served {ITEMS} items: {}",
                        world::text(&r)
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
                early.push(try_read(t0)?);
            };
            let pr = rt.block_on(support::ci_item(&h, &a));
            early.push(try_read(t0)?);
            Ok((ids, pr))
        }))
        .unwrap_or_else(|e| Err(format!("panic: {}", panic_text(&*e))));
        let mut fails: Vec<String> = Vec::new();
        let (ids, pr) = start.unwrap_or_else(|e| {
            fails.push(format!("start phase: {e}"));
            // Kill a live child so the report always carries an exit status and stderr tail.
            let _ = p.child.kill();
            let _ = p.child.wait();
            fails.extend(exited(&mut p, &log));
            (Vec::new(), String::new())
        });

        let stop = Arc::new(AtomicBool::new(false));
        let bad = Arc::new(Writes::default());
        let home = d.scratch.root.join("home");
        let mut threads = Vec::new();
        if fails.is_empty() {
            {
                let (fx, stop) = (d.fixtures.clone(), Arc::clone(&stop));
                threads.push((
                    "terminals",
                    std::thread::spawn(move || terminals(&fx, &stop)),
                ));
            }
            {
                let stop = Arc::clone(&stop);
                threads.push((
                    "sse",
                    std::thread::spawn(move || sse(addr, &session, &stop)),
                ));
            }
            {
                let (env, data) = (cli_env(&home, false), d.data.clone());
                // Ends when the child is killed; never joined.
                std::thread::spawn(move || pernix(&env, &data, &["watch", "--board"]));
            }
            {
                let (env, data, stop, bad) = (
                    cli_env(&home, true),
                    d.data.clone(),
                    Arc::clone(&stop),
                    Arc::clone(&bad),
                );
                let (ids, pr) = (ids[..20].to_vec(), pr.clone());
                threads.push((
                    "writes",
                    std::thread::spawn(move || writes(&env, &data, &pr, &ids, &stop, &bad)),
                ));
            }
        }

        // Measure: outside every 5 s plus `/api/system` `footprint` alongside. A dead child or
        // failed read stops the loop as a failure entry; the report is still written (EH7).
        let load0 = Instant::now();
        let mut rs = Vec::new();
        // Writes completed before each `rs` sample was read.
        let mut done = Vec::new();
        if fails.is_empty() {
            match try_read(t0) {
                Ok(r) => {
                    rs.push(r);
                    done.push(0);
                }
                Err(e) => fails.push(format!("outside read: {e}")),
            }
        }
        let mut fps: Vec<(Duration, Value)> = Vec::new();
        let mut items_served = 0;
        // `at` of the first sample read after the first item edit completed.
        let mut cycled: Option<Duration> = None;
        while fails.is_empty() && load0.elapsed() < run {
            if kill_after == Some(rs.len()) {
                let _ = p.child.kill();
            }
            let next = load0 + POLL * u32::try_from(rs.len()).expect("polls");
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            if let Some(e) = exited(&mut p, &log) {
                fails.push(e);
                break;
            }
            let n = bad.1.load(Ordering::Relaxed);
            match try_read(t0).and_then(|r| Ok((r, system(&rt, &h, &mut own)?))) {
                Ok((r, f)) => {
                    if n >= FIRST_EDIT && cycled.is_none() {
                        cycled = Some(r.at);
                    }
                    items_served = f["items"].as_u64().unwrap_or(0);
                    rs.push(r);
                    done.push(n);
                    fps.push((r.at, f));
                }
                Err(e) => fails.push(exited(&mut p, &log).unwrap_or(e)),
            }
        }
        let loaded = load0.elapsed();
        stop.store(true, Ordering::Relaxed);
        for (name, t) in threads {
            if let Err(e) = t.join() {
                fails.push(format!("load thread {name} panicked: {}", panic_text(&*e)));
            }
        }
        let gh_calls = std::fs::read_to_string(gh_dir.join("fake-gh.log"))
            .unwrap_or_default()
            .lines()
            .count();
        drop(p);

        // Verdict.
        let mut rep = String::new();
        let base = rs.first().map_or(Duration::ZERO, |r| r.at);
        let warm_end = cycled.map(|c| c.max(base + warm));
        let steady: Vec<&Reading> = rs
            .iter()
            .filter(|r| warm_end.is_some_and(|w| r.at >= w))
            .collect();
        let wn = rs.last().copied().unwrap_or_default();
        let w0 = steady.first().copied().copied().unwrap_or_else(|| {
            fails.push("no steady samples".into());
            wn
        });
        let peak = rs.iter().map(|r| r.rss).max().unwrap_or(0);
        testing::report(
            "soak rss, highest sample",
            testing::mib(peak),
            testing::mib(RSS_MAX),
            "MiB",
        );
        for r in &rs {
            if r.rss >= RSS_MAX && !testing::reporting() {
                fails.push(format!(
                    "rss {} at {:?} over {}",
                    mib(r.rss),
                    r.at,
                    mib(RSS_MAX)
                ));
            }
        }
        let judged = wn.at.saturating_sub(w0.at);
        let i0 = rs.len() - steady.len();
        let judged_writes = done
            .last()
            .zip(done.get(i0))
            .map_or(0, |(b, a)| b.saturating_sub(*a));
        if secs <= 60 && (judged < JUDGED_MIN || judged_writes == 0) {
            fails.push(format!(
                "judged window {:.1} s with {judged_writes} writes: a short run needs at least {} s and 1 write after the warm-up end",
                judged.as_secs_f64(),
                JUDGED_MIN.as_secs()
            ));
        }
        let growth = wn.rss.saturating_sub(w0.rss);
        testing::report(
            "soak rss growth after warm-up",
            testing::mib(growth),
            testing::mib(growth_max),
            "MiB",
        );
        if growth > growth_max && !testing::reporting() {
            fails.push(format!(
                "rss growth {} over {}",
                mib(growth),
                mib(growth_max)
            ));
        }
        let mean = cpu_ppm(&w0, &wn);
        let first_end = steady
            .iter()
            .find(|r| r.at >= w0.at + WINDOW)
            .copied()
            .unwrap_or(&wn);
        let last_start = steady
            .iter()
            .rev()
            .find(|r| r.at + WINDOW <= wn.at)
            .copied()
            .unwrap_or(&w0);
        let (first, last) = (cpu_ppm(&w0, first_end), cpu_ppm(last_start, &wn));
        let growth_cpu_max = first * 3 / 2 + 100 * factor;
        if cpu_on {
            let pc = |ppm: u64| ppm as f64 / 1e4;
            testing::report("soak steady CPU mean", pc(mean), pc(cpu_max), "% core");
            testing::report(
                "soak last CPU window",
                pc(last),
                pc(growth_cpu_max),
                "% core",
            );
            if mean > cpu_max && !testing::reporting() {
                fails.push(format!(
                    "steady CPU mean {} over {}",
                    pct(mean),
                    pct(cpu_max)
                ));
            }
            if last > growth_cpu_max && !testing::reporting() {
                fails.push(format!(
                    "last CPU window {} over 1.5 x first {} + {}",
                    pct(last),
                    pct(first),
                    pct(100 * factor)
                ));
            }
        }
        // Own RSS vs outside (N1: RSS only), every self-sample seen.
        let all: Vec<Reading> = early.iter().chain(&rs).copied().collect();
        let mut agree = String::new();
        for o in &own {
            let Some(rss) = o.rss else { continue };
            let (lo, hi) = bracket(&all, o);
            let tol = (hi / 10).max(MIB);
            let ok = rss + tol >= lo && rss <= hi + tol;
            let cpu = match (o.cpu_ppm15, o.cpu_span_ms) {
                (Some(c), Some(s)) => format!(
                    ", own cpu {} vs outside {} over {s} ms",
                    pct(c),
                    pct(outside_ppm(&all, o.wall_ms, s))
                ),
                _ => String::new(),
            };
            let _ = writeln!(
                agree,
                "  own rss {} vs outside {}..{} (tol {}){cpu}: {}",
                mib(rss),
                mib(lo),
                mib(hi),
                mib(tol),
                if ok { "ok" } else { "FAIL" }
            );
            if !ok {
                fails.push(format!(
                    "own rss {} vs outside {}..{}",
                    mib(rss),
                    mib(lo),
                    mib(hi)
                ));
            }
        }
        if own.iter().all(|o| o.rss.is_none()) {
            fails.push("no footprint self-sample served".into());
        }
        // R4.3 breach check (N2): each reported breach start vs outside over the same span.
        let mut breaches = String::new();
        // (limit, start) -> (end, peak)
        let mut starts: BTreeMap<(&str, u64), Ended> = BTreeMap::new();
        for (_, f) in &fps {
            for lim in ["cpu", "rss"] {
                let st = &f[lim];
                if let Some(s) = st["overSince"].as_u64() {
                    starts.entry((lim, s)).or_default().1 = st["peak"].as_u64();
                }
                if let Some(s) = st["last"]["start"].as_u64() {
                    let e = starts.entry((lim, s)).or_default();
                    e.0 = st["last"]["end"].as_u64();
                    e.1 = st["last"]["peak"].as_u64();
                }
            }
        }
        let limits = fps.last().map_or(&Value::Null, |f| &f.1["limits"]);
        // Reported breaches the check could not match to a seen self-sample (R4.3 unchecked).
        let mut unseen = 0;
        for ((lim, start), (end, peak)) in &starts {
            // The two breaching samples: the one at `start` and the next.
            let i = own.iter().position(|o| o.wall_ms.abs_diff(*start) <= 1000);
            let mut verdict = if i.is_some() {
                "confirmed"
            } else {
                unseen += 1;
                "samples not seen"
            };
            for o in own.iter().skip(i.unwrap_or(own.len())).take(2) {
                let (outside, limit, tol) = if *lim == "rss" {
                    let r = nearest(&all, o.wall_ms).rss;
                    let limit = limits["rssBytes"].as_u64().expect("limit");
                    (r, limit, (r / 10).max(MIB))
                } else {
                    let span = o.cpu_span_ms.unwrap_or(1).max(1);
                    let limit = limits["cpuPpm"].as_u64().expect("limit");
                    // 10 ms over the span, in ppm.
                    (outside_ppm(&all, o.wall_ms, span), limit, 10_000_000 / span)
                };
                if outside + tol < limit {
                    verdict = "FAIL: outside under the limit";
                    fails.push(format!("{lim} breach at {start} reported, outside {outside} under limit {limit} by more than {tol}"));
                } else if outside < limit && verdict == "confirmed" {
                    verdict = "at limit";
                }
            }
            let _ = writeln!(
                breaches,
                "  {lim}: start {start}, end {end:?}, peak {peak:?}: {verdict}"
            );
        }
        let mut slowed = None::<(u64, u64)>;
        let mut restored = None;
        let mut slowed_ms = 0;
        for (i, (_, f)) in fps.iter().enumerate() {
            if let Some(s) = f.get("slowed") {
                let (since, rungs) = (
                    s["since"].as_u64().unwrap_or(0),
                    s["rungs"].as_u64().unwrap_or(0),
                );
                slowed = Some(slowed.map_or((since, rungs), |(a, r)| (a, r.max(rungs))));
                if i > 0 {
                    slowed_ms += u64::try_from(POLL.as_millis()).expect("ms");
                }
            }
            if let Some(r) = f["restoredAt"].as_u64() {
                restored = Some(r);
            }
        }
        let errors = bad.0.lock().expect("errors").clone();
        if !errors.is_empty() {
            fails.push(format!("load errors: {errors:?}"));
        }
        let verdict = if fails.is_empty() { "PASS" } else { "FAIL" };
        let _ = writeln!(rep, "pernix soak report: {verdict}");
        let _ = writeln!(
            rep,
            "os {} {}, profile {}, duration {} (warm-up end {}: later of {} s and the first sample after the first item edit), wall {:?}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            if debug { "debug" } else { "release" },
            if loaded < run {
                format!("{:.1} s, cut short of {secs} s", loaded.as_secs_f64())
            } else {
                format!("{secs} s")
            },
            warm_end.map_or_else(
                || "none".to_owned(),
                |w| format!("{:.1} s", w.saturating_sub(base).as_secs_f64())
            ),
            warm.as_secs(),
            started.elapsed()
        );
        let _ = writeln!(
            rep,
            "load: {items_served} items over 2 repos, PR item {pr}, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; {} writes, {gh_calls} fake-gh calls",
            bad.1.load(Ordering::Relaxed)
        );
        let _ = writeln!(
            rep,
            "bounds: rss < {} every sample, rss growth <= {}, steady CPU mean <= {}, last window <= 1.5 x first + {} (CPU {})",
            mib(RSS_MAX),
            mib(growth_max),
            pct(cpu_max),
            pct(100 * factor),
            if cpu_on {
                "asserted"
            } else {
                "printed only, PERNIX_SOAK_CPU unset"
            }
        );
        let _ = writeln!(
            rep,
            "measured: judged window {:.1} s with {judged_writes} writes; rss {} at warm-up end, {} at end (growth {}), peak {}; steady CPU mean {}, first window {}, last window {}",
            judged.as_secs_f64(),
            mib(w0.rss),
            mib(wn.rss),
            mib(growth),
            mib(wn.peak),
            pct(mean),
            pct(first),
            pct(last)
        );
        let _ = writeln!(
            rep,
            "own vs outside ({} self-samples; outside range from the stamp to the first reply serving it):\n{agree}",
            own.len()
        );
        let _ = writeln!(
            rep,
            "breaches: {}\n{breaches}",
            if starts.is_empty() {
                "none".to_owned()
            } else {
                format!(
                    "{} reported, {unseen} unchecked (samples not seen)",
                    starts.len()
                )
            }
        );
        let _ = writeln!(
            rep,
            "step-down: {}",
            match slowed {
                None => "none".to_owned(),
                Some((since, rungs)) => format!(
                    "first since {since}, highest {rungs} rungs, restored {restored:?}, slowed about {slowed_ms} ms"
                ),
            }
        );
        let _ = writeln!(rep, "samples (t s, cpu ms, rss, OS lifetime peak):");
        for r in &rs {
            let _ = writeln!(
                rep,
                "  {:.1} {:.1} {} {}",
                r.at.as_secs_f64(),
                r.cpu_ns as f64 / 1e6,
                r.rss,
                r.peak
            );
        }
        for f in &fails {
            let _ = writeln!(rep, "fail: {f}");
        }
        let out = report.unwrap_or_else(|| d.scratch.root.join("soak-report.txt"));
        std::fs::write(&out, &rep).expect("report");
        println!("{rep}report: {}", out.display());
        (out, fails, d)
    }
}
