//! Heap allocations of the daemon watch rows of design "Performance and allocations" (K18, R11):
//! dispatch to N live streams (plus N doorbell keys with no stream), idle streams, the ack handler. Counted on the calling thread;
//! `Vec` growth reallocs are printed (P5 `alloc.rs` pattern).
// Test-only counting global allocator needs `unsafe impl GlobalAlloc`.
#![allow(unsafe_code)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::BodyExt as _;
use pernix_engine::Core;
use pernix_engine::model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name,
};
use pernix_engine::model::wire::{BoardQuery, EventIdent, WatchAck};
use pernix_engine::model::{Actor, AgentActor, Channel, Command, CommandKind, ItemId, Millis};
use pernix_engine::pernix_orca::Snapshot;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{self, BoardArg, KeyRef, WatchArgs};
use support::Scratch;
use tokio::sync::mpsc;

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

fn counted<R>(f: impl FnOnce() -> R) -> ((usize, usize), R) {
    let a = now();
    let r = f();
    let b = now();
    ((b.0 - a.0, b.1 - a.1), r)
}

/// Events per measured batch (under the 64-frame stream channel).
const K: usize = 16;

fn agent(n: usize) -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(&format!("term_00000000-0000-4000-8000-{n:012x}")).expect("handle"),
        agent: parse_agent_name("claude").expect("agent"),
        model: Some(parse_model_name("opus-5").expect("model")),
        foreman: false,
    })
}

/// Arms a whole-board watch for agent `n`; returns its stream id and receiver.
fn arm(core: &mut Core, n: usize) -> (u64, mpsc::Receiver<Bytes>) {
    let actor = agent(n);
    let (snap, terms) = (Snapshot::empty(), TermIndex::default());
    let (tx, rx) = mpsc::channel(watch::CHANNEL);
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
    let sid = core
        .watch_arm_begin(k, &args, &snap, &terms, tx)
        .unwrap()
        .sid;
    while core.watch_arm_slice(sid, watch::SLICE) {}
    core.watch_arm_finish(sid);
    (sid, rx)
}

fn edits(core: &mut Core, id: ItemId, from: usize, out: &mut Vec<u8>) {
    let html: Arc<str> = Arc::from("<p>x</p>");
    let mut render = move |_: &str, _| Arc::clone(&html);
    for k in from..from + K {
        let cmd = Command {
            key: parse_idem_key(&format!("w{k:06}")).expect("key"),
            kind: CommandKind::EditTitle {
                title: format!("Title {k:06}").into(),
            },
        };
        core.command(id, cmd, &Actor::Human, Channel::Ui, &mut render, out)
            .expect("edit");
    }
}

/// Allocations of `K` human edits on a board watched by `n` live streams (after warm-up).
fn dispatch_total(n: usize) -> (usize, usize) {
    let s = Scratch::new("watch-alloc");
    let (mut core, clock, ids) = support::world::store_core(&s, 3, 0, |_| {});
    let mut rx: Vec<_> = (0..n).map(|i| arm(&mut core, i + 1).1).collect();
    // As many keys with no stream (doorbell R1.1, K18): each owes every event, in a cycle the
    // warm-up opens, so the measured round owes with no allocation.
    for i in 0..n {
        drop(arm(&mut core, 1_000 + i));
    }
    let mut out = Vec::with_capacity(64 << 10);
    let drain = |rx: &mut Vec<mpsc::Receiver<Bytes>>| {
        for r in rx.iter_mut() {
            let mut got = 0;
            while r.try_recv().is_ok() {
                got += 1;
            }
            assert_eq!(got, K, "every stream gets every event");
        }
    };
    for round in 0..3 {
        edits(&mut core, ids[0], round * K, &mut out);
        clock.advance(1);
        drain(&mut rx);
    }
    let (c, ()) = counted(|| edits(&mut core, ids[0], 3 * K, &mut out));
    drain(&mut rx);
    c
}

#[test]
fn dispatch_total_is_independent_of_stream_count() {
    assert_eq!(counted(|| drop(Box::new(1u8))).0.0, 1, "counter is live");
    let rows: Vec<(usize, (usize, usize))> = [1, 8, 32]
        .into_iter()
        .map(|n| (n, dispatch_total(n)))
        .collect();
    for (n, (a, r)) in &rows {
        eprintln!(
            "watch dispatch N = {n}: {a} allocs, {r} reallocs for {K} commands (edit + dispatch)"
        );
    }
    assert!(
        rows.iter().all(|(_, c)| c.0 == rows[0].1.0),
        "dispatch allocs differ by N: {rows:?}"
    );
}

#[test]
fn idle_streams_allocate_nothing() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("runtime");
    rt.block_on(async {
        let mut bodies = Vec::new();
        let mut feeds = Vec::new();
        for _ in 0..8 {
            let (tx, rx) = mpsc::channel(watch::CHANNEL);
            let (out, body) = pernix_api::sse::channel();
            tokio::spawn(async move {
                pernix_api::sse::pump(
                    rx,
                    &out,
                    pernix_api::watch::KEEPALIVE,
                    pernix_api::sse::STALL,
                )
                .await
            });
            feeds.push(tx);
            bodies.push(body);
        }
        // Warm-up: one keepalive through every body.
        tokio::time::sleep(pernix_api::watch::KEEPALIVE + Duration::from_millis(1)).await;
        for b in &mut bodies {
            b.frame().await.expect("frame").expect("ok");
        }
        let a = now();
        for _ in 0..10 {
            tokio::time::sleep(pernix_api::watch::KEEPALIVE).await;
            for b in &mut bodies {
                let f = b.frame().await.expect("frame").expect("ok");
                assert_eq!(
                    f.into_data().expect("data"),
                    pernix_api::sse::KEEPALIVE_FRAME
                );
            }
        }
        let b = now();
        eprintln!(
            "idle watch streams, 8 x 10 paused minutes: {} allocs, {} reallocs (bound 0)",
            b.0 - a.0,
            b.1 - a.1
        );
        assert_eq!((b.0 - a.0, b.1 - a.1), (0, 0), "idle streams allocate");
        drop(feeds);
    });
}

#[test]
fn ack_handler_counts() {
    let s = Scratch::new("watch-alloc-ack");
    let (mut core, _clock, ids) = support::world::store_core(&s, 1, 0, |_| {});
    let (sid, _rx) = arm(&mut core, 1);
    let body = |n: usize, base: usize| -> Vec<u8> {
        let events: Vec<EventIdent> = (base..base + n)
            .map(|i| EventIdent {
                item: ids[0],
                key: parse_idem_key(&format!("k{i:08}")).expect("key"),
                group: 0,
            })
            .collect();
        serde_json::to_vec(&WatchAck {
            watch: sid,
            events: events.into(),
            caught_up: false,
        })
        .expect("ack json")
    };
    let actor = agent(1);
    let mut ack = |b: &[u8]| {
        let k = KeyRef {
            actor: &actor,
            pane: None,
            pty: None,
            wt: None,
        };
        let a: WatchAck<'_> = serde_json::from_slice(b).expect("decode");
        core.watch_ack(k, &a, Millis(1)).expect("ack");
    };
    // Warm-up: the item's delivered set exists.
    ack(&body(16, 0));
    let mut base = 1_000;
    for n in [16, 32, 64] {
        let b = body(n, base);
        base += n;
        let ((a, r), ()) = counted(|| ack(&b));
        let bound = 2 + n / 16;
        eprintln!("ack handler, {n} identities: {a} allocs, {r} reallocs (bound {bound})");
        assert!(a <= bound, "ack of {n}: {a} allocs over {bound}");
    }
}
