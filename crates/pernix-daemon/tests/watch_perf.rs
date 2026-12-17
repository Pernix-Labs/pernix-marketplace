//! Watch arm core-lock holds (gate C2, design "Performance and allocations", DW11): a board
//! watcher arms over a 300-item store while another thread runs `item show` in a loop.
//! Each ceiling judges the best of 3 runs: one hiccup of the host passes, a real slowdown fails.
//! Release ceilings when built without debug assertions, 10x in debug. Release figures:
//! `cargo test --release -p pernix-daemon --test watch_perf -- --nocapture`.

mod support;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bytes::Bytes;
use pernix_engine::Core;
use pernix_engine::model::text::{parse_agent_name, parse_handle, parse_model_name};
use pernix_engine::model::wire::BoardQuery;
use pernix_engine::model::{Actor, AgentActor, Channel, ItemId};
use pernix_engine::pernix_orca::Snapshot;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{self, BoardArg, KeyRef, WatchArgs};
use pernix_store::testing::{ms, report, reporting};
use support::Scratch;
use tokio::sync::mpsc;

const ITEMS: usize = 300;
const EDITS: usize = 200;

fn ceiling(release: Duration) -> Duration {
    if cfg!(debug_assertions) {
        release * 10
    } else {
        release
    }
}

fn lock(c: &Mutex<Core>) -> MutexGuard<'_, Core> {
    c.lock().unwrap_or_else(PoisonError::into_inner)
}

fn p99(mut v: Vec<Duration>) -> Duration {
    assert!(!v.is_empty(), "no samples");
    v.sort_unstable();
    v[(v.len() * 99 / 100).min(v.len() - 1)]
}

fn agent() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle("term_00000000-0000-4000-8000-0000000000a1").expect("handle"),
        agent: parse_agent_name("claude").expect("agent"),
        model: Some(parse_model_name("opus-5").expect("model")),
        foreman: false,
    })
}

/// Registers the agent's whole-board watch on `c`: begin, every slice, finish.
fn register(c: &mut Core, tx: mpsc::Sender<Bytes>) {
    let actor = agent();
    let (snap, terms) = (Snapshot::empty(), TermIndex::default());
    let args = WatchArgs {
        board: BoardArg::Set(BoardQuery::default()),
        ..WatchArgs::default()
    };
    let k = KeyRef {
        actor: &actor,
        pane: None,
        pty: None,
        wt: None,
    };
    let sid = c.watch_arm_begin(k, &args, &snap, &terms, tx).unwrap().sid;
    while c.watch_arm_slice(sid, watch::SLICE) {}
    c.watch_arm_finish(sid);
}

/// `item show` latencies (lock wait included), paced 1 ms apart, until `stop` and `min` samples.
fn shows(core: &Mutex<Core>, id: ItemId, stop: &AtomicBool, min: usize) -> Vec<Duration> {
    let html: Arc<str> = Arc::from("<p>x</p>");
    let mut render = move |_: &str, _| Arc::clone(&html);
    let mut body = Vec::new();
    let mut v = Vec::new();
    while v.len() < min || !stop.load(Ordering::Acquire) {
        let t = Instant::now();
        lock(core)
            .item(id, &Actor::Human, Channel::CliHuman, &mut render, &mut body)
            .expect("item show");
        v.push(t.elapsed());
        std::thread::sleep(Duration::from_millis(1));
    }
    v
}

/// The measured arm as `pernix_api::watch::arm` runs it: each step its own `spawn_blocking`
/// task on a `current_thread` runtime with a blocking pool of 2 (`pernix_api::start`).
fn api_arm(core: &Arc<Mutex<Core>>, tx: mpsc::Sender<Bytes>) -> (usize, usize) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(2)
        .build()
        .expect("runtime");
    rt.block_on(async {
        let step = |f: Box<dyn FnOnce(&mut Core) -> u64 + Send>| {
            let core = Arc::clone(core);
            tokio::task::spawn_blocking(move || f(&mut lock(&core)))
        };
        let sid = step(Box::new(move |c| {
            let actor = agent();
            let (snap, terms) = (Snapshot::empty(), TermIndex::default());
            let k = KeyRef {
                actor: &actor,
                pane: None,
                pty: None,
                wt: None,
            };
            let args = WatchArgs {
                board: BoardArg::Set(BoardQuery::default()),
                ..WatchArgs::default()
            };
            c.watch_arm_begin(k, &args, &snap, &terms, tx).unwrap().sid
        }))
        .await
        .expect("begin");
        let mut slices = 0;
        loop {
            slices += 1;
            let more = step(Box::new(move |c| {
                u64::from(c.watch_arm_slice(sid, watch::SLICE))
            }))
            .await
            .expect("slice");
            if more == 0 {
                break;
            }
        }
        let frames = step(Box::new(move |c| c.watch_arm_finish(sid).len() as u64))
            .await
            .expect("finish");
        (slices, usize::try_from(frames).expect("frames"))
    })
}

struct Run {
    max_hold: Duration,
    idle: Duration,
    during: Duration,
}

/// One measured arm on its own store and `Core`: `max_hold` is a running maximum of the `Core`.
fn measure() -> Run {
    let s = Scratch::new("watch-perf");
    // The agent's board subscription starts before the items, so the measured re-arm replays all.
    let (core, _clock, ids) = support::world::store_core(&s, ITEMS, EDITS, |c| {
        let (tx, rx) = mpsc::channel(watch::CHANNEL);
        drop(rx); // closed: live dispatch drops this stream at the first event
        register(c, tx);
    });
    let core = Arc::new(Mutex::new(core));
    let long = ids[0];

    let idle = p99(shows(&core, long, &AtomicBool::new(true), 200));

    let stop = Arc::new(AtomicBool::new(false));
    let reader = {
        let (core, stop) = (Arc::clone(&core), Arc::clone(&stop));
        std::thread::spawn(move || shows(&core, long, &stop, 20))
    };
    let (tx, _rx) = mpsc::channel(watch::CHANNEL);
    let t0 = Instant::now();
    let (slices, frames) = api_arm(&core, tx);
    let total = t0.elapsed();
    stop.store(true, Ordering::Release);
    let during = p99(reader.join().expect("reader"));
    let max_hold = lock(&core).watch().max_hold;

    eprintln!("board arm, {ITEMS} items: {slices} slices, {frames} replay frames, total {total:?}");
    eprintln!("arm max_hold: {max_hold:?}; item show p99: idle {idle:?}, during arm {during:?}");
    assert_eq!(frames, ITEMS + EDITS, "replay frames");
    Run {
        max_hold,
        idle,
        during,
    }
}

#[test]
#[ignore = "perf: timing budget, run in release by .github/workflows/perf.yml and cargo xtask perf"]
fn board_arm_holds_and_item_show_latency() {
    let runs = [(); 3].map(|()| measure());
    let best = |f: fn(&Run) -> Duration| runs.iter().map(f).min().expect("runs");
    let (max_hold, idle, during) = (best(|r| r.max_hold), best(|r| r.idle), best(|r| r.during));

    let cap = ceiling(Duration::from_millis(5));
    eprintln!("arm max_hold, best of 3: {max_hold:?} (ceiling {cap:?}, gate C2)");
    report("board arm max_hold (gate C2)", ms(max_hold), ms(cap), "ms");
    assert!(
        max_hold <= cap || reporting(),
        "max_hold {max_hold:?} over {cap:?}"
    );
    let cap = idle + ceiling(Duration::from_millis(5));
    eprintln!("item show p99, best of 3: idle {idle:?}, during arm {during:?} (ceiling {cap:?})");
    report(
        "item show p99 during arm (idle + 5 ms)",
        ms(during),
        ms(cap),
        "ms",
    );
    assert!(
        during <= cap || reporting(),
        "item show p99 during arm {during:?} over {cap:?}"
    );
}
