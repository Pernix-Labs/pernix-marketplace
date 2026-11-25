//! Live dispatch with board hits journaled (Q2, R5.5): allocations do not grow with the number
//! of live board streams, and the journal cost per matching event per board key.
// Test-only counting global allocator needs `unsafe impl GlobalAlloc`.
#![allow(unsafe_code)]

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bytes::Bytes;
use pernix_engine::core::RepoState;
use pernix_engine::events::{ActorKey, Audience, Meta};
use pernix_engine::roots::Root;
use pernix_engine::watch::{ArmCtx, BoardArg, CHANNEL, KeyRef, SLICE, Watch, WatchArgs};
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_model::wire::{BoardQuery, EventIdent};
use pernix_model::{Actor, AgentActor, Channel, CreateItem, ItemId, ItemType, Millis, Status};
use pernix_store::GitEnv;
use testutil::Scratch;
use tokio::sync::mpsc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: forwards to `System`; only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        // SAFETY: same contract as the caller's.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: same contract as the caller's.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        // SAFETY: same contract as the caller's.
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

const K: usize = 16;

fn agent(n: usize) -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(&format!("term_{n:04x}")).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: parse_model_name("opus-5").unwrap(),
        foreman: false,
    })
}

struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> Millis {
        Millis(1_000_000)
    }
    fn mono_ms(&self) -> u64 {
        0
    }
}

struct CountEntropy(AtomicU64);
impl Entropy for CountEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&n[..chunk.len()]);
        }
    }
}

/// A core over a scratch repo holding one item.
fn core(s: &Scratch) -> (Core, ItemId) {
    let main = s.repo("r");
    let data = s.root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let (clear, set) = s.env();
    let cfg = Config {
        data: DataDir(data),
        cap: 2,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        orca: pernix_orca::Config {
            user_data_dir: Some(s.root.join("orca")),
            orca_cli: None,
            cli_env: pernix_orca::CliEnv(Box::new([])),
            timeouts: pernix_orca::Timeouts::default(),
        },
        orca_install_dir: None,
        clock: Arc::new(FixedClock) as Arc<dyn Clock>,
        entropy: Arc::new(CountEntropy(AtomicU64::new(1))) as Arc<dyn Entropy>,
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
    };
    let root = Root {
        orca_id: "pernix".into(),
        path: main,
        folder: false,
        remote: None,
    };
    let mut core = Core::open(cfg, &[root], 7);
    if core.slots()[0].state == RepoState::NeedsLogin {
        core.bind_login("pernix", "alice", None).unwrap();
    }
    let item = CreateItem {
        ty: ItemType::OneOff,
        status: Status::Draft,
        title: "x".into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key("pernix").unwrap(),
        agent: None,
        model: None,
        effort: None,
        auto_approve: None,
        auto_merge: false,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
    };
    let mut out = Vec::new();
    let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
    let id = core
        .create(
            item,
            parse_idem_key("c1").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut render,
            &mut out,
        )
        .unwrap();
    (core, id)
}

/// `(allocs during K dispatches after warm-up, journal bytes per event)` for `n` live board streams.
fn run(n: usize) -> (usize, u64) {
    let s = Scratch::new();
    let (core, id) = core(&s);
    let index = core.index();
    let path = s.root.join("watch.jsonl");
    let mut w = Watch::load(&path, Millis(0), |_| true);
    let ctx = ArmCtx {
        index,
        boot: 7,
        now: Millis(0),
        orca: None,
        entropy: &pernix_engine::clock::OsEntropy,
    };
    let args = WatchArgs {
        board: BoardArg::Set(BoardQuery::default()),
        ..WatchArgs::default()
    };
    let mut rx: Vec<mpsc::Receiver<Bytes>> = (0..n)
        .map(|i| {
            let (tx, rx) = mpsc::channel(CHANNEL);
            let actor = agent(i + 1);
            let k = KeyRef {
                actor: &actor,
                pane: None,
                pty: None,
                wt: None,
            };
            let a = w.arm_begin(k, &args, &ctx, tx).unwrap();
            while w.arm_slice(a.sid, &ctx, &mut |_| None, SLICE) {}
            w.arm_finish(a.sid);
            rx
        })
        .collect();
    let e = index.get(index.index(id).unwrap());
    let f = Bytes::from_static(b"event: ev\ndata: {}\n\n");
    let metas: Vec<Meta> = (0..4 * K)
        .map(|i| Meta {
            id: EventIdent {
                item: id,
                key: parse_idem_key(&format!("k{i:06}")).unwrap(),
                group: 0,
            },
            actor: ActorKey::Human,
            thread: None,
            audience: Audience::All,
            at: Millis(1),
        })
        .collect();
    let drain = |rx: &mut Vec<mpsc::Receiver<Bytes>>| {
        for r in rx.iter_mut() {
            let mut got = 0;
            while r.try_recv().is_ok() {
                got += 1;
            }
            assert_eq!(got, K);
        }
    };
    for round in 0..3 {
        for m in &metas[round * K..(round + 1) * K] {
            w.dispatch(index, e, m, &f);
        }
        drain(&mut rx);
    }
    let len0 = std::fs::metadata(&path).unwrap().len();
    let a0 = ALLOCS.with(Cell::get);
    for m in &metas[3 * K..] {
        w.dispatch(index, e, m, &f);
    }
    let allocs = ALLOCS.with(Cell::get) - a0;
    let len1 = std::fs::metadata(&path).unwrap().len();
    drain(&mut rx);
    let per = (len1 - len0) / (K as u64 * n as u64);
    (allocs, per)
}

#[test]
fn board_hits_do_not_allocate_per_stream() {
    let rows: Vec<(usize, (usize, u64))> = [1, 8, 32].into_iter().map(|n| (n, run(n))).collect();
    for (n, (a, b)) in &rows {
        eprintln!(
            "board dispatch N = {n}: {a} allocs for {K} events, {b} journal bytes per event per key"
        );
    }
    assert!(rows.iter().all(|r| r.1.0 == rows[0].1.0), "{rows:?}");
}
