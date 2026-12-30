//! Engine watch registry (design Testing `watch.rs`): match table, key resolve incl. churn,
//! reuse and orphan (gate C6), auto-watch (Q1), replay boundary (gate C2), merge, drain.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use pernix_engine::board::IndexBoard;
use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::events::{ActorKey, Audience, Meta};
use pernix_engine::journal::{Op, State};
use pernix_engine::orca::Published;
use pernix_engine::roots::Root;
use pernix_engine::rules::matrix::Matrix;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{self, ArmCtx, BoardArg, CHANNEL, KeyRef, SLICE, Watch, WatchArgs};
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_model_name,
    parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::wire::{BoardQuery, EventIdent, WatchAck};
use pernix_model::{
    Actor, ActorRef, AgentActor, Assignee, AssignmentStart, Channel, Command, CommandKind,
    CreateItem, EndReason, GitSha, Handle, IdemKey, ItemId, ItemType, Millis, NewPost, ReviewRound,
    StartArgs, StartAssignee, Status, ThreadId,
};
use pernix_orca::{Agent, Inbox, Message, OrcaState, Run, Sections, Snapshot, Terminal, Worker};
use pernix_store::{GitEnv, Index};
use serde_json::Value;
use testutil::Scratch;
use tokio::sync::mpsc;

const REPO: &str = "pernix";

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        0
    }
}

#[derive(Default)]
struct TestEntropy {
    script: Mutex<VecDeque<[u8; 5]>>,
    n: AtomicU64,
}
impl Entropy for TestEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.n.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x77][..chunk.len()]);
        }
        if let Some(first) = self.script.lock().unwrap().pop_front() {
            buf[..5].copy_from_slice(&first);
        }
    }
}

struct Env {
    s: Scratch,
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
}

impl Env {
    fn new() -> Env {
        Env {
            s: Scratch::new(),
            clock: Arc::new(TestClock(AtomicI64::new(1_000_000))),
            ent: Arc::new(TestEntropy::default()),
        }
    }

    fn config(&self, data: &Path) -> Config {
        std::fs::create_dir_all(data).unwrap();
        let (clear, set) = self.s.env();
        Config {
            data: DataDir(data.to_path_buf()),
            cap: 2,
            git: GitEnv {
                clear,
                set,
                remove: Vec::new(),
                credential_filter: false,
            },
            orca: pernix_orca::Config {
                user_data_dir: Some(self.s.root.join("orca")),
                orca_cli: None,
                cli_env: pernix_orca::CliEnv(Box::new([])),
                timeouts: pernix_orca::Timeouts::default(),
            },
            orca_install_dir: None,
            clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
            entropy: Arc::clone(&self.ent) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        }
    }

    fn core(&self, main: &Path, data: &str, login: &str) -> Core {
        self.core_with(main, data, login, &[])
    }

    /// `core` plus `extra` roots after the first.
    fn core_with(&self, main: &Path, data: &str, login: &str, extra: &[Root]) -> Core {
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: main.to_path_buf(),
            folder: false,
            remote: None,
        };
        let roots: Vec<Root> = std::iter::once(root).chain(extra.iter().cloned()).collect();
        let mut core = Core::open(self.config(&self.s.root.join(data)), &roots, 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, login, None).unwrap();
        }
        // First fetches run inline, as `pernix-net` would (fetch-off-core-lock).
        for (job, key) in core.first_jobs() {
            core.fold_first(&key, job.run(), self.clock.now());
        }
        assert!(core.slots()[0].repo.is_some());
        core
    }

    fn tick(&self) {
        self.clock.0.fetch_add(1_000, Ordering::Relaxed);
    }
}

fn h(s: &str) -> Handle {
    parse_handle(s).unwrap()
}

fn key(s: &str) -> IdemKey {
    parse_idem_key(s).unwrap()
}

fn agent_actor(hd: &str) -> AgentActor {
    AgentActor {
        handle: h(hd),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    }
}

fn agent(hd: &str) -> Actor {
    Actor::Agent(agent_actor(hd))
}

fn new_item(status: Status, title: &str) -> CreateItem {
    CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: None,
        status,
        title: title.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
        agent: parse_agent_name("claude").ok(),
        model: parse_model_name("opus-5.5").ok(),
        effort: None,
        auto_approve: None,
        auto_merge: None,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
    }
}

fn channel(a: &Actor) -> Channel {
    match a {
        Actor::Agent(_) => Channel::CliTerminal,
        _ => Channel::Ui,
    }
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn create_as(core: &mut Core, k: &str, status: Status, actor: &Actor) -> ItemId {
    let mut out = Vec::new();
    core.create(
        new_item(status, k),
        key(k),
        actor,
        channel(actor),
        &mut render(),
        &mut out,
    )
    .unwrap()
}

fn create(core: &mut Core, k: &str) -> ItemId {
    create_as(core, k, Status::Draft, &Actor::Human)
}

fn run(core: &mut Core, id: ItemId, k: &str, kind: CommandKind, actor: &Actor) -> bool {
    let mut out = Vec::new();
    core.command(
        id,
        Command { key: key(k), kind },
        actor,
        channel(actor),
        &mut render(),
        &mut out,
    )
    .is_ok()
}

fn title(core: &mut Core, id: ItemId, k: &str, actor: &Actor) {
    let mut out = Vec::new();
    let kind = CommandKind::EditTitle { title: k.into() };
    core.command(
        id,
        Command { key: key(k), kind },
        actor,
        channel(actor),
        &mut render(),
        &mut out,
    )
    .unwrap();
}

fn post(core: &mut Core, id: ItemId, k: &str, actor: &Actor) {
    let p = NewPost {
        body: "q".into(),
        needs_reply: false,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    };
    assert!(run(core, id, k, CommandKind::OpenThread(p), actor));
}

fn start(hd: &str) -> CommandKind {
    CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: parse_task_id("task_000000000001").unwrap(),
            worktree: "/tmp/wt".into(),
            actor: agent_actor(hd),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    })
}

fn term(handle: &str, pane: &str, pty: &str, wt: &str) -> Terminal {
    Terminal {
        handle: handle.into(),
        tab_id: "tab".into(),
        leaf_id: "leaf".into(),
        pane_key: pane.into(),
        pty_id: Some(pty.into()),
        recorded_pane_key: None,
        worktree_id: wt.into(),
        agent_identity: None,
        connected: true,
        writable: true,
        orphaned: false,
        last_output_at: None,
        incarnation: None,
    }
}

fn msg(seq: i64, kind: &str, to: &str, read: bool) -> Message {
    Message {
        id: format!("msg_{seq}").into(),
        sequence: seq,
        kind: kind.into(),
        from: Some("term_from".into()),
        to: Some(to.into()),
        run_id: None,
        subject: Some(format!("subject {seq}").into()),
        read: Some(read),
    }
}

type Pub = (Arc<Snapshot>, Arc<TermIndex>);

thread_local! {
    /// Last `orca` publish: what a request's `Published` carries into `watch_arm_begin`.
    static PUB: std::cell::RefCell<Option<Pub>> = const { std::cell::RefCell::new(None) };
}

/// Orca state as a reader publish builds it.
fn published(
    terms: Vec<Terminal>,
    rows: Vec<Message>,
    runs: Vec<Run>,
    workers: Vec<Worker>,
) -> Pub {
    let mut snap = Snapshot::empty();
    snap.terminals.rows = Arc::from(terms);
    snap.runs.rows = Arc::from(runs);
    snap.workers.rows = Arc::from(workers);
    snap.inbox.rows = Arc::new(Inbox {
        newest: rows.iter().map(|m| m.sequence).max(),
        rows: rows.into(),
    });
    let terms = Arc::new(TermIndex::build(
        &snap.terminals.rows,
        &snap.runs.rows,
        &snap.workers.rows,
    ));
    (Arc::new(snap), terms)
}

/// Orca state as a reader publish would hand it to `Core::watch_orca`.
fn orca(
    core: &mut Core,
    terms: Vec<Terminal>,
    rows: Vec<Message>,
    runs: Vec<Run>,
    workers: Vec<Worker>,
) {
    let p = published(terms, rows, runs, workers);
    core.watch_orca(&p.0, &p.1);
    PUB.with(|c| *c.borrow_mut() = Some(p));
}

fn parse(b: &Bytes) -> (String, Value) {
    let t = std::str::from_utf8(b).unwrap();
    let ev = t
        .lines()
        .find_map(|l| l.strip_prefix("event: "))
        .unwrap()
        .to_owned();
    let data = t.lines().find_map(|l| l.strip_prefix("data: ")).unwrap();
    (ev, serde_json::from_str(data).unwrap())
}

struct Stream {
    sid: u64,
    rx: mpsc::Receiver<Bytes>,
    first: Vec<(String, Value)>,
    replay: Vec<(String, Value)>,
}

impl Stream {
    fn drain(&mut self) -> Vec<(String, Value)> {
        let mut v = Vec::new();
        while let Ok(b) = self.rx.try_recv() {
            v.push(parse(&b));
        }
        v
    }
}

fn kref<'a>(actor: &'a Actor, row: Option<&'a Terminal>) -> KeyRef<'a> {
    KeyRef {
        actor,
        pane: row.map(|r| &*r.pane_key),
        pty: row.and_then(|r| r.pty_id.as_deref()),
        wt: row.map(|r| &*r.worktree_id),
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites build args inline"
)]
fn begin(core: &mut Core, actor: &Actor, row: Option<&Terminal>, a: WatchArgs) -> Stream {
    let p = PUB
        .with(|c| c.borrow().clone())
        .unwrap_or_else(|| published(vec![], vec![], vec![], vec![]));
    begin_at(core, actor, row, a, &p)
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites build args inline"
)]
fn begin_at(
    core: &mut Core,
    actor: &Actor,
    row: Option<&Terminal>,
    a: WatchArgs,
    p: &Pub,
) -> Stream {
    let (tx, rx) = mpsc::channel(CHANNEL);
    let armed = core
        .watch_arm_begin(kref(actor, row), &a, &p.0, &p.1, tx)
        .unwrap();
    Stream {
        sid: armed.sid,
        rx,
        first: armed.first.iter().map(parse).collect(),
        replay: Vec::new(),
    }
}

fn finish(core: &mut Core, s: &mut Stream) {
    s.replay = core.watch_arm_finish(s.sid).iter().map(parse).collect();
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites build args inline"
)]
fn arm(core: &mut Core, actor: &Actor, row: Option<&Terminal>, a: WatchArgs) -> Stream {
    let mut s = begin(core, actor, row, a);
    while core.watch_arm_slice(s.sid, SLICE) {}
    finish(core, &mut s);
    s
}

fn items(ids: &[ItemId]) -> WatchArgs {
    WatchArgs {
        items: ids.to_vec(),
        ..WatchArgs::default()
    }
}

fn states(frames: &[(String, Value)]) -> Vec<Value> {
    frames
        .iter()
        .filter(|f| f.0 == "state")
        .map(|f| f.1.clone())
        .collect()
}

/// `(item, key)` of every `ev` frame.
fn evs(frames: &[(String, Value)]) -> Vec<(String, String)> {
    frames
        .iter()
        .filter(|f| f.0 == "ev")
        .map(|f| {
            let id = &f.1["id"];
            (
                id["item"].as_str().unwrap().to_owned(),
                id["key"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn keys(frames: &[(String, Value)]) -> Vec<String> {
    evs(frames).into_iter().map(|e| e.1).collect()
}

fn key_items(core: &Core, w: u32) -> Vec<ItemId> {
    let mut v: Vec<ItemId> = core.watch().state().keys[&w]
        .items
        .keys()
        .copied()
        .collect();
    v.sort_unstable();
    v
}

fn key_of_handle(core: &Core, hd: &str) -> Option<u32> {
    core.watch()
        .state()
        .keys
        .iter()
        .find(|(_, k)| k.handles.contains(&h(hd)))
        .map(|(&w, _)| w)
}

/// Ack as the stream's own key (its caller is the key's agent or the human).
fn ack(core: &mut Core, sid: u64, events: &[EventIdent]) {
    let w = core.watch().key_of(sid).unwrap();
    let k = &core.watch().state().keys[&w];
    let actor = match k.handles.first() {
        Some(h) => agent(h.as_str()),
        None => Actor::Human,
    };
    let (pane, pty) = (k.pane.clone(), k.pty.clone());
    let by = KeyRef {
        actor: &actor,
        pane: pane.as_deref(),
        pty: pty.as_deref(),
        wt: None,
    };
    let now = core.cfg().clock.now();
    let a = WatchAck {
        watch: sid,
        events: events.into(),
        caught_up: false,
    };
    core.watch_ack(by, &a, now).unwrap();
}

/// Identities of the `ev` frames (for acks).
fn idents(frames: &[(String, Value)]) -> Vec<EventIdent> {
    frames
        .iter()
        .filter(|f| f.0 == "ev")
        .map(|f| {
            let id = &f.1["id"];
            EventIdent {
                item: ItemId::parse(id["item"].as_str().unwrap()).unwrap(),
                key: key(id["key"].as_str().unwrap()),
                group: u16::try_from(id["group"].as_u64().unwrap()).unwrap(),
            }
        })
        .collect()
}

// --- match table --------------------------------------------------------------------------

#[test]
fn matches_table() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let other = create(&mut core, "c2");
    let index: &Index = core.index();
    let e = index.get(index.index(id).unwrap());
    let th = ThreadId::from_raw([9; 5]);
    let q = BoardQuery {
        project: parse_project_key("proj").ok(),
        repo: None,
    };
    let start = Millis(100);
    let mut s = State::default();
    for op in [
        Op::Key {
            w: 0,
            pane: None,
            pty: None,
            h: Some(h("term_a1")),
            wt: None,
            human: false,
            at: Millis(0),
        },
        Op::Handle {
            w: 0,
            h: h("term_a2"),
            at: Millis(0),
        },
        Op::Item {
            w: 0,
            item: id,
            at: start,
        },
        Op::Key {
            w: 1,
            pane: None,
            pty: None,
            h: None,
            wt: None,
            human: true,
            at: Millis(0),
        },
        Op::Thread {
            w: 1,
            item: id,
            th,
            at: start,
        },
        Op::Key {
            w: 2,
            pane: None,
            pty: None,
            h: Some(h("term_b")),
            wt: None,
            human: false,
            at: Millis(0),
        },
        Op::Board {
            w: 2,
            q: Some(&q),
            at: start,
        },
    ] {
        s.apply(&op);
    }
    let m = |actor, thread, audience, at, k: &str| Meta {
        id: EventIdent {
            item: id,
            key: key(k),
            group: 0,
        },
        actor,
        thread,
        audience,
        at: Millis(at),
    };
    let (a, hu, b) = (&s.keys[&0], &s.keys[&1], &s.keys[&2]);
    let no = TermIndex::default();
    let all = Audience::All;
    let sys = ActorKey::System;
    // Self by every handle of the key; others and System delivered.
    assert!(!watch::matches(
        a,
        &m(ActorKey::Agent(h("term_a1")), None, all, 100, "k"),
        index,
        e,
        &no
    ));
    assert!(!watch::matches(
        a,
        &m(ActorKey::Agent(h("term_a2")), None, all, 100, "k"),
        index,
        e,
        &no
    ));
    assert!(watch::matches(
        a,
        &m(ActorKey::Agent(h("term_e")), None, all, 100, "k"),
        index,
        e,
        &no
    ));
    assert!(watch::matches(
        a,
        &m(ActorKey::Human, None, all, 100, "k"),
        index,
        e,
        &no
    ));
    assert!(watch::matches(
        a,
        &m(sys, None, all, 100, "k"),
        index,
        e,
        &no
    ));
    // Human key vs Human.
    assert!(!watch::matches(
        hu,
        &m(ActorKey::Human, Some(th), all, 100, "k"),
        index,
        e,
        &no
    ));
    assert!(watch::matches(
        hu,
        &m(sys, Some(th), all, 100, "k"),
        index,
        e,
        &no
    ));
    // Draft audience never.
    let draft = Audience::Author(ActorKey::Agent(h("term_e")));
    assert!(!watch::matches(
        a,
        &m(sys, None, draft, 100, "k"),
        index,
        e,
        &no
    ));
    // Start boundary: at == start in, before out.
    assert!(!watch::matches(
        a,
        &m(sys, None, all, 99, "k"),
        index,
        e,
        &no
    ));
    assert!(!watch::matches(
        b,
        &m(sys, None, all, 99, "k"),
        index,
        e,
        &no
    ));
    assert!(!watch::matches(
        hu,
        &m(sys, Some(th), all, 99, "k"),
        index,
        e,
        &no
    ));
    // Thread subscription: only events of that thread.
    assert!(!watch::matches(
        hu,
        &m(sys, None, all, 100, "k"),
        index,
        e,
        &no
    ));
    let th2 = ThreadId::from_raw([8; 5]);
    assert!(!watch::matches(
        hu,
        &m(sys, Some(th2), all, 100, "k"),
        index,
        e,
        &no
    ));
    // Board: entry project matches; another project does not.
    assert!(watch::matches(
        b,
        &m(sys, None, all, 100, "k"),
        index,
        e,
        &no
    ));
    let q2 = BoardQuery {
        project: parse_project_key("else").ok(),
        repo: None,
    };
    let mut s2 = s.clone();
    s2.apply(&Op::Board {
        w: 2,
        q: Some(&q2),
        at: start,
    });
    assert!(!watch::matches(
        &s2.keys[&2],
        &m(sys, None, all, 100, "k"),
        index,
        e,
        &no
    ));
    // A wait line (wait-permission R9.4): the foreman key, never the assignee key.
    let rows = ["term_a1", "term_b"].map(|t| term(t, t, t, "wt")).to_vec();
    let runs = vec![Run {
        id: "run_f0".into(),
        coordinator_handle: Some("term_b".into()),
    }];
    let fm = published(rows, vec![], runs, vec![]).1;
    let wait = m(sys, None, Audience::Foreman, 100, "wt-0000000000000001");
    assert!(watch::matches(b, &wait, index, e, &fm));
    assert!(!watch::matches(a, &wait, index, e, &fm));
    assert!(!watch::matches(b, &wait, index, e, &no));
    // Item subscription covers only its item.
    let mut on_other = m(sys, None, all, 100, "k");
    on_other.id.item = other;
    assert!(!watch::matches(a, &on_other, index, e, &no));
    // Delivered, then Complete.
    s.apply(&Op::Ack {
        w: 0,
        item: id,
        k: key("k"),
        g: 0,
    });
    assert!(!watch::matches(
        &s.keys[&0],
        &m(sys, None, all, 100, "k"),
        index,
        e,
        &no
    ));
    assert!(watch::matches(
        &s.keys[&0],
        &m(sys, None, all, 100, "k2"),
        index,
        e,
        &no
    ));
    s.apply(&Op::Done { w: 0, item: id });
    assert!(!watch::matches(
        &s.keys[&0],
        &m(sys, None, all, 100, "k2"),
        index,
        e,
        &no
    ));
}

// --- watcher key ----------------------------------------------------------------------------

#[test]
fn resolve_churn_and_reuse() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let t1 = term("term_a1", "tab1:leaf1", "pty1", "wt1");
    orca(&mut core, vec![t1.clone()], vec![], vec![], vec![]);
    let s1 = arm(
        &mut core,
        &agent("term_a1"),
        Some(&t1),
        WatchArgs::default(),
    );
    let w = core.watch().key_of(s1.sid).unwrap();

    // Orca restart: same pane key, new handle -> same key, handle set grows.
    let t2 = term("term_a2", "tab1:leaf1", "pty2", "wt1");
    let s2 = arm(
        &mut core,
        &agent("term_a2"),
        Some(&t2),
        WatchArgs::default(),
    );
    assert_eq!(core.watch().key_of(s2.sid), Some(w));
    assert_eq!(
        core.watch().state().keys[&w].handles,
        vec![h("term_a1"), h("term_a2")]
    );
    // Same pty, new pane -> same key.
    let t3 = term("term_a3", "tab9:leaf9", "pty2", "wt1");
    let s3 = arm(
        &mut core,
        &agent("term_a3"),
        Some(&t3),
        WatchArgs::default(),
    );
    assert_eq!(core.watch().key_of(s3.sid), Some(w));
    // Handle reused by another pane and pty -> new key (R2.5).
    let other = term("term_a3", "tab5:leaf5", "pty5", "wt2");
    let s4 = arm(
        &mut core,
        &agent("term_a3"),
        Some(&other),
        WatchArgs::default(),
    );
    assert_ne!(core.watch().key_of(s4.sid), Some(w));
    // Handle-only key (auto-watched assignee, no row) adopted by the arm from its terminal.
    let id = create_as(&mut core, "p1", Status::Planned, &Actor::Human);
    assert!(run(
        &mut core,
        id,
        "qa",
        CommandKind::DeclareQa { needs: true },
        &Actor::Human
    ));
    assert!(run(&mut core, id, "st", start("term_ae"), &Actor::Human));
    let auto = key_of_handle(&core, "term_ae").unwrap();
    assert!(core.watch().state().keys[&auto].pane.is_none());
    let tn = term("term_ae", "tab7:leaf7", "pty7", "wt3");
    let s5 = arm(
        &mut core,
        &agent("term_ae"),
        Some(&tn),
        WatchArgs::default(),
    );
    assert_eq!(core.watch().key_of(s5.sid), Some(auto));
    // Human key: one for every human arm.
    let a = arm(&mut core, &Actor::Human, None, WatchArgs::default());
    let b = arm(&mut core, &Actor::Human, None, WatchArgs::default());
    assert_eq!(core.watch().key_of(a.sid), core.watch().key_of(b.sid));
    // One live stream per key: the older one gets `Replaced` and is dropped.
    let mut a = a;
    assert!(!core.watch().is_live(a.sid) && core.watch().is_live(b.sid));
    assert_eq!(states(&a.drain()), vec![Value::from("replaced")]);
}

#[test]
fn orphan_resumed_once() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (i1, i2) = (create(&mut core, "c1"), create(&mut core, "c2"));
    let t1 = term("term_0d", "tab1:leaf1", "pty1", "W");
    orca(&mut core, vec![t1.clone()], vec![], vec![], vec![]);
    let s = arm(&mut core, &agent("term_0d"), Some(&t1), items(&[i1, i2]));
    let old = core.watch().key_of(s.sid).unwrap();
    drop(s);
    env.tick();

    // Still listed: another pane in W arms -> no line.
    let t2 = term("term_ae", "tab2:leaf2", "pty2", "W");
    orca(
        &mut core,
        vec![t1.clone(), t2.clone()],
        vec![],
        vec![],
        vec![],
    );
    let o = term("term_0", "tab4:leaf4", "pty4", "W");
    orca(
        &mut core,
        vec![t1.clone(), o.clone()],
        vec![],
        vec![],
        vec![],
    );
    let s = arm(&mut core, &agent("term_0"), Some(&o), WatchArgs::default());
    assert!(states(&s.first).is_empty());
    // Other worktree, old terminal gone -> no line.
    let x = term("term_e", "tab3:leaf3", "pty3", "X");
    orca(
        &mut core,
        vec![x.clone(), t2.clone()],
        vec![],
        vec![],
        vec![],
    );
    let s = arm(&mut core, &agent("term_e"), Some(&x), WatchArgs::default());
    assert!(states(&s.first).is_empty());
    // Human key -> no line.
    let s = arm(&mut core, &Actor::Human, None, WatchArgs::default());
    assert!(states(&s.first).is_empty());

    // Same worktree, old terminal gone -> `Resumed` once, subscriptions not moved.
    let s = arm(
        &mut core,
        &agent("term_ae"),
        Some(&t2),
        WatchArgs::default(),
    );
    let st = states(&s.first);
    assert_eq!(st.len(), 1, "{st:?}");
    let r = &st[0]["resumed"];
    assert_eq!(r["items"], 2);
    assert_eq!(r["threads"], 0);
    assert_eq!(r["board"], false);
    let mut sample: Vec<String> = r["sample"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    sample.sort();
    let mut want = vec![i1.to_string(), i2.to_string()];
    want.sort();
    assert_eq!(sample, want);
    assert_eq!(r["since"], 1_000_000);
    let new = core.watch().key_of(s.sid).unwrap();
    assert!(core.watch().state().keys[&new].items.is_empty());
    assert!(core.watch().state().keys[&old].orphaned);
    // Re-arm -> none; another new key in W -> none (predecessor reported; the new key has no subs).
    let s = arm(
        &mut core,
        &agent("term_ae"),
        Some(&t2),
        WatchArgs::default(),
    );
    assert!(states(&s.first).is_empty());
    let t3 = term("term_3", "tab6:leaf6", "pty6", "W");
    orca(&mut core, vec![t3.clone()], vec![], vec![], vec![]);
    let s = arm(&mut core, &agent("term_3"), Some(&t3), WatchArgs::default());
    assert!(states(&s.first).is_empty());
    drop(s);
    // Daemon restart -> still none.
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    let t4 = term("term_4", "tab8:leaf8", "pty8", "W");
    orca(&mut core, vec![t4.clone()], vec![], vec![], vec![]);
    let s = arm(&mut core, &agent("term_4"), Some(&t4), WatchArgs::default());
    assert!(states(&s.first).is_empty());
}

#[test]
fn arm_uses_request_publish() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let i1 = create(&mut core, "c1");
    let t1 = term("term_0d", "tab1:leaf1", "pty1", "W");
    orca(&mut core, vec![t1.clone()], vec![], vec![], vec![]);
    let s = arm(&mut core, &agent("term_0d"), Some(&t1), items(&[i1]));
    let old = core.watch().key_of(s.sid).unwrap();
    drop(s);
    env.tick();
    // Cached Orca state is empty (daemon start); the request's publish lists t1 and a new t2.
    orca(&mut core, vec![], vec![], vec![], vec![]);
    let t2 = term("term_ae", "tab2:leaf2", "pty2", "W");
    let fresh = published(
        vec![t1, t2.clone()],
        vec![msg(1, "status", "term_ae", false)],
        vec![],
        vec![],
    );
    let mut s = begin_at(
        &mut core,
        &agent("term_ae"),
        Some(&t2),
        WatchArgs::default(),
        &fresh,
    );
    while core.watch_arm_slice(s.sid, SLICE) {}
    finish(&mut core, &mut s);
    assert!(states(&s.first).is_empty(), "{:?}", s.first);
    assert!(!core.watch().state().keys[&old].orphaned);
}

// --- auto-watch ------------------------------------------------------------------------------

#[test]
fn auto_watch_rules() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    // Human actors subscribe nobody.
    let id = create(&mut core, "c1");
    title(&mut core, id, "t1", &Actor::Human);
    assert!(core.watch().state().keys.is_empty());
    // Agent create and agent command subscribe the actor.
    let bot = agent("term_b0");
    let mine = create_as(&mut core, "c2", Status::Draft, &bot);
    let w = key_of_handle(&core, "term_b0").unwrap();
    assert_eq!(key_items(&core, w), vec![mine]);
    post(&mut core, id, "t2", &bot);
    let mut want = vec![id, mine];
    want.sort_unstable();
    assert_eq!(key_items(&core, w), want);
    // A rejected command adds nothing.
    let other = create(&mut core, "c3");
    assert!(!run(
        &mut core,
        other,
        "bad",
        start("term_b0"),
        &agent("term_dead")
    ));
    assert!(key_of_handle(&core, "term_dead").is_none());
    assert!(!key_items(&core, w).contains(&other));
    // Assignment (human actor) subscribes the assignee.
    let p = create_as(&mut core, "c4", Status::Planned, &Actor::Human);
    assert!(run(
        &mut core,
        p,
        "qa",
        CommandKind::DeclareQa { needs: true },
        &Actor::Human
    ));
    assert!(run(&mut core, p, "st", start("term_de"), &Actor::Human));
    let dev = key_of_handle(&core, "term_de").unwrap();
    assert_eq!(key_items(&core, dev), vec![p]);
    // Replay of a known key adds nothing new and keeps the start.
    let at = core.watch().state().keys[&dev].items[&p];
    env.tick();
    assert!(run(&mut core, p, "st", start("term_de"), &Actor::Human));
    assert_eq!(core.watch().state().keys[&dev].items[&p], at);
    // Watch state reloads unchanged (R3.10).
    let before = core.watch().state().clone();
    drop(core);
    let core = env.core(&main, "data", "alice");
    let mut after = core.watch().state().clone();
    for k in after.keys.values_mut() {
        k.reset = false;
    }
    assert_eq!(after, before);
}

/// Q1 b: a post or changes-requested subscribes the assignee, the open reviewer and QA agents.
#[test]
fn auto_watch_q1_targets() {
    let s = Scratch::new();
    let path = s.root.join("watch.jsonl");
    let mut w = Watch::load(&path, Millis(0), |_| true);
    let index = Index::default();
    let matrix = Matrix::placeholder();
    let board = IndexBoard {
        index: &index,
        matrix: &matrix,
        ci: &pernix_engine::ci::Recorder::default(),
        in_progress: 0,
        auto_merge_default: false,
        auto_approve_default: true,
        roles: Default::default(),
    };
    let ent = |seed: u8| -> [u8; 5 * 64] { std::array::from_fn(|i| seed ^ (i as u8)) };
    let (e1, e2, e3) = (ent(1), ent(2), ent(3));
    let ctx = |entropy| pernix_rules::Ctx {
        now: Millis(10),
        entropy,
        board: &board,
        cap: 2,
        channel: Channel::Ui,
    };
    let mut item = pernix_rules::create(
        new_item(Status::Draft, "q1"),
        key("c1"),
        &Actor::Human,
        &ctx(&e1),
    )
    .unwrap();
    let ix = |item: &mut pernix_model::Item, hd: &str| {
        item.actors.push(agent_actor(hd));
        u16::try_from(item.actors.len() - 1).unwrap()
    };
    let (asg, rev, done_rev, author, reviewer, runner) = (
        ix(&mut item, "term_a5"),
        ix(&mut item, "term_ee"),
        ix(&mut item, "term_d0"),
        ix(&mut item, "term_ac"),
        ix(&mut item, "term_c5"),
        ix(&mut item, "term_e1"),
    );
    item.assignee = Assignee::Agent(asg);
    // A closed round: its reviewer is not subscribed (open round only).
    item.review.rounds.push(ReviewRound {
        n: 0,
        from: None,
        to: GitSha::parse(&"b".repeat(40)).unwrap(),
        report: None,
        reviewer: Some(ActorRef::Agent(done_rev)),
        verdict: Some(pernix_model::Verdict::Pass),
        findings: None,
    });
    item.review.rounds.push(ReviewRound {
        n: 1,
        from: None,
        to: GitSha::parse(&"a".repeat(40)).unwrap(),
        report: None,
        reviewer: Some(ActorRef::Agent(rev)),
        verdict: None,
        findings: None,
    });
    item.status = Status::Qa;
    item.qa.case_author = Some(ActorRef::Agent(author));
    item.qa.case_review = Some((ActorRef::Agent(reviewer), pernix_model::Verdict::Pass));
    let _ = runner;
    // Title change: no Q1 trigger.
    let before = item.history.len();
    pernix_rules::apply(
        &mut item,
        Command {
            key: key("t1"),
            kind: CommandKind::EditTitle { title: "x".into() },
        },
        &Actor::Human,
        &ctx(&e2),
    )
    .unwrap();
    w.auto(&item, before, &Actor::Human, Millis(10));
    assert!(w.state().keys.is_empty());
    // Post: every target.
    let before = item.history.len();
    pernix_rules::apply(
        &mut item,
        Command {
            key: key("p1"),
            kind: CommandKind::OpenThread(NewPost {
                body: "q".into(),
                needs_reply: false,
                images: Box::new([]),
                cites: Box::new([]),
                title: None,
            }),
        },
        &Actor::Human,
        &ctx(&e3),
    )
    .unwrap();
    w.auto(&item, before, &Actor::Human, Millis(10));
    let mut got: Vec<String> = w
        .state()
        .keys
        .values()
        .filter(|k| k.items.contains_key(&item.id))
        .flat_map(|k| k.handles.iter().map(|h| h.as_str().to_owned()))
        .collect();
    got.sort();
    assert_eq!(got, ["term_a5", "term_ac", "term_c5", "term_ee"]);
}

// --- replay boundary (gate C2) ----------------------------------------------------------------

/// Two subscribed items with one undelivered event each, sorted `(lo, hi)`; the agent stream
/// is dropped so the next arm replays.
fn replay_setup(env: &Env, core: &mut Core) -> (ItemId, ItemId) {
    let a = create(core, "c1");
    let b = create(core, "c2");
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    let s = arm(core, &agent("term_fa"), None, items(&[lo, hi]));
    assert_eq!(
        keys(&s.replay),
        ["c1", "c2"],
        "created at the start: delivered"
    );
    ack(core, s.sid, &idents(&s.replay));
    drop(s);
    env.tick();
    title(core, lo, "e1", &Actor::Human);
    title(core, hi, "e2", &Actor::Human);
    (lo, hi)
}

#[test]
fn replay_boundary_each_once() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (lo, hi) = replay_setup(&env, &mut core);
    let mut s = begin(&mut core, &agent("term_fa"), None, WatchArgs::default());
    // Zero budget: one item per slice. `lo` is loaded, `hi` still in `todo`.
    assert!(core.watch_arm_slice(s.sid, Duration::ZERO));
    env.tick();
    title(&mut core, hi, "e3", &Actor::Human); // in todo: found by its slice
    title(&mut core, lo, "e4", &Actor::Human); // loaded: held
    // Auto-watched during replay (assignment of the watcher): held.
    let n = create_as(&mut core, "c3", Status::Planned, &Actor::Human);
    assert!(run(
        &mut core,
        n,
        "qa",
        CommandKind::DeclareQa { needs: true },
        &Actor::Human
    ));
    assert!(run(&mut core, n, "st", start("term_fa"), &Actor::Human));
    assert!(s.drain().is_empty(), "nothing live before finish");
    assert!(!core.watch_arm_slice(s.sid, Duration::ZERO));
    finish(&mut core, &mut s);
    let got = evs(&s.replay);
    let k: Vec<&str> = got.iter().map(|e| e.1.as_str()).collect();
    assert_eq!(&k[..3], ["e1", "e2", "e3"], "{got:?}");
    assert_eq!(k[3], "e4");
    assert!(k[4..].iter().all(|k| *k == "st") && k.len() > 4, "{got:?}");
    assert!(got[4..].iter().all(|e| e.0 == n.to_string()));
    let ids = idents(&s.replay);
    let mut uniq: Vec<_> = ids
        .iter()
        .map(|i| (i.item, i.key.as_str().to_owned(), i.group))
        .collect();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), ids.len(), "each identity once");
    // Streaming now: a live event goes to the channel once.
    title(&mut core, hi, "e5", &Actor::Human);
    assert_eq!(keys(&s.drain()), ["e5"]);
    // Acked identities never replay; un-acked do.
    let mut all = s.replay.clone();
    all.retain(|f| f.0 == "ev" && f.1["id"]["key"] != "e2");
    ack(&mut core, s.sid, &idents(&all));
    drop(s);
    let s = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    // `c3` (create of `n`) and `qa` (its QA declaration) share their ms with the auto-watch
    // start (`start <= at`), never sent live.
    assert_eq!(keys(&s.replay), ["e2", "e5", "c3", "qa"]);
}

#[test]
fn ack_between_slices_drops_frame() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (lo, _) = replay_setup(&env, &mut core);
    let mut s = begin(&mut core, &agent("term_fa"), None, WatchArgs::default());
    assert!(core.watch_arm_slice(s.sid, Duration::ZERO));
    // The collected `e1` (loaded with `lo`) is acked, e.g. by the replaced stream, before finish.
    let e1 = EventIdent {
        item: lo,
        key: key("e1"),
        group: 0,
    };
    ack(&mut core, s.sid, &[e1]);
    assert!(!core.watch_arm_slice(s.sid, Duration::ZERO));
    finish(&mut core, &mut s);
    assert_eq!(keys(&s.replay), ["e2"]);
}

/// R5.4: the same identity published twice (two clones of one repo) reaches a stream once.
#[test]
fn identity_once_across_clones() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let mut w = Watch::load(&env.s.root.join("w.jsonl"), Millis(0), |_| true);
    let index = core.index();
    let ctx = ArmCtx {
        index,
        boot: 7,
        now: Millis(0),
        orca: None,
        entropy: &pernix_engine::clock::OsEntropy,
    };
    let (tx, mut rx) = mpsc::channel(CHANNEL);
    let armed = w
        .arm_begin(kref(&agent("term_fa"), None), &items(&[id]), &ctx, tx)
        .unwrap();
    while w.arm_slice(
        armed.sid,
        &ctx,
        &mut |id| Err(CoreError::NotFound(id)),
        SLICE,
    ) {}
    assert!(w.arm_finish(armed.sid).is_empty());
    let e = index.get(index.index(id).unwrap());
    let m = Meta {
        id: EventIdent {
            item: id,
            key: key("k1"),
            group: 0,
        },
        actor: ActorKey::Human,
        thread: None,
        audience: Audience::All,
        at: Millis(5),
    };
    let f = Bytes::from_static(b"event: ev\ndata: {}\n\n");
    w.dispatch(index, e, &m, &f);
    w.dispatch(index, e, &m, &f);
    assert!(rx.try_recv().is_ok());
    assert!(rx.try_recv().is_err());
}

#[test]
fn merge_arrived_events_delivered() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let mut a = env.core(&ma, "data-a", "alice");
    let mut b = env.core(&mb, "data-b", "bob");
    assert!(a.set_push(REPO, true).unwrap());
    let id = create(&mut a, "c1");
    let sync = |a: &mut Core, b: &mut Core| {
        env.tick();
        let now = env.clock.now();
        a.commit_due(now, true);
        if let Some((job, k)) = a.push_job(0) {
            a.fold_push(&k, job.run(), now);
        }
        let (job, k) = b.fetch_job(0).unwrap();
        b.fold_fetch(&k, job.run(), now);
    };
    sync(&mut a, &mut b);
    let mut s = arm(&mut b, &agent("term_fa"), None, items(&[id]));
    env.tick();
    title(&mut a, id, "m1", &Actor::Human);
    sync(&mut a, &mut b);
    assert_eq!(keys(&s.drain()), ["m1"]);
    sync(&mut a, &mut b);
    assert!(s.drain().is_empty());
}

#[test]
fn stalled_stream_dropped() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let s = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    for n in 0..=CHANNEL {
        title(&mut core, id, &format!("t{n}"), &Actor::Human);
    }
    assert!(
        !core.watch().is_live(s.sid),
        "full channel drops the stream"
    );
}

#[test]
fn closed_receiver_dropped_during_replay() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (i1, i2) = (create(&mut core, "c1"), create(&mut core, "c2"));
    // Item loaded, receiver gone: the next matching event drops the stream, no `held` growth.
    let s = begin(&mut core, &agent("term_fa"), None, items(&[i1]));
    while core.watch_arm_slice(s.sid, SLICE) {}
    let sid = s.sid;
    drop(s);
    title(&mut core, i1, "t1", &Actor::Human);
    assert!(!core.watch().is_live(sid));
    // Receiver gone before a slice: slice and finish stop.
    let s = begin(&mut core, &agent("term_fb"), None, items(&[i1, i2]));
    let sid = s.sid;
    drop(s);
    assert!(!core.watch_arm_slice(sid, Duration::ZERO));
    assert!(core.watch_arm_finish(sid).is_empty());
    assert!(!core.watch().is_live(sid));
}

// --- drain (doorbell R5.3) -----------------------------------------------------------------

/// A drain ends its replay with one `caught-up` frame, sends nothing after it (a later event
/// stays undelivered), and its sid still takes acks.
#[test]
fn drain_marker_last_frame() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (lo, hi) = replay_setup(&env, &mut core);
    let drain = WatchArgs {
        drain: true,
        ..WatchArgs::default()
    };
    let mut s = begin(&mut core, &agent("term_fa"), None, drain.clone());
    assert!(core.watch_arm_slice(s.sid, Duration::ZERO));
    env.tick();
    title(&mut core, lo, "e3", &Actor::Human); // held during the replay
    while core.watch_arm_slice(s.sid, SLICE) {}
    finish(&mut core, &mut s);
    assert_eq!(keys(&s.replay), ["e1", "e2", "e3"]);
    assert_eq!(
        s.replay.last().unwrap(),
        &("state".to_owned(), Value::from("caught-up"))
    );
    assert_eq!(states(&s.replay).len(), 1);
    assert!(!core.watch().is_live(s.sid), "drain left the live set");
    env.tick();
    title(&mut core, hi, "e4", &Actor::Human);
    assert!(s.drain().is_empty(), "nothing after the marker");
    assert!(s.rx.is_closed(), "sender dropped: the body ends");
    ack(&mut core, s.sid, &idents(&s.replay));
    // The next drain replays only what came after the marker.
    let s = arm(&mut core, &agent("term_fa"), None, drain);
    assert_eq!(keys(&s.replay), ["e4"]);
    assert_eq!(states(&s.replay), vec![Value::from("caught-up")]);
}

// --- review round 1 fixes -------------------------------------------------------------------

fn root(main: &Path) -> Root {
    Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: main.to_path_buf(),
        folder: false,
        remote: None,
    }
}

fn abandon(core: &mut Core, id: ItemId, k: &str) {
    let kind = CommandKind::Move(pernix_model::MoveArgs {
        to: Status::Abandoned,
        reason: Some("x".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    let mut out = Vec::new();
    let c = Command { key: key(k), kind };
    core.command(id, c, &Actor::Human, Channel::Ui, &mut render(), &mut out)
        .unwrap();
}

/// F7 (R5.4): a merge that adds history to a `Complete` terminal item delivers the new event.
#[test]
fn merge_into_complete_item_delivered() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let mut a = env.core(&ma, "data-a", "alice");
    let mut b = env.core(&mb, "data-b", "alice"); // second clone of the owner
    assert!(a.set_push(REPO, true).unwrap());
    assert!(b.set_push(REPO, true).unwrap());
    let id = create(&mut a, "c1");
    let sync = |from: &mut Core, to: &mut Core| {
        env.tick();
        let now = env.clock.now();
        from.commit_due(now, true);
        if let Some((job, k)) = from.push_job(0) {
            from.fold_push(&k, job.run(), now);
        }
        let (job, k) = to.fetch_job(0).unwrap();
        to.fold_fetch(&k, job.run(), now);
    };
    sync(&mut a, &mut b);
    let s = arm(&mut a, &agent("term_fa"), None, items(&[id]));
    ack(&mut a, s.sid, &idents(&s.replay));
    drop(s);
    // Both clones seal concurrently; B's later write wins the merge (store D4) and brings
    // B's post and seal into A's terminal item.
    env.tick();
    abandon(&mut a, id, "ab");
    env.tick();
    post(&mut b, id, "p1", &Actor::Human);
    abandon(&mut b, id, "zz");
    let s = arm(&mut a, &agent("term_fa"), None, WatchArgs::default());
    let k = keys(&s.replay);
    assert!(!k.is_empty() && k.iter().all(|k| k == "ab"), "{k:?}");
    ack(&mut a, s.sid, &idents(&s.replay));
    drop(s);
    // Nothing left to collect on the terminal item: `Complete`.
    let mut s = arm(&mut a, &agent("term_fa"), None, WatchArgs::default());
    assert!(s.replay.is_empty());
    let w = core_key(&a, s.sid);
    assert!(matches!(
        a.watch().state().keys[&w].delivered.get(&id),
        Some(pernix_engine::journal::Delivered::Complete)
    ));
    sync(&mut b, &mut a);
    let got = s.drain();
    let k = keys(&got);
    assert_eq!(
        k.first().map(String::as_str),
        Some("p1"),
        "merged event delivered live"
    );
    assert!(k[1..].iter().all(|k| k == "zz"), "{k:?}");
    ack(&mut a, s.sid, &idents(&got));
    drop(s);
    let s = arm(&mut a, &agent("term_fa"), None, WatchArgs::default());
    assert!(
        s.replay.is_empty(),
        "delivered once, old ones stay delivered"
    );
}

fn core_key(core: &Core, sid: u64) -> u32 {
    core.watch().key_of(sid).unwrap()
}

/// F8 (R2.4): a replaced stream with a full channel still gets `Replaced`.
#[test]
fn replaced_reaches_full_channel() {
    const FRAMES: usize = 64;
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let mut a = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    for n in 0..FRAMES {
        title(&mut core, id, &format!("t{n}"), &Actor::Human);
    }
    assert!(core.watch().is_live(a.sid), "64 frames fit");
    let _b = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    let got = a.drain();
    assert_eq!(keys(&got).len(), FRAMES);
    assert_eq!(states(&got), vec![Value::from("replaced")]);
}

/// F19 (R5.1): replay output is ordered by event time across collected and held frames.
#[test]
fn replay_sorted_across_held() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (lo, hi) = replay_setup(&env, &mut core);
    let mut s = begin(&mut core, &agent("term_fa"), None, WatchArgs::default());
    assert!(core.watch_arm_slice(s.sid, Duration::ZERO));
    env.tick();
    title(&mut core, lo, "e4", &Actor::Human); // loaded: held
    env.tick();
    title(&mut core, hi, "e3", &Actor::Human); // in todo: collected
    assert!(!core.watch_arm_slice(s.sid, Duration::ZERO));
    finish(&mut core, &mut s);
    assert_eq!(keys(&s.replay), ["e1", "e2", "e4", "e3"]);
    let at: Vec<i64> = s
        .replay
        .iter()
        .filter(|f| f.0 == "ev")
        .map(|f| f.1["at"].as_i64().unwrap())
        .collect();
    assert!(at.windows(2).all(|p| p[0] <= p[1]), "{at:?}");
}

/// F2: delivered records survive a start where the item's repo slot is not open.
#[test]
fn unopened_slot_keeps_delivered() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    env.tick();
    title(&mut core, id, "e1", &Actor::Human);
    let s = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    assert_eq!(keys(&s.replay), ["e1"]);
    ack(&mut core, s.sid, &idents(&s.replay));
    drop(s);
    drop(core);
    // Start with no repo open (empty roots), then the slot opens.
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[], 7);
    core.set_roots(&[root(&main)]);
    assert!(core.slots()[0].repo.is_some());
    let s = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    assert!(s.replay.is_empty(), "{:?}", keys(&s.replay));
}

fn board(project: &str) -> WatchArgs {
    WatchArgs {
        board: BoardArg::Set(BoardQuery {
            project: Some(parse_project_key(project).unwrap()),
            repo: None,
        }),
        ..WatchArgs::default()
    }
}

/// F6 (R3.5): a board key replays what matched at event time, once.
#[test]
fn board_matches_at_event_time() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let x = create(&mut core, "c1");
    env.tick();
    let s = arm(&mut core, &agent("term_fa"), None, board("proj"));
    ack(&mut core, s.sid, &idents(&s.replay));
    drop(s);
    env.tick();
    title(&mut core, x, "e1", &Actor::Human); // offline, matches `proj`
    // X leaves the filter: the key now watches another project.
    let s = arm(&mut core, &agent("term_fa"), None, board("other"));
    assert_eq!(keys(&s.replay), ["e1"]);
    ack(&mut core, s.sid, &idents(&s.replay));
    drop(s);
    let s = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    assert!(s.replay.is_empty(), "delivered once");
    drop(s);
    // Y joins the filter after old events: those are not replayed.
    let mut y = new_item(Status::Draft, "y");
    y.project = parse_project_key("late").unwrap();
    let mut out = Vec::new();
    let y = core
        .create(
            y,
            key("cy"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    env.tick();
    title(&mut core, y, "old", &Actor::Human);
    env.tick();
    let mut s = arm(&mut core, &agent("term_fa"), None, board("late"));
    assert!(s.replay.is_empty(), "{:?}", keys(&s.replay));
    env.tick();
    title(&mut core, y, "new", &Actor::Human);
    assert_eq!(keys(&s.drain()), ["new"], "live ones still match");
}

/// F13: a handle seen on another pane is closed for the old key: no self-exclusion.
#[test]
fn moved_handle_closed_for_old_key() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let t1 = term("term_b1", "tab1:leaf1", "pty1", "W");
    orca(&mut core, vec![t1.clone()], vec![], vec![], vec![]);
    let mut s = arm(&mut core, &agent("term_b1"), Some(&t1), items(&[id]));
    let w = core_key(&core, s.sid);
    s.drain();
    // Orca restart: the handle now names a terminal on another pane.
    env.tick();
    let moved = term("term_b1", "tab2:leaf2", "pty2", "W");
    orca(
        &mut core,
        vec![moved],
        vec![msg(1, "status", "term_b1", false)],
        vec![],
        vec![],
    );
    assert!(
        !core.watch().state().keys[&w]
            .handles
            .contains(&h("term_b1"))
    );
    env.tick();
    post(&mut core, id, "e1", &agent("term_b1"));
    let got = s.drain();
    assert_eq!(keys(&got), ["e1"], "event by the new owner is not self");
}

/// F10 (R5.9): an unreadable journal is moved aside and the next arm says `StateReset`.
#[cfg(unix)]
#[test]
fn unreadable_journal_resets() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new();
    let path = s.root.join("watch.jsonl");
    std::fs::write(&path, "{}\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        return; // running as root: nothing is unreadable
    }
    let mut w = Watch::load(&path, Millis(5), |_| true);
    let index = Index::default();
    let ctx = ArmCtx {
        index: &index,
        boot: 7,
        now: Millis(5),
        orca: None,
        entropy: &pernix_engine::clock::OsEntropy,
    };
    let (tx, _rx) = mpsc::channel(CHANNEL);
    let armed = w
        .arm_begin(
            kref(&agent("term_fa"), None),
            &WatchArgs::default(),
            &ctx,
            tx,
        )
        .unwrap();
    let first: Vec<_> = armed.first.iter().map(parse).collect();
    assert_eq!(states(&first), vec![Value::from("state-reset")]);
    assert!(s.root.join("watch.jsonl.bad-5").exists(), "moved aside");
    assert_eq!(
        w.journal_damage().map(|d| (d.at, d.bytes)),
        Some((Millis(5), 3))
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("\"op\":\"key\""),
        "new journal written: {text}"
    );
}

/// F14: stream ids are random; an ack counts only from the stream's own watcher key, which
/// resolves by pane key first (a new handle on the same pane is the same key).
#[test]
fn ack_only_from_own_key() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let ta = term("term_a1", "tab1:leaf1", "pty1", "W");
    let tb = term("term_b2", "tab2:leaf2", "pty2", "W");
    orca(
        &mut core,
        vec![ta.clone(), tb.clone()],
        vec![],
        vec![],
        vec![],
    );
    env.tick();
    let a = arm(&mut core, &agent("term_a1"), Some(&ta), items(&[id]));
    let b = arm(&mut core, &agent("term_b2"), Some(&tb), items(&[id]));
    assert!(b.sid.abs_diff(a.sid) > 1 << 20, "not sequential");
    env.tick();
    title(&mut core, id, "e1", &Actor::Human);
    let ids = vec![EventIdent {
        item: id,
        key: key("e1"),
        group: 0,
    }];
    let wa = WatchAck {
        watch: a.sid,
        events: ids.as_slice().into(),
        caught_up: false,
    };
    let actor_b = agent("term_b2");
    let by_b = kref(&actor_b, Some(&tb));
    assert!(matches!(
        core.watch_ack(by_b, &wa, env.clock.now()),
        Err(pernix_engine::core::CoreError::NoWatch)
    ));
    // Orca restart: new handle, same pane key -> still A's key.
    let ta2 = term("term_a3", "tab1:leaf1", "pty9", "W");
    core.watch_ack(kref(&agent("term_a3"), Some(&ta2)), &wa, env.clock.now())
        .unwrap();
    drop((a, b));
    let a = arm(
        &mut core,
        &agent("term_a1"),
        Some(&ta),
        WatchArgs::default(),
    );
    let b = arm(
        &mut core,
        &agent("term_b2"),
        Some(&tb),
        WatchArgs::default(),
    );
    assert!(a.replay.is_empty(), "acked by its own key");
    assert_eq!(
        keys(&b.replay),
        ["e1"],
        "B's ack refused, so B still gets it"
    );
}

/// F16: a key with a live stream survives compaction past the key TTL, `used` refreshed.
#[test]
fn live_key_kept_at_compaction() {
    let s = Scratch::new();
    let mut w = Watch::load(&s.root.join("watch.jsonl"), Millis(0), |_| true);
    let index = Index::default();
    let ctx = ArmCtx {
        index: &index,
        boot: 7,
        now: Millis(0),
        orca: None,
        entropy: &pernix_engine::clock::OsEntropy,
    };
    let (tx, _rx) = mpsc::channel(CHANNEL);
    let live = w
        .arm_begin(
            kref(&agent("term_fa"), None),
            &WatchArgs::default(),
            &ctx,
            tx,
        )
        .unwrap();
    let (tx, rx) = mpsc::channel(CHANNEL);
    let gone = w
        .arm_begin(
            kref(&agent("term_fb"), None),
            &WatchArgs::default(),
            &ctx,
            tx,
        )
        .unwrap();
    drop(rx);
    let (lw, gw) = (w.key_of(live.sid).unwrap(), w.key_of(gone.sid).unwrap());
    assert!(
        w.arm_slice(
            gone.sid,
            &ctx,
            &mut |id| Err(CoreError::NotFound(id)),
            SLICE
        ) || !w.is_live(gone.sid)
    );
    let later = Millis(pernix_engine::journal::KEY_TTL.0 + 1);
    w.compact_now(later, |_| true);
    assert_eq!(w.state().keys[&lw].used, Some(later));
    assert!(!w.state().keys.contains_key(&gw), "no stream: dropped");
}

/// F18: replay of one 5000-event item gives the per-event identities in a linear pass.
#[test]
fn long_item_replay_linear() {
    #[cfg(not(debug_assertions))]
    use pernix_store::testing::{ms, report, reporting};
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let mut run = 0;
    let mut replay = |n: i64| {
        let index = Index::default();
        let matrix = Matrix::placeholder();
        let board = IndexBoard {
            index: &index,
            matrix: &matrix,
            ci: &pernix_engine::ci::Recorder::default(),
            in_progress: 0,
            auto_merge_default: false,
            auto_approve_default: true,
            roles: Default::default(),
        };
        let e: [u8; 5 * 64] = std::array::from_fn(|i| i as u8);
        let ctx = pernix_rules::Ctx {
            now: Millis(10),
            entropy: &e,
            board: &board,
            cap: 2,
            channel: Channel::Ui,
        };
        let mut item =
            pernix_rules::create(new_item(Status::Draft, "x"), key("c1"), &Actor::Human, &ctx)
                .unwrap();
        item.id = id;
        let op = item.history.as_slice()[0].op.clone();
        for n in 0..n {
            let k = key(&format!("k{}", n % 7));
            item.history.append(
                Millis(20 + n),
                ActorRef::Human,
                Channel::Ui,
                k,
                0,
                op.clone(),
            );
        }
        run += 1;
        let path = env.s.root.join(format!("w{run}.jsonl"));
        let mut w = Watch::load(&path, Millis(0), |_| true);
        let ictx = ArmCtx {
            index: core.index(),
            boot: 7,
            now: Millis(0),
            orca: None,
            entropy: &pernix_engine::clock::OsEntropy,
        };
        let (tx, _rx) = mpsc::channel(CHANNEL);
        let armed = w
            .arm_begin(kref(&agent("term_fa"), None), &items(&[id]), &ictx, tx)
            .unwrap();
        w.max_hold = Duration::ZERO;
        assert!(!w.arm_slice(armed.sid, &ictx, &mut |_| Ok(item.clone()), SLICE));
        let got: Vec<_> = w.arm_finish(armed.sid).iter().map(parse).collect();
        (w.max_hold, item, got)
    };
    let (hold, item, got) = replay(5000);
    let want: Vec<(String, u16)> = (0..item.history.len())
        .map(|ix| {
            let k = item.history.as_slice()[ix].key.as_str().to_owned();
            (k, pernix_engine::events::group(&item, ix))
        })
        .collect();
    let have: Vec<(String, u16)> = idents(&got)
        .into_iter()
        .map(|i| (i.key.as_str().to_owned(), i.group))
        .collect();
    assert_eq!(have, want, "identities unchanged");
    // Gate C2. Measured: linear 3.3 ms release; per-event rescan 18 ms.
    #[cfg(not(debug_assertions))]
    {
        let max = Duration::from_millis(5);
        report(
            "watch replay max hold, 5000 events (gate C2)",
            ms(hold),
            ms(max),
            "ms",
        );
        assert!(hold <= max || reporting(), "{hold:?}");
    }
    #[cfg(debug_assertions)]
    let _ = hold;
    // Shape check: 4x the events costs ~4x linear, ~10x with the per-event rescan. Best of 3
    // per size drops scheduler noise. Release only, like the hold check: debug timing on shared
    // runners is noise (7.1x on Windows CI); perf.yml and `cargo xtask perf` run it in release.
    #[cfg(not(debug_assertions))]
    {
        let mut best = |n| (0..3).map(|_| replay(n).0).min().unwrap();
        let (small, large) = (best(2500), best(10000));
        report(
            "watch replay 4x events, time ratio (best of 3)",
            large.as_secs_f64() / small.as_secs_f64(),
            7.0,
            "x",
        );
        assert!(
            large < small * 7 || reporting(),
            "4x events took {:.1}x: {small:?} -> {large:?}",
            large.as_secs_f64() / small.as_secs_f64()
        );
    }
}

/// Q2, R5.5: a board event delivered live but never acked replays once after the stream drops,
/// even when the item left the filter (`restart`: with a daemon restart in between).
fn board_unacked_replays(restart: bool) {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let x = create(&mut core, "c1");
    env.tick();
    let mut s = arm(&mut core, &agent("term_fa"), None, board("proj"));
    ack(&mut core, s.sid, &idents(&s.replay));
    env.tick();
    title(&mut core, x, "e1", &Actor::Human);
    assert_eq!(keys(&s.drain()), ["e1"], "delivered live");
    drop(s);
    if restart {
        drop(core);
        core = env.core(&main, "data", "alice");
    }
    let s = arm(&mut core, &agent("term_fa"), None, board("other"));
    assert_eq!(keys(&s.replay), ["e1"], "un-acked: delivered again");
    ack(&mut core, s.sid, &idents(&s.replay));
    drop(s);
    let s = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    assert!(s.replay.is_empty(), "once");
}

#[test]
fn board_unacked_live_replays() {
    board_unacked_replays(false);
}

#[test]
fn board_unacked_live_replays_after_restart() {
    board_unacked_replays(true);
}

// --- review round 2 fixes -------------------------------------------------------------------

/// R2-F1 (R5.1, gate C2): a board-start candidate closed during its replay still delivers the
/// held close events (the slice must not mark it `Complete`).
#[test]
fn board_start_closed_during_replay_delivered() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let x = create(&mut core, "c1");
    env.tick();
    let mut s = begin(&mut core, &agent("term_fa"), None, board("proj"));
    env.tick();
    abandon(&mut core, x, "close1");
    while core.watch_arm_slice(s.sid, SLICE) {}
    finish(&mut core, &mut s);
    assert_eq!(keys(&s.replay), ["close1", "close1"]);
}

/// R2-F3: a key whose stream was live when the daemon stopped survives the load compaction
/// past `KEY_TTL`, with its subscriptions.
#[test]
fn live_key_kept_across_restart() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let s = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    let w = core_key(&core, s.sid);
    drop(core); // daemon stops, the stream still live
    env.clock
        .0
        .fetch_add(pernix_engine::journal::KEY_TTL.0 + 1, Ordering::Relaxed);
    let mut core = env.core(&main, "data", "alice");
    let again = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    assert_eq!(core_key(&core, again.sid), w);
    assert_eq!(key_items(&core, w), [id]);
    assert!(states(&again.first).is_empty(), "{:?}", again.first);
    drop(s);
}

/// R2-F5: a failed hit append reaches disk with the next journal write, so a restart replays it.
#[test]
fn failed_append_rewritten_at_next_write() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let x = create(&mut core, "c1");
    env.tick();
    let s = arm(&mut core, &agent("term_fa"), None, board("proj"));
    ack(&mut core, s.sid, &idents(&s.replay));
    drop(s);
    core.watch_mut().fail_next_append();
    env.tick();
    title(&mut core, x, "e1", &Actor::Human); // its hit append fails
    env.tick();
    title(&mut core, x, "e2", &Actor::Human);
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    let s = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    assert_eq!(keys(&s.replay), ["e1", "e2"]);
}

/// R2-F6: a handle that joins key B owns B's events only from its join time: B replays the
/// handle's earlier post (made as A's handle).
#[test]
fn joined_handle_owns_from_join() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let ta = term("term_c1", "tab1:leaf1", "pty1", "W");
    let tb = term("term_b2", "tab2:leaf2", "pty2", "W");
    orca(
        &mut core,
        vec![ta.clone(), tb.clone()],
        vec![],
        vec![],
        vec![],
    );
    let sb = arm(&mut core, &agent("term_b2"), Some(&tb), items(&[id]));
    let wb = core_key(&core, sb.sid);
    ack(&mut core, sb.sid, &idents(&sb.replay));
    drop(sb);
    drop(arm(
        &mut core,
        &agent("term_c1"),
        Some(&ta),
        WatchArgs::default(),
    ));
    env.tick();
    post(&mut core, id, "p1", &agent("term_c1")); // t1: A's handle
    env.tick();
    // t2: the handle now names a terminal on B's pane.
    let moved = term("term_c1", "tab2:leaf2", "pty2", "W");
    orca(&mut core, vec![moved.clone()], vec![], vec![], vec![]);
    let s = arm(
        &mut core,
        &agent("term_c1"),
        Some(&moved),
        WatchArgs::default(),
    );
    assert_eq!(core_key(&core, s.sid), wb);
    let k = keys(&s.replay);
    assert!(!k.is_empty() && k.iter().all(|k| k == "p1"), "{k:?}");
}

/// R2-F9: a merge into a `Complete` item held by 20 keys costs O(new events) per key, and
/// only the merged event is delivered, once.
#[test]
fn merge_into_complete_cost_new_only() {
    use pernix_engine::journal::Journal;
    const KEYS: u32 = 20;
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create(&mut core, "c1");
    let index = Index::default();
    let matrix = Matrix::placeholder();
    let board = IndexBoard {
        index: &index,
        matrix: &matrix,
        ci: &pernix_engine::ci::Recorder::default(),
        in_progress: 0,
        auto_merge_default: false,
        auto_approve_default: true,
        roles: Default::default(),
    };
    let e: [u8; 5 * 64] = std::array::from_fn(|i| i as u8);
    let ctx = pernix_rules::Ctx {
        now: Millis(10),
        entropy: &e,
        board: &board,
        cap: 2,
        channel: Channel::Ui,
    };
    let mut item =
        pernix_rules::create(new_item(Status::Draft, "x"), key("c1"), &Actor::Human, &ctx).unwrap();
    item.id = id;
    let op = item.history.as_slice()[0].op.clone();
    for n in 0..2000_i64 {
        let k = key(&format!("k{n}"));
        item.history.append(
            Millis(20 + n),
            ActorRef::Human,
            Channel::Ui,
            k,
            0,
            op.clone(),
        );
    }
    let path = env.s.root.join("w.jsonl");
    let hs: Vec<String> = (0..KEYS).map(|n| format!("term_d{n:02x}")).collect();
    let mut ops = Vec::new();
    for (w, hd) in (0..KEYS).zip(&hs) {
        ops.push(Op::Key {
            w,
            pane: None,
            pty: None,
            h: Some(h(hd)),
            wt: None,
            human: false,
            at: Millis(0),
        });
        ops.push(Op::Item {
            w,
            item: id,
            at: Millis(0),
        });
        ops.push(Op::Done { w, item: id });
    }
    Journal::open(&path).unwrap().append(&ops).unwrap();
    let mut w = Watch::load(&path, Millis(0), |_| true);
    item.history
        .append(Millis(9000), ActorRef::Human, Channel::Ui, key("p1"), 0, op);
    let ix = item.history.len() - 1;
    let g = pernix_engine::events::group(&item, ix);
    let t = std::time::Instant::now();
    w.reopen(&item, &[(ix, g)]);
    let hold = t.elapsed();
    let bound = if cfg!(debug_assertions) {
        Duration::from_millis(50)
    } else {
        Duration::from_millis(5)
    };
    assert!(hold <= bound, "{hold:?}");
    let ictx = ArmCtx {
        index: core.index(),
        boot: 7,
        now: Millis(9001),
        orca: None,
        entropy: &pernix_engine::clock::OsEntropy,
    };
    let replay = |w: &mut Watch| {
        let (tx, _rx) = mpsc::channel(CHANNEL);
        let a = w
            .arm_begin(
                kref(&agent("term_d00"), None),
                &WatchArgs::default(),
                &ictx,
                tx,
            )
            .unwrap();
        while w.arm_slice(a.sid, &ictx, &mut |_| Ok(item.clone()), SLICE) {}
        let got: Vec<_> = w.arm_finish(a.sid).iter().map(parse).collect();
        (a.sid, got)
    };
    let (sid, got) = replay(&mut w);
    assert_eq!(keys(&got), ["p1"]);
    let ids = idents(&got);
    let a = WatchAck {
        watch: sid,
        events: ids.as_slice().into(),
        caught_up: false,
    };
    w.ack(0, &a, Millis(9002), |_| true).unwrap();
    assert!(replay(&mut w).1.is_empty(), "once");
}

/// R2-F13: the stream id comes from the injected entropy; a failed source is `Unavailable`
/// with nothing changed, not a panic under the core lock.
#[test]
fn arm_without_entropy_unavailable() {
    struct Broken;
    impl Entropy for Broken {
        fn fill(&self, _: &mut [u8]) {
            unreachable!("try_fill only")
        }
        fn try_fill(&self, _: &mut [u8]) -> bool {
            false
        }
    }
    struct Fixed;
    impl Entropy for Fixed {
        fn fill(&self, buf: &mut [u8]) {
            buf.fill(0x5a);
        }
    }
    let s = Scratch::new();
    let mut w = Watch::load(&s.root.join("watch.jsonl"), Millis(0), |_| true);
    let index = Index::default();
    let mut ctx = ArmCtx {
        index: &index,
        boot: 7,
        now: Millis(0),
        orca: None,
        entropy: &Broken,
    };
    let (tx, _rx) = mpsc::channel(CHANNEL);
    let r = w.arm_begin(
        kref(&agent("term_fa"), None),
        &WatchArgs::default(),
        &ctx,
        tx,
    );
    assert!(matches!(
        r,
        Err(pernix_engine::core::CoreError::Unavailable("entropy"))
    ));
    assert!(w.state().keys.is_empty(), "nothing changed");
    ctx.entropy = &Fixed;
    let (tx, _rx) = mpsc::channel(CHANNEL);
    let a = w
        .arm_begin(
            kref(&agent("term_fa"), None),
            &WatchArgs::default(),
            &ctx,
            tx,
        )
        .unwrap();
    assert_eq!(a.sid, u64::from_le_bytes([0x5a; 8]), "injected source");
}

/// R3.7: a start request reaches the item's watcher and a board-query watcher as one event
/// naming item, requester, agent and model; the CLI line builds `pernix item start <id>` from it
/// (golden in `pernix-cli/src/line.rs`).
#[test]
fn start_request_line_names_command() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = create_as(&mut core, "c1", Status::Planned, &Actor::Human);
    assert!(run(
        &mut core,
        id,
        "qa",
        CommandKind::DeclareQa { needs: true },
        &Actor::Human
    ));
    env.tick();
    let mut on_item = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    let mut on_board = arm(&mut core, &agent("term_fb"), None, board("proj"));
    env.tick();
    assert!(run(
        &mut core,
        id,
        "rq",
        CommandKind::RequestStart,
        &Actor::Human
    ));
    for s in [&mut on_item, &mut on_board] {
        let got: Vec<Value> = s
            .drain()
            .into_iter()
            .filter(|f| f.0 == "ev")
            .map(|f| f.1)
            .collect();
        assert_eq!(got.len(), 1, "{got:?}");
        let ev = &got[0];
        assert_eq!(ev["id"]["item"], id.to_string());
        assert_eq!(ev["id"]["key"], "rq");
        assert_eq!(ev["kind"], "assign");
        assert_eq!(ev["actor"], "human");
        assert_eq!(
            ev["detail"]["op"]["start-requested"],
            serde_json::json!({"agent": "claude", "model": "opus-5.5", "restart": false})
        );
    }
}

// --- spec DAG events (spec-engine R10.1, R10.2 daemon side) -------------------------------

const TASKS: &str = "- [ ] 1 First\n  - Agent: claude\n  - Files: a.rs\n\
                     - [ ] 2 Second\n  - Deps: 1\n  - Agent: claude\n  - Files: b.rs\n";

fn upload_doc(core: &mut Core, id: ItemId, k: &str, doc: pernix_model::DocKind, text: &str) {
    let s = core
        .stage(id, text.as_bytes(), &pernix_model::MediaType::Markdown)
        .unwrap();
    let file = pernix_model::NewAttachment {
        name: "doc.md".into(),
        media: pernix_model::MediaType::Markdown,
        size: s.size,
        hash: s.hash,
        lines: s.lines,
    };
    let hash = file.hash;
    let h = &Actor::Human;
    assert!(run(
        core,
        id,
        &format!("{k}u"),
        CommandKind::UploadDoc {
            doc,
            file,
            cases: None,
        },
        h
    ));
    assert!(run(
        core,
        id,
        &format!("{k}s"),
        CommandKind::SubmitDoc { doc },
        h
    ));
    let approve = CommandKind::ApproveDoc {
        doc,
        hash,
        via: pernix_model::Via::Ui,
        quote: None,
    };
    assert!(run(core, id, &format!("{k}a"), approve, h));
}

/// A Spec item In Progress, assignee `hd`, every doc approved.
fn spec_item(core: &mut Core, hd: &str) -> ItemId {
    let mut out = Vec::new();
    let mut c = new_item(Status::Planned, "Spec");
    c.ty = ItemType::Spec;
    let id = core
        .create(
            c,
            key("sc"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    assert!(run(core, id, "ss", start(hd), &Actor::Human));
    use pernix_model::DocKind as D;
    upload_doc(core, id, "r", D::Requirements, "# R\n");
    upload_doc(core, id, "d", D::Design, "# D\n");
    upload_doc(core, id, "c", D::TestCases, "### TC1 One\nCovers: R1.1\n");
    upload_doc(core, id, "t", D::Tasks, TASKS);
    let mv: CommandKind = serde_json::from_value(serde_json::json!({"kind": "move",
        "to": "in-progress", "reason": null, "quote": null, "supersededBy": null, "pr": null}))
    .unwrap();
    assert!(run(core, id, "si", mv, &Actor::Human));
    id
}

fn dag_check(
    core: &mut Core,
    id: ItemId,
    k: &str,
    op: pernix_model::wire::DagOp,
    by: &Actor,
) -> Value {
    let mut out = Vec::new();
    core.dag_check(id, key(k), op, by, &mut render(), &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn dag_record(
    core: &mut Core,
    id: ItemId,
    k: &str,
    lease: &str,
    rec: pernix_model::wire::DagRecord,
    by: &Actor,
) {
    let mut out = Vec::new();
    core.dag_record(id, key(k), lease, rec, by, &mut render(), &mut out)
        .unwrap();
}

/// Materialize (`m*` keys) then mint the verify round of coord 1 (`i*` keys), both by `by`.
fn dag_run(core: &mut Core, id: ItemId, by: &Actor, tag: &str) {
    use pernix_model::wire::{CoordAction, CoordResult, DagOp, DagRecord, MaterializePlan};
    let v = dag_check(
        core,
        id,
        &format!("m{tag}c"),
        DagOp::Materialize { dry_run: false },
        by,
    );
    let p: MaterializePlan = serde_json::from_value(v["plan"].clone()).unwrap();
    let t1 = parse_task_id("task_0000000000b1").unwrap();
    let t2 = parse_task_id("task_0000000000b2").unwrap();
    let results = p
        .coords
        .iter()
        .zip([t1, t2])
        .map(|(c, t)| CoordResult {
            coord: c.coord,
            action: CoordAction::Create,
            task: Some(t),
            deps: if c.deps.is_empty() {
                Box::new([])
            } else {
                Box::new([t1])
            },
            blocked: None,
        })
        .collect();
    let rec = DagRecord::Materialize {
        results,
        orphans: Vec::new(),
        failed: None,
        interrupted: false,
    };
    dag_record(
        core,
        id,
        &format!("m{tag}r"),
        p.lease.as_deref().unwrap(),
        rec,
        by,
    );
    let op = DagOp::ImplDone {
        coord: pernix_model::parse_coord("1").unwrap(),
        sha: GitSha::parse(&"ab".repeat(20)).unwrap(),
        note: None,
    };
    let v = dag_check(core, id, &format!("i{tag}c"), op, by);
    let lease = v["mint"]["lease"].as_str().unwrap().to_owned();
    let t = parse_task_id("task_0000000000c1").unwrap();
    dag_record(
        core,
        id,
        &format!("i{tag}r"),
        &lease,
        DagRecord::Mint { task: t },
        by,
    );
}

fn dag_frames(frames: &[(String, Value)]) -> Vec<(String, String)> {
    frames
        .iter()
        .filter(|f| f.0 == "ev" && f.1["kind"] == "dag")
        .map(|f| {
            (
                f.1["id"]["key"].as_str().unwrap().to_owned(),
                f.1["summary"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn dag_events_published_and_replayed() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = spec_item(&mut core, "term_a1");
    let mut s = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    ack(&mut core, s.sid, &idents(&s.replay));
    env.tick();
    dag_run(&mut core, id, &agent("term_a1"), "");
    let want = [
        (
            "mr".to_owned(),
            "DAG materialized: 2 created, 0 replaced, 0 orphaned, 0 unchanged, 0 warning(s)"
                .to_owned(),
        ),
        (
            "ir".to_owned(),
            "1 impl done at abababa: verify round 1 minted".to_owned(),
        ),
    ];
    assert_eq!(dag_frames(&s.drain()), want, "live, once each");
    // Not acked: a re-arm replays them from the event log.
    drop(s);
    let s = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    assert_eq!(dag_frames(&s.replay), want);
    // In the daemon log as `dag` events.
    let n = match core.log().since(core.log().boot(), 0) {
        pernix_engine::events::Since::Replay(it) => it
            .filter(|e| {
                std::str::from_utf8(&e.frame)
                    .unwrap()
                    .contains(r#""kind":"dag""#)
            })
            .count(),
        pernix_engine::events::Since::Resync => 0,
    };
    assert_eq!(n, 2);
}

#[test]
fn dag_lines_and_self_exclusion() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = spec_item(&mut core, "term_a1");
    let mut own = arm(&mut core, &agent("term_a1"), None, items(&[id]));
    let mut other = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    for s in [&own, &other] {
        ack(&mut core, s.sid, &idents(&s.replay));
    }
    env.tick();
    dag_run(&mut core, id, &agent("term_a1"), "");
    assert!(
        dag_frames(&own.drain()).is_empty(),
        "own DAG events excluded"
    );
    let got: Vec<Value> = other
        .drain()
        .into_iter()
        .filter(|f| f.0 == "ev")
        .map(|f| f.1)
        .collect();
    assert_eq!(got.len(), 2, "{got:?}");
    let ev = &got[1];
    // The CLI line `<item> dag <key>/<group> by=<actor> <summary>` is built from these fields.
    assert_eq!(ev["id"]["item"], id.to_string());
    assert_eq!(ev["kind"], "dag");
    assert_eq!(ev["id"]["key"], "ir");
    assert_eq!(
        ev["summary"],
        "1 impl done at abababa: verify round 1 minted"
    );
    assert!(ev["detail"]["op"]["dag"]["round"].is_object(), "{ev}");
    // The foreman's change reaches the assignee.
    let fm = Actor::Agent(AgentActor {
        foreman: true,
        ..agent_actor("term_fa")
    });
    let op = pernix_model::wire::DagOp::ImplDone {
        coord: pernix_model::parse_coord("1").unwrap(),
        sha: GitSha::parse(&"cd".repeat(20)).unwrap(),
        note: None,
    };
    let v = dag_check(&mut core, id, "f1c", op, &fm);
    let lease = v["mint"]["lease"].as_str().unwrap().to_owned();
    let t = parse_task_id("task_0000000000c2").unwrap();
    let rec = pernix_model::wire::DagRecord::Mint { task: t };
    dag_record(&mut core, id, "f1r", &lease, rec, &fm);
    assert_eq!(
        dag_frames(&own.drain()),
        [(
            "f1r".to_owned(),
            "1 impl done at cdcdcdc: verify round 2 minted".to_owned()
        )]
    );
}

/// quiet-items R7.3: the coordinator uploads new requirements himself. His own key is owed one
/// line per approved later doc, written by Pernix under the key of that upload.
#[test]
fn own_upload_owes_the_decision_lines() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = spec_item(&mut core, PZ_A);
    pz_orca(&mut core);
    let row = term(PZ_A, PZ_A, PZ_A, "wt");
    let drain = || WatchArgs {
        drain: true,
        ..WatchArgs::default()
    };
    let s = arm(&mut core, &agent(PZ_A), Some(&row), drain());
    ack(&mut core, s.sid, &idents(&s.replay));
    env.tick();
    let staged = core
        .stage(id, b"# R2\n", &pernix_model::MediaType::Markdown)
        .unwrap();
    let up = CommandKind::UploadDoc {
        doc: pernix_model::DocKind::Requirements,
        file: pernix_model::NewAttachment {
            name: "doc.md".into(),
            media: pernix_model::MediaType::Markdown,
            size: staged.size,
            hash: staged.hash,
            lines: staged.lines,
        },
        cases: None,
    };
    assert!(run(&mut core, id, "up2", up, &agent(PZ_A)));
    let w = key_of_handle(&core, PZ_A).unwrap();
    let owed: Vec<String> = core.watch().state().keys[&w]
        .bell
        .owed
        .iter()
        .filter(|e| e.item == id)
        .map(|e| e.key.as_str().to_owned())
        .collect();
    assert_eq!(owed, ["up2"; 3]);
    let s = arm(&mut core, &agent(PZ_A), Some(&row), drain());
    let got: Vec<(&Value, &Value, &Value)> = s
        .replay
        .iter()
        .filter(|f| f.0 == "ev")
        .map(|f| {
            let v = &f.1;
            (
                &v["actor"],
                &v["id"]["key"],
                &v["detail"]["op"]["doc-outdated"],
            )
        })
        .collect();
    let (by, k) = (Value::from("system"), Value::from("up2"));
    let line = |doc: &str| serde_json::json!({"doc": doc, "by": "requirements", "asked": true});
    let want = ["design", "test-cases", "tasks"].map(line);
    assert_eq!(got, want.each_ref().map(|d| (&by, &k, d)));
}

// --- project pause lines (pause-agents C5) ------------------------------------------------

const PZ_FM: &str = "term_f0";
const PZ_A: &str = "term_a1";
const PZ_B: &str = "term_b2";

/// Orca knows projects `proj` and `other`, without an Orca change for the watch.
fn pz_snap() -> Snapshot {
    let mut snap = Snapshot::empty();
    snap.projects.rows = ["proj", "other"]
        .map(|n| pernix_orca::Project {
            id: n.into(),
            name: n.into(),
            repo_ids: Box::new([REPO.into()]),
        })
        .to_vec()
        .into();
    snap
}

/// Orca change: the foreman's run and the three terminals.
fn pz_orca(core: &mut Core) {
    let rows = [PZ_FM, PZ_A, PZ_B].map(|t| term(t, t, t, "wt")).to_vec();
    let runs = vec![Run {
        id: "run_f0".into(),
        coordinator_handle: Some(PZ_FM.into()),
    }];
    let (snap, terms) = published(rows, vec![], runs, vec![]);
    let mut snap = Arc::try_unwrap(snap).unwrap();
    snap.projects = pz_snap().projects;
    let p = (Arc::new(snap), terms);
    core.watch_orca(&p.0, &p.1);
    PUB.with(|c| *c.borrow_mut() = Some(p));
}

/// An item of `project` with an open agent assignment of `hd`.
fn pz_assigned(core: &mut Core, k: &str, project: &str, hd: &str) -> ItemId {
    let mut out = Vec::new();
    let item = CreateItem {
        project: parse_project_key(project).unwrap(),
        ..new_item(Status::Planned, k)
    };
    let id = core
        .create(
            item,
            key(k),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    let qa = CommandKind::DeclareQa { needs: true };
    assert!(run(core, id, &format!("{k}qa"), qa, &Actor::Human));
    assert!(run(core, id, &format!("{k}st"), start(hd), &Actor::Human));
    id
}

fn pz(i: usize) -> EventIdent {
    EventIdent {
        item: watch::NO_ITEM,
        key: key(&format!("pz{i}")),
        group: 0,
    }
}

fn owed(core: &Core, hd: &str) -> Vec<EventIdent> {
    let w = key_of_handle(core, hd).unwrap();
    let owed = &core.watch().state().keys[&w].bell.owed;
    owed.iter()
        .filter(|id| id.item == watch::NO_ITEM)
        .copied()
        .collect()
}

/// Drains as `hd` and acks: the `pause` frames it got.
fn pz_drain(core: &mut Core, hd: &str, a: WatchArgs) -> Vec<Value> {
    let row = term(hd, hd, hd, "wt");
    let s = arm(core, &agent(hd), Some(&row), WatchArgs { drain: true, ..a });
    let got: Vec<Value> = s
        .replay
        .iter()
        .filter(|f| f.0 == "pause")
        .map(|f| f.1.clone())
        .collect();
    let mut ids = idents(&s.replay);
    ids.extend(
        got.iter()
            .map(|v| pz(usize::try_from(v["n"].as_u64().unwrap()).unwrap())),
    );
    ack(core, s.sid, &ids);
    got
}

fn pz_change(core: &mut Core, paused: bool) {
    let projects = vec!["proj".to_owned()];
    if paused {
        let req = pernix_model::wire::PauseRequest {
            projects,
            reason: Some("Orca Restart".into()),
            quote: None,
        };
        core.pause(req, &Actor::Human).unwrap();
    } else {
        let req = pernix_model::wire::ResumeRequest {
            projects,
            quote: None,
        };
        core.resume(req, &Actor::Human).unwrap();
    }
}

/// pause-agents C5 (R3.1, R5.3): the pause is owed to the foreman and the project's assignee,
/// not to another project's assignee; the resume only to a key that has the pause delivered;
/// a delivered line is not owed again.
#[test]
fn pause_lines_owed_to_audience() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    pz_assigned(&mut core, "c1", "proj", PZ_A);
    pz_assigned(&mut core, "c2", "other", PZ_B);
    pz_orca(&mut core);
    let fm = WatchArgs {
        board: BoardArg::Set(BoardQuery::default()),
        ..WatchArgs::default()
    };
    assert!(pz_drain(&mut core, PZ_FM, fm.clone()).is_empty());
    env.tick();
    pz_change(&mut core, true);
    assert_eq!(owed(&core, PZ_FM), [pz(0)]);
    assert_eq!(owed(&core, PZ_A), [pz(0)]);
    assert!(owed(&core, PZ_B).is_empty());
    let got = pz_drain(&mut core, PZ_A, WatchArgs::default());
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(
        (&got[0]["project"], &got[0]["paused"], &got[0]["reason"]),
        (
            &Value::from("proj"),
            &Value::from(true),
            &Value::from("Orca Restart")
        )
    );
    assert!(owed(&core, PZ_A).is_empty());
    env.tick();
    pz_change(&mut core, false);
    assert_eq!(owed(&core, PZ_A), [pz(1)]);
    // The foreman never drained the pause: no resume, and the dropped pause is not replayed.
    assert!(pz_drain(&mut core, PZ_FM, fm).is_empty());
    assert!(owed(&core, PZ_B).is_empty());
    let got = pz_drain(&mut core, PZ_A, WatchArgs::default());
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["paused"], false);
    env.tick();
    pz_orca(&mut core);
    assert!(owed(&core, PZ_A).is_empty());
    assert!(pz_drain(&mut core, PZ_A, WatchArgs::default()).is_empty());
}

/// pause-agents "pernixd restarts between storing the pause and ringing": a pause stored while
/// no Orca change came is owed at the first Orca change after a restart.
#[test]
fn pause_owed_after_restart() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    pz_assigned(&mut core, "c1", "proj", PZ_A);
    // No cycle left open at the crash: an open one is `blind` after it (doorbell limit).
    assert!(pz_drain(&mut core, PZ_A, WatchArgs::default()).is_empty());
    core.observe_projects(&Arc::new(pz_snap()));
    pz_change(&mut core, true);
    assert!(owed(&core, PZ_A).is_empty());
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    assert!(owed(&core, PZ_A).is_empty());
    pz_orca(&mut core);
    assert_eq!(owed(&core, PZ_A), [pz(0)]);
}

/// Foreman PR finding: `PZ_A` drains pause 1, then `pairs` resume/pause pairs and a last resume
/// come while it does not drain (resume 1 too, unless `heard_resume`). The frames its drain gets.
fn pz_undrained(pairs: usize, heard_resume: bool) -> (Vec<Value>, Vec<EventIdent>) {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    pz_assigned(&mut core, "c1", "proj", PZ_A);
    pz_orca(&mut core);
    pz_change(&mut core, true);
    assert_eq!(pz_drain(&mut core, PZ_A, WatchArgs::default()).len(), 1);
    env.tick();
    pz_change(&mut core, false);
    if heard_resume {
        assert_eq!(pz_drain(&mut core, PZ_A, WatchArgs::default()).len(), 1);
    }
    for _ in 0..pairs {
        env.tick();
        pz_change(&mut core, true);
        env.tick();
        pz_change(&mut core, false);
    }
    let owed = owed(&core, PZ_A);
    (pz_drain(&mut core, PZ_A, WatchArgs::default()), owed)
}

/// Pause 1 delivered, resume 1, pause 2, resume 2 undrained: resume 2 is owed and drained.
#[test]
fn resume_owed_after_undrained_pause_pair() {
    let (got, owed) = pz_undrained(1, false);
    assert!(owed.contains(&pz(3)), "{owed:?}");
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(
        (&got[0]["n"], &got[0]["paused"]),
        (&Value::from(3), &Value::from(false))
    );
}

/// The same with one more pause/resume pair: the last resume is owed.
#[test]
fn resume_owed_after_two_undrained_pause_pairs() {
    let (got, owed) = pz_undrained(2, false);
    assert!(owed.contains(&pz(5)), "{owed:?}");
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(
        (&got[0]["n"], &got[0]["paused"]),
        (&Value::from(5), &Value::from(false))
    );
}

/// Pause 1 and resume 1 delivered, pause 2 and resume 2 undrained: the key last heard a resume,
/// so no line is owed.
#[test]
fn no_resume_owed_after_heard_resume() {
    let (got, owed) = pz_undrained(1, true);
    assert!(!owed.contains(&pz(3)), "{owed:?}");
    assert!(got.is_empty(), "{got:?}");
}

// --- wait-permission R9: foreman wait lines -----------------------------------------------

/// Orca: the foreman's run, and `PZ_A` waiting since `since` on its own pane (`None`: answered).
fn wt_orca(core: &mut Core, since: Option<i64>) {
    wt_orca_read(core, since, true);
}

/// `wt_orca`; `agents_read` false: the agents section was never read yet.
fn wt_orca_read(core: &mut Core, since: Option<i64>, agents_read: bool) {
    let rows = [PZ_FM, PZ_A].map(|t| term(t, t, t, "wt")).to_vec();
    let runs = vec![Run {
        id: "run_f0".into(),
        coordinator_handle: Some(PZ_FM.into()),
    }];
    let (snap, terms) = published(rows, vec![], runs, vec![]);
    let mut snap = Arc::try_unwrap(snap).unwrap();
    let rows: Vec<Agent> = since
        .map(|s| Agent {
            worktree_id: "wt".into(),
            pane_key: PZ_A.into(),
            parent_pane_key: None,
            state: "waiting".into(),
            agent_type: None,
            blocked: Some(true),
            blocked_source: None,
            address: None,
            state_started_at: None,
            last_assistant_message: None,
            program_kind: None,
            program_message: None,
            wait_source: None,
            wait_reason: None,
            wait_since: Some(s),
        })
        .into_iter()
        .collect();
    snap.agents.rows = Arc::from(rows);
    let snap = Arc::new(snap);
    core.watch_orca(&snap, &terms);
    let order = [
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
    let now = u64::try_from(core.cfg().clock.now().0).unwrap();
    core.observe_orca(&Published {
        snap: Arc::clone(&snap),
        state: OrcaState::Connected {
            app_version: "1.4.259".into(),
            runtime_id: "rt".into(),
            protocol: Some(1),
            unread_hosts: 0,
            last_read: now,
        },
        paths: std::array::from_fn(|i| (order[i], pernix_orca::Path::Socket)),
        fresh: Arc::new(std::array::from_fn(|i| {
            let unread = !agents_read && order[i] == Sections::AGENTS;
            AtomicU64::new(if unread {
                pernix_engine::orca::NEVER
            } else {
                now
            })
        })),
        terms: Arc::clone(&terms),
        at: now,
        endpoint: None,
    });
    PUB.with(|c| *c.borrow_mut() = Some((snap, terms)));
}

/// `wt-` identities the foreman owes.
fn wt_owed(core: &Core) -> Vec<EventIdent> {
    let w = key_of_handle(core, PZ_FM).unwrap();
    let owed = &core.watch().state().keys[&w].bell.owed;
    owed.iter()
        .filter(|id| id.key.as_str().starts_with("wt-"))
        .copied()
        .collect()
}

/// Drains as the foreman and acks: the `wait` lines it got.
fn wt_drain(core: &mut Core) -> Vec<Value> {
    let row = term(PZ_FM, PZ_FM, PZ_FM, "wt");
    let a = WatchArgs {
        board: BoardArg::Set(BoardQuery::default()),
        drain: true,
        ..WatchArgs::default()
    };
    let s = arm(core, &agent(PZ_FM), Some(&row), a);
    ack(core, s.sid, &idents(&s.replay));
    s.replay
        .iter()
        .filter(|f| f.0 == "ev" && f.1["kind"] == "wait")
        .map(|f| f.1.clone())
        .collect()
}

/// D18 (R9.5): a wait answered before the foreman drains is marked delivered, not sent, and
/// the foreman owes nothing more.
#[test]
fn answered_wait_dropped_at_drain() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    pz_assigned(&mut core, "c1", "proj", PZ_A);
    wt_orca(&mut core, None);
    assert!(wt_drain(&mut core).is_empty());
    env.tick();
    wt_orca(&mut core, Some(5));
    assert_eq!(wt_owed(&core).len(), 1);
    env.tick();
    wt_orca(&mut core, None);
    assert!(wt_drain(&mut core).is_empty());
    assert!(wt_owed(&core).is_empty());
    let w = key_of_handle(&core, PZ_FM).unwrap();
    let notes = &core.watch().state().keys[&w].notes;
    assert!(notes.values().all(Vec::is_empty), "{notes:?}");
}

/// D16, D17 (R8.2, R9.3): the same question seen again after a pernixd restart owes once and
/// drains as one line; once acked, a live foreman stream gets it no more.
#[test]
fn same_wait_twice_owes_once() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    pz_assigned(&mut core, "c1", "proj", PZ_A);
    wt_orca(&mut core, None);
    assert!(wt_drain(&mut core).is_empty());
    env.tick();
    wt_orca(&mut core, Some(5));
    let once = wt_owed(&core);
    assert_eq!(once.len(), 1);
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    env.tick();
    wt_orca(&mut core, Some(5));
    assert!(wt_owed(&core).len() <= 1);
    let got = wt_drain(&mut core);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["id"]["key"], once[0].key.as_str());
    assert_eq!(got[0]["detail"]["wait"]["wait"]["terminal"], PZ_A);
    env.tick();
    wt_orca(&mut core, Some(5));
    assert!(wt_owed(&core).is_empty());
    // Acked before this restart: a live foreman stream gets nothing for the same question.
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    env.tick();
    let row = term(PZ_FM, PZ_FM, PZ_FM, "wt");
    let a = WatchArgs {
        board: BoardArg::Set(BoardQuery::default()),
        ..WatchArgs::default()
    };
    let mut live = arm(&mut core, &agent(PZ_FM), Some(&row), a);
    wt_orca(&mut core, Some(5));
    assert!(
        !live
            .drain()
            .iter()
            .any(|f| f.0 == "ev" && f.1["kind"] == "wait")
    );
    assert!(wt_owed(&core).is_empty());
}

/// R9.1 (review DATA-3): after a restart, a join before Orca's agents were read is no proof
/// that a question was answered: its line stays owed and drains once the wait is seen.
#[test]
fn pending_wait_kept_until_agents_read() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    pz_assigned(&mut core, "c1", "proj", PZ_A);
    wt_orca(&mut core, None);
    assert!(wt_drain(&mut core).is_empty());
    env.tick();
    wt_orca(&mut core, Some(5));
    assert_eq!(wt_owed(&core).len(), 1);
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    env.tick();
    wt_orca_read(&mut core, None, false);
    assert!(wt_drain(&mut core).is_empty());
    let w = key_of_handle(&core, PZ_FM).unwrap();
    let notes = &core.watch().state().keys[&w].notes;
    assert_eq!(
        notes.values().flatten().count(),
        1,
        "an unread join dropped the line"
    );
    env.tick();
    wt_orca(&mut core, Some(5));
    let got = wt_drain(&mut core);
    assert_eq!(got.len(), 1, "{got:?}");
}

/// Review round 2 DATA-1 (R9.1): a repo that does not open keeps no foreman `wait` line back,
/// and a wait first seen in a join before Orca's agents were read still gets its line later.
#[test]
fn wait_line_with_a_repo_not_open() {
    let env = Env::new();
    let main = env.s.repo("r");
    let broken = Root {
        orca_id: "repo-missing".into(),
        name: "".into(),
        path: env.s.root.join("missing"),
        folder: false,
        remote: None,
    };
    let mut core = env.core_with(&main, "data", "alice", &[broken]);
    assert!(core.slots()[1].repo.is_none());
    pz_assigned(&mut core, "c1", "proj", PZ_A);
    wt_orca(&mut core, None);
    assert!(wt_drain(&mut core).is_empty());
    env.tick();
    wt_orca(&mut core, Some(5));
    assert_eq!(wt_drain(&mut core).len(), 1, "one repo not open");
    env.tick();
    wt_orca_read(&mut core, Some(6), false);
    env.tick();
    wt_orca(&mut core, Some(6));
    assert_eq!(wt_drain(&mut core).len(), 1, "a wait of a skipped join");
}

/// Review round 2 DATA-2 (R9.5): an assignment ended by a command takes its wait out of the
/// foreman's set too: a foreman that drains later is not asked about it.
#[test]
fn ended_assignment_wait_not_sent_to_the_foreman() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let id = pz_assigned(&mut core, "c1", "proj", PZ_A);
    wt_orca(&mut core, None);
    assert!(wt_drain(&mut core).is_empty());
    env.tick();
    wt_orca(&mut core, Some(5));
    assert_eq!(wt_owed(&core).len(), 1);
    let end = CommandKind::EndAssignment {
        reason: EndReason::Failed,
        cause: Some("gone".into()),
    };
    assert!(run(&mut core, id, "c1end", end, &Actor::Human));
    env.tick();
    wt_orca(&mut core, Some(5));
    assert!(wt_drain(&mut core).is_empty());
    assert!(wt_owed(&core).is_empty());
}

// --- required-consult D8 ----------------------------------------------------------------------

/// A replayed submit of a waiting doc names its required expert without an answer, read now.
#[test]
fn replayed_submit_names_missing_expert() {
    use pernix_model::{DocKind, ExpertAssignPost, ItemPart, wire::ProjectCommand};
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let mut snap = Snapshot::empty();
    snap.projects.rows = vec![pernix_orca::Project {
        id: "id-proj".into(),
        name: "proj".into(),
        repo_ids: vec![REPO.into()].into(),
    }]
    .into();
    core.observe_projects(&Arc::new(snap));
    let add = ProjectCommand::AddExpert {
        name: "PostgreSQL DBA".into(),
        description: "Schema design".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    let pe = core
        .project_command(
            &parse_project_key("proj").unwrap(),
            &add,
            key("x1"),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap()
        .id;
    let mut c = new_item(Status::Draft, "Spec");
    c.ty = ItemType::Spec;
    let mut out = Vec::new();
    let id = core
        .create(
            c,
            key("sc"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    let assign = ExpertAssignPost::Assign {
        expert: pe,
        part: ItemPart::Requirements,
        required: true,
    };
    core.item_experts_post(id, key("a1"), &assign, &Actor::Human, Channel::Ui)
        .unwrap();
    let s = core
        .stage(id, b"# R\n", &pernix_model::MediaType::Markdown)
        .unwrap();
    let file = pernix_model::NewAttachment {
        name: "requirements.md".into(),
        media: pernix_model::MediaType::Markdown,
        size: s.size,
        hash: s.hash,
        lines: s.lines,
    };
    let doc = DocKind::Requirements;
    let up = CommandKind::UploadDoc {
        doc,
        file,
        cases: None,
    };
    assert!(run(&mut core, id, "ru", up, &Actor::Human));
    assert!(run(
        &mut core,
        id,
        "rs",
        CommandKind::SubmitDoc { doc },
        &Actor::Human
    ));
    let s = arm(&mut core, &agent("term_fa"), None, items(&[id]));
    let got: Vec<&Value> = s
        .replay
        .iter()
        .filter(|f| f.0 == "ev" && f.1["id"]["key"] == "rs")
        .map(|f| &f.1["summary"])
        .collect();
    assert_eq!(
        got,
        ["Spec: Requirements submitted; no answer yet from required expert PostgreSQL DBA"]
    );
}
