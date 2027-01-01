//! Doorbell cycle in the engine (doorbell design "Doorbell state machine", "Mailbox", R1, R2.5,
//! R3, R4): when `Core::bell_job` hands out a ring, where to, and when it stays silent. No Orca
//! process: `fold_bell` gets the answer a send would have had.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use bytes::Bytes;
use pernix_engine::core::{BellDone, BellJob, CoreError, RepoState};
use pernix_engine::events::{ActorKey, Audience, Meta};
use pernix_engine::orca::Published;
use pernix_engine::roots::Root;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{ArmCtx, BoardArg, CHANNEL, KeyRef, NO_ITEM, SLICE, Watch, WatchArgs};
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_model_name,
    parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::wire::{
    BoardQuery, EventIdent, FinishMessage, ForemanState, SubmitMessage, WatchAck,
};
use pernix_model::{
    Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, CreateItem, DocKind, DocSet,
    ItemId, ItemType, MediaType, MessageId, MessageKind, Millis, NewAttachment, StartArgs,
    StartAssignee, Status, Via,
};
use pernix_orca::bell::Outcome;
use pernix_orca::{OrcaState, Path as ReadPath, Reason, Run, Sections, Snapshot, Terminal, Worker};
use pernix_store::GitEnv;
use serde_json::Value;
use testutil::Scratch;
use tokio::sync::mpsc;

const REPO: &str = "pernix";
const T0: i64 = 1_000_000;
const SETTLE: i64 = 2_000;
const MIN: i64 = 60_000;
/// The watcher agent and its terminal row.
const A: &str = "term_00000000-0000-4000-8000-00000000000a";
/// A dispatched worker (attention notes).
const W: &str = "term_00000000-0000-4000-8000-00000000000b";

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
struct TestEntropy(AtomicU64);
impl Entropy for TestEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&n[..chunk.len()]);
        }
    }
}

struct Env {
    s: Scratch,
    main: PathBuf,
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
}

impl Env {
    fn new() -> Env {
        let s = Scratch::new();
        let main = s.repo("r");
        Env {
            s,
            main,
            clock: Arc::new(TestClock(AtomicI64::new(T0))),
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

    /// A core over the scratch repo; the same data dir each time (a restart).
    fn core(&self) -> Core {
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: self.main.clone(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(self.config(&self.s.root.join("data")), &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, "alice", None).unwrap();
        }
        core
    }

    fn set(&self, t: i64) {
        self.clock.0.store(t, Ordering::Relaxed);
    }
}

fn agent_actor(hd: &str) -> AgentActor {
    AgentActor {
        handle: parse_handle(hd).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    }
}

fn agent(hd: &str) -> Actor {
    Actor::Agent(agent_actor(hd))
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn channel(a: &Actor) -> Channel {
    match a {
        Actor::Agent(_) => Channel::CliTerminal,
        _ => Channel::Ui,
    }
}

fn create_as(core: &mut Core, k: &str, status: Status) -> ItemId {
    let item = CreateItem {
        status,
        ..create_item(k)
    };
    let mut out = Vec::new();
    core.create(
        item,
        parse_idem_key(k).unwrap(),
        &Actor::Human,
        Channel::Ui,
        &mut render(),
        &mut out,
    )
    .unwrap()
}

fn create_item(k: &str) -> CreateItem {
    CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(true),
        status: Status::Draft,
        title: k.into(),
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

fn command(core: &mut Core, id: ItemId, k: &str, kind: CommandKind, actor: &Actor) {
    let mut out = Vec::new();
    let c = Command {
        key: parse_idem_key(k).unwrap(),
        kind,
    };
    core.command(id, c, actor, channel(actor), &mut render(), &mut out)
        .unwrap();
}

/// A title edit: one history event.
fn title(core: &mut Core, id: ItemId, k: &str, actor: &Actor) {
    let kind = CommandKind::EditTitle { title: k.into() };
    command(core, id, k, kind, actor);
}

/// A thread opened by `actor` (agents may post, not edit titles).
fn post(core: &mut Core, id: ItemId, k: &str, actor: &Actor) {
    let p = pernix_model::NewPost {
        body: "q".into(),
        needs_reply: false,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    };
    command(core, id, k, CommandKind::OpenThread(p), actor);
}

fn human_title(core: &mut Core, id: ItemId, k: &str) {
    title(core, id, k, &Actor::Human);
}

fn term(handle: &str, pane: &str, pty: &str) -> Terminal {
    Terminal {
        handle: handle.into(),
        tab_id: "tab".into(),
        leaf_id: "leaf".into(),
        pane_key: pane.into(),
        pty_id: Some(pty.into()),
        recorded_pane_key: None,
        worktree_id: "wt1".into(),
        agent_identity: None,
        connected: true,
        writable: true,
        orphaned: false,
        last_output_at: None,
        incarnation: None,
    }
}

fn row_a() -> Terminal {
    term(A, "tab1:leaf1", "pty1")
}

fn coordinator(id: &str) -> Run {
    Run {
        id: id.into(),
        coordinator_handle: Some(A.into()),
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

fn published(up: bool, terms: Vec<Terminal>, runs: Vec<Run>, workers: Vec<Worker>) -> Published {
    let mut snap = Snapshot::empty();
    snap.terminals.rows = Arc::from(terms);
    snap.runs.rows = Arc::from(runs);
    snap.workers.rows = Arc::from(workers);
    let terms = Arc::new(TermIndex::build(
        &snap.terminals.rows,
        &snap.runs.rows,
        &snap.workers.rows,
    ));
    let state = if up {
        OrcaState::Connected {
            app_version: "1.4.278".into(),
            runtime_id: "rt".into(),
            protocol: Some(1),
            unread_hosts: 0,
            last_read: 1,
        }
    } else {
        OrcaState::Unavailable {
            reason: Reason::Unreachable,
            since: 1,
            last_good_read: Some(1),
        }
    };
    Published {
        snap: Arc::new(snap),
        state,
        paths: std::array::from_fn(|i| (ORDER[i], ReadPath::Socket)),
        fresh: Arc::new(std::array::from_fn(|_| AtomicU64::new(1))),
        terms,
        at: 1,
        endpoint: None,
    }
}

/// An Orca change as the API's `orca_changes` task applies it.
fn orca(core: &mut Core, up: bool, terms: Vec<Terminal>, runs: Vec<Run>) {
    let p = published(up, terms, runs, vec![]);
    core.sync_matrix(&p);
    core.watch_orca(&p.snap, &p.terms);
}

fn parse(b: &Bytes) -> (String, Value) {
    let t = std::str::from_utf8(b).unwrap();
    let ev = t.lines().find_map(|l| l.strip_prefix("event: ")).unwrap();
    let data = t.lines().find_map(|l| l.strip_prefix("data: ")).unwrap();
    (ev.to_owned(), serde_json::from_str(data).unwrap())
}

struct Stream {
    sid: u64,
    rx: mpsc::Receiver<Bytes>,
    replay: Vec<(String, Value)>,
}

impl Stream {
    fn live(&mut self) -> Vec<(String, Value)> {
        std::iter::from_fn(|| self.rx.try_recv().ok())
            .map(|b| parse(&b))
            .collect()
    }
}

fn kref<'a>(actor: &'a Actor, row: &'a Terminal) -> KeyRef<'a> {
    KeyRef {
        actor,
        pane: Some(&row.pane_key),
        pty: row.pty_id.as_deref(),
        wt: Some(&row.worktree_id),
    }
}

/// Agent A arms (`drain` or a stream) through replay.
fn arm(core: &mut Core, items: &[ItemId], drain: bool) -> Stream {
    let p = published(true, vec![], vec![], vec![]);
    let (actor, row) = (agent(A), row_a());
    let a = WatchArgs {
        items: items.to_vec(),
        drain,
        ..WatchArgs::default()
    };
    let (tx, rx) = mpsc::channel(CHANNEL);
    let sid = core
        .watch_arm_begin(kref(&actor, &row), &a, &p.snap, &p.terms, tx)
        .unwrap()
        .sid;
    while core.watch_arm_slice(sid, SLICE) {}
    let replay = core.watch_arm_finish(sid).iter().map(parse).collect();
    Stream { sid, rx, replay }
}

fn idents(frames: &[(String, Value)]) -> Vec<EventIdent> {
    frames
        .iter()
        .filter(|f| f.0 == "ev")
        .map(|f| {
            let id = &f.1["id"];
            EventIdent {
                item: ItemId::parse(id["item"].as_str().unwrap()).unwrap(),
                key: parse_idem_key(id["key"].as_str().unwrap()).unwrap(),
                group: u16::try_from(id["group"].as_u64().unwrap()).unwrap(),
            }
        })
        .collect()
}

/// Agent A acks `events` on stream `sid`.
fn ack(core: &mut Core, sid: u64, events: &[EventIdent], caught_up: bool) {
    let (actor, row) = (agent(A), row_a());
    let a = WatchAck {
        watch: sid,
        events: events.into(),
        caught_up,
    };
    let now = core.cfg().clock.now();
    core.watch_ack(kref(&actor, &row), &a, now).unwrap();
}

/// A's key subscribed to `it` with its replay acked and no live stream; returns the key.
fn subscribe(core: &mut Core, it: ItemId) -> u32 {
    let s = arm(core, &[it], false);
    ack(core, s.sid, &idents(&s.replay), false);
    core.watch().key_of(s.sid).unwrap()
}

/// Env, core with Orca up showing A's row, an item, A subscribed to it.
fn setup() -> (Env, Core, ItemId, u32) {
    let env = Env::new();
    let mut core = env.core();
    orca(&mut core, true, vec![row_a()], vec![]);
    let it = create_as(&mut core, "it", Status::Draft);
    let w = subscribe(&mut core, it);
    (env, core, it, w)
}

fn job(core: &mut Core, at: i64) -> Option<BellJob> {
    core.bell_job(Millis(at))
}

/// Takes the ring due at `at` and folds `out` for it; returns its mailbox and count.
fn ring(core: &mut Core, at: i64, out: Outcome) -> Option<(String, u32)> {
    let j = core.bell_job(Millis(at))?;
    let got = (j.ring.to.as_str().to_owned(), j.ring.events);
    let d = BellDone {
        w: j.w,
        since: j.since,
        to: j.ring.to,
        out,
    };
    core.fold_bell(d, Millis(at));
    Some(got)
}

fn since(core: &Core, w: u32) -> Option<Millis> {
    core.watch().state().keys[&w].bell.since
}

// ---- R1.1, R1.2 ----

#[test]
fn rings_once_after_settle() {
    let (env, mut c, it, w) = setup();
    let t1 = T0 + 10_000;
    env.set(t1);
    human_title(&mut c, it, "t1");
    assert_eq!(c.bell_due(), Some(Millis(t1 + SETTLE)));
    assert!(job(&mut c, t1 + SETTLE - 1).is_none());
    let j = job(&mut c, t1 + SETTLE).expect("due after the settle delay");
    assert_eq!((j.w, j.ring.to.as_str(), j.ring.events), (w, A, 1));
    // In flight: nothing else for the key.
    assert!(job(&mut c, t1 + SETTLE).is_none());
    c.fold_bell(
        BellDone {
            w,
            since: j.since,
            to: j.ring.to,
            out: Outcome::Accepted,
        },
        Millis(t1 + SETTLE),
    );
    assert!(job(&mut c, t1 + SETTLE + MIN).is_none());
    assert_eq!(c.bell_due(), Some(Millis(t1 + SETTLE + 30 * MIN)));
}

#[test]
fn burst_rings_once() {
    let (env, mut c, it, _) = setup();
    let t1 = T0 + 10_000;
    for (i, dt) in [0, 500, 1_500].into_iter().enumerate() {
        env.set(t1 + dt);
        human_title(&mut c, it, &format!("b{i}"));
    }
    assert_eq!(c.bell_due(), Some(Millis(t1 + SETTLE)));
    assert_eq!(
        ring(&mut c, t1 + SETTLE, Outcome::Accepted),
        Some((A.into(), 3))
    );
    assert!(job(&mut c, t1 + 10 * MIN).is_none());
}

#[test]
fn outstanding_sends_nothing_more() {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 1);
    human_title(&mut c, it, "one");
    let s = T0 + 1 + SETTLE;
    assert!(ring(&mut c, s, Outcome::Accepted).is_some());
    for (i, dt) in [10_000, 5 * MIN].into_iter().enumerate() {
        env.set(s + dt);
        human_title(&mut c, it, &format!("more{i}"));
        assert!(job(&mut c, s + dt + MIN + SETTLE).is_none(), "{dt}");
    }
    assert_eq!(c.bell_due(), Some(Millis(s + 30 * MIN)));
}

// ---- R1.3 ----

#[test]
fn live_stream_suppresses() {
    let (env, mut c, it, w) = setup();
    let mut s = arm(&mut c, &[], false);
    env.set(T0 + 5_000);
    human_title(&mut c, it, "live");
    assert_eq!(s.live().len(), 1);
    assert_eq!(c.bell_due(), None);
    assert!(job(&mut c, T0 + 60 * MIN).is_none());
    assert_eq!(since(&c, w), None);
    drop(s);
}

#[test]
fn stream_end_with_unacked_rings() {
    let (env, mut c, it, w) = setup();
    let mut s = arm(&mut c, &[], false);
    env.set(T0 + 5_000);
    human_title(&mut c, it, "unacked");
    assert_eq!(s.live().len(), 1);
    drop(s);
    // A closed stream is due now: the lane's next step sweeps it.
    assert_eq!(c.bell_due(), Some(Millis(0)));
    let end = T0 + 9_000;
    assert!(job(&mut c, end).is_none());
    assert_eq!(since(&c, w), Some(Millis(end)));
    assert_eq!(
        ring(&mut c, end + SETTLE, Outcome::Accepted),
        Some((A.into(), 1))
    );
}

#[test]
fn replay_dropped_mid_way_rings() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    let p = published(true, vec![], vec![], vec![]);
    let (actor, row) = (agent(A), row_a());
    let (tx, rx) = mpsc::channel(CHANNEL);
    let a = WatchArgs::default();
    let sid = c
        .watch_arm_begin(kref(&actor, &row), &a, &p.snap, &p.terms, tx)
        .unwrap()
        .sid;
    drop(rx);
    assert!(!c.watch_arm_slice(sid, SLICE));
    assert_eq!(since(&c, w), Some(Millis(T0 + 5_000)));
    assert!(c.watch().state().keys[&w].bell.blind);
    assert_eq!(c.bell_due(), Some(Millis(T0 + 5_000 + SETTLE)));
    assert!(ring(&mut c, T0 + 5_000 + SETTLE, Outcome::Accepted).is_some());
    let _ = it;
}

// ---- R1.4 ----

#[test]
fn self_and_prestart_events_never_ring() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    post(&mut c, it, "mine", &agent(A));
    // Before the subscription started (a clone's clock behind).
    env.set(T0 - 5_000);
    human_title(&mut c, it, "early");
    // Another item: no subscription.
    env.set(T0 + 6_000);
    let other = create_as(&mut c, "other", Status::Draft);
    human_title(&mut c, other, "elsewhere");
    assert_eq!(since(&c, w), None);
    assert_eq!(c.bell_due(), None);
    assert!(job(&mut c, T0 + 60 * MIN).is_none());
}

#[test]
fn draft_audience_never_rings() {
    let env = Env::new();
    let mut core = env.core();
    let it = create_as(&mut core, "it", Status::Draft);
    let index = core.index();
    let mut w = Watch::load(&env.s.root.join("solo.jsonl"), Millis(0), |_| true);
    let ctx = ArmCtx {
        index,
        boot: 7,
        now: Millis(0),
        orca: None,
        entropy: &pernix_engine::clock::OsEntropy,
    };
    let (tx, rx) = mpsc::channel(CHANNEL);
    let actor = agent(A);
    let k = KeyRef {
        actor: &actor,
        pane: None,
        pty: None,
        wt: None,
    };
    let args = WatchArgs {
        items: vec![it],
        ..WatchArgs::default()
    };
    let sid = w.arm_begin(k, &args, &ctx, tx).unwrap().sid;
    while w.arm_slice(sid, &ctx, &mut |id| Err(CoreError::NotFound(id)), SLICE) {}
    w.arm_finish(sid);
    drop(rx);
    let e = index.get(index.index(it).unwrap());
    let f = Bytes::from_static(b"event: ev\ndata: {}\n\n");
    let meta = |k: &str, audience| Meta {
        id: EventIdent {
            item: it,
            key: parse_idem_key(k).unwrap(),
            group: 0,
        },
        actor: ActorKey::Human,
        thread: None,
        audience,
        at: Millis(5),
    };
    let draft = Audience::Author(ActorKey::Agent(parse_handle(W).unwrap()));
    w.dispatch(index, e, &meta("draft", draft), &f);
    assert_eq!(w.bell_due(), None);
    w.dispatch(index, e, &meta("sent", Audience::All), &f);
    assert_eq!(w.bell_due(), Some(Millis(5 + SETTLE)));
}

// ---- R1.5 ----

#[test]
fn ack_to_head_ends_cycle() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    assert!(since(&c, w).is_some());
    let s = arm(&mut c, &[], false);
    assert_eq!(idents(&s.replay).len(), 1);
    ack(&mut c, s.sid, &idents(&s.replay), false);
    assert_eq!(since(&c, w), None);
    drop(s);
    assert!(job(&mut c, T0 + 60 * MIN).is_none());
    assert_eq!(since(&c, w), None);
}

#[test]
fn caught_up_ends_cycle() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    // A restart: the cycle loads `blind`, so acks alone cannot end it.
    drop(c);
    let mut c = env.core();
    assert!(c.watch().state().keys[&w].bell.blind);
    let s = arm(&mut c, &[], false);
    ack(&mut c, s.sid, &idents(&s.replay), false);
    assert!(
        since(&c, w).is_some(),
        "blind: a stream ack does not end it"
    );
    drop(s);
    let d = arm(&mut c, &[], true);
    assert_eq!(
        d.replay.last().map(|f| f.1.clone()),
        Some(Value::from("caught-up"))
    );
    ack(&mut c, d.sid, &idents(&d.replay), true);
    assert_eq!(since(&c, w), None);
}

/// Doorbell R5.1, R1.5: owed events of an item that no longer loads cannot be drained. The drain
/// reports the item and acks them, so its caught-up ack ends the cycle and nothing rings again.
#[test]
fn unreadable_item_drain_ends_cycle() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    assert_eq!(
        ring(&mut c, T0 + 5_000 + SETTLE, Outcome::Accepted),
        Some((A.into(), 1))
    );
    let dir = find_dir(&env.main, &it.to_string()).expect("item dir");
    std::fs::write(dir.join("qa.jsonl"), "{\"run\":0}\n").unwrap();
    env.set(T0 + 6_000);
    let d = arm(&mut c, &[], true);
    let frames: Vec<Value> = d.replay.iter().map(|f| f.1.clone()).collect();
    assert_eq!(
        frames,
        [
            serde_json::json!({"unreadable": {"item": it.to_string()}}),
            Value::from("caught-up")
        ],
    );
    ack(&mut c, d.sid, &idents(&d.replay), true);
    assert_eq!(since(&c, w), None);
    assert!(job(&mut c, T0 + 60 * MIN).is_none());
    drop(d);
    // Nothing owed any more: no report.
    let d = arm(&mut c, &[], true);
    assert_eq!(d.replay.len(), 1, "{:?}", d.replay);
}

/// Doorbell R5.1: a load error that is not corruption acks nothing and reports nothing. The
/// cycle still ends, and the events replay once the item loads again.
#[test]
fn transient_load_error_keeps_events() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let dir = find_dir(&env.main, &it.to_string()).expect("item dir");
    let away = dir.with_extension("away");
    std::fs::rename(&dir, &away).unwrap();
    env.set(T0 + 6_000);
    let d = arm(&mut c, &[], true);
    let frames: Vec<Value> = d.replay.iter().map(|f| f.1.clone()).collect();
    assert_eq!(frames, [Value::from("caught-up")]);
    ack(&mut c, d.sid, &idents(&d.replay), true);
    assert_eq!(since(&c, w), None);
    assert!(job(&mut c, T0 + 60 * MIN).is_none());
    drop(d);
    std::fs::rename(&away, &dir).unwrap();
    let d = arm(&mut c, &[], true);
    assert_eq!(idents(&d.replay).len(), 1, "{:?}", d.replay);
}

/// The directory named `name` under `root`.
fn find_dir(root: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(root).ok()?.flatten().find_map(|e| {
        let p = e.path();
        if !p.is_dir() {
            return None;
        }
        if e.file_name() == name {
            return Some(p);
        }
        find_dir(&p, name)
    })
}

#[test]
fn event_after_marker_starts_new_cycle() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "before");
    let d = arm(&mut c, &[], true);
    assert_eq!(idents(&d.replay).len(), 1);
    // The drain ended at its marker: a later event is owed, not sent.
    env.set(T0 + 6_000);
    human_title(&mut c, it, "after");
    env.set(T0 + 7_000);
    ack(&mut c, d.sid, &idents(&d.replay), true);
    assert_eq!(since(&c, w), Some(Millis(T0 + 7_000)));
    let b = &c.watch().state().keys[&w].bell;
    assert_eq!((b.events, b.owed.len(), b.sent_at), (1, 1, None));
    assert_eq!(
        ring(&mut c, T0 + 7_000 + SETTLE, Outcome::Accepted),
        Some((A.into(), 1))
    );
}

/// R1-F3: a send in flight while its cycle ends and the next opens folds nothing into the new
/// cycle; R4.1 spacing still counts from that send.
#[test]
fn fold_from_previous_cycle_ignored() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    let j = job(&mut c, s).expect("due");
    let d = arm(&mut c, &[], true);
    env.set(s + 200);
    human_title(&mut c, it, "after");
    env.set(s + 300);
    ack(&mut c, d.sid, &idents(&d.replay), true);
    assert_eq!(since(&c, w), Some(Millis(s + 300)));
    c.fold_bell(
        BellDone {
            w,
            since: j.since,
            to: j.ring.to,
            out: Outcome::Accepted,
        },
        Millis(s + 400),
    );
    let b = &c.watch().state().keys[&w].bell;
    assert_eq!((b.first_at, b.out, b.inflight), (None, None, false));
    assert_eq!(c.bell_due(), Some(Millis(s + MIN)));
    assert_eq!(
        ring(&mut c, s + MIN, Outcome::Accepted),
        Some((A.into(), 1))
    );
}

// ---- R1.7 ----

#[test]
fn restart_no_storm() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::Accepted).is_some());
    drop(c);
    env.set(s + 2 * MIN);
    let mut c = env.core();
    orca(&mut c, true, vec![row_a()], vec![]);
    let b = &c.watch().state().keys[&w].bell;
    assert_eq!(
        (b.blind, b.first_at, b.sent_at),
        (true, Some(Millis(s)), Some(Millis(s)))
    );
    assert!(job(&mut c, s + 2 * MIN).is_none());
    assert!(job(&mut c, s + 30 * MIN - 1).is_none());
    assert_eq!(
        ring(&mut c, s + 30 * MIN, Outcome::Accepted),
        Some((A.into(), 1))
    );
    assert!(job(&mut c, s + 300 * MIN).is_none());
}

#[test]
fn restart_unrung_cycle_rings() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    drop(c);
    env.set(T0 + 5_500);
    let mut c = env.core();
    assert_eq!(since(&c, w), Some(Millis(T0 + 5_000)));
    // No Orca publish yet since the restart: no mailbox.
    assert!(job(&mut c, T0 + 5_000 + SETTLE).is_none());
    orca(&mut c, true, vec![row_a()], vec![]);
    assert!(ring(&mut c, T0 + 5_000 + SETTLE, Outcome::Accepted).is_some());
}

// ---- R1.8 (Q2 O1, DB6) ----

#[test]
fn attention_note_durable_and_rings() {
    let env = Env::new();
    let mut c = env.core();
    orca(
        &mut c,
        true,
        vec![row_a(), term(W, "tab2:leaf2", "pty2")],
        vec![],
    );
    let it = create_as(&mut c, "it", Status::Planned);
    let start = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: parse_task_id("task_000000000001").unwrap(),
            worktree: "/tmp/wt".into(),
            actor: agent_actor(W),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    });
    command(&mut c, it, "st", start, &Actor::Human);
    let w = subscribe(&mut c, it);
    // The worker's terminal is gone: one attention notice, journaled for A's key.
    env.set(T0 + 5_000);
    let p = published(true, vec![row_a()], vec![], vec![]);
    c.sync_matrix(&p);
    c.watch_orca(&p.snap, &p.terms);
    c.observe_orca(&p);
    assert_eq!(
        c.watch().state().keys[&w].notes.get(&it).map(Vec::len),
        Some(1)
    );
    assert_eq!(since(&c, w), Some(Millis(T0 + 5_000)));
    // The notice plus the record's `system` end (assignee-start R6.6 as amended).
    assert_eq!(
        ring(&mut c, T0 + 5_000 + SETTLE, Outcome::Accepted),
        Some((A.into(), 2))
    );
    // Durable: after a restart the next arm replays it as an attention line.
    drop(c);
    let mut c = env.core();
    let s = arm(&mut c, &[], false);
    let att: Vec<&Value> = s
        .replay
        .iter()
        .filter(|f| f.1["kind"] == "attention")
        .map(|f| &f.1)
        .collect();
    assert_eq!(att.len(), 1, "{:?}", s.replay);
    assert_eq!(att[0]["detail"]["attention"]["reason"], "terminal-gone");
    assert_eq!(
        att[0]["detail"]["attention"]["dispatch"],
        "ctx_000000000001"
    );
    ack(&mut c, s.sid, &idents(&s.replay), false);
    assert!(c.watch().state().keys[&w].notes.values().all(Vec::is_empty));
    drop(s);
    assert!(arm(&mut c, &[], false).replay.is_empty());
}

/// R3-2: a foreman's `doc approve --via auto-approve` rings the Spec coordinator, whose
/// terminal carries a live worker row in Orca 1.4.285's terms (dispatch `pending`, terminal
/// `retained`, liveness `unverifiable`).
#[test]
fn doc_approved_by_foreman_rings_coordinator() {
    let env = Env::new();
    let mut c = env.core();
    let fm = Actor::Agent(AgentActor {
        foreman: true,
        ..agent_actor(W)
    });
    let mut item = CreateItem {
        ty: ItemType::Spec,
        needs_qa: None,
        auto_approve: Some(DocSet::NONE.with(DocKind::Requirements)),
        ..create_item("spec")
    };
    item.status = Status::Planned;
    let mut out = Vec::new();
    let it = c
        .create(
            item,
            parse_idem_key("spec").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    let start = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: parse_task_id("task_000000000001").unwrap(),
            worktree: "/tmp/wt".into(),
            actor: agent_actor(A),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    });
    command(&mut c, it, "st", start, &Actor::Human);
    let s = c.stage(it, b"# R\n", &MediaType::Markdown).unwrap();
    let file = NewAttachment {
        name: "requirements.md".into(),
        media: MediaType::Markdown,
        size: s.size,
        hash: s.hash,
        lines: s.lines,
    };
    let hash = file.hash;
    let doc = DocKind::Requirements;
    command(
        &mut c,
        it,
        "up",
        CommandKind::UploadDoc {
            doc,
            file,
            cases: None,
        },
        &agent(A),
    );
    command(&mut c, it, "sb", CommandKind::SubmitDoc { doc }, &agent(A));
    let mut w = Worker {
        dispatch_id: "ctx_000000000001".into(),
        task_id: Some("task_000000000001".into()),
        run_id: Some("run_pernix".into()),
        terminal_handle: Some(A.into()),
        terminal_state: Some("retained".into()),
        dispatch_status: Some("pending".into()),
        worktree_id: None,
        liveness: Some("unverifiable".into()),
        liveness_source: None,
        observed_at: None,
        outcome: Some("in_progress".into()),
        requires_action: None,
        incarnation: None,
    };
    let p = published(
        true,
        vec![row_a(), term(W, "tab2:leaf2", "pty2")],
        vec![],
        vec![w.clone()],
    );
    c.sync_matrix(&p);
    c.watch_orca(&p.snap, &p.terms);
    subscribe(&mut c, it);
    env.set(T0 + 10_000);
    let approve = CommandKind::ApproveDoc {
        doc,
        hash,
        via: Via::AutoApprove,
        quote: None,
    };
    command(&mut c, it, "ap", approve, &fm);
    assert_eq!(
        ring(&mut c, T0 + 10_000 + SETTLE, Outcome::Accepted),
        Some((A.into(), 1))
    );
    // The same row settled by Orca (`circuit_broken`): a coordinator that is no longer a live
    // worker is not rung there.
    w.dispatch_status = Some("circuit_broken".into());
    let p = published(true, vec![row_a()], vec![], vec![w]);
    c.sync_matrix(&p);
    c.watch_orca(&p.snap, &p.terms);
    env.set(T0 + 40 * MIN);
    human_title(&mut c, it, "t2");
    assert!(job(&mut c, T0 + 40 * MIN + SETTLE).is_none());
}

// ---- R2.5, R3 ----

#[test]
fn no_row_or_orca_down_no_send_then_rings() {
    let (env, mut c, it, w) = setup();
    orca(&mut c, true, vec![], vec![]);
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let due = T0 + 5_000 + SETTLE;
    assert!(job(&mut c, due).is_none(), "no terminal row");
    assert_eq!(c.bell_due(), None, "waits for the next Orca change");
    orca(&mut c, false, vec![row_a()], vec![]);
    assert!(job(&mut c, due).is_none(), "Orca down");
    orca(&mut c, true, vec![row_a()], vec![]);
    assert_eq!(ring(&mut c, due, Outcome::Accepted), Some((A.into(), 1)));
    assert!(since(&c, w).is_some());
}

#[test]
fn not_found_not_resent_same_mailbox() {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::NotFound).is_some());
    assert_eq!(c.bell_due(), None);
    assert!(job(&mut c, s + 60 * MIN).is_none());
    orca(&mut c, true, vec![row_a()], vec![]);
    env.set(s + 61 * MIN);
    human_title(&mut c, it, "more");
    assert!(job(&mut c, s + 120 * MIN).is_none());
}

#[test]
fn mailbox_change_rings_again() {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert_eq!(ring(&mut c, s, Outcome::Accepted), Some((A.into(), 1)));
    // A becomes a run's coordinator: its mailbox is `run:<id>` now.
    orca(&mut c, true, vec![row_a()], vec![coordinator("run_c1")]);
    assert_eq!(c.bell_due(), Some(Millis(s + MIN)));
    assert_eq!(
        ring(&mut c, s + MIN, Outcome::Accepted),
        Some(("run:run_c1".into(), 1))
    );
    // Once per change: the second send of the cycle was it.
    assert!(job(&mut c, s + 300 * MIN).is_none());
}

// ---- R4 ----

#[test]
fn spacing_60s() {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::NotFound).is_some());
    orca(&mut c, true, vec![row_a()], vec![coordinator("run_c1")]);
    assert!(job(&mut c, s + MIN - 1).is_none());
    assert_eq!(
        ring(&mut c, s + MIN, Outcome::Accepted),
        Some(("run:run_c1".into(), 1))
    );
}

/// R1-F1: R4.1 spacing holds across a cycle end (a drain's `caughtUp` with an event after
/// the marker, then a stream ack to head followed by a new event).
#[test]
fn spacing_60s_across_cycles() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::Accepted).is_some());
    let d = arm(&mut c, &[], true);
    env.set(s + 2_000);
    human_title(&mut c, it, "after");
    env.set(s + 3_000);
    ack(&mut c, d.sid, &idents(&d.replay), true);
    assert_eq!(since(&c, w), Some(Millis(s + 3_000)));
    assert!(job(&mut c, s + 3_000 + SETTLE).is_none());
    assert_eq!(c.bell_due(), Some(Millis(s + MIN)));
    let s2 = s + MIN;
    assert!(ring(&mut c, s2, Outcome::Accepted).is_some());
    // A stream acks to head (`quiet`), then a new event: still 60 s from the last send.
    let st = arm(&mut c, &[], false);
    ack(&mut c, st.sid, &idents(&st.replay), false);
    assert_eq!(since(&c, w), None);
    drop(st);
    env.set(s2 + 1_000);
    human_title(&mut c, it, "next");
    assert!(job(&mut c, s2 + 1_000 + SETTLE).is_none());
    assert_eq!(c.bell_due(), Some(Millis(s2 + MIN)));
}

/// R1-F1, R1.7: the last send time survives a cycle end and a restart (load rewrites).
#[test]
fn spacing_60s_across_restart() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::Accepted).is_some());
    let st = arm(&mut c, &[], false);
    ack(&mut c, st.sid, &idents(&st.replay), false);
    assert_eq!(since(&c, w), None);
    drop(st);
    drop(c);
    env.set(s + 10_000);
    let mut c = env.core();
    orca(&mut c, true, vec![row_a()], vec![]);
    human_title(&mut c, it, "restarted");
    assert!(job(&mut c, s + 10_000 + SETTLE).is_none());
    assert_eq!(c.bell_due(), Some(Millis(s + MIN)));
    // A second restart (a second rewrite) keeps it too.
    drop(c);
    let mut c = env.core();
    orca(&mut c, true, vec![row_a()], vec![]);
    assert!(job(&mut c, s + MIN - 1).is_none());
    assert!(ring(&mut c, s + MIN, Outcome::Accepted).is_some());
}

/// Flaps A's run row every minute for 3 h and counts sends per mailbox; `first` answers the
/// first send.
fn flap(first: Outcome) -> std::collections::HashMap<String, u32> {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    let mut n = std::collections::HashMap::new();
    let (mb, _) = ring(&mut c, s, first).expect("first send");
    *n.entry(mb).or_insert(0) += 1;
    for i in 1..=180 {
        let runs = if i % 2 == 1 {
            vec![coordinator("run_c1")]
        } else {
            vec![]
        };
        orca(&mut c, true, vec![row_a()], runs);
        if let Some((mb, _)) = ring(&mut c, s + i * MIN, Outcome::Accepted) {
            *n.entry(mb).or_insert(0) += 1;
        }
    }
    n
}

/// R1-F2: a flapping run row moves the mailbox back and forth; R4.3 (<= 2 per mailbox per
/// cycle) and R3.3 (a not-found mailbox is never rung again this cycle) still hold.
#[test]
fn mailbox_flap_bounded() {
    let n = flap(Outcome::Accepted);
    assert!(n.values().all(|v| *v <= 2), "{n:?}");
    assert_eq!(n.get("run:run_c1"), Some(&2), "{n:?}");
    let n = flap(Outcome::NotFound);
    assert_eq!(n.get(A), Some(&1), "{n:?}");
    assert!(n.values().all(|v| *v <= 2), "{n:?}");
}

#[test]
fn rering_once_at_30min() {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::Held).is_some());
    assert!(job(&mut c, s + 30 * MIN - 1).is_none());
    assert_eq!(
        ring(&mut c, s + 30 * MIN, Outcome::Accepted),
        Some((A.into(), 1))
    );
    assert_eq!(c.bell_due(), None);
    assert!(job(&mut c, s + 300 * MIN).is_none());
}

#[test]
fn two_ignored_sends_then_silence() {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "one");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::Accepted).is_some());
    // Both delivered (a timed-out send re-arms on the next event: `event_after_timeouts_rings`).
    assert!(ring(&mut c, s + 30 * MIN, Outcome::Held).is_some());
    env.set(s + 40 * MIN);
    human_title(&mut c, it, "two");
    orca(&mut c, true, vec![row_a()], vec![]);
    assert!(job(&mut c, s + 300 * MIN).is_none());
    assert_eq!(c.bell_due(), None);
    // Nothing was marked delivered: the next arm replays both events.
    let r = arm(&mut c, &[], false);
    assert_eq!(idents(&r.replay).len(), 2, "{:?}", r.replay);
}

/// R2-F1: a drain replays 64+ lines, so `owed` is full with pre-marker ids; an event after the
/// marker still opens a new cycle at `caughtUp` and rings (R1.1).
#[test]
fn post_marker_event_after_full_owed_rings() {
    let (env, mut c, it, w) = setup();
    env.set(T0 + 5_000);
    for i in 0..70 {
        human_title(&mut c, it, &format!("owed{i}"));
    }
    let d = arm(&mut c, &[], true);
    assert_eq!(idents(&d.replay).len(), 70);
    env.set(T0 + 6_000);
    human_title(&mut c, it, "after");
    env.set(T0 + 7_000);
    ack(&mut c, d.sid, &idents(&d.replay), false);
    ack(&mut c, d.sid, &[], true);
    assert_eq!(since(&c, w), Some(Millis(T0 + 7_000)));
    assert!(ring(&mut c, T0 + 7_000 + SETTLE, Outcome::Accepted).is_some());
    // Only a completed drain ends it: a stream ack to head does not (the event overflowed).
    let r = arm(&mut c, &[], false);
    assert_eq!(idents(&r.replay).len(), 1, "{:?}", r.replay);
}

/// R2-F3: the mailbox flaps away and back within the 60 s spacing; the 30 min re-ring to the
/// first mailbox still comes with no further Orca change (R4.2).
#[test]
fn mailbox_flap_back_keeps_rering() {
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert_eq!(ring(&mut c, s, Outcome::Accepted), Some((A.into(), 1)));
    env.set(s + 30_000);
    orca(&mut c, true, vec![row_a()], vec![coordinator("run_c1")]);
    env.set(s + 40_000);
    orca(&mut c, true, vec![row_a()], vec![]);
    assert!(job(&mut c, s + MIN).is_none());
    assert_eq!(c.bell_due(), Some(Millis(s + 30 * MIN)));
    assert_eq!(
        ring(&mut c, s + 30 * MIN, Outcome::Accepted),
        Some((A.into(), 1))
    );
}

/// R3-2: two sends of a cycle time out, the second to a moved mailbox. A doc approval after
/// them still rings within the 60 s spacing.
#[test]
fn event_after_timeouts_rings() {
    let timeout = || Outcome::Failed(pernix_orca::bell::Code::Timeout);
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert_eq!(ring(&mut c, s, timeout()), Some((A.into(), 1)));
    orca(&mut c, true, vec![row_a()], vec![coordinator("run_c1")]);
    assert_eq!(
        ring(&mut c, s + MIN, timeout()),
        Some(("run:run_c1".into(), 1))
    );
    assert_eq!(c.bell_due(), Some(Millis(s + 2 * MIN)));
    env.set(s + 2 * MIN);
    human_title(&mut c, it, "approved");
    assert_eq!(c.bell_due(), Some(Millis(s + 2 * MIN)));
    assert_eq!(
        ring(&mut c, s + 2 * MIN, Outcome::Accepted),
        Some(("run:run_c1".into(), 2))
    );
    // Accepted: the next event waits for the drain or the 30 min re-ring.
    env.set(s + 3 * MIN);
    human_title(&mut c, it, "later");
    assert!(job(&mut c, s + 29 * MIN).is_none());
}

/// R3-2 (review F1, F2): an event owed while the second send (the 30 min re-ring) runs, which then times out,
/// still rings within the 60 s spacing; the rearm is journaled, so it survives a restart.
#[test]
fn event_during_timed_out_send_rings() {
    let timeout = || Outcome::Failed(pernix_orca::bell::Code::Timeout);
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert_eq!(ring(&mut c, s, timeout()), Some((A.into(), 1)));
    let r = s + 30 * MIN;
    let j = job(&mut c, r).expect("the 30 min re-ring");
    env.set(r + 1_000);
    human_title(&mut c, it, "approved");
    let d = BellDone {
        w: j.w,
        since: j.since,
        to: j.ring.to,
        out: timeout(),
    };
    c.fold_bell(d, Millis(r + 2_000));
    assert_eq!(c.bell_due(), Some(Millis(r + MIN + 2_000)));
    drop(c);
    let mut c = env.core();
    orca(&mut c, true, vec![row_a()], vec![]);
    assert!(job(&mut c, r + MIN + 1_999).is_none());
    assert_eq!(
        ring(&mut c, r + MIN + 2_000, Outcome::Accepted).map(|r| r.0),
        Some(A.into())
    );
}

/// R3-2, R4.1 (review F3): timeouts with a new event each time, before or during the send,
/// ring at most once per 60 s.
#[test]
fn timeouts_with_events_ring_once_per_minute() {
    let timeout = || Outcome::Failed(pernix_orca::bell::Code::Timeout);
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let mut t = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, t, timeout()).is_some());
    for i in 0..6 {
        env.set(t + 1_000);
        human_title(&mut c, it, &format!("e{i}"));
        assert!(job(&mut c, t + MIN - 1).is_none(), "round {i}");
        t += MIN;
        let j = job(&mut c, t).expect("rings after the spacing");
        assert!(job(&mut c, t).is_none());
        if i % 2 == 1 {
            env.set(t);
            human_title(&mut c, it, &format!("during{i}"));
        }
        let d = BellDone {
            w: j.w,
            since: j.since,
            to: j.ring.to,
            out: timeout(),
        };
        c.fold_bell(d, Millis(t));
    }
}

/// Failed and timed-out sends use up neither of the two sends: tried again after 1, 2, 4, 8,
/// then every 16 min, also after a restart, until one is accepted. Then the usual one re-ring.
#[test]
fn failed_sends_retried_until_accepted() {
    use pernix_orca::bell::Code;
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "merged");
    let mut t = T0 + 5_000 + SETTLE;
    for (i, wait) in [1, 2, 4, 8, 16, 16, 16].into_iter().enumerate() {
        let code = if i % 2 == 0 {
            Code::Timeout
        } else {
            Code::Exit
        };
        let got = ring(&mut c, t, Outcome::Failed(code));
        assert_eq!(got, Some((A.into(), 1)), "send {i}");
        if i == 3 {
            drop(c);
            c = env.core();
            // A second load reads what the first one rewrote.
            drop(c);
            c = env.core();
            orca(&mut c, true, vec![row_a()], vec![]);
        }
        assert_eq!(c.bell_due(), Some(Millis(t + wait * MIN)), "send {i}");
        assert!(job(&mut c, t + wait * MIN - 1).is_none());
        t += wait * MIN;
    }
    assert!(ring(&mut c, t, Outcome::Accepted).is_some());
    assert_eq!(c.bell_due(), Some(Millis(t + 30 * MIN)));
    // The re-ring fails too: tried again, and the accepted one is the last.
    t += 30 * MIN;
    assert!(ring(&mut c, t, Outcome::Failed(Code::Timeout)).is_some());
    assert!(ring(&mut c, t + MIN, Outcome::Accepted).is_some());
    assert_eq!(c.bell_due(), None);
    assert!(job(&mut c, t + 600 * MIN).is_none());
}

/// An accepted send to the old mailbox does not hold back retries to the new one.
#[test]
fn failed_send_to_moved_mailbox_retried() {
    let timeout = || Outcome::Failed(pernix_orca::bell::Code::Timeout);
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    assert!(ring(&mut c, s, Outcome::Accepted).is_some());
    orca(&mut c, true, vec![row_a()], vec![coordinator("run_c1")]);
    assert!(ring(&mut c, s + MIN, timeout()).is_some());
    assert_eq!(
        ring(&mut c, s + 2 * MIN, Outcome::Accepted),
        Some(("run:run_c1".into(), 1))
    );
    assert!(job(&mut c, s + 300 * MIN).is_none());
}

/// R3.5: a moved mailbox is rung after the 60 s spacing, not after the grown wait.
#[test]
fn moved_mailbox_does_not_wait_for_backoff() {
    let timeout = || Outcome::Failed(pernix_orca::bell::Code::Timeout);
    let (env, mut c, it, _) = setup();
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    let s = T0 + 5_000 + SETTLE;
    for m in [0, 1, 3, 7, 15] {
        assert!(ring(&mut c, s + m * MIN, timeout()).is_some());
    }
    assert_eq!(c.bell_due(), Some(Millis(s + 31 * MIN)));
    orca(&mut c, true, vec![row_a()], vec![coordinator("run_c1")]);
    assert_eq!(
        ring(&mut c, s + 16 * MIN, Outcome::Accepted),
        Some(("run:run_c1".into(), 1))
    );
}

/// The `attention` flag on the item page.
fn attention(c: &mut Core, it: ItemId) -> Option<Value> {
    let mut out = Vec::new();
    c.item(it, &Actor::Human, Channel::Ui, &mut render(), &mut out)
        .unwrap();
    let v: Value = serde_json::from_slice(&out).unwrap();
    let flags = v["flags"].as_array().unwrap();
    flags.iter().find(|f| f["kind"] == "attention").cloned()
}

/// Goal "shows on the board": the item of an agent no send reaches for 15 min is flagged; an
/// accepted send, a drain and a stream each clear it.
#[test]
fn unreachable_agent_flags_its_item() {
    let timeout = || Outcome::Failed(pernix_orca::bell::Code::Timeout);
    for clear in ["accepted", "drain", "stream"] {
        let env = Env::new();
        let mut c = env.core();
        let p = published(true, vec![busy_a()], vec![], vec![]);
        c.sync_matrix(&p);
        c.watch_orca(&p.snap, &p.terms);
        let it = create_as(&mut c, "it", Status::Planned);
        start(&mut c, it, 1, A);
        c.observe_orca(&p);
        let w = subscribe(&mut c, it);
        env.set(T0 + 5_000);
        human_title(&mut c, it, "owed");
        let s = T0 + 5_000 + SETTLE;
        for m in [0, 1, 3, 7] {
            env.set(s + m * MIN);
            assert!(ring(&mut c, s + m * MIN, timeout()).is_some());
        }
        env.set(s + 15 * MIN - 1);
        assert_eq!(attention(&mut c, it), None);
        env.set(s + 15 * MIN);
        let f = attention(&mut c, it).expect("flagged");
        assert_eq!(f["reason"], "agent-unreachable");
        assert_eq!(f["raisedAt"], s + 15 * MIN);
        assert!(!c.watch().state().keys[&w].bell.told);
        // The next failure writes the one log line (an agent without an item has only that).
        assert!(ring(&mut c, s + 15 * MIN, timeout()).is_some());
        assert!(c.watch().state().keys[&w].bell.told);
        match clear {
            "accepted" => {
                env.set(s + 31 * MIN);
                assert!(ring(&mut c, s + 31 * MIN, Outcome::Accepted).is_some());
            }
            "drain" => {
                let d = arm(&mut c, &[], true);
                ack(&mut c, d.sid, &idents(&d.replay), true);
                assert_eq!(since(&c, w), None);
            }
            _ => drop(arm(&mut c, &[], false)),
        }
        env.set(s + 40 * MIN);
        assert_eq!(attention(&mut c, it), None, "{clear}");
        assert!(!c.watch().state().keys[&w].bell.told);
    }
}

/// Start of `it` by the worker on `handle`, with dispatch number `n`.
fn start(core: &mut Core, it: ItemId, n: u8, handle: &str) {
    let start = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id(&format!("ctx_00000000000{n}")).unwrap(),
            task: parse_task_id(&format!("task_00000000000{n}")).unwrap(),
            worktree: "/tmp/wt".into(),
            actor: agent_actor(handle),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    });
    command(core, it, &format!("st{n}"), start, &Actor::Human);
}

/// A's row with output after the start: no `no-heartbeat` flag in the way.
fn busy_a() -> Terminal {
    Terminal {
        last_output_at: Some(T0 + 1),
        ..row_a()
    }
}

/// `setup` with `it` assigned to A, and the time A's first ring for an owed event is due.
fn assigned() -> (Env, Core, ItemId, u32, i64) {
    let env = Env::new();
    let mut c = env.core();
    let p = published(true, vec![busy_a()], vec![], vec![]);
    c.sync_matrix(&p);
    c.watch_orca(&p.snap, &p.terms);
    let it = create_as(&mut c, "it", Status::Planned);
    start(&mut c, it, 1, A);
    c.observe_orca(&p);
    let w = subscribe(&mut c, it);
    env.set(T0 + 5_000);
    human_title(&mut c, it, "owed");
    (env, c, it, w, T0 + 5_000 + SETTLE)
}

/// When the item page shows `agent-unreachable` as raised, read at `at`.
fn unreachable(env: &Env, c: &mut Core, it: ItemId, at: i64) -> Option<i64> {
    env.set(at);
    let f = attention(c, it).filter(|f| f["reason"] == "agent-unreachable")?;
    f["raisedAt"].as_i64()
}

fn timeout() -> Outcome {
    Outcome::Failed(pernix_orca::bell::Code::Timeout)
}

/// BELL-1: a not-found answer alone starts the unreachable time. Nothing is sent again (R3.3);
/// the next Orca change writes the log line, as no later send can.
#[test]
fn not_found_flags_without_resend() {
    let (env, mut c, it, w, s) = assigned();
    assert!(ring(&mut c, s, Outcome::NotFound).is_some());
    assert_eq!(unreachable(&env, &mut c, it, s + 15 * MIN - 1), None);
    let raised = Some(s + 15 * MIN);
    assert_eq!(unreachable(&env, &mut c, it, s + 15 * MIN), raised);
    assert_eq!(unreachable(&env, &mut c, it, s + 120 * MIN), raised);
    assert_eq!(c.watch().bell_due(), None);
    assert!(job(&mut c, s + 120 * MIN).is_none());
    assert!(!c.watch().state().keys[&w].bell.told);
    orca(&mut c, true, vec![row_a()], vec![]);
    assert!(c.watch().state().keys[&w].bell.told);
    // A stream clears it. An event owed after that still has no send: the time starts again.
    drop(arm(&mut c, &[], false));
    assert_eq!(unreachable(&env, &mut c, it, s + 121 * MIN), None);
    human_title(&mut c, it, "more");
    assert!(job(&mut c, s + 136 * MIN).is_none());
    let raised = Some(s + 136 * MIN);
    assert_eq!(unreachable(&env, &mut c, it, s + 136 * MIN), raised);
}

/// BELL-2: after a timeout then not-found nothing more is sent, and the flag counts from the
/// timeout, also after a restart (the second load reads what the first one rewrote).
#[test]
fn timeout_then_not_found_keeps_flag() {
    let (env, mut c, it, _, s) = assigned();
    assert!(ring(&mut c, s, timeout()).is_some());
    assert!(ring(&mut c, s + MIN, Outcome::NotFound).is_some());
    let raised = Some(s + 15 * MIN);
    assert_eq!(unreachable(&env, &mut c, it, s + 120 * MIN), raised);
    assert_eq!(c.watch().bell_due(), None);
    assert!(job(&mut c, s + 120 * MIN).is_none());
    for _ in 0..2 {
        drop(c);
        c = env.core();
    }
    let p = published(true, vec![busy_a()], vec![], vec![]);
    c.sync_matrix(&p);
    c.watch_orca(&p.snap, &p.terms);
    c.observe_orca(&p);
    assert_eq!(unreachable(&env, &mut c, it, s + 120 * MIN), raised);
    assert!(job(&mut c, s + 120 * MIN).is_none());
}

/// Orca's row of the worker `assigned` started on A.
fn worker_a(status: &str) -> Worker {
    Worker {
        dispatch_id: "ctx_000000000001".into(),
        task_id: Some("task_000000000001".into()),
        run_id: None,
        terminal_handle: Some(A.into()),
        terminal_state: Some("retained".into()),
        dispatch_status: Some(status.into()),
        worktree_id: None,
        liveness: None,
        liveness_source: None,
        observed_at: None,
        outcome: None,
        requires_action: None,
        incarnation: None,
    }
}

/// BELL-2: a settled worker is never rung, so its still open item is not flagged.
#[test]
fn settled_worker_is_not_flagged() {
    let (env, mut c, it, _, s) = assigned();
    for m in [0, 1, 3, 7, 15] {
        assert!(ring(&mut c, s + m * MIN, timeout()).is_some());
    }
    let raised = Some(s + 15 * MIN);
    assert_eq!(unreachable(&env, &mut c, it, s + 16 * MIN), raised);
    let p = published(true, vec![row_a()], vec![], vec![worker_a("completed")]);
    c.sync_matrix(&p);
    c.watch_orca(&p.snap, &p.terms);
    assert_eq!(unreachable(&env, &mut c, it, s + 16 * MIN), None);
    assert!(job(&mut c, s + 300 * MIN).is_none());
    assert_eq!(c.watch().bell_due(), None);
    assert_eq!(unreachable(&env, &mut c, it, s + 300 * MIN), None);
}

/// BELL-3: the dead-worker notice of another item adds to what A is owed and keeps A's failing
/// run, so A's own item stays flagged since the same time.
#[test]
fn dead_worker_notice_keeps_failing_run() {
    let (env, mut c, it, w, s) = assigned();
    let rows = || vec![row_a(), term(W, "tab2:leaf2", "pty2")];
    orca(&mut c, true, rows(), vec![]);
    let other = create_as(&mut c, "other", Status::Planned);
    start(&mut c, other, 2, W);
    subscribe(&mut c, other);
    // Whatever that stream delivered, A is owed this one.
    human_title(&mut c, it, "owed2");
    // W, started on `other`, is rung too.
    for m in [0, 1, 3, 7, 15] {
        while ring(&mut c, s + m * MIN, timeout()).is_some() {}
    }
    let raised = Some(s + 15 * MIN);
    assert_eq!(unreachable(&env, &mut c, it, s + 16 * MIN), raised);
    let before = c.watch().state().keys[&w].bell.clone();
    assert!(before.told && !before.owed.is_empty());
    // W's terminal is gone.
    let p = published(true, vec![busy_a()], vec![], vec![]);
    c.sync_matrix(&p);
    c.watch_orca(&p.snap, &p.terms);
    c.observe_orca(&p);
    let key = &c.watch().state().keys[&w];
    assert_eq!(key.notes.get(&other).map(Vec::len), Some(1));
    assert_eq!((key.bell.failing, key.bell.told), (before.failing, true));
    assert!(key.bell.owed.starts_with(&before.owed));
    assert!(key.bell.owed.len() > before.owed.len());
    assert_eq!(unreachable(&env, &mut c, it, s + 16 * MIN), raised);
}

/// BELL-4: a terminals read over the CLI does not end the assignment of a worker whose terminal
/// row is gone. Settled, it is neither flagged nor logged; live, or coordinating a run, it is.
#[test]
fn settled_worker_without_terminal_is_not_flagged() {
    for (status, runs, quiet) in [
        ("completed", vec![], true),
        ("dispatched", vec![], false),
        ("completed", vec![coordinator("run_c1")], false),
    ] {
        let (env, mut c, it, w, s) = assigned();
        for m in [0, 1, 3, 7] {
            assert!(ring(&mut c, s + m * MIN, timeout()).is_some());
        }
        env.set(s + 20 * MIN);
        let mut p = published(true, vec![], runs, vec![worker_a(status)]);
        for x in &mut p.paths {
            x.1 = ReadPath::Cli;
        }
        c.sync_matrix(&p);
        c.watch_orca(&p.snap, &p.terms);
        c.observe_orca(&p);
        assert_eq!(c.open_assignments().len(), 1);
        let raised = (!quiet).then_some(s + 15 * MIN);
        assert_eq!(unreachable(&env, &mut c, it, s + 20 * MIN), raised);
        assert_eq!(c.watch().state().keys[&w].bell.told, !quiet);
    }
}

// ---- foreman messages (foreman-messages C3, UT1) ----

/// A second and third agent terminal.
const B: &str = "term_00000000-0000-4000-8000-0000000000b1";
const C: &str = "term_00000000-0000-4000-8000-0000000000c1";

fn row_of(h: &str) -> Terminal {
    term(h, &format!("pane-{h}"), &format!("pty-{h}"))
}

fn run_of(h: &str) -> Run {
    Run {
        id: format!("run_{}", &h[h.len() - 2..]).into(),
        coordinator_handle: Some(h.into()),
    }
}

/// `h` arms against `p`, with a board subscription when `board`; not replayed yet.
fn begin(core: &mut Core, p: &Published, h: &str, board: bool) -> (u64, mpsc::Receiver<Bytes>) {
    let (actor, row) = (agent(h), row_of(h));
    let a = WatchArgs {
        board: match board {
            true => BoardArg::Set(BoardQuery::default()),
            false => BoardArg::Keep,
        },
        drain: true,
        ..WatchArgs::default()
    };
    let (tx, rx) = mpsc::channel(CHANNEL);
    let armed = core.watch_arm_begin(kref(&actor, &row), &a, &p.snap, &p.terms, tx);
    (armed.unwrap().sid, rx)
}

/// A whole drain of `h`: its message identities, acked with the `caught-up` marker.
fn drain(core: &mut Core, p: &Published, h: &str, board: bool) -> Vec<EventIdent> {
    let (sid, _rx) = begin(core, p, h, board);
    while core.watch_arm_slice(sid, SLICE) {}
    let frames: Vec<_> = core.watch_arm_finish(sid).iter().map(parse).collect();
    assert_eq!(frames.last().unwrap().1, "caught-up");
    let got: Vec<EventIdent> = frames
        .iter()
        .filter(|f| f.0 == "msg")
        .map(|f| EventIdent {
            item: NO_ITEM,
            key: parse_idem_key(f.1["id"].as_str().unwrap()).unwrap(),
            group: u16::try_from(f.1["n"].as_u64().unwrap()).unwrap(),
        })
        .collect();
    let (actor, row) = (agent(h), row_of(h));
    let a = WatchAck {
        watch: sid,
        events: got.clone().into(),
        caught_up: true,
    };
    let now = core.cfg().clock.now();
    core.watch_ack(kref(&actor, &row), &a, now).unwrap();
    got
}

fn orca_at(core: &mut Core, p: &Published) {
    core.sync_matrix(p);
    core.watch_orca(&p.snap, &p.terms);
}

fn submit(core: &mut Core, k: &str) -> MessageId {
    let req = SubmitMessage {
        kind: MessageKind::NewItem,
        text: "The board jumps".into(),
        project: None,
        images: vec![],
    };
    let key = parse_idem_key(k).unwrap();
    core.message_submit(req, key, &Actor::Human, Channel::Ui, &mut render())
        .unwrap()
        .id
}

fn ident(id: MessageId) -> EventIdent {
    EventIdent {
        item: NO_ITEM,
        key: parse_idem_key(&id.to_string()).unwrap(),
        group: 0,
    }
}

/// R4.4: only a foreman's key owes a message. Not a coordinator with a dispatch, nor a run
/// coordinator without a board subscription, nor any of them while the list lacks their run.
#[test]
fn message_rings_the_foreman_only() {
    let env = Env::new();
    let mut c = env.core();
    let mut busy = worker_a("dispatched");
    busy.terminal_handle = Some(B.into());
    let p = published(
        true,
        vec![row_of(A), row_of(B), row_of(C)],
        vec![run_of(A), run_of(B), run_of(C)],
        vec![busy],
    );
    orca_at(&mut c, &p);
    for (h, board) in [(A, true), (B, true), (C, false)] {
        assert_eq!(drain(&mut c, &p, h, board), []);
    }
    let w = |c: &Core, h: &str| {
        let h = parse_handle(h).unwrap();
        let mut keys = c.watch().state().keys.iter();
        *keys.find(|(_, k)| k.handles.contains(&h)).unwrap().0
    };
    let (wa, wb, wc) = (w(&c, A), w(&c, B), w(&c, C));
    let t1 = T0 + 10_000;
    env.set(t1);
    let id = submit(&mut c, "m1");
    assert_eq!(since(&c, wa), Some(Millis(t1)));
    assert_eq!(c.watch().state().keys[&wa].bell.owed, [ident(id)]);
    assert_eq!((since(&c, wb), since(&c, wc)), (None, None));
    assert_eq!(
        ring(&mut c, t1 + SETTLE, Outcome::Accepted),
        Some(("run:run_0a".into(), 1))
    );
    for (h, board) in [(B, true), (C, false)] {
        assert_eq!(drain(&mut c, &p, h, board), []);
    }
    assert_eq!(drain(&mut c, &p, A, true), [ident(id)]);
    assert_eq!(since(&c, wa), None);

    // A message that comes while a drain replays, and the client is gone before its end.
    let (sid, rx) = begin(&mut c, &p, A, true);
    let id = submit(&mut c, "m2");
    assert_eq!(since(&c, wa), None);
    drop(rx);
    c.watch_arm_finish(sid);
    assert_eq!(c.watch().state().keys[&wa].bell.owed, [ident(id)]);
}

/// R4.3, R4.5: nothing is owed while no foreman runs; one who starts later gets the message
/// with his first board drain, once.
#[test]
fn late_foreman_gets_the_message_once() {
    let env = Env::new();
    let mut c = env.core();
    orca_at(&mut c, &published(true, vec![row_of(A)], vec![], vec![]));
    assert_eq!(c.watch().foreman_state(), ForemanState::None);
    let id = submit(&mut c, "m1");
    assert_eq!(c.bell_due(), None);
    let p = published(true, vec![row_of(A)], vec![run_of(A)], vec![]);
    orca_at(&mut c, &p);
    assert_eq!(c.bell_due(), None);
    assert_eq!(drain(&mut c, &p, A, true), [ident(id)]);
    assert_eq!(c.watch().foreman_state(), ForemanState::Running);
    orca_at(&mut c, &p);
    assert_eq!(drain(&mut c, &p, A, true), []);
    assert_eq!(c.bell_due(), None);
}

/// A message finished before its drain: the drain catches up and ends the cycle, though nothing
/// of the owed event is left to ack.
#[test]
fn message_finished_before_its_drain_ends_cycle() {
    let env = Env::new();
    let mut c = env.core();
    // Before the board subscription, so its own event rings nothing.
    let it = create_as(&mut c, "it", Status::Draft);
    env.set(T0 + 1);
    let p = published(true, vec![row_of(A)], vec![run_of(A)], vec![]);
    orca_at(&mut c, &p);
    assert_eq!(drain(&mut c, &p, A, true), []);
    let id = submit(&mut c, "m1");
    assert!(ring(&mut c, T0 + 1 + SETTLE, Outcome::Accepted).is_some());
    let foreman = Actor::Agent(AgentActor {
        foreman: true,
        ..agent_actor(A)
    });
    let req = FinishMessage {
        text: "Created one item.".into(),
        items: vec![it],
    };
    let (key, ch) = (parse_idem_key("f1").unwrap(), Channel::CliTerminal);
    c.message_finish(id, req, key, &foreman, ch, &mut render())
        .unwrap();
    assert_eq!(drain(&mut c, &p, A, true), []);
    orca_at(&mut c, &p);
    assert_eq!(c.bell_due(), None);
    assert!(job(&mut c, T0 + 60 * MIN).is_none());
}

/// A whole drain of `h`, acked: the numbers of its upgrade lines.
fn news(core: &mut Core, p: &Published, h: &str, board: bool) -> Vec<u64> {
    let (sid, _rx) = begin(core, p, h, board);
    while core.watch_arm_slice(sid, SLICE) {}
    let frames: Vec<_> = core.watch_arm_finish(sid).iter().map(parse).collect();
    let got: Vec<u64> = frames
        .iter()
        .filter(|f| f.0 == "news")
        .map(|f| f.1["n"].as_u64().unwrap())
        .collect();
    let ids = got.iter().map(|n| EventIdent {
        item: NO_ITEM,
        key: parse_idem_key(&format!("up{n}")).unwrap(),
        group: 0,
    });
    let a = WatchAck {
        watch: sid,
        events: idents(&frames).into_iter().chain(ids).collect(),
        caught_up: true,
    };
    let now = core.cfg().clock.now();
    let (actor, row) = (agent(h), row_of(h));
    core.watch_ack(kref(&actor, &row), &a, now).unwrap();
    got
}

/// V8 (it_739c2ce8d2 R7): a key from before the first start with a row gets its role's line once,
/// a later key none, a restart repeats none.
#[test]
fn upgrade_line_once_for_older_keys() {
    const LATE: &str = "term_00000000-0000-4000-8000-00000000000c";
    // Keys the doorbell rings for an upgrade line.
    let told = |c: &Core| {
        let keys = c.watch().state().keys.values();
        keys.filter(|k| k.bell.owed.iter().any(|id| id.item == NO_ITEM))
            .count()
    };
    let env = Env::new();
    let p = published(
        true,
        vec![row_of(A), row_of(W), row_of(LATE)],
        vec![run_of(A)],
        vec![],
    );
    let mut c = env.core();
    orca_at(&mut c, &p);
    let it = create_as(&mut c, "it", Status::Planned);
    start(&mut c, it, 1, W);
    // A new install: every key is newer than the first start, nobody is told.
    assert!(news(&mut c, &p, A, true).is_empty());
    assert!(news(&mut c, &p, W, false).is_empty());
    drop(c);

    // The version before had no row: the next start is the first one with it.
    let file = env.s.root.join("data/settings.json");
    let text = std::fs::read_to_string(&file).unwrap();
    let mut old: Value = serde_json::from_str(&text).unwrap();
    assert!(old.as_object_mut().unwrap().remove("upgradeNews").is_some());
    std::fs::write(&file, old.to_string()).unwrap();
    env.set(T0 + MIN);
    let mut c = env.core();
    orca_at(&mut c, &p);
    assert_eq!(told(&c), 2);
    assert_eq!(news(&mut c, &p, A, true), [2]);
    assert_eq!(news(&mut c, &p, W, false), [1]);
    assert_eq!(told(&c), 0);
    env.set(T0 + 2 * MIN);
    let it = create_as(&mut c, "late", Status::Planned);
    start(&mut c, it, 2, LATE);
    assert!(news(&mut c, &p, LATE, false).is_empty());
    drop(c);

    env.set(T0 + 3 * MIN);
    let mut c = env.core();
    orca_at(&mut c, &p);
    assert_eq!(told(&c), 0);
    for (h, board) in [(A, true), (W, false), (LATE, false)] {
        assert!(news(&mut c, &p, h, board).is_empty(), "{h}");
    }
}
