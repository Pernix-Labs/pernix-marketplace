//! Latency budgets of the design Budgets table (K18, R16) with the real binary against the
//! in-process daemon. Release ceilings when built without debug assertions, 10x in debug.
//! Figures: `cargo test --release -p pernix-cli --test perf -- --nocapture`.
// Test-only counting global allocator (human-mode decode figure) needs `unsafe impl GlobalAlloc`.
#![allow(unsafe_code)]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::support::Daemon;
use common::{DEADLINE, expect, world};
use pernix_cli::{Env, build, cli, run};
use pernix_store::testing::{ms, report, reporting};
use serde_json::Value;

const SPAWNS: usize = 50;

struct CountingAlloc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: forwards every call unchanged to `System`, only counting on this thread.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // `try_with`: the allocator also runs during thread-local teardown.
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn ceiling(release: Duration) -> Duration {
    if cfg!(debug_assertions) {
        release * 10
    } else {
        release
    }
}

fn check(row: &str, took: Duration, release: Duration) {
    let max = ceiling(release);
    eprintln!("{row}: {took:?} (ceiling {max:?})");
    report(row, ms(took), ms(max), "ms");
    assert!(took <= max || reporting(), "{row}: {took:?} over {max:?}");
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort_unstable();
    v[v.len() / 2]
}

/// Wall time of one `pernix` child, spawn to exit; cleared env, `PATH` = fakes only, output
/// discarded, killed past the parent-side [`DEADLINE`]. Asserts exit 0.
fn spawn_once(home: &Path, fakes: &Path, args: &[&str]) -> Duration {
    let t = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_pernix"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PATH", fakes)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn pernix");
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait pernix") {
            break s;
        }
        if t.elapsed() > DEADLINE {
            let _ = child.kill();
            let _ = child.wait();
            panic!("pernix {args:?} hung past {DEADLINE:?}");
        }
        std::thread::sleep(Duration::from_micros(50));
    };
    let took = t.elapsed();
    assert!(status.success(), "pernix {args:?}: {status}");
    took
}

fn create(d: &Daemon, fakes: &Path, desc: &str) -> String {
    let out = expect(
        d,
        fakes,
        &[],
        &[
            "--json",
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "perf",
            "--project",
            "proj",
            "--repo",
            "r1",
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
            "--description-file",
            desc,
        ],
        0,
    );
    let v: Value = serde_json::from_str(&out).expect("applied");
    v["item"].as_str().expect("item id").to_owned()
}

fn argv(data: &Path, args: &[&str]) -> Vec<OsString> {
    let mut v: Vec<OsString> = vec!["pernix".into(), "--data-dir".into(), data.into()];
    v.extend(args.iter().map(OsString::from));
    v
}

#[test]
#[ignore = "perf: timing budget, run in release by .github/workflows/perf.yml and cargo xtask perf"]
fn budgets() {
    let (d, fakes) = world("cli-perf", &[]);
    let home = d.scratch.root.join("home");
    let data = d.data.to_str().expect("utf-8 data dir").to_owned();
    let desc = d.scratch.root.join("desc.md");
    std::fs::write(&desc, "a".repeat(900)).expect("desc");
    let desc = desc.to_str().expect("utf-8 path").to_owned();

    let version = (0..SPAWNS)
        .map(|_| spawn_once(&home, &fakes, &["--version"]))
        .collect();
    check(
        "pernix --version wall, median of 50 spawns",
        median(version),
        Duration::from_millis(5),
    );

    let id = create(&d, &fakes, &desc);
    let show_args = ["--data-dir", &data, "--json", "item", "show", &id];
    let show = (0..SPAWNS)
        .map(|_| spawn_once(&home, &fakes, &show_args))
        .collect();
    check(
        "pernix item show --json wall, median of 50 spawns",
        median(show),
        Duration::from_millis(15),
    );

    let ids: Vec<String> = (0..SPAWNS).map(|_| create(&d, &fakes, &desc)).collect();
    let moves = ids
        .iter()
        .map(|id| {
            let args = [
                "--data-dir",
                &data,
                "--json",
                "item",
                "move",
                id,
                "--to",
                "planned",
            ];
            spawn_once(&home, &fakes, &args)
        })
        .collect();
    check(
        "pernix item move --json wall, median of 50 spawns",
        median(moves),
        Duration::from_millis(70),
    );

    // In-process: CLI side of `daemon status` (daemon side 13 ns, P5).
    let env = Env {
        home: Some(home.clone().into()),
        userprofile: Some(home.into()),
        path: Some(fakes.into()),
        ..Env::default()
    };
    let status: Vec<Duration> = (0..SPAWNS)
        .map(|_| {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let t = Instant::now();
            let code = pernix_cli::run(
                argv(&d.data, &["daemon", "status"]),
                &env,
                &mut out,
                &mut err,
            );
            let took = t.elapsed();
            assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
            took
        })
        .collect();
    check(
        "pernix daemon status in-process via run, median of 50",
        median(status),
        Duration::from_millis(1),
    );

    // Human-mode decode allocations (printed only, design "Hot path": one per JSON node).
    let mut counts = [0usize; 2];
    for (i, json) in [true, false].into_iter().enumerate() {
        let mut args = vec!["item", "show", &id];
        if json {
            args.insert(0, "--json");
        }
        let c = cli::parse(argv(&d.data, &args)).unwrap_or_else(|_| panic!("parse {args:?}"));
        let mut out = Vec::with_capacity(1 << 20);
        let mut err = Vec::new();
        let a = ALLOCS.with(Cell::get);
        let plan = build::plan(&c.cmd, &c.global, &env).expect("plan");
        let code = run::execute(&plan, &c.global, &env, &mut out, &mut err);
        counts[i] = ALLOCS.with(Cell::get) - a;
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    }
    eprintln!(
        "item show post-parse allocations: --json {}, human {} (decode + formatting {})",
        counts[0],
        counts[1],
        counts[1] - counts[0]
    );
}

#[test]
#[ignore = "perf: timing budget, run in release by .github/workflows/perf.yml and cargo xtask perf"]
fn clap_parse_time() {
    let mut args = vec![
        "pernix".to_owned(),
        "qa".into(),
        "run".into(),
        "it_0000000000".into(),
        "run.md".into(),
        "--head".into(),
        "ab".repeat(20),
    ];
    for i in 0..8 {
        args.push("--case".into());
        args.push(format!("docs/test-cases/product/case-{i}.md=pass"));
    }
    let v: Vec<OsString> = args.iter().map(OsString::from).collect();
    assert!(cli::parse(v.clone()).is_ok(), "qa run with 8 --case");
    let n = 1000u32;
    let t = Instant::now();
    for _ in 0..n {
        let _ = std::hint::black_box(cli::parse(v.clone()));
    }
    check(
        "clap parse, qa run with 8 --case, mean of 1000",
        t.elapsed() / n,
        Duration::from_micros(300),
    );
}

// ---- pernix watch (P7, R11.4) ----

/// `(cpu, peak bytes)` of process `pid`: user + system time and the lifetime max physical
/// footprint (the macOS peak; `ri_resident_size` is only the current size).
#[cfg(target_os = "macos")]
fn usage(pid: u32) -> (Duration, u64) {
    let mut ri: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    let pid = i32::try_from(pid).expect("pid");
    // SAFETY: `ri` is a zeroed `rusage_info_v4`, the flavor `proc_pid_rusage` fills.
    let rc = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V4,
            (&raw mut ri).cast::<libc::rusage_info_t>(),
        )
    };
    assert_eq!(
        rc,
        0,
        "proc_pid_rusage: {}",
        std::io::Error::last_os_error()
    );
    #[allow(
        deprecated,
        reason = "libc's mach_timebase_info is the one in our pins (no mach2 crate)"
    )]
    let (numer, denom) = {
        let mut tb = libc::mach_timebase_info { numer: 0, denom: 0 };
        // SAFETY: plain out-parameter call.
        unsafe {
            libc::mach_timebase_info(&raw mut tb);
        }
        (tb.numer, tb.denom)
    };
    let ticks = u128::from(ri.ri_user_time + ri.ri_system_time);
    let ns = ticks * u128::from(numer) / u128::from(denom.max(1));
    (
        Duration::from_nanos(u64::try_from(ns).expect("ns")),
        ri.ri_lifetime_max_phys_footprint,
    )
}

/// `(cpu, peak resident bytes)` from `/proc/<pid>/stat` and `status` `VmHWM`.
#[cfg(target_os = "linux")]
fn usage(pid: u32) -> (Duration, u64) {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
    let rest = &stat[stat.rfind(')').expect("comm") + 2..];
    let f: Vec<&str> = rest.split(' ').collect();
    // Fields 14 and 15 of stat(5); `rest` starts at field 3.
    let ticks: u64 = f[11].parse::<u64>().expect("utime") + f[12].parse::<u64>().expect("stime");
    // SAFETY: plain sysconf query.
    let hz = u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) }).expect("clk tck");
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).expect("status");
    let kb: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .expect("VmHWM");
    (Duration::from_millis(ticks * 1000 / hz), kb * 1024)
}

/// Current private dirty bytes (`smaps_rollup` `Private_Dirty`): our process's own memory,
/// the quantity closest to the macOS phys footprint.
#[cfg(target_os = "linux")]
fn private_dirty(pid: u32) -> u64 {
    let s = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).expect("smaps_rollup");
    let kb: u64 = s
        .lines()
        .find_map(|l| l.strip_prefix("Private_Dirty:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .expect("Private_Dirty");
    kb * 1024
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "perf: timing budget, run in release by .github/workflows/perf.yml and cargo xtask perf"]
fn watch_idle_cpu_rss_latency_and_replay() {
    let (d, fakes) = world("cli-perf-watch", &["a1", "b2"]);

    // Idle: settle 5 s, then 60 s blocked on the stream (one daemon keepalive).
    let w = common::Watcher::spawn(&d, &fakes, &["--board"], &[]);
    std::thread::sleep(Duration::from_secs(5));
    let (cpu0, _) = usage(w.child.id());
    std::thread::sleep(Duration::from_secs(60));
    let (cpu1, rss) = usage(w.child.id());
    let cpu = cpu1.saturating_sub(cpu0);
    check("watch idle CPU over 60 s", cpu, Duration::from_millis(6));
    let max = if cfg!(debug_assertions) { 50 } else { 5 } << 20;
    eprintln!("watch idle RSS: {rss} B (ceiling {max} B)");
    report(
        "watch idle RSS, peak (R11.4: VmHWM on Linux)",
        pernix_store::testing::mib(rss),
        pernix_store::testing::mib(max),
        "MiB",
    );
    #[cfg(target_os = "linux")]
    {
        // Shown beside VmHWM, never asserted: R11.4 names VmHWM (design.md:413).
        let private = private_dirty(w.child.id());
        eprintln!("watch idle private dirty (smaps_rollup), current: {private} B");
        report(
            "watch idle private dirty (smaps_rollup), current",
            pernix_store::testing::mib(private),
            pernix_store::testing::mib(max),
            "MiB",
        );
    }
    assert!(rss < max || reporting(), "watch RSS {rss} B over {max} B");

    // Event to stdout: agent post -> line on the board watcher, median of 100.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let a = common::support::world::agent(&d, "a1");
    let it = rt.block_on(agent_task(&a, "lat", "Latency"));
    w.expect("created");
    let mut lat = Vec::with_capacity(100);
    for i in 0..100 {
        let body = serde_json::json!({"kind": "open-thread", "body": "b", "needsReply": false, "images": [], "cites": []});
        let t = Instant::now();
        let r = rt.block_on(common::support::world::cmd(
            &a,
            &it,
            &format!("l{i}"),
            &body,
        ));
        assert_eq!(r.status, 200, "{}", common::support::world::text(&r));
        w.expect("thread-open");
        lat.push(t.elapsed());
    }
    eprintln!(
        "watch event to stdout (command round trip incl.): median {:?} of 100",
        median(lat)
    );
    drop(w);

    // Replay of a 300-item board (items by another agent, not self for the human).
    let b = common::support::world::agent(&d, "b2");
    rt.block_on(async {
        for i in 0..300 {
            agent_task(&b, &format!("r{i}"), &format!("R {i}")).await;
        }
    });
    let t = Instant::now();
    let w = common::Watcher::spawn(&d, &fakes, &["--board"], &[]);
    let mut created = 0;
    while created < 300 {
        if w.expect("replay").contains(" created ") {
            created += 1;
        }
    }
    eprintln!(
        "watch replay, 300-item board: {:?} (arm incl. process start)",
        t.elapsed()
    );
}

/// An agent creates an undeclared Task: declaring QA at create is H or FM only (R4.2).
#[cfg(any(target_os = "macos", target_os = "linux"))]
async fn agent_task(c: &common::support::Client, key: &str, title: &str) -> String {
    let mut body = common::support::world::new_item("task", title);
    body["needsQa"] = Value::Null;
    let r = common::support::world::idem(c, key)
        .post_json("/api/items", &body)
        .await;
    common::support::world::ok(&r)["item"]
        .as_str()
        .expect("item id")
        .to_owned()
}
