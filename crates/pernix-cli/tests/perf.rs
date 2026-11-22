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
    assert!(took <= max, "{row}: {took:?} over {max:?}");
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
            "one-off",
            "--title",
            "perf",
            "--project",
            "proj",
            "--repo",
            "r1",
            "--agent",
            "claude",
            "--model",
            "opus-5",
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
