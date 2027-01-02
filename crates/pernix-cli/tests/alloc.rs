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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::support::Daemon;
use common::{DEADLINE, expect, world};
use pernix_cli::{Env, build, cli, run};
use serde_json::Value;

struct CountingAlloc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static REALLOCS: Cell<usize> = const { Cell::new(0) };
    /// Set on an in-process `pernix watch` thread: its allocations also go to [`WATCH`].
    static WATCHED: Cell<bool> = const { Cell::new(false) };
}

/// `(allocs, reallocs)` of every watched thread, readable from the test thread.
static WATCH: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

fn bump(c: &'static std::thread::LocalKey<Cell<usize>>) {
    // `try_with`: the allocator also runs during thread-local teardown.
    let _ = c.try_with(|c| c.set(c.get() + 1));
    if WATCHED.try_with(Cell::get).unwrap_or(false) {
        let i = usize::from(std::ptr::eq(c, &REALLOCS));
        WATCH[i].fetch_add(1, Ordering::Relaxed);
    }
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
            "task",
            "--title",
            title,
            "--project",
            "proj",
            "--repo",
            "r1",
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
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
    // The small body includes `roleAgents`, five entries (it_59e90fcbf6).
    for (id, want) in ids.iter().zip([(1024, 5 * 1024), (200 * 1024, usize::MAX)]) {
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
    // clap builds the whole tree per parse, and later items add CLI flags: release measured 1657
    // before it_f18cf41106 and 1672 with it. it_5d43fb0b0c adds the expert subcommands, about 85
    // allocations per parse: release measured 1746 on main and 1831 on that branch, debug 1885.
    // Release 1875 also covers about 20 more from the merge of main (#255 pause, #256 image dialog).
    // The expert ask, wait and stop subcommands add about 40 more: debug 1950, release 1925.
    // Global experts (it_987ccdc321) add `--global` and a `copy` verb (removed later): debug 1965, release 1931 measured.
    // Merge of main 166508483 (it_6ecb454421 assign) with the AI help setting: debug 2018 measured.
    // Required consultation (it_1398ec9ec3) adds `--required` to expert assign and change: debug 2022, release 1988 measured.
    // Help chats 1 (it_d91e4d3f3a) adds the `chat` subcommands and their flags: debug 2159, release 2125 measured.
    let budget = if cfg!(debug_assertions) { 2161 } else { 2127 };
    eprintln!(
        "clap parse, qa run with 8 --case: {} allocations, {} reallocs (budget {budget})",
        n.0, n.1
    );
    assert!(
        n.0 <= budget,
        "clap parse: {} allocations over {budget}",
        n.0
    );
}

// ---- pernix watch (P7 K18 CLI rows) ----

/// Watch stdout: presized, so writes never allocate on the watch thread.
#[derive(Clone)]
struct Out(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Out {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let mut v = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(
            v.len() + b.len() <= v.capacity(),
            "watch stdout buffer too small"
        );
        v.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Out {
    fn lines(&self) -> usize {
        self.0
            .lock()
            .expect("out")
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
    }

    /// Waits until `n` lines, then lets the burst's ack land.
    fn wait(&self, n: usize) {
        let t = Instant::now();
        while self.lines() < n {
            assert!(
                t.elapsed() < Duration::from_secs(30),
                "watch printed {} of {n} lines",
                self.lines()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// The watch counters are process-wide: one counted watch at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn watched() -> (usize, usize) {
    (
        WATCH[0].load(Ordering::Relaxed),
        WATCH[1].load(Ordering::Relaxed),
    )
}

/// `pernix_cli::watch::run` on its own counted thread; returns stdout and the exit code handle.
fn watch_thread(
    env: Env,
    opts: pernix_cli::watch::WatchOpts,
) -> (Out, std::thread::JoinHandle<u8>) {
    let out = Out(Arc::new(Mutex::new(Vec::with_capacity(4 << 20))));
    let o = out.clone();
    let t = std::thread::spawn(move || {
        let mut o = o;
        let mut err = Vec::with_capacity(64 << 10);
        WATCHED.with(|w| w.set(true));
        let code = pernix_cli::watch::run(&env, &opts, &mut o, &mut err);
        WATCHED.with(|w| w.set(false));
        eprint!("{}", String::from_utf8_lossy(&err));
        code
    });
    (out, t)
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

/// `n` thread openings by agent `who` on `it`, one command each.
fn posts(d: &Daemon, rt: &tokio::runtime::Runtime, who: &str, it: &str, n: usize, tag: &str) {
    let c = common::support::world::agent(d, who);
    rt.block_on(async {
        for i in 0..n {
            let body = serde_json::json!({"kind": "open-thread", "body": "b", "needsReply": false, "images": [], "cites": []});
            let r = common::support::world::cmd(&c, it, &format!("{tag}{i}"), &body).await;
            assert_eq!(r.status, 200, "{}", common::support::world::text(&r));
        }
    });
}

/// Ends an in-process watch: a second watch of the same key replaces it (exit 6).
fn replace(
    d: &Daemon,
    fakes: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    t: std::thread::JoinHandle<u8>,
) {
    let w = common::Watcher::spawn(d, fakes, args, env);
    assert_eq!(t.join().expect("watch thread"), 6);
    drop(w);
}

#[test]
fn watch_event_allocations() {
    watch_allocations(false);
}

/// The idle half waits for one real 60 s daemon keepalive.
#[test]
#[ignore = "perf: 62 s idle wait, run by .github/workflows/perf.yml and cargo xtask perf"]
fn watch_event_and_idle_allocations() {
    watch_allocations(true);
}

fn watch_allocations(idle: bool) {
    const N: usize = 64;
    let _g = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (d, fakes) = world("cli-alloc-watch", &["a1"]);
    let home = d.scratch.root.join("home");
    let plain = create_titled(&d, &fakes, "plain title");
    let quoted = create_titled(&d, &fakes, "say \"hi\" \\ there");
    let env = Env {
        home: Some(home.clone().into()),
        userprofile: Some(home.into()),
        path: Some(fakes.clone().into()),
        ..Env::default()
    };
    let opts = pernix_cli::watch::WatchOpts {
        data_dir: Some(d.data.clone()),
        timeout: 30,
        items: vec![plain.clone(), quoted.clone()],
        ..Default::default()
    };
    let rt = rt();
    let (out, t) = watch_thread(env, opts);
    // Warm-up: the first bursts (connections, ring, buffers).
    posts(&d, &rt, "a1", &plain, 2, "warm");
    out.wait(2);
    posts(&d, &rt, "a1", &quoted, 1, "warmq");
    out.wait(3);

    let a = watched();
    posts(&d, &rt, "a1", &plain, N, "p");
    out.wait(3 + N);
    let b = watched();
    eprintln!(
        "watch, {N} events without escapes: {} allocs, {} reallocs (bound 0 per event)",
        b.0 - a.0,
        b.1 - a.1
    );
    assert_eq!(b.0 - a.0, 0, "allocations for unescaped events");

    posts(&d, &rt, "a1", &quoted, N, "q");
    out.wait(3 + 2 * N);
    let c = watched();
    eprintln!(
        "watch, {N} events with an escaped summary: {} allocs, {} reallocs (bound 1 per event)",
        c.0 - b.0,
        c.1 - b.1
    );
    assert!(
        c.0 - b.0 <= N,
        "escaped events: {} allocs over {N}",
        c.0 - b.0
    );

    if idle {
        // Idle: blocked read, one daemon keepalive (60 s) parsed.
        std::thread::sleep(Duration::from_secs(62));
        let e = watched();
        eprintln!(
            "watch, 62 s idle incl. one keepalive: {} allocs, {} reallocs (bound 0)",
            e.0 - c.0,
            e.1 - c.1
        );
        assert_eq!((e.0 - c.0, e.1 - c.1), (0, 0), "idle watch allocates");
    }
    replace(&d, &fakes, &["--item", &plain], &[], t);
}

fn create_titled(d: &Daemon, fakes: &Path, title: &str) -> String {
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
            title,
            "--project",
            "proj",
            "--repo",
            "r1",
        ],
        0,
    );
    let v: Value = serde_json::from_str(&out).expect("applied");
    v["item"].as_str().expect("item id").to_owned()
}

/// `--json <args>` as terminal `who` (`None` = human); returns the JSON body.
fn walk_run(d: &Daemon, fakes: &Path, who: Option<&str>, args: &[&str]) -> Value {
    let env = who.map(common::claim_env).unwrap_or_default();
    let mut a = vec!["--json"];
    a.extend_from_slice(args);
    let out = expect(d, fakes, &common::env_ref(&env), &a, 0);
    serde_json::from_str(&out).expect("json")
}

/// One real `ev` frame per event kind (a command walk under an agent's `--board --json` watch,
/// which splices the frame's `EventView` verbatim), plus the two kinds no command walk makes
/// (`lww` from a merge, `report` from the store) built from the wire types. Every frame decodes
/// and formats with 0 allocations unless it holds an escaped string (+1 each), K18.
#[test]
fn watch_every_event_kind_decodes_without_allocations() {
    let (d, fakes) = world("cli-alloc-kinds", &["a1", "b2", "c3", "d4", "e5"]);
    let (h, a, b, q) = (None, Some("a1"), Some("b2"), Some("d4"));
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).expect("files");
    let file = |name: &str, body: &[u8]| {
        let p = files.join(name);
        std::fs::write(&p, body).expect("file");
        p.to_str().expect("utf-8").to_owned()
    };
    let e5 = common::claim_env("e5");
    let w = common::Watcher::spawn(&d, &fakes, &["--board", "--json"], &common::env_ref(&e5));
    std::thread::sleep(Duration::from_millis(800));
    let r = |who, args: &[&str]| walk_run(&d, &fakes, who, args);
    let id = |v: Value| v["item"].as_str().expect("id").to_owned();
    let new = |ty: &str, title: &str| {
        let mut a = vec![
            "item",
            "create",
            "--type",
            ty,
            "--title",
            title,
            "--project",
            "proj",
            "--repo",
            "r1",
        ];
        if ty == "task" {
            a.extend(["--qa", "yes"]);
        }
        id(r(h, &a))
    };
    let sha = |n: u8| format!("{n:02x}").repeat(20);

    let x = new("task", "Kinds");
    let y = new("task", "Follow-up");
    let tc = file("test-cases.md", common::TEST_CASES.as_bytes());
    r(h, &["doc", "upload", &x, "test-cases", &tc]);
    r(h, &["doc", "submit", &x, "test-cases"]);
    r(h, &["doc", "approve", &x, "test-cases"]);
    r(h, &["item", "edit", &x, "--title", "Kinds 2"]);
    let desc = file("desc.md", b"d");
    r(h, &["item", "edit", &x, "--description-file", &desc]);
    r(
        h,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    let t = r(
        a,
        &["thread", "open", &x, "--body", "question", "--no-reply"],
    );
    let th = t["itemView"]["threads"][0]["id"]
        .as_str()
        .expect("thread")
        .to_owned();
    r(
        h,
        &["thread", "reply", &x, &th, "--body", "answer", "--no-reply"],
    );
    r(h, &["thread", "resolve", &x, &th, "--note", "ok"]);
    let plan = file("plan.md", b"one\ntwo\n");
    r(h, &["item", "attach", &x, &plan]);
    let note = file("n.md", b"n");
    r(
        h,
        &[
            "item",
            "note",
            &x,
            "plan.md",
            "--lines",
            "1-2",
            "--body-file",
            &note,
        ],
    );
    r(h, &["item", "request-changes", &x, "plan.md"]);
    r(h, &["item", "ruling", &x, "--quote", "ship it"]);
    let s = new("spec", "Spec");
    let req = file("requirements.md", b"r\n");
    r(h, &["doc", "upload", &s, "requirements", &req]);
    r(h, &["doc", "submit", &s, "requirements"]);
    r(h, &["doc", "approve", &s, "requirements"]);
    r(h, &["item", "move", &x, "--to", "planned"]);
    let ha = common::support::world::handle("a1");
    r(
        h,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000a",
            "--task",
            "task_00000000000a",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    r(a, &["item", "branch", &x, "feat/kinds"]);
    for round in 1..=3u8 {
        r(a, &["item", "pushed", &x, &sha(round)]);
        r(a, &["item", "move", &x, "--to", "code-review"]);
        let rep = file(&format!("review-{round}.md"), b"report\n");
        r(
            b,
            &[
                "review",
                "record",
                &x,
                &rep,
                "--verdict",
                "changes-requested",
                "--head",
                &sha(round),
            ],
        );
        if round < 3 {
            r(b, &["item", "move", &x, "--to", "in-progress"]);
        }
    }
    r(h, &["item", "override", &x, "--reason", "one more"]);
    let head = sha(4);
    r(a, &["item", "pushed", &x, &head]);
    r(a, &["item", "move", &x, "--to", "code-review"]);
    let rep = file("review-4.md", b"report\n");
    r(
        b,
        &[
            "review",
            "record",
            &x,
            &rep,
            "--verdict",
            "pass",
            "--head",
            &head,
        ],
    );
    r(a, &["item", "move", &x, "--to", "qa"]);
    let (ca, cb) = ("TC1", "TC2");
    let run_md = file("run.md", b"ran\n");
    let (pa, fb) = (format!("{ca}=pass"), format!("{cb}=fail:env"));
    r(
        q,
        &[
            "qa", "run", &x, &run_md, "--head", &head, "--case", &pa, "--case", &fb,
        ],
    );
    r(
        h,
        &[
            "qa",
            "waive",
            &x,
            "--run",
            "0",
            "--case",
            cb,
            "--follow-up",
            &y,
            "--reason",
            "env only",
        ],
    );
    r(h, &["item", "move", &x, "--to", "pr", "--pr", "7"]);
    // `approved` waits for CI green (R2-12); `changes` gives the same `pr` event.
    r(h, &["pr", "verdict", &x, "changes"]);

    // First frame of each kind, verbatim from the `--json` splice.
    let mut frames: Vec<(String, String)> = Vec::new();
    while let Some(l) = w.line(Duration::from_secs(3)) {
        let Some(ev) = l
            .strip_prefix(r#"{"type":"event","event":"#)
            .and_then(|e| e.strip_suffix('}'))
        else {
            continue;
        };
        let v: Value = serde_json::from_str(ev).expect("event json");
        let kind = v["kind"].as_str().expect("kind").to_owned();
        if !frames.iter().any(|(k, _)| *k == kind) {
            frames.push((kind, ev.to_owned()));
        }
    }
    drop(w);
    // `lww` and `report`: a real frame with the detail of those kinds.
    let base: Value = serde_json::from_str(&frames[0].1).expect("frame");
    for (kind, detail) in [
        (
            "lww",
            serde_json::json!({"op": {"lww": {"wonAt": 1, "lostAt": 0, "itemMd": "md", "state": "s"}}}),
        ),
        (
            "report",
            serde_json::json!({"report": {"code": "parse", "item": null, "path": null}}),
        ),
    ] {
        let mut v = base.clone();
        v["kind"] = kind.into();
        v["detail"] = detail;
        let ev = serde_json::to_string(&v).expect("frame");
        assert!(
            serde_json::from_str::<pernix_model::wire::EventView<'_>>(&ev).is_ok(),
            "{kind} frame is no EventView: {ev}"
        );
        frames.push((kind.to_owned(), ev));
    }

    // Note events are drafts (audience = author) and never reach a watch line (R4.4).
    let mut seen: Vec<&str> = frames.iter().map(|(k, _)| k.as_str()).collect();
    seen.sort_unstable();
    let mut want = vec![
        "assign",
        "attach",
        "changes-requested",
        "created",
        "doc",
        "field",
        "lww",
        "override",
        "pr",
        "qa",
        "report",
        "review",
        "ruling",
        "status",
        "thread-open",
        "thread-post",
        "thread-state",
    ];
    want.sort_unstable();
    assert_eq!(seen, want, "event kinds covered");

    let mut line = Vec::with_capacity(4096);
    for (kind, ev) in &frames {
        let data = ev.as_bytes();
        let fmt = |line: &mut Vec<u8>| {
            line.clear();
            let e = pernix_cli::line::decode_event(data).expect("decode");
            pernix_cli::line::event(line, &e);
        };
        fmt(&mut line); // warm: `line` capacity
        let ((n, re), ()) = counted(|| fmt(&mut line));
        let escaped = ev.matches('\\').count();
        eprintln!(
            "watch {kind} frame ({} B, {escaped} escapes): {n} allocs, {re} reallocs",
            data.len()
        );
        assert!(
            n <= escaped,
            "{kind}: {n} allocs for {escaped} escaped strings: {ev}"
        );
    }
}
