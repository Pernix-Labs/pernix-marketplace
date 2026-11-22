//! Heap allocations of the CLI hot path (design "Performance and allocations", K18, R16).
//! `pernix_cli` runs in-process against the in-process daemon; the counting allocator counts
//! only the calling thread, so daemon threads are excluded. Post-parse rows count
//! `build::plan` + `run::execute` (everything after clap parse); reallocs are printed.
// Test-only counting global allocator needs `unsafe impl GlobalAlloc`.
#![allow(unsafe_code)]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::support::Daemon;
use common::{DEADLINE, expect, world};
use pernix_cli::{Env, build, cli, run};
use serde_json::Value;

struct CountingAlloc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static REALLOCS: Cell<usize> = const { Cell::new(0) };
}

fn bump(c: &'static std::thread::LocalKey<Cell<usize>>) {
    // `try_with`: the allocator also runs during thread-local teardown.
    let _ = c.try_with(|c| c.set(c.get() + 1));
}

// SAFETY: forwards every call unchanged to `System`, only counting on this thread.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump(&ALLOCS);
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump(&ALLOCS);
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump(&REALLOCS);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn now() -> (usize, usize) {
    (ALLOCS.with(Cell::get), REALLOCS.with(Cell::get))
}

/// `(allocs, reallocs)` made on this thread while running `f`.
fn counted<R>(f: impl FnOnce() -> R) -> ((usize, usize), R) {
    let a = now();
    let r = f();
    let b = now();
    ((b.0 - a.0, b.1 - a.1), r)
}

fn argv(data: &Path, args: &[&str]) -> Vec<OsString> {
    let mut v: Vec<OsString> = vec!["pernix".into(), "--data-dir".into(), data.into()];
    v.extend(args.iter().map(OsString::from));
    v
}

/// Parses outside the count, then counts plan + execute. Returns `(allocs, reallocs)` and stdout.
fn post_parse(d: &Daemon, env: &Env, args: &[&str]) -> ((usize, usize), Vec<u8>) {
    let c = cli::parse(argv(&d.data, args)).unwrap_or_else(|_| panic!("parse {args:?}"));
    // Presized so writing the body does not grow the buffers inside the count.
    let mut out = Vec::with_capacity(1 << 20);
    let mut err = Vec::with_capacity(4096);
    let (n, code) = counted(|| {
        let plan = build::plan(&c.cmd, &c.global, env).expect("plan");
        run::execute(&plan, &c.global, env, &mut out, &mut err)
    });
    assert_eq!(
        code,
        0,
        "{args:?}: {}{}",
        String::from_utf8_lossy(&err).trim_end(),
        String::from_utf8_lossy(&out).trim_end()
    );
    (n, out)
}

fn create(d: &Daemon, fakes: &Path, desc: &Path, title: &str) -> String {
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
            title,
            "--project",
            "proj",
            "--repo",
            "r1",
            "--agent",
            "claude",
            "--model",
            "opus-5",
            "--description-file",
            desc.to_str().expect("utf-8 path"),
        ],
        0,
    );
    let v: Value = serde_json::from_str(&out).expect("applied");
    v["item"].as_str().expect("item id").to_owned()
}

/// libtest output capture makes every `thread::spawn` (the watchdog) allocate 2 more on the
/// spawning thread; the real binary has no capture. So the rows run in a child of this test
/// binary with `--nocapture`, under the parent-side kill deadline.
#[test]
fn hot_path_allocations() {
    let mut child = Command::new(std::env::current_exe().expect("test exe"))
        .args(["--ignored", "--exact", "hot_path_uncaptured", "--nocapture"])
        .args(["--test-threads", "1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn test child");
    let t = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait test child") {
            break s;
        }
        if t.elapsed() > DEADLINE {
            let _ = child.kill();
            let _ = child.wait();
            panic!("hot_path_uncaptured hung past {DEADLINE:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut text = String::new();
    for p in [
        child.stdout.take().map(|p| Box::new(p) as Box<dyn Read>),
        child.stderr.take().map(|p| Box::new(p) as Box<dyn Read>),
    ]
    .into_iter()
    .flatten()
    {
        let mut p = p;
        let _ = p.read_to_string(&mut text);
    }
    eprintln!("{text}");
    assert!(status.success(), "hot_path_uncaptured failed:\n{text}");
    assert!(text.contains("1 passed"), "child ran no test:\n{text}");
}

#[test]
#[ignore = "run by hot_path_allocations without output capture"]
fn hot_path_uncaptured() {
    let (d, fakes) = world("cli-alloc", &[]);
    let home = d.scratch.root.join("home");
    let env = Env {
        home: Some(home.clone().into()),
        userprofile: Some(home.into()),
        path: Some(fakes.clone().into()),
        ..Env::default()
    };

    // Small and large `item show` bodies: `<` renders as `&lt;` in `descriptionHtml`.
    let small_desc = d.scratch.root.join("small.md");
    std::fs::write(&small_desc, "a".repeat(900)).expect("small desc");
    let large_desc = d.scratch.root.join("large.md");
    std::fs::write(&large_desc, "<".repeat(40 * 1024)).expect("large desc");
    let ids = [
        create(&d, &fakes, &small_desc, "small"),
        create(&d, &fakes, &large_desc, "large"),
    ];

    // Warm call: one-time std state on this thread (stdio, thread-name statics).
    post_parse(&d, &env, &["--json", "item", "show", &ids[0]]);

    let mut shows = Vec::new();
    for (id, want) in ids.iter().zip([(1024, 4 * 1024), (200 * 1024, usize::MAX)]) {
        let (n, out) = post_parse(&d, &env, &["--json", "item", "show", id]);
        let len = out.len();
        assert!(
            (want.0..=want.1).contains(&len),
            "item show body {len} B not in {want:?}"
        );
        eprintln!(
            "item show --json ({len} B body): {} allocations, {} reallocs (budget 10)",
            n.0, n.1
        );
        assert!(n.0 <= 10, "item show --json: {} allocations over 10", n.0);
        shows.push(n.0);
    }
    assert_eq!(shows[0], shows[1], "item show count depends on body size");

    let mut moves = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        let key = format!("alloc-move-{i}");
        let args = [
            "--json", "--key", &key, "item", "move", id, "--to", "planned", "--reason", "ready",
            "--quote", "go",
        ];
        let (n, out) = post_parse(&d, &env, &args);
        let v: Value = serde_json::from_slice(&out).expect("applied");
        assert_eq!(v["replayed"], false);
        eprintln!(
            "item move --json: {} allocations, {} reallocs (budget 14)",
            n.0, n.1
        );
        assert!(n.0 <= 14, "item move --json: {} allocations over 14", n.0);
        moves.push(n.0);
    }
    assert_eq!(moves[0], moves[1], "item move count depends on the item");
}

#[test]
fn clap_parse_largest_form() {
    let mut args = vec![
        "qa".to_owned(),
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
    let v: Vec<OsString> = std::iter::once(OsString::from("pernix"))
        .chain(args.iter().map(OsString::from))
        .collect();
    let _ = cli::parse(v.clone()); // warm clap's one-time state
    let (n, c) = counted(|| cli::parse(v));
    assert!(c.is_ok(), "qa run with 8 --case did not parse");
    eprintln!(
        "clap parse, qa run with 8 --case: {} allocations, {} reallocs (budget 1500)",
        n.0, n.1
    );
    assert!(n.0 <= 1500, "clap parse: {} allocations over 1500", n.0);
}
