//! Heap allocations per tick against `FakeRuntime` on the 1.4.259 fixtures (K18, R9.1-R9.3).
// Test-only counting global allocator needs `unsafe impl GlobalAlloc` (requirements NFR Security).
#![allow(unsafe_code)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::time::Duration;

use pernix_orca::fake::FakeRuntime;
use serde_json::Value;

use pernix_orca::{CliEnv, Config, Path as Route, Reader, Sections, Timeouts};

struct CountingAlloc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static REALLOCS: Cell<usize> = const { Cell::new(0) };
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

fn bump(c: &'static std::thread::LocalKey<Cell<usize>>) {
    // `try_with`: the allocator also runs during thread-local teardown.
    let _ = c.try_with(|c| c.set(c.get() + 1));
}

fn add_bytes(n: usize) {
    let _ = BYTES.try_with(|c| c.set(c.get() + n));
}

// SAFETY: forwards every call unchanged to `System`, only counting on this thread.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump(&ALLOCS);
        add_bytes(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump(&ALLOCS);
        add_bytes(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump(&REALLOCS);
        add_bytes(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

/// `(allocs, reallocs)` made on this thread while running `f`.
fn counted(f: impl FnOnce()) -> (usize, usize) {
    let (a, r) = (ALLOCS.with(Cell::get), REALLOCS.with(Cell::get));
    f();
    (ALLOCS.with(Cell::get) - a, REALLOCS.with(Cell::get) - r)
}

const S: u64 = 1_000;
/// Unwatched T0 band: every tick reads T0.
const STEP: u64 = 10 * S;

/// 1.4.259 fixtures with `worktree.ps` from the `ps-no-agentwait` drift file (gated `terminal.show` runs).
fn fixtures(dir: &Path) {
    let root = support::fixtures_dir();
    for e in fs::read_dir(root.join("1.4.259")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    fs::copy(
        root.join("drift/ps-no-agentwait.json"),
        dir.join("worktree.ps.json"),
    )
    .unwrap();
    // The recording showed 5 terminals; every listed terminal answers `terminal.show` (a miss is
    // the documented `Remote` error path, not an unchanged tick).
    let read =
        |n: &str| -> Value { serde_json::from_slice(&fs::read(dir.join(n)).unwrap()).unwrap() };
    let mut show = read("terminal.show.json");
    let shows = show.as_object_mut().unwrap();
    let template = shows.values().next().unwrap().clone();
    for t in read("terminal.list.json")["terminals"].as_array().unwrap() {
        let h = t["handle"].as_str().unwrap();
        shows.entry(h).or_insert_with(|| {
            let mut v = template.clone();
            v["terminal"]["handle"] = h.into();
            v
        });
    }
    fs::write(dir.join("terminal.show.json"), show.to_string()).unwrap();
}

fn reader(fake: &FakeRuntime, cli: &Path) -> Reader {
    Reader::new(Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        orca_cli: Some(cli.to_owned()),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: Duration::from_secs(5),
            worker_list: Duration::from_secs(5),
            cli: Duration::from_secs(5),
        },
    })
}

fn calls(fake: &FakeRuntime, name: &str) -> usize {
    fake.calls().iter().filter(|(m, _)| &**m == name).count()
}

const METHODS: [&str; 9] = [
    "status.get",
    "terminal.list",
    "orchestration.inbox",
    "worktree.ps",
    "terminal.show",
    "orchestration.workerList",
    "orchestration.runList",
    "repo.list",
    "project.list",
];

#[test]
fn unchanged_ticks_allocate_nothing_and_changed_row_meets_bound() {
    let scratch = support::Scratch::new("alloc");
    let dir = scratch.path().join("f");
    fs::create_dir_all(&dir).unwrap();
    fixtures(&dir);
    let fake = FakeRuntime::start(&dir);
    let mut r = reader(&fake, &scratch.path().join("no-orca"));
    assert_eq!(counted(|| drop(Box::new(1u8))).0, 1, "counter is live");

    let mut now = 0;
    for _ in 0..3 {
        r.tick(now);
        now += STEP;
    }
    // The fixtures omit an ssh host, nothing truncated: Connected, every method on the socket.
    assert!(
        matches!(r.state(), pernix_orca::OrcaState::Connected { .. }),
        "{:?}",
        r.state()
    );
    let before: Vec<usize> = METHODS.iter().map(|m| calls(&fake, m)).collect();

    let mut changed = Sections::EMPTY;
    let (allocs, reallocs) = counted(|| {
        for _ in 0..100 {
            let t = r.tick(now);
            changed.insert(t.changed);
            now += STEP;
        }
    });
    for (m, b) in METHODS.iter().zip(&before) {
        assert!(calls(&fake, m) > *b, "{m} not read in the measured ticks");
    }
    assert!(changed.is_empty(), "unchanged ticks changed {changed:?}");
    assert_eq!(
        (allocs, reallocs),
        (0, 0),
        "unchanged ticks (allocs, reallocs)"
    );

    // One changed terminal row: `lastOutputAt` of the first terminal.
    let path = dir.join("terminal.list.json");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replacen("1794919782735", "1794919782736", 1)).unwrap();
    // The caller holds the published snapshot (P5 serves it), so the tick allocates a new one.
    let held = std::sync::Arc::clone(r.snapshot());
    let mut t = None;
    let (allocs, reallocs) = counted(|| t = Some(r.tick(now)));
    drop(held);
    let t = t.unwrap();
    assert_eq!(t.changed, Sections::TERMINALS, "{t:?}");
    assert!(!t.state_changed);
    // Design bound `2 + Σ_changed (rows × kept strings + 1)`, the `2` being the new `Arc<Snapshot>`
    // and the build pass's row `Vec`, the `+ 1` the section's `Arc<[T]>`; plus one per changed
    // section for its sorted hashes, an `Arc<[u64]>` since task 10.
    let terms = &r.snapshot().terminals.rows;
    let strings: usize = terms
        .iter()
        .map(|t| {
            5 // handle, tab_id, leaf_id, pane_key, worktree_id
                + usize::from(t.pty_id.is_some())
                + usize::from(t.recorded_pane_key.is_some())
                + usize::from(t.agent_identity.is_some())
                + usize::from(t.incarnation.is_some())
        })
        .sum();
    let bound = 2 + (strings + 1) + 1;
    eprintln!(
        "changed tick: {allocs} allocs (bound {bound}, {} rows), {reallocs} reallocs (row Vec growth)",
        terms.len()
    );
    assert_eq!(allocs, bound, "changed tick allocs");
}

/// Bytes allocated on this thread while running `f`.
fn bytes(f: impl FnOnce()) -> usize {
    let b = BYTES.with(Cell::get);
    f();
    BYTES.with(Cell::get) - b
}

#[test]
fn socket_retry_mid_cli_cursor_reuses_the_paging_buffers() {
    let scratch = support::Scratch::new("alloc-retry");
    let dir = scratch.path().join("f");
    fs::create_dir_all(&dir).unwrap();
    fixtures(&dir);
    let fake = FakeRuntime::start(&dir);
    // CLI: `status` reachable; `worker-list` page 1 says more under cursor `w-1` (DD4 degraded).
    let recorded = support::fixtures_dir().join("1.4.259/cli");
    let mut page: Value =
        serde_json::from_slice(&fs::read(recorded.join("orchestration.workerList.json")).unwrap())
            .unwrap();
    page["result"]["page"]["hasMore"] = true.into();
    page["result"]["page"]["nextCursor"] = "w-1".into();
    let page_path = scratch.path().join("w-1.json");
    fs::write(&page_path, page.to_string()).unwrap();
    let status = format!(
        "status --json\t{}\t0",
        recorded.join("status.json").display()
    );
    let workers = format!(
        "orchestration worker-list --terminal-state active --json --full\t{}\t0",
        page_path.display()
    );
    let cli = support::fake_cli(scratch.path(), &[&status, &workers]);
    fake.stop();
    let mut r = reader(&fake, &cli);
    r.tick(0);
    assert_eq!(r.snapshot().status.path, Route::Cli, "{:?}", r.state());
    // Socket retries every 60 s fail while the CLI cursor waits for its 300 s slot.
    let mut most = 0;
    for now in (STEP..300 * S).step_by(STEP as usize) {
        most = most.max(bytes(|| {
            r.tick(now);
        }));
    }
    assert!(most < 64 << 10, "a retry tick allocated {most} bytes");
}
