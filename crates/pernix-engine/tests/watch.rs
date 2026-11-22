//! Engine watch registry (design Testing `watch.rs`): match table, key resolve incl. churn,
//! reuse and orphan (gate C6), auto-watch (Q1), replay boundary (gate C2), merge, mail.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use pernix_engine::board::IndexBoard;
use pernix_engine::core::RepoState;
use pernix_engine::events::{ActorKey, Audience, Meta};
use pernix_engine::journal::{MailFilter, Op, State};
use pernix_engine::roots::Root;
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
    CreateItem, GitSha, Handle, IdemKey, ItemId, ItemType, Millis, NewPost, ReviewRound, StartArgs,
    StartAssignee, Status, ThreadId,
};
use pernix_orca::{Inbox, Message, Run, Snapshot, Terminal, Worker};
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
        }
    }

    fn core(&self, main: &Path, data: &str, login: &str) -> Core {
        let root = Root {
            orca_id: REPO.into(),
            path: main.to_path_buf(),
            folder: false,
        };
        let mut core = Core::open(self.config(&self.s.root.join(data)), &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, login).unwrap();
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
        model: parse_model_name("opus-5").unwrap(),
        foreman: false,
    }
}

fn agent(hd: &str) -> Actor {
    Actor::Agent(agent_actor(hd))
}

fn new_item(status: Status, title: &str) -> CreateItem {
    CreateItem {
        ty: ItemType::OneOff,
        status,
        title: title.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
        agent: parse_agent_name("claude").ok(),
        model: parse_model_name("opus-5").ok(),
        effort: None,
        auto_approve: None,
        auto_merge: false,
        relates_to: Box::new([]),
        quote: None,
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
        }),
        capacity_override: None,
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

fn worker(dispatch: &str, handle: &str) -> Worker {
    Worker {
        dispatch_id: dispatch.into(),
        task_id: None,
        run_id: None,
        terminal_handle: Some(handle.into()),
        terminal_state: None,
        dispatch_status: None,
        worktree_id: None,
        liveness: None,
        liveness_source: None,
        observed_at: None,
        outcome: None,
        requires_action: None,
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
    let armed = core.watch_arm_begin(kref(actor, row), &a, &p.0, &p.1, tx);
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

fn ack(core: &mut Core, sid: u64, events: &[EventIdent], mail: &[&str]) {
    core.watch_ack(
        kref(&Actor::Human, None),
        &WatchAck {
            watch: sid,
            events: events.into(),
            mail: mail.iter().map(|&m| m.into()).collect(),
        },
        Millis(1_000_000),
    )
    .unwrap();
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
    let all = Audience::All;
    let sys = ActorKey::System;
    // Self by every handle of the key; others and System delivered.
    assert!(!watch::matches(
        a,
        &m(ActorKey::Agent(h("term_a1")), None, all, 100, "k"),
        index,
        e
    ));
    assert!(!watch::matches(
        a,
        &m(ActorKey::Agent(h("term_a2")), None, all, 100, "k"),
        index,
        e
    ));
    assert!(watch::matches(
        a,
        &m(ActorKey::Agent(h("term_e")), None, all, 100, "k"),
        index,
        e
    ));
    assert!(watch::matches(
        a,
        &m(ActorKey::Human, None, all, 100, "k"),
        index,
        e
    ));
    assert!(watch::matches(a, &m(sys, None, all, 100, "k"), index, e));
    // Human key vs Human.
    assert!(!watch::matches(
        hu,
        &m(ActorKey::Human, Some(th), all, 100, "k"),
        index,
        e
    ));
    assert!(watch::matches(
        hu,
        &m(sys, Some(th), all, 100, "k"),
        index,
        e
    ));
    // Draft audience never.
    let draft = Audience::Author(ActorKey::Agent(h("term_e")));
    assert!(!watch::matches(a, &m(sys, None, draft, 100, "k"), index, e));
    // Start boundary: at == start in, before out.
    assert!(!watch::matches(a, &m(sys, None, all, 99, "k"), index, e));
    assert!(!watch::matches(b, &m(sys, None, all, 99, "k"), index, e));
    assert!(!watch::matches(
        hu,
        &m(sys, Some(th), all, 99, "k"),
        index,
        e
    ));
    // Thread subscription: only events of that thread.
    assert!(!watch::matches(hu, &m(sys, None, all, 100, "k"), index, e));
    let th2 = ThreadId::from_raw([8; 5]);
    assert!(!watch::matches(
        hu,
        &m(sys, Some(th2), all, 100, "k"),
        index,
        e
    ));
    // Board: entry project matches; another project does not.
    assert!(watch::matches(b, &m(sys, None, all, 100, "k"), index, e));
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
        e
    ));
    // Item subscription covers only its item.
    let mut on_other = m(sys, None, all, 100, "k");
    on_other.id.item = other;
    assert!(!watch::matches(a, &on_other, index, e));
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
        e
    ));
    assert!(watch::matches(
        &s.keys[&0],
        &m(sys, None, all, 100, "k2"),
        index,
        e
    ));
    s.apply(&Op::Done { w: 0, item: id });
    assert!(!watch::matches(
        &s.keys[&0],
        &m(sys, None, all, 100, "k2"),
        index,
        e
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
        mail_args(MailFilter::Default),
        &fresh,
    );
    while core.watch_arm_slice(s.sid, SLICE) {}
    finish(&mut core, &mut s);
    assert!(states(&s.first).is_empty(), "{:?}", s.first);
    assert!(!core.watch().state().keys[&old].orphaned);
    assert_eq!(mail_ids(&s.replay), ["msg_1"]);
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
    let board = IndexBoard { index: &index };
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
    let _ = done_rev;
    item.assignee = Assignee::Agent(asg);
    item.review.rounds.push(ReviewRound {
        n: 1,
        from: None,
        to: GitSha::parse(&"a".repeat(40)).unwrap(),
        report: None,
        reviewer: Some(ActorRef::Agent(rev)),
        verdict: None,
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
    ack(core, s.sid, &idents(&s.replay), &[]);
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
    ack(&mut core, s.sid, &idents(&all), &[]);
    drop(s);
    let s = arm(&mut core, &agent("term_fa"), None, WatchArgs::default());
    // `c3` (create of `n`) shares its ms with the auto-watch start (`start <= at`), never sent live.
    assert_eq!(keys(&s.replay), ["e2", "e5", "c3"]);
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
    ack(&mut core, s.sid, &[e1], &[]);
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
    };
    let (tx, mut rx) = mpsc::channel(CHANNEL);
    let armed = w.arm_begin(kref(&agent("term_fa"), None), &items(&[id]), &ctx, tx);
    while w.arm_slice(armed.sid, &ctx, &mut |_| None, SLICE) {}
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

// --- mail -------------------------------------------------------------------------------------

fn mail_args(f: MailFilter) -> WatchArgs {
    WatchArgs {
        mail: Some(f),
        board: BoardArg::Keep,
        ..WatchArgs::default()
    }
}

fn mail_ids(frames: &[(String, Value)]) -> Vec<String> {
    frames
        .iter()
        .filter(|f| f.0 == "mail")
        .map(|f| f.1["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn mail_mailboxes_filter_gap_once() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let t = term("term_cc", "tab1:leaf1", "pty1", "W");
    let runs = || {
        vec![
            Run {
                id: "run_1".into(),
                coordinator_handle: Some("term_cc".into()),
            },
            Run {
                id: "run_2".into(),
                coordinator_handle: Some("term_ff".into()),
            },
        ]
    };
    let workers = || vec![worker("ctx_1", "term_cc")];
    let up =
        |core: &mut Core, rows: Vec<Message>| orca(core, vec![t.clone()], rows, runs(), workers());
    // First read: unread rows in the window are pending at the first arm (R7.5); read ones not.
    up(
        &mut core,
        vec![
            msg(1, "status", "term_cc", false),
            msg(2, "status", "term_cc", true),
        ],
    );
    let mut s = arm(
        &mut core,
        &agent("term_cc"),
        Some(&t),
        mail_args(MailFilter::Default),
    );
    assert_eq!(mail_ids(&s.replay), ["msg_1"]);
    // Mailbox map, heartbeat suppressed.
    up(
        &mut core,
        vec![
            msg(3, "worker_done", "run:run_1", true),
            msg(4, "question", "dispatch:ctx_1", true),
            msg(5, "status", "term_cc", true),
            msg(6, "heartbeat", "term_cc", false),
            msg(7, "status", "run:run_2", false),
            msg(8, "status", "dispatch:ctx_9", false),
        ],
    );
    assert_eq!(mail_ids(&s.drain()), ["msg_3", "msg_4", "msg_5"]);
    ack(&mut core, s.sid, &[], &["msg_1", "msg_3", "msg_4"]);
    // Type filter.
    let mut s = arm(
        &mut core,
        &agent("term_cc"),
        Some(&t),
        mail_args(MailFilter::Types(vec!["question".into()])),
    );
    assert_eq!(mail_ids(&s.replay), ["msg_5"], "pending until acked");
    up(
        &mut core,
        vec![
            msg(9, "status", "term_cc", false),
            msg(10, "question", "term_cc", false),
        ],
    );
    assert_eq!(mail_ids(&s.drain()), ["msg_10"]);
    // Gap: ten rows, all newer than the last read.
    up(
        &mut core,
        (11..21)
            .map(|n| msg(n, "heartbeat", "term_ff", false))
            .collect(),
    );
    assert_eq!(states(&s.drain()), vec![Value::from("mail-gap")]);
    // Once per id across a daemon restart: acked never again, pending again.
    ack(&mut core, s.sid, &[], &["msg_10"]);
    drop(s);
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    orca(
        &mut core,
        vec![t.clone()],
        vec![
            msg(1, "status", "term_cc", false),
            msg(10, "question", "term_cc", false),
        ],
        runs(),
        workers(),
    );
    let s = arm(
        &mut core,
        &agent("term_cc"),
        Some(&t),
        mail_args(MailFilter::Default),
    );
    assert_eq!(mail_ids(&s.replay), ["msg_5"]);
    // No mail flag on this arm: no mail lines, pending kept.
    let s = arm(&mut core, &agent("term_cc"), Some(&t), WatchArgs::default());
    assert!(mail_ids(&s.replay).is_empty());
}
