//! Daemon-side doorbell cost per ring (watch-doorbell "Cost", R4.4): core-lock holds of
//! `bell_due` + `bell_job` + `fold_bell` with 1, 8 and 32 keys owing, 0 allocations in
//! `bell_due`, and the lane's wall time per ring through the fake `orca` (measured, not
//! asserted). Ceiling 1 ms per ring at 32 keys, asserted in release only (perf workflow, `cargo xtask perf`);
//! a debug build prints it. The ceiling judges the best of 3 runs at 32 keys: one hiccup of the
//! host passes, a real slowdown fails. Release figures:
//! `cargo test --release -p pernix-daemon --test bell_perf -- --nocapture`.
// Test-only counting global allocator needs `unsafe impl GlobalAlloc`.
#![allow(unsafe_code)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::OsString;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use pernix_engine::Core;
use pernix_engine::core::BellDone;
use pernix_engine::model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name,
};
use pernix_engine::model::wire::BoardQuery;
use pernix_engine::model::{Actor, AgentActor, Channel, Command, CommandKind, Millis};
use pernix_engine::orca::Published;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{self, BoardArg, KeyRef, WatchArgs};
use pernix_orca::bell;
use pernix_orca::{OrcaState, Path as ReadPath, Sections, Snapshot, Terminal};
use pernix_store::testing::{ms, report, reporting};
use support::Scratch;
use tokio::sync::mpsc;

struct CountingAlloc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: forwards every call unchanged to `System`, only counting on this thread.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn allocs() -> usize {
    ALLOCS.with(Cell::get)
}

fn handle(i: usize) -> String {
    format!("term_00000000-0000-4000-8000-{:012x}", 0x100 + i)
}

fn term(i: usize) -> Terminal {
    Terminal {
        handle: handle(i).into(),
        tab_id: format!("tab{i}").into(),
        leaf_id: format!("leaf{i}").into(),
        pane_key: format!("tab{i}:leaf{i}").into(),
        pty_id: Some(format!("pty{i}").into()),
        recorded_pane_key: None,
        worktree_id: format!("wt{i}").into(),
        agent_identity: None,
        connected: true,
        writable: true,
        orphaned: false,
        last_output_at: None,
        incarnation: None,
    }
}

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

/// A connected Orca publish with one terminal per key.
fn published(n: usize) -> Published {
    let mut snap = Snapshot::empty();
    snap.terminals.rows = (0..n).map(term).collect::<Vec<_>>().into();
    let terms = Arc::new(TermIndex::build(&snap.terminals.rows, &[], &[]));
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

/// `n` keys with a whole-board watch and no stream, each owing one human edit, past the
/// settle: returns the core, the fake-orca config and the time to ring at.
fn owing(s: &Scratch, n: usize) -> (Core, pernix_orca::Config, Millis) {
    let (mut core, clock, ids) = support::world::store_core(s, 3, 0, |_| {});
    let p = published(n);
    core.sync_matrix(&p);
    core.watch_orca(&p.snap, &p.terms);
    for i in 0..n {
        let row = term(i);
        let actor = Actor::Agent(AgentActor {
            handle: parse_handle(&handle(i)).expect("handle"),
            agent: parse_agent_name("claude").expect("agent"),
            model: Some(parse_model_name("opus-5").expect("model")),
            foreman: false,
        });
        let k = KeyRef {
            actor: &actor,
            pane: Some(&row.pane_key),
            pty: row.pty_id.as_deref(),
            wt: Some(&row.worktree_id),
        };
        let args = WatchArgs {
            board: BoardArg::Set(BoardQuery::default()),
            ..WatchArgs::default()
        };
        let (tx, rx) = mpsc::channel(watch::CHANNEL);
        let sid = core
            .watch_arm_begin(k, &args, &p.snap, &p.terms, tx)
            .expect("arm")
            .sid;
        while core.watch_arm_slice(sid, watch::SLICE) {}
        core.watch_arm_finish(sid);
        drop(rx);
    }
    clock.advance(1_000);
    let html: Arc<str> = Arc::from("<p>x</p>");
    let mut render = move |_: &str, _| Arc::clone(&html);
    let cmd = Command {
        key: parse_idem_key("perf-edit").expect("key"),
        kind: CommandKind::EditTitle {
            title: "Owed".into(),
        },
    };
    let mut out = Vec::new();
    core.command(
        ids[0],
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut render,
        &mut out,
    )
    .expect("edit");
    // The edit's dispatch sweeps the closed streams; every key owes it.
    clock.advance(2_500);
    let cli = support::fake_orca(&s.root);
    let cfg = pernix_orca::Config {
        orca_cli: Some(cli),
        cli_env: pernix_orca::CliEnv(
            [(OsString::from("HOME"), s.root.join("home").into_os_string())].into(),
        ),
        ..pernix_orca::Config::default()
    };
    (core, cfg, pernix_engine::Clock::now(&*clock))
}

struct Row {
    keys: usize,
    lock_max: Duration,
    lock_mean: Duration,
    due_allocs: usize,
    ring_mean: Duration,
}

/// Rings every owing key once as the lane does: lock steps timed, the send through fake-orca.
fn measure(n: usize) -> Row {
    let s = Scratch::new("bell-perf");
    let (mut core, cfg, now) = owing(&s, n);
    let mut cli = bell::cli(&cfg);
    let (mut locks, mut rings) = (Vec::new(), Vec::new());
    let mut due_allocs = 0;
    for _ in 0..n {
        let t0 = Instant::now();
        let a0 = allocs();
        let due = core.bell_due();
        due_allocs = due_allocs.max(allocs() - a0);
        assert!(due.is_some_and(|d| d <= now), "nothing due: {due:?}");
        let job = core.bell_job(now).expect("a job per key");
        let held = t0.elapsed();
        let r0 = Instant::now();
        let roots = job.roots();
        let out = bell::ring(&mut cli, &job.ring, &roots);
        rings.push(r0.elapsed());
        let (w, to) = (job.w, job.ring.to.clone());
        let t1 = Instant::now();
        core.fold_bell(
            BellDone {
                w,
                since: job.since,
                to,
                out,
            },
            now,
        );
        locks.push(held + t1.elapsed());
    }
    assert_eq!(core.bell_job(now).map(|j| j.w), None, "a key rang twice");
    let log = std::fs::read_to_string(s.root.join("bin/fake-orca.log")).expect("fake-orca log");
    assert_eq!(
        log.lines()
            .filter(|l| l.starts_with("orchestration send "))
            .count(),
        n
    );
    let mean = |v: &[Duration]| v.iter().sum::<Duration>() / u32::try_from(v.len()).expect("n");
    Row {
        keys: n,
        lock_max: locks.iter().copied().max().expect("rings"),
        lock_mean: mean(&locks),
        due_allocs,
        ring_mean: mean(&rings),
    }
}

#[test]
fn ring_cost_1_8_32_keys() {
    let sizes: &[usize] = if cfg!(debug_assertions) {
        &[1, 8, 32]
    } else {
        &[1, 8, 32, 32, 32]
    };
    let rows: Vec<Row> = sizes.iter().copied().map(measure).collect();
    for r in &rows {
        eprintln!(
            "bell ring, {} keys: lock per ring max {:?} mean {:?}; bell_due allocs {}; lane ring (fake orca) mean {:?}",
            r.keys, r.lock_max, r.lock_mean, r.due_allocs, r.ring_mean
        );
    }
    let at32 = rows.iter().filter(|r| r.keys == 32).map(|r| r.lock_max);
    let best = at32.min().expect("32 keys");
    // Timing on shared debug runners is noise; perf.yml and `cargo xtask perf` run this in release.
    if cfg!(not(debug_assertions)) {
        let max = Duration::from_millis(1);
        report("bell lock per ring, 32 keys (max)", ms(best), ms(max), "ms");
        assert!(
            best <= max || reporting(),
            "lock per ring at 32 keys, best of 3: {best:?}"
        );
    }
    assert!(rows.iter().all(|r| r.due_allocs == 0), "bell_due allocates");
}
