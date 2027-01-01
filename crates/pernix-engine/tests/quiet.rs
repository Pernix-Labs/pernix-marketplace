//! Nobody works on an item (quiet-items R1, R2, R3.7, R9): the engine finds it by itself, wakes
//! the coordinator once, tells the foreman once and shows it. Clock injected; after an agent
//! stops, Orca's rows stay the same and only `Core::bell_job` runs, as in pernixd.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use bytes::Bytes;
use pernix_engine::core::{BellDone, RepoState};
use pernix_engine::liveness::joins;
use pernix_engine::orca::Published;
use pernix_engine::roots::Root;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{BoardArg, CHANNEL, KeyRef, SLICE, WatchArgs};
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_model_name,
    parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::wire::{BoardQuery, EventIdent, ProjectCommand, WatchAck};
use pernix_model::{
    Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, ConsultId, ConsultLine,
    ConsultPost, CreateItem, ExpertRef, ItemId, ItemType, Millis, MoveArgs, StartArgs,
    StartAssignee, Status, Until,
};
use pernix_orca::bell::Outcome;
use pernix_orca::{Agent, OrcaState, Path as ReadPath, Run, Sections, Snapshot, Terminal, Worker};
use pernix_store::GitEnv;
use serde_json::Value;
use testutil::Scratch;
use tokio::sync::mpsc;

const REPO: &str = "pernix";
const T0: i64 = 100_000_000;
const SEC: i64 = 1_000;
const MIN: i64 = 60 * SEC;
/// The coordinator, a worker of its run, the foreman.
const A: &str = "term_00000000-0000-4000-8000-00000000000a";
const W: &str = "term_00000000-0000-4000-8000-00000000000b";
const F: &str = "term_00000000-0000-4000-8000-00000000000f";
/// An expert's terminal before and after an Orca restart gives it a new handle.
const E1: &str = "term_00000000-0000-4000-8000-0000000000e1";
const E2: &str = "term_00000000-0000-4000-8000-0000000000e2";

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        1
    }
}

#[derive(Default)]
struct TestEntropy(AtomicU64);
impl Entropy for TestEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x77][..chunk.len()]);
        }
    }
}

struct Rig {
    s: Scratch,
    main: PathBuf,
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
}

impl Rig {
    fn new() -> Rig {
        let s = Scratch::new();
        let main = s.repo("r");
        Rig {
            s,
            main,
            clock: Arc::new(TestClock(AtomicI64::new(T0))),
            ent: Arc::default(),
        }
    }

    /// A core over the scratch repo; the same data dir each time (a restart).
    fn core(&self) -> Core {
        let data = self.s.root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let (clear, set) = self.s.env();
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
                user_data_dir: Some(self.s.root.join("orca")),
                orca_cli: None,
                cli_env: pernix_orca::CliEnv(Box::new([])),
                timeouts: pernix_orca::Timeouts::default(),
            },
            orca_install_dir: None,
            clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
            entropy: Arc::clone(&self.ent) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        };
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: self.main.clone(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(cfg, &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, "alice", None).unwrap();
        }
        core
    }

    fn at(&self, t: i64) {
        self.clock.0.store(t, Ordering::Relaxed);
    }

    /// The bell lane from now to `to`: it runs when something is due, at least every 10 s here.
    /// Orca publishes nothing.
    fn run(&self, c: &mut Core, to: i64) {
        let mut t = self.clock.now().0;
        while t < to {
            t = (t + 10 * SEC).min(to);
            self.at(t);
            while let Some(j) = c.bell_job(Millis(t)) {
                let done = BellDone {
                    w: j.w,
                    since: j.since,
                    to: j.ring.to,
                    out: Outcome::Accepted,
                };
                c.fold_bell(done, Millis(t));
            }
        }
    }
}

fn actor(hd: &str, name: &str) -> AgentActor {
    AgentActor {
        handle: parse_handle(hd).unwrap(),
        agent: parse_agent_name(name).unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    }
}

fn command(c: &mut Core, id: ItemId, k: &str, kind: CommandKind, by: &Actor) {
    let cmd = Command {
        key: parse_idem_key(k).unwrap(),
        kind,
    };
    let ch = match by {
        Actor::Agent(_) => Channel::CliTerminal,
        _ => Channel::Ui,
    };
    let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
    c.command(id, cmd, by, ch, &mut render, &mut Vec::new())
        .unwrap_or_else(|e| panic!("{k}: {e:?}"));
}

/// An In Progress task whose coordinator `name` runs on terminal A.
fn started(c: &mut Core, name: &str) -> ItemId {
    started_as(c, name, "it")
}

/// As `started`, with the title `title`.
fn started_as(c: &mut Core, name: &str, title: &str) -> ItemId {
    let id = created(c, "new", title, Some(name));
    let start = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: parse_task_id("task_000000000001").unwrap(),
            worktree: "/tmp/wt".into(),
            actor: actor(A, name),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    });
    command(c, id, "st", start, &Actor::Human);
    id
}

/// A Planned task titled `title` under create key `key`, with coordinator `name` if any.
fn created(c: &mut Core, key: &str, title: &str, name: Option<&str>) -> ItemId {
    let item = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(true),
        status: Status::Planned,
        title: title.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
        agent: name.and_then(|n| parse_agent_name(n).ok()),
        model: None,
        effort: None,
        auto_approve: None,
        auto_merge: None,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
    };
    let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
    let key = parse_idem_key(key).unwrap();
    c.create(
        item,
        key,
        &Actor::Human,
        Channel::Ui,
        &mut render,
        &mut Vec::new(),
    )
    .unwrap()
}

/// Terminal row of `h`, last output at `out`.
fn row(h: &str, out: Option<i64>) -> Terminal {
    Terminal {
        handle: h.into(),
        tab_id: "tab".into(),
        leaf_id: "leaf".into(),
        pane_key: format!("pane-{h}").into(),
        pty_id: Some(format!("pty-{h}").into()),
        recorded_pane_key: None,
        worktree_id: "wt1".into(),
        agent_identity: None,
        connected: true,
        writable: true,
        orphaned: false,
        last_output_at: out,
        incarnation: None,
    }
}

/// Agent row of `h` in `state` since `at`.
fn agent(h: &str, state: &str, at: i64) -> Agent {
    Agent {
        worktree_id: "wt1".into(),
        pane_key: format!("pane-{h}").into(),
        parent_pane_key: None,
        state: state.into(),
        agent_type: Some("claude".into()),
        blocked: (state == "blocked").then_some(true),
        blocked_source: None,
        address: None,
        state_started_at: Some(at),
        last_assistant_message: None,
        program_kind: None,
        program_message: None,
        wait_source: None,
        wait_reason: None,
        wait_since: None,
    }
}

fn run_of(id: &str, h: &str) -> Run {
    Run {
        id: id.into(),
        coordinator_handle: Some(h.into()),
    }
}

/// A running worker of A's run on terminal W.
fn worker() -> Worker {
    Worker {
        dispatch_id: "ctx_000000000002".into(),
        task_id: None,
        run_id: Some("run_a".into()),
        terminal_handle: Some(W.into()),
        terminal_state: Some("active".into()),
        dispatch_status: Some("running".into()),
        worktree_id: None,
        liveness: None,
        liveness_source: None,
        observed_at: None,
        outcome: None,
        requires_action: None,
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

/// What Orca shows: the coordinator's row, an idle foreman, and `helpers` of the coordinator.
fn shows(coordinator: Terminal, mut agents: Vec<Agent>, helpers: Vec<Worker>) -> Published {
    agents.push(agent(F, "done", T0));
    let mut snap = Snapshot::empty();
    snap.terminals.rows = Arc::from(vec![coordinator, row(W, None), row(F, None)]);
    snap.runs.rows = Arc::from(vec![run_of("run_a", A), run_of("run_f", F)]);
    snap.workers.rows = Arc::from(helpers);
    snap.agents.rows = Arc::from(agents);
    let terms = Arc::new(TermIndex::build(
        &snap.terminals.rows,
        &snap.runs.rows,
        &snap.workers.rows,
    ));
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

/// An Orca change as the API's `orca_changes` task applies it.
fn orca(c: &mut Core, p: &Published) {
    c.sync_matrix(p);
    c.watch_orca(&p.snap, &p.terms);
    c.observe_orca(p);
}

fn parse(b: &Bytes) -> (String, Value) {
    let t = std::str::from_utf8(b).unwrap();
    let ev = t.lines().find_map(|l| l.strip_prefix("event: ")).unwrap();
    let data = t.lines().find_map(|l| l.strip_prefix("data: ")).unwrap();
    (ev.to_owned(), serde_json::from_str(data).unwrap())
}

/// The summaries of `drain_events`.
fn drain(c: &mut Core, p: &Published, h: &str, id: ItemId) -> (u32, Vec<String>) {
    let (w, evs) = drain_events(c, p, h, id);
    (
        w,
        evs.iter()
            .map(|v| v["summary"].as_str().unwrap().into())
            .collect(),
    )
}

/// `pernix watch --drain` of `h`: the coordinator on the item, the foreman on the board. Returns
/// its key and the `nudge` events it read; everything read is acked.
fn drain_events(c: &mut Core, p: &Published, h: &str, id: ItemId) -> (u32, Vec<Value>) {
    let (who, r) = (Actor::Agent(actor(h, "claude")), row(h, None));
    let kref = KeyRef {
        actor: &who,
        pane: Some(&r.pane_key),
        pty: r.pty_id.as_deref(),
        wt: Some(&r.worktree_id),
    };
    let fm = h == F;
    let a = WatchArgs {
        items: if fm { vec![] } else { vec![id] },
        board: match fm {
            true => BoardArg::Set(BoardQuery::default()),
            false => BoardArg::Keep,
        },
        drain: true,
        ..WatchArgs::default()
    };
    let (tx, _rx) = mpsc::channel(CHANNEL);
    let armed = c.watch_arm_begin(kref, &a, &p.snap, &p.terms, tx);
    let sid = armed.unwrap().sid;
    while c.watch_arm_slice(sid, SLICE) {}
    let frames: Vec<_> = c.watch_arm_finish(sid).iter().map(parse).collect();
    let evs = || frames.iter().filter(|f| f.0 == "ev").map(|f| &f.1);
    let events: Vec<EventIdent> = evs()
        .map(|v| EventIdent {
            item: ItemId::parse(v["id"]["item"].as_str().unwrap()).unwrap(),
            key: parse_idem_key(v["id"]["key"].as_str().unwrap()).unwrap(),
            group: u16::try_from(v["id"]["group"].as_u64().unwrap()).unwrap(),
        })
        .collect();
    let w = c.watch().key_of(sid).unwrap();
    let ack = WatchAck {
        watch: sid,
        events: events.into(),
        caught_up: true,
    };
    let now = c.cfg().clock.now();
    c.watch_ack(kref, &ack, now).unwrap();
    let nudges = evs().filter(|v| v["kind"] == "nudge").cloned();
    (w, nudges.collect())
}

/// Events the doorbell owes key `w`.
fn owed(c: &Core, w: u32) -> usize {
    c.watch().state().keys[&w].bell.owed.len()
}

fn board_entry(c: &Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    c.board(&BoardQuery::default(), &Actor::Human, &mut out)
        .unwrap();
    let v: Value = serde_json::from_slice(&out).unwrap();
    let mut all = v["entries"].as_array().unwrap().iter();
    all.find(|e| e["id"] == id.to_string()).unwrap().clone()
}

fn item(c: &mut Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    let mut render = |s: &str, _: ItemId| Arc::<str>::from(s);
    c.item(id, &Actor::Human, Channel::CliHuman, &mut render, &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

/// `standing` of the card, which must be the one of the item page.
fn standing(c: &mut Core, id: ItemId) -> Value {
    let v = board_entry(c, id)["standing"].clone();
    assert_eq!(item(c, id)["standing"], v);
    v
}

/// The flag of `kind` on the card.
fn flag(c: &Core, id: ItemId, kind: &str) -> Value {
    let e = board_entry(c, id);
    let f = e["flags"].as_array().unwrap().iter();
    f.clone()
        .find(|f| f["kind"] == kind)
        .cloned()
        .unwrap_or(Value::Null)
}

/// `why` of each history line that Pernix wrote about a quiet item, oldest first.
fn nudges(c: &mut Core, id: ItemId) -> Vec<String> {
    let v = item(c, id);
    let h = v["history"].as_array().unwrap().iter();
    h.filter_map(|e| Some(e["op"]["nudge"]["why"].as_str()?.to_owned()))
        .collect()
}

/// What stops: the coordinator worked since T0 and is `done` at `stop`.
fn works() -> Published {
    works_from(T0)
}

/// The coordinator works from `at` on.
fn works_from(at: i64) -> Published {
    shows(row(A, Some(at)), vec![agent(A, "working", at)], vec![])
}

fn done(stop: i64) -> Published {
    shows(row(A, Some(stop)), vec![agent(A, "done", stop)], vec![])
}

const STOP: i64 = T0 + 10 * MIN;
/// One tick of the rule and the doorbell's settle time.
const TICK: i64 = 32 * SEC;

/// A core whose coordinator stopped at `STOP`, with the keys of coordinator and foreman.
fn stopped(rig: &Rig, name: &str) -> (Core, ItemId, u32, u32) {
    stopped_as(rig, name, "it")
}

/// As `stopped`, with the item titled `title`.
fn stopped_as(rig: &Rig, name: &str, title: &str) -> (Core, ItemId, u32, u32) {
    let mut c = rig.core();
    let id = started_as(&mut c, name, title);
    let works = works();
    orca(&mut c, &works);
    let (a, _) = drain(&mut c, &works, A, id);
    let (f, _) = drain(&mut c, &works, F, id);
    rig.run(&mut c, STOP);
    let done = done(STOP);
    assert!(joins(&works, &done));
    orca(&mut c, &done);
    (c, id, a, f)
}

/// Worked example 1 (R11.1), the standstill of 2026-12-29: the agent stops in the middle and Orca
/// changes nothing more. After 15 minutes the coordinator is owed one event, the foreman none.
/// After 15 more it is red and the foreman is owed one. A restart repeats nothing (R3.7).
#[test]
fn a_stopped_coordinator_is_woken_after_15_minutes() {
    let rig = Rig::new();
    let (mut c, id, a, f) = stopped(&rig, "claude");
    let done = done(STOP);

    rig.run(&mut c, STOP + 15 * MIN - SEC);
    assert_eq!((owed(&c, a), owed(&c, f)), (0, 0), "before 15 minutes");
    assert_eq!(standing(&mut c, id)["quietSince"], STOP);
    rig.run(&mut c, STOP + 15 * MIN + TICK);
    assert_eq!((owed(&c, a), owed(&c, f)), (1, 0), "coordinator, foreman");
    let read = drain(&mut c, &done, A, id).1;
    assert_eq!(read.len(), 1, "{read:?}");
    assert!(read[0].contains("inactive 15m"), "{read:?}");

    rig.run(&mut c, STOP + 30 * MIN + 2 * TICK);
    assert_eq!((owed(&c, a), owed(&c, f)), (0, 1), "coordinator, foreman");
    assert_eq!(nudges(&mut c, id), ["quiet", "agent-stopped"]);
    let red = standing(&mut c, id)["red"].clone();
    assert_eq!(red["raisedAt"], STOP);
    assert!(red["reason"]["agent-stopped"]["woken"].is_i64(), "{red}");
    assert_eq!(flag(&c, id, "attention"), red);
    let read = drain(&mut c, &done, F, id).1;
    assert_eq!(read.len(), 1, "{read:?}");
    assert!(read[0].contains("Agent stopped"), "{read:?}");

    // Red at the first check after a restart, and no second line.
    drop(c);
    let mut c = rig.core();
    assert_eq!(standing(&mut c, id), Value::Null);
    orca(&mut c, &done);
    assert_eq!(standing(&mut c, id)["red"]["reason"], red["reason"]);
    rig.run(&mut c, STOP + 75 * MIN);
    assert_eq!(nudges(&mut c, id), ["quiet", "agent-stopped"]);
    assert_eq!((owed(&c, a), owed(&c, f)), (0, 0));
}

/// R2.1, R2.3 to R2.6: 40 minutes in which nobody has to be woken, with an idle foreman.
#[test]
fn who_counts_as_working() {
    let stop = T0 + MIN;
    let coordinator = || agent(A, "done", stop);
    let named = |mut a: Agent, name: &str| {
        a.agent_type = Some(name.into());
        a
    };
    let idle = |agents| shows(row(A, Some(stop)), agents, vec![worker()]);
    let end = stop + 40 * MIN;
    let fresh = shows(
        row(A, Some(end)),
        vec![named(coordinator(), "antigravity")],
        vec![],
    );
    let table = [
        (
            "a helper works",
            "claude",
            idle(vec![coordinator(), agent(W, "working", T0)]),
            Value::Null,
        ),
        (
            "a helper waits on a prompt",
            "claude",
            idle(vec![coordinator(), agent(W, "blocked", stop)]),
            "agent-blocked".into(),
        ),
        (
            "antigravity with fresh output",
            "antigravity",
            fresh,
            Value::Null,
        ),
    ];
    for (what, name, p, waits) in table {
        let rig = Rig::new();
        let mut c = rig.core();
        let id = started(&mut c, name);
        orca(&mut c, &works());
        let (f, _) = drain(&mut c, &p, F, id);
        rig.at(stop);
        orca(&mut c, &p);
        rig.run(&mut c, end);
        assert_eq!(standing(&mut c, id), Value::Null, "{what}");
        assert_eq!(nudges(&mut c, id), [""; 0], "{what}");
        // The foreman's line about a waiting agent is today's, not one of the quiet rule.
        assert_eq!(owed(&c, f), usize::from(!waits.is_null()), "{what}");
        assert_eq!(flag(&c, id, "waiting-human")["reason"], waits, "{what}");
    }
}

/// An Orca restart gives a worker's terminal a new handle and the worker row keeps the old one. The
/// worker never ran a `pernix` command. He still works, and one that is really gone does not.
#[test]
fn a_worker_with_a_new_handle_still_works() {
    const W2: &str = "term_00000000-0000-4000-8000-0000000000b2";
    let stop = T0 + MIN;
    for (listed, want) in [
        (Some("inc-w"), &[][..]),
        (Some("inc-other"), &["quiet"][..]),
        (None, &["quiet"][..]),
    ] {
        let rig = Rig::new();
        let mut c = rig.core();
        let id = started(&mut c, "claude");
        orca(&mut c, &works());
        let mut w = worker();
        w.incarnation = Some("inc-w".into());
        let agents = vec![agent(A, "done", stop), agent(W2, "working", T0)];
        let mut p = shows(row(A, Some(stop)), agents, vec![w]);
        let mut snap = (*p.snap).clone();
        let mut rows = vec![row(A, Some(stop)), row(F, None)];
        rows.extend(listed.map(|i| Terminal {
            incarnation: Some(i.into()),
            ..row(W2, None)
        }));
        snap.terminals.rows = Arc::from(rows);
        p.terms = Arc::new(TermIndex::build(
            &snap.terminals.rows,
            &snap.runs.rows,
            &snap.workers.rows,
        ));
        p.snap = Arc::new(snap);
        rig.at(stop);
        orca(&mut c, &p);
        rig.run(&mut c, stop + 29 * MIN);
        assert_eq!(nudges(&mut c, id), want, "{listed:?}");
        assert_eq!(
            standing(&mut c, id).is_null(),
            want.is_empty(),
            "{listed:?}"
        );
    }
}

/// R2.3, G1: a worker's prompt is "Waiting on you" when his terminal is found, by its handle or,
/// after an Orca restart, by its process. If not, he counts as stopped. The item is never silent.
#[test]
fn a_prompt_of_a_worker_is_never_silent() {
    const W2: &str = "term_00000000-0000-4000-8000-0000000000b2";
    let stop = T0 + MIN;
    let (mut got, mut want) = (Vec::new(), Vec::new());
    for n in 0..24 {
        let state = ["blocked", "done", "working"][n / 8];
        let (moved, process, typed) = (n & 4 != 0, n & 2 == 0, n & 1 == 0);
        let (h, inc) = (if moved { W2 } else { W }, process.then(|| "inc-w".into()));
        let mut w = worker();
        w.incarnation.clone_from(&inc);
        let mut helper = agent(h, state, stop);
        helper.agent_type = helper.agent_type.filter(|_| typed);
        let mut p = shows(
            row(A, Some(stop)),
            vec![agent(A, "done", stop), helper],
            vec![w],
        );
        let mut snap = (*p.snap).clone();
        let helper = Terminal {
            incarnation: inc,
            ..row(h, None)
        };
        snap.terminals.rows = Arc::from(vec![row(A, Some(stop)), helper, row(F, None)]);
        p.terms = Arc::new(TermIndex::build(
            &snap.terminals.rows,
            &snap.runs.rows,
            &snap.workers.rows,
        ));
        p.snap = Arc::new(snap);

        let rig = Rig::new();
        let mut c = rig.core();
        let id = started(&mut c, "claude");
        orca(&mut c, &works());
        rig.at(stop);
        orca(&mut c, &p);
        rig.run(&mut c, stop + 32 * MIN);
        let shown = (
            flag(&c, id, "waiting-human")["reason"] == "agent-blocked",
            !standing(&mut c, id)["red"].is_null(),
        );
        let label = |s: (bool, bool)| {
            let s = match s {
                (true, false) => "waiting on you",
                (false, true) => "red",
                (false, false) => "nothing",
                _ => "both",
            };
            format!("{state} moved={moved} process={process} type={typed}: {s}")
        };
        let found = !moved || process;
        got.push(label(shown));
        want.push(label((
            found && state == "blocked",
            !found || state == "done",
        )));
    }
    assert_eq!(got, want);
}

/// R2.6: Orca knows no state of the coordinator. He works up to 59 s after his last output, and
/// quiet time starts at 60 s, without any Orca change.
#[test]
fn an_agent_without_a_state_stops_after_60_seconds() {
    let rig = Rig::new();
    let mut c = rig.core();
    let id = started(&mut c, "claude");
    let out = T0 + 5 * MIN;
    rig.at(out);
    orca(&mut c, &shows(row(A, Some(out)), vec![], vec![]));
    rig.run(&mut c, out + 59 * SEC);
    assert_eq!(standing(&mut c, id), Value::Null);
    assert_eq!(c.bell_due(), Some(Millis(out + 60 * SEC)));
    rig.run(&mut c, out + 60 * SEC);
    assert_eq!(standing(&mut c, id)["quietSince"], out + 60 * SEC);
}

/// R9.1: Codex can not be woken, so the foreman gets the message in its place.
#[test]
fn the_foreman_is_told_when_the_coordinator_can_not_be_woken() {
    let rig = Rig::new();
    let (mut c, id, a, f) = stopped(&rig, "codex");
    rig.run(&mut c, STOP + 15 * MIN + TICK);
    assert_eq!((owed(&c, a), owed(&c, f)), (0, 1), "coordinator, foreman");
    assert_eq!(nudges(&mut c, id), ["cannot-wake"]);
}

/// R5.7, R5.10: a wait for the foreman is his step until it ends, by time alone. The second wait
/// in a row is his message, and no other agent's.
#[test]
fn a_wait_for_the_foreman_ends_by_time() {
    let rig = Rig::new();
    let (mut c, id, a, f) = stopped(&rig, "claude");
    let wait = |c: &mut Core, k: &str, until: i64| {
        let kind = CommandKind::Wait {
            what: "foreman".into(),
            until: Millis(until),
        };
        command(c, id, k, kind, &Actor::Agent(actor(A, "claude")));
    };
    let end = STOP + 10 * MIN;
    wait(&mut c, "w1", end);
    assert_eq!((owed(&c, a), owed(&c, f)), (0, 0));
    assert_eq!(standing(&mut c, id)["wait"]["until"], end);
    let asked = flag(&c, id, "waiting-foreman");
    assert_eq!(
        (&asked["reason"], &asked["raisedAt"]),
        (&"asked".into(), &STOP.into())
    );
    rig.run(&mut c, end);
    assert_eq!(flag(&c, id, "waiting-foreman"), Value::Null);
    assert_eq!(standing(&mut c, id)["quietSince"], end);
    wait(&mut c, "w2", end + 5 * MIN);
    assert_eq!((owed(&c, a), owed(&c, f)), (0, 1), "coordinator, foreman");
}

/// R4.1, R4.3: the coordinator's terminal goes and his record ends. Only the bell lane runs: red
/// after 5 minutes, and nobody gets a line.
#[test]
fn an_item_without_an_agent_is_red_after_5_minutes() {
    let rig = Rig::new();
    let (mut c, id, a, f) = stopped(&rig, "claude");
    let mut gone = shows(row(A, None), vec![], vec![]);
    let mut snap = (*gone.snap).clone();
    snap.terminals.rows = Arc::from(vec![row(W, None), row(F, None)]);
    gone.terms = Arc::new(TermIndex::build(
        &snap.terminals.rows,
        &snap.runs.rows,
        &snap.workers.rows,
    ));
    gone.snap = Arc::new(snap);
    orca(&mut c, &gone);
    let end = item(&mut c, id)["assignments"][0]["end"].clone();
    assert!(end.is_object(), "{end}");

    rig.run(&mut c, STOP + 5 * MIN - SEC);
    assert_eq!(standing(&mut c, id), Value::Null, "before 5 minutes");
    assert_eq!(flag(&c, id, "attention"), Value::Null);
    let before = (owed(&c, a), owed(&c, f));
    rig.run(&mut c, STOP + 5 * MIN + TICK);
    let red = standing(&mut c, id)["red"].clone();
    assert_eq!(
        (&red["reason"], &red["raisedAt"]),
        (&"no-agent".into(), &STOP.into())
    );
    assert_eq!(flag(&c, id, "attention"), red);
    rig.run(&mut c, STOP + 60 * MIN);
    assert_eq!(nudges(&mut c, id), [""; 0]);
    assert_eq!((owed(&c, a), owed(&c, f)), before, "coordinator, foreman");
}

/// An item that leaves the active statuses while its timer runs takes the timer along: the bell
/// lane has nothing of the quiet rule to wake for, and no line comes later.
#[test]
fn an_item_that_ends_takes_its_timer_along() {
    let rig = Rig::new();
    let (mut c, id, _, _) = stopped(&rig, "claude");
    rig.run(&mut c, STOP + 10 * MIN);
    assert_eq!(standing(&mut c, id)["quietSince"], STOP);
    assert_ne!(c.bell_due(), c.watch().bell_due(), "the timer runs");
    let abandon = CommandKind::Move(MoveArgs {
        to: Status::Abandoned,
        reason: Some("not needed".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    command(&mut c, id, "mv", abandon, &Actor::Human);
    rig.run(&mut c, STOP + 12 * MIN);
    assert_eq!(c.bell_due(), c.watch().bell_due(), "no timer is left");
    assert_eq!(standing(&mut c, id), Value::Null);
    rig.run(&mut c, STOP + 80 * MIN);
    assert_eq!(c.bell_due(), c.watch().bell_due(), "no timer is left");
    assert_eq!(nudges(&mut c, id), [""; 0]);
}

/// An open expert question of the coordinator on item `id`, asked on terminal E1 at T0.
fn consult(c: &mut Core, id: ItemId) {
    let mut s = Snapshot::empty();
    s.projects.rows = vec![pernix_orca::Project {
        id: "id-proj".into(),
        name: "proj".into(),
        repo_ids: vec![REPO.into()].into(),
    }]
    .into();
    c.observe_projects(&Arc::new(s));
    let add = ProjectCommand::AddExpert {
        name: "DBA".into(),
        description: "Schema".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    let pe = c
        .project_command(
            &parse_project_key("proj").unwrap(),
            &add,
            parse_idem_key("x1").unwrap(),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap()
        .id;
    let cs = ConsultId::from_raw([7; 5]);
    let started = ConsultPost::Started {
        id: cs,
        turn: 1,
        at: Millis(T0),
        expert: ExpertRef::Project(pe),
        rev: None,
        terminal: parse_handle(E1).unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    };
    let who = Actor::Agent(actor(A, "claude"));
    c.consult_post(id, parse_idem_key("c1").unwrap(), started, &who)
        .unwrap();
    let sent = ConsultLine::Sent {
        id: cs,
        turn: 1,
        sent_at: Millis(T0),
        git: None,
    };
    c.consult_append(id, sent).unwrap();
}

/// Terminal row of `h` after an Orca restart: its process is `inc-e`, the same as the worker's.
fn with_process(h: &str) -> Terminal {
    Terminal {
        incarnation: Some("inc-e".into()),
        ..row(h, None)
    }
}

/// Agent row of a helper or an expert `h` in `state` since `at`, which names its own handle.
/// `typed`: whether Orca names its agent type.
fn helper_agent(h: &str, state: &str, at: i64, typed: bool) -> Agent {
    let mut a = agent(h, state, at);
    a.address = Some(h.into());
    a.agent_type = a.agent_type.filter(|_| typed);
    if state == "blocked" {
        a.program_kind = Some("permission".into());
    }
    a
}

/// Orca's view with terminal rows `rows` (the foreman's is added), agent rows `agents` (the
/// foreman's `done` is added), `workers` of the run, and the terminal list read at `read`.
fn view(rows: Vec<Terminal>, mut agents: Vec<Agent>, workers: Vec<Worker>, read: u64) -> Published {
    agents.push(agent(F, "done", T0));
    let mut p = shows(row(A, None), vec![], workers);
    let mut snap = (*p.snap).clone();
    let mut rows = rows;
    rows.push(row(F, None));
    snap.terminals.rows = Arc::from(rows);
    snap.agents.rows = Arc::from(agents);
    snap.terminals.read_at = Some(read);
    p.terms = Arc::new(TermIndex::build(
        &snap.terminals.rows,
        &snap.runs.rows,
        &snap.workers.rows,
    ));
    p.snap = Arc::new(snap);
    p
}

/// The coordinator done at `at`, and an unnamed worker (no agent type) of his run in `state`
/// on terminal `h`: E1 before the restart, E2 after it.
fn unnamed_worker(h: &str, state: &str, at: i64, read: u64) -> Published {
    let mut w = worker();
    w.terminal_handle = Some(E1.into());
    w.incarnation = Some("inc-e".into());
    view(
        vec![row(A, Some(at)), with_process(h)],
        vec![agent(A, "done", at), helper_agent(h, state, at, false)],
        vec![w],
        read,
    )
}

/// The label of the item in words, as its card and its item page show it.
fn shown(c: &mut Core, id: ItemId) -> &'static str {
    let waiting = !flag(c, id, "waiting-human").is_null();
    match (waiting, !standing(c, id)["red"].is_null()) {
        (true, false) => "waiting on you",
        (false, true) => "red",
        (false, false) => "nothing",
        _ => "both",
    }
}

/// R2.3, R5.4: after an Orca restart an expert on a prompt keeps his place in the wait list under
/// his new handle, with or without an agent type.
#[test]
fn an_expert_on_a_prompt_is_listed_under_his_new_handle() {
    for typed in [true, false] {
        let rig = Rig::new();
        let mut c = rig.core();
        let id = started(&mut c, "claude");
        consult(&mut c, id);
        let v = |h: &str, s: &str, a: &str, at: i64, read: u64| {
            view(
                vec![row(A, Some(at)), with_process(h)],
                vec![agent(A, a, at), helper_agent(h, s, at, typed)],
                vec![],
                read,
            )
        };
        orca(&mut c, &v(E1, "blocked", "working", T0 + 1, 1));
        rig.at(T0 + MIN);
        orca(&mut c, &v(E2, "blocked", "done", T0 + MIN, 2));
        assert_eq!(
            item(&mut c, id)["waits"][0]["terminal"],
            E2,
            "typed={typed}"
        );
    }
}

/// R2.3, G1: an expert on a prompt whose Orca agent row does not name his current handle gives no
/// flag, and nobody else works. The item goes red and is never silent.
#[test]
fn an_expert_prompt_without_a_flag_goes_red() {
    for address in [None, Some(E1)] {
        let rig = Rig::new();
        let mut c = rig.core();
        let id = started(&mut c, "claude");
        consult(&mut c, id);
        let v = |h: &str, s: &str, a: &str, at: i64, read: u64, addr: Option<&str>| {
            let mut e = helper_agent(h, s, at, true);
            e.address = addr.map(Into::into);
            view(
                vec![row(A, Some(at)), with_process(h)],
                vec![agent(A, a, at), e],
                vec![],
                read,
            )
        };
        orca(&mut c, &v(E1, "working", "working", T0 + 1, 1, Some(E1)));
        rig.at(T0 + MIN);
        orca(&mut c, &v(E2, "blocked", "done", T0 + MIN, 2, address));
        rig.run(&mut c, T0 + 33 * MIN);
        assert_eq!(shown(&mut c, id), "red", "address {address:?}");
    }
}

/// R2.3: a worker whose Orca agent row names no agent type is "Waiting on you" while he waits on a
/// prompt, and the label ends when he works again.
#[test]
fn an_unnamed_worker_label_ends_when_he_works_again() {
    let rig = Rig::new();
    let mut c = rig.core();
    let id = started(&mut c, "claude");
    orca(&mut c, &unnamed_worker(E1, "working", T0 + 1, 1));
    rig.at(T0 + MIN);
    orca(&mut c, &unnamed_worker(E2, "blocked", T0 + MIN, 2));
    let on = shown(&mut c, id);
    rig.run(&mut c, T0 + 40 * MIN);
    orca(&mut c, &unnamed_worker(E2, "working", T0 + 40 * MIN, 3));
    assert_eq!((on, shown(&mut c, id)), ("waiting on you", "nothing"));
}

/// R2.3: the label of an unnamed worker goes with his assignment. Ended, the item is not
/// "Waiting on you" any more, and it is red after 5 minutes.
#[test]
fn an_unnamed_worker_label_goes_with_the_assignment() {
    let rig = Rig::new();
    let mut c = rig.core();
    let id = started(&mut c, "claude");
    orca(&mut c, &unnamed_worker(E1, "working", T0 + 1, 1));
    orca(&mut c, &unnamed_worker(E2, "blocked", T0 + 2, 2));
    assert_eq!(shown(&mut c, id), "waiting on you");
    let end = CommandKind::EndAssignment {
        reason: pernix_model::EndReason::Dropped,
        cause: None,
    };
    command(&mut c, id, "end", end, &Actor::Human);
    assert_eq!(shown(&mut c, id), "nothing");
    rig.run(&mut c, T0 + 10 * MIN);
    assert_eq!(shown(&mut c, id), "red");
}

/// R8.1, R8.2 (cases 1 and 4): the wake-up line cut at 200 holds the wait command whole, and the
/// coordinator runs it. A later turn that changes nothing ends that wait: the coordinator is told
/// once and the foreman not at all. Recording the wait again keeps the item quiet and not red.
#[test]
fn a_woken_coordinator_records_its_wait_and_is_told_when_it_ends() {
    const TITLE: &str = "Import projects from the old planning tool and keep every id, label and attachment as it was before the move";
    let rig = Rig::new();
    let (mut c, id, a, f) = stopped_as(&rig, "claude", TITLE);

    // Woken after 15 minutes: one line, the command inside the first 200 characters of it.
    rig.run(&mut c, STOP + 15 * MIN + TICK);
    assert_eq!((owed(&c, a), owed(&c, f)), (1, 0), "coordinator, foreman");
    let (_, woken) = drain_events(&mut c, &done(STOP), A, id);
    assert_eq!(woken.len(), 1, "{woken:?}");
    let ev = &woken[0];
    let line = format!(
        "{id} nudge {}/{} by=system {}",
        ev["id"]["key"].as_str().unwrap(),
        ev["id"]["group"],
        ev["summary"].as_str().unwrap(),
    );
    let cut: String = line.chars().take(200).collect();
    let cmd =
        format!("pernix item wait {id} --for \"<foreman|what>\" --until <YYYY-MM-DDTHH:MM:SSZ>");
    assert!(cut.contains(&cmd), "{cut}");

    // The coordinator runs the command with its values filled in, and stops.
    let t2 = STOP + 16 * MIN;
    rig.run(&mut c, t2);
    orca(&mut c, &works_from(t2));
    let until = t2 + 180 * MIN;
    let wait = CommandKind::Wait {
        what: "foreman".into(),
        until: Millis(until),
    };
    command(&mut c, id, "w1", wait, &Actor::Agent(actor(A, "claude")));
    let stop2 = t2 + 10 * SEC;
    rig.run(&mut c, stop2);
    orca(&mut c, &done(stop2));
    assert_eq!(standing(&mut c, id)["wait"]["until"], until);

    // A later turn changes nothing and stops. The wait ends; the coordinator is told once.
    let t3 = stop2 + 10 * MIN;
    rig.run(&mut c, t3);
    orca(&mut c, &works_from(t3));
    let stop3 = t3 + 10 * SEC;
    rig.run(&mut c, stop3);
    let end3 = done(stop3);
    orca(&mut c, &end3);
    rig.run(&mut c, stop3 + TICK);
    assert_eq!((owed(&c, a), owed(&c, f)), (1, 0), "coordinator, foreman");
    let told = drain(&mut c, &end3, A, id).1;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with("Your wait ended."), "{told:?}");

    // It records the wait again and stops. 31 minutes on, the wait stands and nothing is red.
    let t4 = stop3 + 2 * TICK;
    rig.run(&mut c, t4);
    orca(&mut c, &works_from(t4));
    let wait = CommandKind::Wait {
        what: "foreman".into(),
        until: Millis(t4 + 180 * MIN),
    };
    command(&mut c, id, "w2", wait, &Actor::Agent(actor(A, "claude")));
    let stop4 = t4 + 10 * SEC;
    rig.run(&mut c, stop4);
    orca(&mut c, &done(stop4));
    rig.run(&mut c, stop4 + 31 * MIN);
    assert!(!standing(&mut c, id)["wait"].is_null(), "wait");
    assert!(standing(&mut c, id)["red"].is_null(), "red");
    // Only the coordinator: the foreman may be owed lines of two older rules here. The second wait
    // is recorded with `again: true`, which `events.rs` sends on, and the open foreman step gets
    // its late line after 15 minutes.
    assert_eq!(owed(&c, a), 0, "coordinator");
}

/// R8.3 (case 5): an item In Progress with an open dependency until merge and work left is blocked
/// by it. Its coordinator stopped, and 31 minutes on nobody is woken and nothing is red. The
/// quiet timer runs, and the blocked flag names the dependency.
#[test]
fn a_blocked_item_is_neither_nudged_nor_red() {
    let rig = Rig::new();
    let mut c = rig.core();
    let id = started(&mut c, "claude");
    let target = created(&mut c, "target", "Blocking item", None);
    let add = CommandKind::AddDependency {
        target,
        until: Until::Merge,
    };
    command(&mut c, id, "dep", add, &Actor::Human);
    orca(&mut c, &works());
    let (a, _) = drain(&mut c, &works(), A, id);
    let (f, _) = drain(&mut c, &works(), F, id);
    rig.run(&mut c, STOP);
    orca(&mut c, &done(STOP));
    rig.run(&mut c, STOP + 31 * MIN);

    assert_eq!((owed(&c, a), owed(&c, f)), (0, 0), "coordinator, foreman");
    assert!(standing(&mut c, id)["red"].is_null(), "red");
    assert_eq!(standing(&mut c, id)["quietSince"], STOP);
    assert_eq!(
        flag(&c, id, "blocked")["reason"]["dependency"]["target"],
        target.to_string()
    );
}
