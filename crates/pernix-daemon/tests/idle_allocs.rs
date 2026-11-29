//! R1.9 with the real counter: `CountAlloc` is this binary's global allocator (C3), so the
//! served `idleTickAllocs` comes from `alloc_count::thread_allocs` on the `pernix-orca` thread.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use pernix_api::alloc_count::{CountAlloc, thread_allocs};
use pernix_engine::meter::Sample;
use support::Daemon;
use support::world::{human, ok, one_repo, seed_session};

#[global_allocator]
static A: CountAlloc = CountAlloc;

/// Unchanged Orca ticks over an unchanging fake runtime allocate nothing: `idleTickAllocs == 0`.
#[tokio::test(flavor = "current_thread")]
async fn unchanged_tick_serves_zero_allocs() {
    let samples = Arc::new(AtomicU64::new(0));
    let mut d = Daemon::new("idle-allocs");
    one_repo(&d, "alice", &["a1"]);
    let n = Arc::clone(&samples);
    d.meter_source = Some(Arc::new(move |mono_ms, wall| {
        n.fetch_add(1, Ordering::SeqCst);
        Sample {
            mono_ms,
            wall,
            cpu_ns: None,
            rss: Some(8 << 20),
        }
    }));
    d.meter_gap_ms = Some(0);
    d.counts_allocs = true;
    let session = seed_session(&d);
    d.start();
    let c = human(&d, &session);

    // Advances the frozen clock, wakes the Orca thread and waits for its sample (taken after its
    // step and the idle-allocs read).
    let tick = |ms: u64| {
        d.clock.advance(ms);
        let seen = samples.load(Ordering::SeqCst);
        d.running.as_ref().expect("running").wake_orca();
        for _ in 0..1000 {
            if samples.load(Ordering::SeqCst) > seen {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("orca thread did not wake");
    };
    // Past the start hold and the start reads; the last ticks find nothing due.
    for _ in 0..4 {
        tick(1_000);
    }
    tick(1);
    tick(1);
    let f = ok(&c.get("/api/system").await)["footprint"].clone();
    assert_eq!(f["idleTickAllocs"], 0, "{f}");
}

/// The C4 window counts an allocation made on its own thread during the window.
#[test]
fn window_counts_forced_allocation() {
    let n = std::thread::spawn(|| {
        let a0 = thread_allocs();
        drop(std::hint::black_box(Box::new(0u8)));
        thread_allocs() - a0
    })
    .join()
    .expect("join");
    assert_eq!(n, 1);
}
