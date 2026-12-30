//! Liveness join (R6, R7.1, design C5, D5): mapping table over synthetic publishes, freeze,
//! handle churn, and the `Core` side (flags, no writes, open-assignment index).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pernix_engine::core::RepoState;
use pernix_engine::liveness::{LiveTracker, Open, joins};
use pernix_engine::orca::{NEVER, Published};
use pernix_engine::roots::Root;
use pernix_engine::verify::TermIndex;
use pernix_engine::{Clock, Config, Core, CoreError, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_model_name,
    parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::wire::{LivenessState, LivenessView};
use pernix_model::{
    Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, CreateItem, DispatchHealth,
    DispatchId, EndReason, FlagKind, FlagReason, ItemId, ItemType, Liveness, Millis, RestartArgs,
    RuleError, StartArgs, StartAssignee, Status,
};
use pernix_orca::{
    Agent, OrcaState, Path as ReadPath, Reason, Sections, Snapshot, Terminal, Worker,
};
use pernix_store::GitEnv;
use serde_json::Value;
use testutil::Scratch;

const REPO: &str = "pernix";
/// Wall clock of the synthetic publishes.
const NOW: i64 = 1_000_000;
/// Orca (monotonic) clock of the synthetic publishes.
const AT: u64 = 50_000;
const H1: &str = "term_00000000-0000-4000-8000-000000000001";
const H2: &str = "term_00000000-0000-4000-8000-000000000002";
const H3: &str = "term_00000000-0000-4000-8000-000000000003";

fn d(n: u8) -> DispatchId {
    parse_dispatch_id(&format!("ctx_{n:012}")).unwrap()
}

fn term(handle: &str, pane: &str, pty: &str, out: Option<i64>) -> Terminal {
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
        last_output_at: out,
        incarnation: None,
    }
}

fn worker(dispatch: &DispatchId, handle: Option<&str>) -> Worker {
    Worker {
        dispatch_id: dispatch.as_str().into(),
        task_id: None,
        run_id: None,
        terminal_handle: handle.map(Into::into),
        terminal_state: None,
        dispatch_status: None,
        worktree_id: None,
        liveness: None,
        liveness_source: None,
        observed_at: None,
        outcome: None,
        requires_action: None,
        incarnation: None,
    }
}

fn agent_row(pane: &str, state: &str, blocked: Option<bool>) -> Agent {
    Agent {
        worktree_id: "wt1".into(),
        pane_key: pane.into(),
        parent_pane_key: None,
        state: state.into(),
        agent_type: None,
        blocked,
        blocked_source: None,
        address: None,
        state_started_at: None,
        last_assistant_message: None,
        program_kind: None,
        program_message: None,
        wait_source: None,
        wait_reason: None,
        wait_since: None,
    }
}

fn connected() -> OrcaState {
    OrcaState::Connected {
        app_version: "1.4.259".into(),
        runtime_id: "rt".into(),
        protocol: Some(1),
        unread_hosts: 0,
        last_read: AT,
    }
}

fn down() -> OrcaState {
    OrcaState::Unavailable {
        reason: Reason::Unreachable,
        since: AT,
        last_good_read: Some(AT),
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

/// A reader publish at `AT`; `terms_path` = how terminals were last read (`None` = never).
fn publish(
    state: OrcaState,
    terms: Vec<Terminal>,
    workers: Vec<Worker>,
    agents: Vec<Agent>,
    terms_path: Option<ReadPath>,
) -> Published {
    let mut snap = Snapshot::empty();
    snap.terminals.rows = Arc::from(terms);
    snap.workers.rows = Arc::from(workers);
    snap.agents.rows = Arc::from(agents);
    let index = Arc::new(TermIndex::build(
        &snap.terminals.rows,
        &snap.runs.rows,
        &snap.workers.rows,
    ));
    let fresh: Arc<[AtomicU64; 9]> = Arc::new(std::array::from_fn(|_| AtomicU64::new(AT)));
    if terms_path.is_none() {
        fresh[1].store(NEVER, Ordering::Relaxed);
    }
    Published {
        snap: Arc::new(snap),
        state,
        paths: std::array::from_fn(|i| {
            let path = if i == 1 {
                terms_path.unwrap_or(ReadPath::Socket)
            } else {
                ReadPath::Socket
            };
            (ORDER[i], path)
        }),
        fresh,
        terms: index,
        at: AT,
        endpoint: None,
    }
}

fn live(terms: Vec<Terminal>, workers: Vec<Worker>, agents: Vec<Agent>) -> Published {
    publish(connected(), terms, workers, agents, Some(ReadPath::Socket))
}

fn open(n: u8, handle: &str) -> Open {
    Open {
        item: ItemId::from_raw([n; 5]),
        dispatch: d(n),
        handle: parse_handle(handle).unwrap(),
        agent: pernix_model::text::parse_agent_name("claude").unwrap(),
        model: Some(pernix_model::text::parse_model_name("opus-5.5").unwrap()),
        started: Millis(NOW - 1_000),
    }
}

fn view(t: &LiveTracker, o: &Open, now: i64) -> LivenessView {
    t.view(&o.dispatch, o.started, Millis(now), AT)
}

fn state(t: &LiveTracker, o: &Open) -> LivenessState {
    view(t, o, NOW).state
}

#[test]
fn join_by_dispatch_and_resolver() {
    let o = open(1, H1);
    // Worker row by dispatch names a terminal other than the record handle: the worker wins.
    let w = worker(&o.dispatch, Some(H2));
    let p = live(
        vec![term(H2, "tab2:leaf2", "pty2", Some(NOW - 5_000))],
        vec![w],
        vec![agent_row("tab2:leaf2", "idle", Some(true))],
    );
    let mut t = LiveTracker::default();
    assert_eq!(
        t.update(&p, std::slice::from_ref(&o), Millis(NOW)),
        vec![o.item]
    );
    // Agent row joined by the worker terminal's pane key.
    assert_eq!(state(&t, &o), LivenessState::Blocked);
    assert_eq!(view(&t, &o, NOW).heartbeat, Some(Millis(NOW - 5_000)));

    // No worker row: the record handle resolves the terminal.
    let o = open(2, H3);
    let p = live(
        vec![term(H3, "tab3:leaf3", "pty3", Some(NOW))],
        vec![],
        vec![],
    );
    let mut t = LiveTracker::default();
    t.update(&p, std::slice::from_ref(&o), Millis(NOW));
    assert_eq!(state(&t, &o), LivenessState::Working);
    // Other dispatches stay unjoined.
    assert_eq!(state(&t, &open(9, H1)), LivenessState::Unknown);
}

#[test]
fn states_table() {
    let o = open(1, H1);
    let one = std::slice::from_ref(&o);
    let run = |p: Published| {
        let mut t = LiveTracker::default();
        t.update(&p, one, Millis(NOW));
        t
    };
    let pane = "tab1:leaf1";

    // blocked
    let t = run(live(
        vec![term(H1, pane, "pty1", Some(NOW))],
        vec![],
        vec![agent_row(pane, "working", Some(true))],
    ));
    assert_eq!(state(&t, &o), LivenessState::Blocked);
    assert_eq!(
        t.obs(&o.dispatch).liveness,
        Some((Liveness::BlockedOnInput, Millis(NOW)))
    );

    // gone: fresh read, no row, no worker; and worker row without a live terminal
    let t = run(live(vec![], vec![], vec![]));
    assert_eq!(state(&t, &o), LivenessState::Gone);
    assert_eq!(
        t.obs(&o.dispatch).liveness,
        Some((Liveness::TerminalGone, Millis(NOW)))
    );
    let mut w = worker(&o.dispatch, Some(H1));
    w.terminal_state = Some("exited".into());
    assert_eq!(
        state(&run(live(vec![], vec![w.clone()], vec![])), &o),
        LivenessState::Gone
    );
    // ...but a worker whose terminal Orca calls active is not gone
    w.terminal_state = Some("active".into());
    assert_eq!(
        state(&run(live(vec![], vec![w], vec![])), &o),
        LivenessState::Unknown
    );

    // working: output within 60 s, or the agent row says working
    let t = run(live(
        vec![term(H1, pane, "pty1", Some(NOW - 10_000))],
        vec![],
        vec![],
    ));
    assert_eq!(state(&t, &o), LivenessState::Working);
    assert_eq!(
        t.obs(&o.dispatch).liveness,
        Some((Liveness::Working, Millis(NOW)))
    );
    // ...and idle later, computed at read time (R6.7)
    let v = view(&t, &o, NOW + 60_000);
    assert_eq!(v.state, LivenessState::Idle);
    assert_eq!(v.since, Millis(NOW + 50_000));
    let t = run(live(
        vec![term(H1, pane, "pty1", Some(NOW - 600_000))],
        vec![],
        vec![agent_row(pane, "working", None)],
    ));
    assert_eq!(state(&t, &o), LivenessState::Working);

    // idle: alive, quiet for over 60 s
    let t = run(live(
        vec![term(H1, pane, "pty1", Some(NOW - 120_000))],
        vec![],
        vec![],
    ));
    assert_eq!(state(&t, &o), LivenessState::Idle);
    assert_eq!(
        t.obs(&o.dispatch).last_heartbeat,
        Some(Millis(NOW - 120_000))
    );

    // unknown: never read; no terminals read yet; chat worker without a terminal (NG9)
    assert_eq!(state(&LiveTracker::default(), &o), LivenessState::Unknown);
    assert_eq!(view(&LiveTracker::default(), &o, NOW).since, o.started);
    let t = run(publish(connected(), vec![], vec![], vec![], None));
    assert_eq!(state(&t, &o), LivenessState::Unknown);
    let t = run(live(vec![], vec![worker(&o.dispatch, None)], vec![]));
    assert_eq!(state(&t, &o), LivenessState::Unknown);
    assert_eq!(t.obs(&o.dispatch).liveness, None);

    // dispatch strings (D5); unknown strings are no observation
    let health = |status: Option<&str>, outcome: Option<&str>| {
        let mut w = worker(&o.dispatch, Some(H1));
        w.dispatch_status = status.map(Into::into);
        w.outcome = outcome.map(Into::into);
        run(live(
            vec![term(H1, pane, "pty1", Some(NOW))],
            vec![w],
            vec![],
        ))
        .obs(&o.dispatch)
        .dispatch
        .map(|d| d.0)
    };
    assert_eq!(health(Some("failed"), None), Some(DispatchHealth::Failed));
    assert_eq!(
        health(Some("completed"), Some("failed")),
        Some(DispatchHealth::Failed)
    );
    assert_eq!(health(Some("abandoned"), None), Some(DispatchHealth::Lost));
    assert_eq!(health(Some("lost"), None), Some(DispatchHealth::Lost));
    assert_eq!(health(Some("dispatched"), None), None);
    assert_eq!(health(Some("in_progress"), Some("done")), None);
    assert_eq!(health(Some("new-orca-string"), None), None);
}

#[test]
fn orca_down_freezes_not_gone() {
    let o = open(1, H1);
    let one = std::slice::from_ref(&o);
    let mut t = LiveTracker::default();
    t.update(
        &live(
            vec![term(H1, "tab1:leaf1", "pty1", Some(NOW))],
            vec![],
            vec![],
        ),
        one,
        Millis(NOW),
    );
    let before = view(&t, &o, NOW);
    assert_eq!(before.state, LivenessState::Working);
    assert_eq!(before.observed_age_ms, Some(0));

    // Orca unavailable with empty rows: kept, not gone; the age grows with the Orca clock.
    let later = Millis(NOW + 30_000);
    assert!(
        t.update(
            &publish(down(), vec![], vec![], vec![], Some(ReadPath::Socket)),
            one,
            later
        )
        .is_empty()
    );
    let v = t.view(&o.dispatch, o.started, Millis(NOW), AT + 30_000);
    assert_eq!((v.state, v.since), (LivenessState::Working, Millis(NOW)));
    assert_eq!(v.observed_age_ms, Some(30_000));

    // Stale terminals (CLI fallback) or a partial list: no row is not gone.
    t.update(
        &publish(connected(), vec![], vec![], vec![], Some(ReadPath::Cli)),
        one,
        later,
    );
    assert_eq!(state(&t, &o), LivenessState::Working);
    let mut p = live(vec![], vec![], vec![]);
    Arc::get_mut(&mut p.snap).unwrap().terminals.partial = Some(pernix_orca::Partial {
        shown: 0,
        total: Some(3),
        truncated: false,
        omitted_hosts: 1,
    });
    t.update(&p, one, later);
    assert_eq!(state(&t, &o), LivenessState::Working);
    assert_eq!(
        t.obs(&o.dispatch).liveness,
        Some((Liveness::Working, Millis(NOW)))
    );
    // E9: other hosts left out only, the list is complete for `local`: no row is gone,
    // unless the worker list was cut (F4): the missing worker row may be live.
    let mut p = live(vec![], vec![], vec![]);
    let snap = Arc::get_mut(&mut p.snap).unwrap();
    snap.terminals.partial = Some(pernix_orca::Partial {
        shown: 0,
        total: None,
        truncated: false,
        omitted_hosts: 1,
    });
    snap.workers.partial = Some(pernix_orca::Partial {
        shown: 0,
        total: None,
        truncated: true,
        omitted_hosts: 0,
    });
    t.update(&p, one, later);
    assert_eq!(state(&t, &o), LivenessState::Working);
    Arc::get_mut(&mut p.snap).unwrap().workers.partial = None;
    t.update(&p, one, later);
    assert_eq!(state(&t, &o), LivenessState::Gone);

    // Orca down at first observation: unknown.
    let mut t = LiveTracker::default();
    t.update(
        &publish(down(), vec![], vec![], vec![], None),
        one,
        Millis(NOW),
    );
    assert_eq!(state(&t, &o), LivenessState::Unknown);
}

#[test]
fn handle_churn_not_gone() {
    let o = open(1, H1);
    let one = std::slice::from_ref(&o);
    let mut t = LiveTracker::default();
    t.update(
        &live(
            vec![term(H1, "tab1:leaf1", "pty1", Some(NOW))],
            vec![],
            vec![],
        ),
        one,
        Millis(NOW),
    );
    // Orca restart: new handle, same pane key.
    t.update(
        &live(
            vec![term(H2, "tab1:leaf1", "pty9", Some(NOW + 1_000))],
            vec![],
            vec![],
        ),
        one,
        Millis(NOW + 1_000),
    );
    assert_eq!(state(&t, &o), LivenessState::Working);
    assert_eq!(view(&t, &o, NOW).heartbeat, Some(Millis(NOW + 1_000)));
    // Another restart: new handle and placeholder pane key, same pty id.
    t.update(
        &live(
            vec![term(H3, "pty:pty9", "pty9", Some(NOW + 2_000))],
            vec![],
            vec![],
        ),
        one,
        Millis(NOW + 2_000),
    );
    assert_eq!(state(&t, &o), LivenessState::Working);
    assert_eq!(view(&t, &o, NOW).since, Millis(NOW));
    assert_eq!(view(&t, &o, NOW).heartbeat, Some(Millis(NOW + 2_000)));
}

#[test]
fn joins_only_on_input_changes() {
    let p = live(vec![term(H1, "tab1:leaf1", "pty1", None)], vec![], vec![]);
    let mut same = p.clone();
    same.state = down();
    assert!(!joins(&p, &same));
    for s in [
        Sections::TERMINALS,
        Sections::WORKERS,
        Sections::AGENTS,
        Sections::RUNS,
    ] {
        let mut snap = (*p.snap).clone();
        match s {
            Sections::TERMINALS => snap.terminals.rows = Arc::from(vec![]),
            Sections::WORKERS => snap.workers.rows = Arc::from(vec![]),
            Sections::RUNS => snap.runs.rows = Arc::from(vec![]),
            _ => snap.agents.rows = Arc::from(vec![]),
        }
        let mut next = p.clone();
        next.snap = Arc::new(snap);
        assert!(joins(&p, &next), "{s:?}");
    }
}

// --- `Core` side ------------------------------------------------------------------------

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        AT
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
}

impl Env {
    fn new() -> Env {
        Env {
            s: Scratch::new(),
            clock: Arc::new(TestClock(AtomicI64::new(NOW))),
        }
    }

    fn core(&self) -> Core {
        let main = self.s.repo("r");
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
            entropy: Arc::new(TestEntropy::default()) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        };
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: main,
            folder: false,
            remote: None,
        };
        let mut core = Core::open(cfg, &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, "alice", None).unwrap();
        }
        assert!(core.slots()[0].repo.is_some());
        core
    }
}

fn agent_actor(hd: &str, foreman: bool) -> AgentActor {
    AgentActor {
        handle: parse_handle(hd).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman,
    }
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn run(core: &mut Core, id: ItemId, k: &str, kind: CommandKind, actor: &Actor) {
    let ch = match actor {
        Actor::Agent(_) => Channel::CliTerminal,
        _ => Channel::Ui,
    };
    let cmd = Command {
        key: parse_idem_key(k).unwrap(),
        kind,
    };
    core.command(id, cmd, actor, ch, &mut render(), &mut Vec::new())
        .unwrap_or_else(|e| panic!("{k}: {e:?}"));
}

fn create(core: &mut Core, k: &str, status: Status) -> ItemId {
    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(true),
        status,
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
    };
    core.create(
        c,
        parse_idem_key(k).unwrap(),
        &Actor::Human,
        Channel::Ui,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap()
}

/// A Planned item started by the human for dispatch `n` on terminal `hd`.
fn started(core: &mut Core, k: &str, n: u8, hd: &str) -> ItemId {
    let id = create(core, k, Status::Planned);
    let kind = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: d(n),
            task: parse_task_id(&format!("task_{n:012}")).unwrap(),
            worktree: "/wt".into(),
            actor: agent_actor(hd, false),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    });
    run(core, id, &format!("{k}-st"), kind, &Actor::Human);
    id
}

fn flag(core: &Core, id: ItemId, kind: FlagKind) -> Option<FlagReason> {
    core.derived(id).unwrap().flags.get(kind).map(|f| f.reason)
}

fn item(core: &mut Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    core.item(
        id,
        &Actor::Human,
        Channel::CliHuman,
        &mut render(),
        &mut out,
    )
    .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn board_entry(core: &Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    core.board(&Default::default(), &Actor::Human, &mut out)
        .unwrap();
    let v: Value = serde_json::from_slice(&out).unwrap();
    v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id.to_string())
        .unwrap()
        .clone()
}

#[test]
fn observations_raise_flags() {
    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, H1);
    let pane = "tab1:leaf1";
    let row = |out| vec![term(H1, pane, "pty1", out)];

    // blocked -> waiting: human (agent blocked)
    core.observe_orca(&live(
        row(Some(NOW)),
        vec![],
        vec![agent_row(pane, "idle", Some(true))],
    ));
    assert_eq!(
        flag(&core, id, FlagKind::WaitingHuman),
        Some(FlagReason::AgentBlocked)
    );
    // dispatch failed / lost -> attention
    for (status, reason) in [
        ("failed", FlagReason::DispatchFailed),
        ("lost", FlagReason::DispatchLost),
    ] {
        let mut w = worker(&d(1), Some(H1));
        w.dispatch_status = Some(status.into());
        core.observe_orca(&live(row(Some(NOW)), vec![w], vec![]));
        assert_eq!(flag(&core, id, FlagKind::WaitingHuman), None);
        assert_eq!(
            flag(&core, id, FlagKind::Attention),
            Some(reason),
            "{status}"
        );
    }
    // terminal gone -> the record ends `dropped` (R6.6 as amended), so no flag is left
    core.observe_orca(&live(vec![], vec![], vec![]));
    assert_eq!(
        item(&mut core, id)["assignments"][0]["end"]["reason"],
        "dropped"
    );
    assert_eq!(flag(&core, id, FlagKind::Attention), None);
    // no heartbeat 5 min after start -> attention; a heartbeat after start clears it
    let id = started(&mut core, "b", 2, H2);
    env.clock.0.fetch_add(400_000, Ordering::Relaxed);
    let at = env.clock.now().0;
    let both = |out| {
        vec![
            term(H1, pane, "pty1", Some(NOW)),
            term(H2, "tab2:leaf2", "pty2", out),
        ]
    };
    core.observe_orca(&live(both(None), vec![], vec![]));
    assert_eq!(
        flag(&core, id, FlagKind::Attention),
        Some(FlagReason::NoHeartbeat)
    );
    core.observe_orca(&live(both(Some(at)), vec![], vec![]));
    assert_eq!(flag(&core, id, FlagKind::Attention), None);

    // joined silent before the grace; the first join after it (another terminal printed) raises
    let id = create(&mut core, "c", Status::Planned);
    let kind = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: d(3),
            task: parse_task_id("task_000000000003").unwrap(),
            worktree: "/wt".into(),
            actor: agent_actor(H3, false),
            once: None,
        }),
        // a and b hold the cap of 2
        capacity_override: Some("third".into()),
        quote: None,
    });
    run(&mut core, id, "c-st", kind, &Actor::Human);
    let three = |out| {
        vec![
            term(H1, pane, "pty1", Some(out)),
            term(H3, "tab3:leaf3", "pty3", None),
        ]
    };
    core.observe_orca(&live(three(NOW), vec![], vec![]));
    assert_eq!(flag(&core, id, FlagKind::Attention), None);
    env.clock.0.fetch_add(400_000, Ordering::Relaxed);
    core.observe_orca(&live(three(env.clock.now().0), vec![], vec![]));
    assert_eq!(
        flag(&core, id, FlagKind::Attention),
        Some(FlagReason::NoHeartbeat)
    );
}

/// A fully quiet system: no Orca change after the grace, the read still shows the flag.
#[test]
fn no_heartbeat_without_publish() {
    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, H1);
    let silent = live(vec![term(H1, "tab1:leaf1", "pty1", None)], vec![], vec![]);
    core.observe_orca(&silent);
    let attention = |v: &Value| {
        v["flags"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == "attention")
            .cloned()
    };
    assert_eq!(attention(&item(&mut core, id)), None);
    assert_eq!(attention(&board_entry(&core, id)), None);
    env.clock.0.fetch_add(400_000, Ordering::Relaxed);
    let read = attention(&item(&mut core, id)).expect("item attention");
    assert_eq!(read["reason"], "no-heartbeat");
    assert_eq!(attention(&board_entry(&core, id)), Some(read.clone()));
    // the read-time flag matches what the rules raise on the next join
    core.observe_orca(&live(
        vec![
            term(H1, "tab1:leaf1", "pty1", None),
            term(H2, "tab2:leaf2", "pty2", None),
        ],
        vec![],
        vec![],
    ));
    assert_eq!(
        flag(&core, id, FlagKind::Attention),
        Some(FlagReason::NoHeartbeat)
    );
    assert_eq!(attention(&item(&mut core, id)), Some(read));
}

/// Every file under `dir` with its bytes, `.git` included.
fn tree(dir: &Path, out: &mut Vec<(std::path::PathBuf, Vec<u8>)>) {
    let mut es: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    es.sort();
    for p in es {
        if p.is_dir() {
            tree(&p, out);
        } else if cfg!(windows) && p.ends_with("pernix/lock") {
            // Windows LockFileEx bars reading the store lock the core holds: compare its length.
            let len = std::fs::metadata(&p).unwrap().len();
            out.push((p, len.to_le_bytes().to_vec()));
        } else {
            let b = std::fs::read(&p).unwrap();
            out.push((p, b));
        }
    }
}

/// Ops appended to a watch journal since `before`: `(op, w)` sorted.
fn journal_growth(before: &[u8], after: &[u8]) -> Vec<(String, u64)> {
    assert!(after.starts_with(before), "journal rewritten, not appended");
    let mut ops: Vec<(String, u64)> = std::str::from_utf8(&after[before.len()..])
        .unwrap()
        .lines()
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            (
                v["op"].as_str().unwrap().to_owned(),
                v["w"].as_u64().unwrap(),
            )
        })
        .collect();
    ops.sort();
    ops
}

/// Doorbell Q2 O1 (DB6): the only writes are one durable attention `note` per key in `keys`
/// and, for a key with no open doorbell cycle, its `bell` (cycle start).
fn note_and_bell_only(before: &[u8], after: &[u8], keys: &[u64]) {
    let ops = journal_growth(before, after);
    let notes: Vec<u64> = ops.iter().filter(|o| o.0 == "note").map(|o| o.1).collect();
    assert_eq!(notes, keys, "{ops:?}");
    let other: Vec<&(String, u64)> = ops.iter().filter(|o| o.0 != "note").collect();
    assert!(
        other.iter().all(|o| o.0 == "bell" && keys.contains(&o.1)),
        "{ops:?}"
    );
    assert!(other.len() <= keys.len(), "{ops:?}");
}

/// Watch key holding handle `hd`.
fn key_of(core: &Core, hd: &str) -> u64 {
    let (w, _) = core
        .watch()
        .state()
        .keys
        .iter()
        .find(|(_, k)| k.handles.iter().any(|h| h.as_str() == hd))
        .unwrap();
    u64::from(*w)
}

#[test]
fn observations_write_nothing() {
    // A wait alone writes nothing (wait-permission R1.6).
    {
        let env = Env::new();
        let mut core = env.core();
        let id = started(&mut core, "a", 1, H1);
        let journal = env.s.root.join("data/watch.jsonl");
        let snap = |core: &Core| {
            let mut files = Vec::new();
            tree(&env.s.root, &mut files);
            files.retain(|f| f.0 != journal);
            let e = core.index().get(core.index().index(id).unwrap()).clone();
            // A `waits` frame tells open pages to reread; it is no write.
            let log = match core.log().since(core.log().boot(), 0) {
                pernix_engine::events::Since::Replay(it) => it
                    .filter(|e| ev(&e.frame).is_none_or(|v| v["kind"] != "item-waits"))
                    .count(),
                pernix_engine::events::Since::Resync => 0,
            };
            (files, e.status, e.rev, e.wrote, log)
        };
        let before = snap(&core);
        let pane = "tab1:leaf1";
        core.observe_orca(&live(
            vec![term(H1, pane, "pty1", Some(NOW))],
            vec![],
            vec![agent_row(pane, "idle", Some(true))],
        ));
        assert!(before == snap(&core), "a wait wrote");
        // An answered wait, then the dispatch fails: no start-blocked line (wait-permission D13).
        let waiting = vec![term(H1, pane, "pty1", Some(NOW))];
        core.observe_orca(&live(
            waiting.clone(),
            vec![worker(&d(1), Some(H1))],
            vec![agent_row(pane, "idle", Some(true))],
        ));
        core.observe_orca(&live(
            waiting.clone(),
            vec![worker(&d(1), Some(H1))],
            vec![agent_row(pane, "idle", None)],
        ));
        let mut w = worker(&d(1), Some(H1));
        w.dispatch_status = Some("failed".into());
        core.observe_orca(&live(waiting, vec![w], vec![]));
        assert!(
            before == snap(&core),
            "an answered wait then a failure wrote"
        );
    }
    // The same wait on two ticks, then the dispatch fails: one start-blocked line (D13), its
    // reason `failed` also when only `outcome` says so (review DATA-1).
    for (status, outcome) in [("failed", None), ("dispatched", Some("failed"))] {
        let env = Env::new();
        let mut core = env.core();
        started(&mut core, "a", 1, H1);
        let pane = "tab1:leaf1";
        let waiting = vec![term(H1, pane, "pty1", Some(NOW))];
        for _ in 0..2 {
            core.observe_orca(&live(
                waiting.clone(),
                vec![worker(&d(1), Some(H1))],
                vec![agent_row(pane, "idle", Some(true))],
            ));
        }
        let mut w = worker(&d(1), Some(H1));
        w.dispatch_status = Some(status.into());
        w.outcome = outcome.map(Into::into);
        core.observe_orca(&live(waiting, vec![w], vec![]));
        let lines = start_lines(&env);
        assert_eq!(
            lines.len(),
            1,
            "a wait seen on two ticks then a failure wrote no line"
        );
        assert_eq!(lines[0]["reason"], "failed", "{status}");
    }
    // A failed dispatch never seen waiting writes nothing (wait-permission D13).
    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, H1);
    let journal = env.s.root.join("data/watch.jsonl");
    let snap = |core: &Core| {
        let mut files = Vec::new();
        tree(&env.s.root, &mut files);
        files.retain(|f| f.0 != journal);
        let e = core.index().get(core.index().index(id).unwrap()).clone();
        let log = match core.log().since(core.log().boot(), 0) {
            pernix_engine::events::Since::Replay(it) => it.count(),
            pernix_engine::events::Since::Resync => 0,
        };
        (files, e.status, e.rev, e.wrote, log)
    };
    let before = snap(&core);
    let journal_before = std::fs::read(&journal).unwrap_or_default();
    let pane = "tab1:leaf1";
    core.observe_orca(&live(
        vec![term(H1, pane, "pty1", Some(NOW))],
        vec![],
        vec![agent_row(pane, "idle", None)],
    ));
    let mut w = worker(&d(1), Some(H1));
    w.dispatch_status = Some("failed".into());
    core.observe_orca(&live(
        vec![term(H1, pane, "pty1", Some(NOW))],
        vec![w],
        vec![],
    ));
    assert_eq!(
        flag(&core, id, FlagKind::Attention),
        Some(FlagReason::DispatchFailed)
    );
    assert!(before == snap(&core), "an observation wrote");
    note_and_bell_only(
        &journal_before,
        &std::fs::read(&journal).unwrap(),
        &[key_of(&core, H1)],
    );
}

/// The lines of every `starts.jsonl` under the scratch root.
fn start_lines(env: &Env) -> Vec<Value> {
    let mut files = Vec::new();
    tree(&env.s.root, &mut files);
    files
        .iter()
        .filter(|f| f.0.ends_with("starts.jsonl"))
        .flat_map(|f| f.1.split(|&b| b == b'\n').filter(|l| !l.is_empty()))
        .map(|l| serde_json::from_slice(l).unwrap())
        .collect()
}

/// UI `item-waits` frames of `id` in the event ring.
fn ui_waits(core: &Core, id: ItemId) -> usize {
    match core.log().since(core.log().boot(), 0) {
        pernix_engine::events::Since::Replay(it) => it
            .filter_map(|e| ev(&e.frame))
            .filter(|v| {
                v["kind"] == "item-waits" && v["detail"]["item-waits"]["item"] == id.to_string()
            })
            .count(),
        pernix_engine::events::Since::Resync => 0,
    }
}

/// Review API-1, API-2 (R1.1, R3.1, R3.2): a wait that appears or clears tells open pages; an
/// assignment ended by a command drops its wait at once, with no Orca change.
#[test]
fn waits_reach_pages_and_end_with_the_assignment() {
    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, H1);
    let pane = "tab1:leaf1";
    let orca = |blocked| {
        live(
            vec![term(H1, pane, "pty1", Some(NOW))],
            vec![],
            vec![agent_row(pane, "idle", blocked)],
        )
    };
    core.observe_orca(&orca(Some(true)));
    assert_eq!(ui_waits(&core, id), 1, "a new wait");
    core.observe_orca(&orca(None));
    assert_eq!(ui_waits(&core, id), 2, "an answered wait");
    core.observe_orca(&orca(Some(true)));
    assert!(item(&mut core, id)["waits"].is_array());
    assert!(board_entry(&core, id).get("wait").is_some());
    let fm = Actor::Agent(agent_actor(H3, true));
    let end = CommandKind::EndAssignment {
        reason: EndReason::Failed,
        cause: Some("gone".into()),
    };
    run(&mut core, id, "end", end, &fm);
    assert_eq!(item(&mut core, id).get("waits"), None);
    assert_eq!(board_entry(&core, id).get("wait"), None);
    assert_eq!(flag(&core, id, FlagKind::WaitingHuman), None);
    assert_eq!(ui_waits(&core, id), 4, "the ended assignment's wait");
}

/// Review round 2 API-1 (R3.2): a restart ends the waiting assignment and opens a new one in one
/// write: the replaced agent's wait goes at once, with no Orca change.
#[test]
fn restart_drops_the_replaced_agents_wait() {
    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, H1);
    let pane = "tab1:leaf1";
    core.observe_orca(&live(
        vec![term(H1, pane, "pty1", Some(NOW))],
        vec![],
        vec![agent_row(pane, "idle", Some(true))],
    ));
    assert!(item(&mut core, id)["waits"].is_array());
    let restart = CommandKind::Restart(RestartArgs {
        cause: "gone".into(),
        start: AssignmentStart {
            dispatch: d(2),
            task: parse_task_id("task_000000000002").unwrap(),
            worktree: "/wt".into(),
            actor: agent_actor(H2, false),
            once: None,
        },
    });
    run(
        &mut core,
        id,
        "restart",
        restart,
        &Actor::Agent(agent_actor(H3, true)),
    );
    assert_eq!(item(&mut core, id).get("waits"), None);
    assert_eq!(board_entry(&core, id).get("wait"), None);
    assert_eq!(flag(&core, id, FlagKind::WaitingHuman), None);
}

/// Review DATA-4 (R4.1): a start-blocked line a store error kept out is written on a later join.
#[test]
fn start_line_retried_after_a_store_error() {
    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, H1);
    let pane = "tab1:leaf1";
    let waiting = vec![term(H1, pane, "pty1", Some(NOW))];
    for _ in 0..2 {
        core.observe_orca(&live(
            waiting.clone(),
            vec![worker(&d(1), Some(H1))],
            vec![agent_row(pane, "idle", Some(true))],
        ));
    }
    // A directory in the file's place makes the append fail.
    let mut files = Vec::new();
    tree(&env.s.root, &mut files);
    let dir = files
        .iter()
        .map(|f| &f.0)
        .find(|p| p.ends_with("history.jsonl") && p.to_string_lossy().contains(&id.to_string()))
        .unwrap()
        .with_file_name("starts.jsonl");
    std::fs::create_dir(&dir).unwrap();
    let failed = |n: i64| {
        let mut w = worker(&d(1), Some(H1));
        w.dispatch_status = Some("failed".into());
        w.observed_at = Some(n);
        live(waiting.clone(), vec![w], vec![])
    };
    core.observe_orca(&failed(1));
    std::fs::remove_dir(&dir).unwrap();
    assert!(start_lines(&env).is_empty());
    core.observe_orca(&failed(2));
    assert_eq!(start_lines(&env).len(), 1, "the line was not retried");
}

#[test]
fn join_only_open_assignments() {
    let env = Env::new();
    let mut core = env.core();
    let idle: Vec<ItemId> = (0..5)
        .map(|i| create(&mut core, &format!("d{i}"), Status::Draft))
        .collect();
    let a = started(&mut core, "a", 1, H1);
    let b = started(&mut core, "b", 2, H2);
    let ids =
        |core: &Core| -> Vec<ItemId> { core.open_assignments().iter().map(|o| o.item).collect() };
    assert_eq!(ids(&core), vec![a, b]);
    // An ended record leaves the index.
    let fm = Actor::Agent(agent_actor(H3, true));
    run(
        &mut core,
        b,
        "end",
        CommandKind::EndAssignment {
            reason: pernix_model::EndReason::Failed,
            cause: Some("gone".into()),
        },
        &fm,
    );
    assert_eq!(ids(&core), vec![a]);
    let flags_before: Vec<_> = idle
        .iter()
        .map(|&i| core.derived(i).unwrap().flags)
        .collect();
    let mut w = worker(&d(1), Some(H1));
    w.dispatch_status = Some("failed".into());
    core.observe_orca(&live(
        vec![term(H1, "tab1:leaf1", "pty1", Some(NOW))],
        vec![w],
        vec![],
    ));
    assert_eq!(
        flag(&core, a, FlagKind::Attention),
        Some(FlagReason::DispatchFailed)
    );
    assert_eq!(flag(&core, b, FlagKind::Attention), None);
    let flags_after: Vec<_> = idle
        .iter()
        .map(|&i| core.derived(i).unwrap().flags)
        .collect();
    assert_eq!(flags_before, flags_after);
    assert!(
        item(&mut core, b)["assignments"][0]
            .get("liveness")
            .is_none()
    );
    assert!(board_entry(&core, b).get("liveness").is_none());
}

/// E5/E9: a gone terminal ends its record as `system`, `done` when Orca says the dispatch
/// succeeded, else `dropped`; the status stays and the next dispatch can be recorded.
#[test]
fn dead_worker_keeps_status() {
    let env = Env::new();
    let mut core = env.core();
    for (n, h, outcome, want) in [
        (1, H1, Some("failed"), "dropped"),
        (2, H2, Some("succeeded"), "done"),
    ] {
        let id = started(&mut core, &format!("k{n}"), n, h);
        let before = item(&mut core, id)["status"].clone();
        let mut w = worker(&d(n), Some(h));
        w.outcome = outcome.map(Into::into);
        core.observe_orca(&live(vec![], vec![w], vec![]));
        let v = item(&mut core, id);
        assert_eq!(v["status"], before);
        let rec = &v["assignments"][0];
        assert_eq!(rec["end"]["reason"], want, "{rec}");
        assert!(rec.get("liveness").is_none(), "{rec}");
        assert!(board_entry(&core, id).get("liveness").is_none());
        let last = v["history"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["actor"], "system", "{last}");
    }
    assert!(core.open_assignments().is_empty());
}

/// R2-7: the coordinator's worker_done (`succeeded`) is seen, then the foreman disposes the
/// worker (row and terminal gone) before `item end --reason done`. Both orders end `done`; a
/// real drop (outcome never seen) refuses the foreman's correction (model-rules R12.5).
#[test]
fn disposed_after_success_ends_done_either_order() {
    let env = Env::new();
    let mut core = env.core();
    let fm = Actor::Agent(agent_actor(H3, true));
    let end = |reason| CommandKind::EndAssignment {
        reason,
        cause: None,
    };
    // System first, outcome seen: the row is gone at the next read, the end is still `done`.
    let a = started(&mut core, "ka", 1, H1);
    let mut w = worker(&d(1), Some(H1));
    w.outcome = Some("succeeded".into());
    core.observe_orca(&live(
        vec![term(H1, "p1", "y1", Some(NOW))],
        vec![w],
        vec![],
    ));
    assert!(item(&mut core, a)["assignments"][0]["end"].is_null());
    core.observe_orca(&live(vec![], vec![], vec![]));
    assert_eq!(
        item(&mut core, a)["assignments"][0]["end"]["reason"],
        "done"
    );

    // System first, outcome never seen: a real drop. The foreman's `done` is refused (R12.5).
    let b = started(&mut core, "kb", 2, H2);
    core.observe_orca(&live(vec![], vec![], vec![]));
    assert_eq!(
        item(&mut core, b)["assignments"][0]["end"]["reason"],
        "dropped"
    );
    let try_end = |core: &mut Core, id, k: &str| {
        let cmd = Command {
            key: parse_idem_key(k).unwrap(),
            kind: end(EndReason::Done),
        };
        core.command(
            id,
            cmd,
            &fm,
            Channel::CliTerminal,
            &mut render(),
            &mut Vec::new(),
        )
    };
    let refused = try_end(&mut core, b, "kb-end");
    assert!(
        matches!(
            refused,
            Err(CoreError::Rule(RuleError::NoOpenAssignment { .. }))
        ),
        "{refused:?}"
    );
    assert_eq!(
        item(&mut core, b)["assignments"][0]["end"]["reason"],
        "dropped"
    );

    // Terminal gone first (`dropped`), the `succeeded` outcome seen after, then the row goes:
    // the foreman's `done` corrects the reason and keeps the original end time.
    let e = started(&mut core, "ke", 4, H2);
    let mut w = worker(&d(4), Some(H2));
    w.terminal_state = Some("closed".into());
    core.observe_orca(&live(vec![], vec![w.clone()], vec![]));
    let dropped = item(&mut core, e)["assignments"][0]["end"].clone();
    assert_eq!(dropped["reason"], "dropped", "{dropped}");
    w.outcome = Some("succeeded".into());
    core.observe_orca(&live(vec![], vec![w], vec![]));
    core.observe_orca(&live(vec![], vec![], vec![]));
    env.clock.0.fetch_add(60_000, Ordering::Relaxed);
    run(&mut core, e, "ke-end", end(EndReason::Done), &fm);
    let v = item(&mut core, e);
    assert_eq!(v["assignments"][0]["end"]["reason"], "done", "{v}");
    assert_eq!(v["assignments"][0]["end"]["at"], dropped["at"], "{v}");
    let last = v["history"].as_array().unwrap().last().unwrap().clone();
    assert_ne!(last["actor"], "system", "{last}");
    // Only once, and never over a foreman's own end.
    let again = try_end(&mut core, e, "ke-end2");
    assert!(again.is_err(), "{again:?}");

    // Foreman first: the system finds no open record when the terminal goes.
    let c = started(&mut core, "kc", 3, H1);
    run(&mut core, c, "kc-end", end(EndReason::Done), &fm);
    core.observe_orca(&live(vec![], vec![], vec![]));
    let v = item(&mut core, c);
    assert_eq!(v["assignments"][0]["end"]["reason"], "done", "{v}");
}

/// An agents-only change wakes the `orca_changes` loop and passes the join gate, so a blocked
/// agent shows without a terminals or workers change (R6.1, R6.2).
#[test]
fn agents_only_change_runs_the_join() {
    use pernix_engine::orca::{Shared, step};
    use pernix_orca::fake::FakeRuntime;
    use pernix_orca::{CliEnv, Reader, Timeouts};
    use std::sync::RwLock;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    let s = Scratch::new();
    let dir = s.root.join("f");
    std::fs::create_dir_all(&dir).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orca");
    for e in std::fs::read_dir(fixtures.join("1.4.259")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let ps = dir.join("worktree.ps.json");
    std::fs::copy(fixtures.join("drift/ps-no-agentwait.json"), &ps).unwrap();
    let fake = FakeRuntime::start(&dir);
    let secs = Duration::from_secs(5);
    let mut reader = Reader::new(pernix_orca::Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        // Missing CLI: the socket path only, nothing spawned.
        orca_cli: Some(s.root.join("no-orca")),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: secs,
            worker_list: secs,
            cli: secs,
        },
    });
    let shared = Shared {
        cur: RwLock::new(Arc::new(Published::of(&reader, Sections::EMPTY, None, 0))),
        watched: AtomicBool::new(false),
        read_now: AtomicBool::new(false),
        thread: std::thread::current(),
        orca_changed: tokio::sync::Notify::new(),
        meter: std::sync::Mutex::new(
            pernix_engine::meter::Meter::new(pernix_engine::meter::MIN_GAP_MS).view(),
        ),
        scans: std::sync::OnceLock::new(),
        consults_open: std::sync::OnceLock::new(),
    };
    let cur = || Arc::clone(&*shared.cur.read().unwrap());
    // Takes the stored wake-up, if any.
    let woke = || {
        let n = shared.orca_changed.notified();
        let mut n = std::pin::pin!(n);
        n.as_mut().enable()
    };
    step(&mut reader, &shared, 1_000);
    let first = cur();
    woke();
    // A terminal with an agent row on its pane is the assignee.
    let snap = &first.snap;
    let row = snap
        .terminals
        .rows
        .iter()
        .find(|r| snap.agents.rows.iter().any(|a| a.pane_key == r.pane_key))
        .expect("a terminal with an agent row");
    let o = open(1, &row.handle);
    let one = std::slice::from_ref(&o);
    let mut t = LiveTracker::default();
    t.update(&first, one, Millis(NOW));
    assert_ne!(state(&t, &o), LivenessState::Blocked);

    // Only `worktree.ps` changes: that agent now waits on the human.
    let mut v: Value = serde_json::from_slice(&std::fs::read(&ps).unwrap()).unwrap();
    for w in v["worktrees"].as_array_mut().unwrap() {
        for a in w["agents"].as_array_mut().into_iter().flatten() {
            if a["paneKey"] == *row.pane_key {
                a["agentWait"] = serde_json::json!({"since": 5});
            }
        }
    }
    std::fs::write(&ps, v.to_string()).unwrap();
    shared.read_now.store(true, Ordering::Release);
    step(&mut reader, &shared, 2_000);
    let next = cur();
    assert!(!Arc::ptr_eq(&first, &next), "the agents change publishes");
    assert!(Arc::ptr_eq(
        &first.snap.terminals.rows,
        &next.snap.terminals.rows
    ));
    assert!(Arc::ptr_eq(
        &first.snap.workers.rows,
        &next.snap.workers.rows
    ));
    assert!(woke(), "an agents-only change wakes the orca_changes loop");
    assert!(joins(&first, &next));
    t.update(&next, one, Millis(NOW + 1_000));
    assert_eq!(state(&t, &o), LivenessState::Blocked);
}

/// A failed supervised dispatch is dropped by `workerList terminalState:active` (Orca 1.4.285:
/// `w.state` `failed` is not active); the socket recent read (orca-reader R3.1, R6.3, foreman
/// ruling 2026-12-04 P104 D3) still brings it, so dispatch-failed fires.
#[test]
fn failed_dispatch_outside_active_list_raises_dispatch_failed() {
    use pernix_orca::fake::FakeRuntime;
    use pernix_orca::{CliEnv, Reader, Timeouts};
    use std::time::Duration;

    let s = Scratch::new();
    let dir = s.root.join("f");
    std::fs::create_dir_all(&dir).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orca");
    for e in std::fs::read_dir(fixtures.join("1.4.259")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let terms: Value =
        serde_json::from_slice(&std::fs::read(dir.join("terminal.list.json")).unwrap()).unwrap();
    let hd = terms["terminals"][0]["handle"].as_str().unwrap().to_owned();
    let recent = serde_json::json!({
        "workers": [{
            "dispatchId": d(1).as_str(),
            "agentTerminalHandle": hd,
            "dispatchStatus": "failed",
            "terminalState": "reclaimable",
        }],
        "page": {"hasMore": false, "nextCursor": null},
    });
    let file = dir.join("orchestration.workerList.recent.json");
    std::fs::write(&file, recent.to_string()).unwrap();
    let fake = FakeRuntime::start(&dir);
    let secs = Duration::from_secs(5);
    let mut reader = Reader::new(pernix_orca::Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        orca_cli: Some(s.root.join("no-orca")),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: secs,
            worker_list: secs,
            cli: secs,
        },
    });
    reader.tick(0);
    let p = Published::of(&reader, Sections::ALL, None, 0);
    let active = std::fs::read_to_string(dir.join("orchestration.workerList.json")).unwrap();
    assert!(!active.contains(d(1).as_str()), "not in the active list");

    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, &hd);
    core.observe_orca(&p);
    assert_eq!(
        flag(&core, id, FlagKind::Attention),
        Some(FlagReason::DispatchFailed)
    );
}

/// The `data` of an `ev` frame, as JSON.
fn ev(b: &bytes::Bytes) -> Option<Value> {
    let t = std::str::from_utf8(b).unwrap();
    t.lines()
        .find_map(|l| l.strip_prefix("data: "))
        .filter(|_| t.lines().any(|l| l == "event: ev"))
        .map(|d| serde_json::from_str(d).unwrap())
}

/// `ev` frames sent on a watch stream since the last call.
fn frames(rx: &mut tokio::sync::mpsc::Receiver<bytes::Bytes>) -> Vec<Value> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|b| ev(&b))
        .collect()
}

type Rx = tokio::sync::mpsc::Receiver<bytes::Bytes>;

/// The watcher: an agent on no terminal of the test, so the human's events are not its own.
fn watch_actor() -> Actor {
    Actor::Agent(agent_actor(
        "term_00000000-0000-4000-8000-0000000000aa",
        false,
    ))
}

/// An agent's watch stream on `a`, armed through replay: sid, receiver, replayed `ev` frames.
fn watcher(core: &mut Core, a: &pernix_engine::watch::WatchArgs) -> (u64, Rx, Vec<Value>) {
    use pernix_engine::watch::{CHANNEL, KeyRef, SLICE};
    let p = live(vec![], vec![], vec![]);
    let (tx, rx) = tokio::sync::mpsc::channel(CHANNEL);
    let k = KeyRef {
        actor: &watch_actor(),
        pane: None,
        pty: None,
        wt: None,
    };
    let sid = core
        .watch_arm_begin(k, a, &p.snap, &p.terms, tx)
        .unwrap()
        .sid;
    while core.watch_arm_slice(sid, SLICE) {}
    let replay = core.watch_arm_finish(sid).iter().filter_map(ev).collect();
    (sid, rx, replay)
}

fn ack_all(core: &mut Core, sid: u64, evs: &[Value]) {
    use pernix_engine::watch::KeyRef;
    let ids: Vec<pernix_model::wire::EventIdent> = evs
        .iter()
        .map(|e| pernix_model::wire::EventIdent {
            item: ItemId::parse(e["id"]["item"].as_str().unwrap()).unwrap(),
            key: parse_idem_key(e["id"]["key"].as_str().unwrap()).unwrap(),
            group: u16::try_from(e["id"]["group"].as_u64().unwrap()).unwrap(),
        })
        .collect();
    let k = KeyRef {
        actor: &watch_actor(),
        pane: None,
        pty: None,
        wt: None,
    };
    let a = pernix_model::wire::WatchAck {
        watch: sid,
        events: ids.into(),
        caught_up: false,
    };
    let now = core.cfg().clock.now();
    core.watch_ack(k, &a, now).unwrap();
}

/// Q7 a2 (R-2): a dead worker sends one `attention` watch line per (dispatch, reason) to the
/// item's live watchers, even when every history event was delivered; not history, nothing
/// journaled for a watcher without a live stream.
#[test]
fn attention_line_once_per_reason() {
    use pernix_engine::watch::{BoardArg, WatchArgs};
    let env = Env::new();
    let mut core = env.core();
    let id = started(&mut core, "a", 1, H1);
    let items = WatchArgs {
        items: vec![id],
        ..WatchArgs::default()
    };
    // Replay delivers the item's history; acking all of it leaves nothing undelivered.
    let (sid, mut rx, replay) = watcher(&mut core, &items);
    assert!(!replay.is_empty());
    ack_all(&mut core, sid, &replay);
    let log = |core: &Core| match core.log().since(core.log().boot(), 0) {
        pernix_engine::events::Since::Replay(it) => it.count(),
        pernix_engine::events::Since::Resync => 0,
    };
    let log_before = log(&core);
    let ev_count = item(&mut core, id)["history"].as_array().map(Vec::len);

    let row = |n: &str| vec![term(n, "tab:leaf", "pty", Some(NOW))];
    let failed = |n: u8| {
        let mut w = worker(&d(n), Some([H1, H2][usize::from(n) - 1]));
        w.dispatch_status = Some("failed".into());
        w
    };
    // Dispatch failed, terminal still there: one line; a repeat observation sends none.
    core.observe_orca(&live(row(H1), vec![failed(1)], vec![]));
    let got = frames(&mut rx);
    assert_eq!(got.len(), 1, "{got:?}");
    let e = &got[0];
    assert_eq!(e["kind"], "attention");
    assert_eq!(e["id"]["item"], id.to_string());
    assert_eq!(e["id"]["key"], d(1).as_str());
    assert_eq!(e["actor"], "system");
    assert_eq!(e["detail"]["attention"]["reason"], "dispatch-failed", "{e}");
    assert_eq!(e["detail"]["attention"]["dispatch"], d(1).as_str());
    core.observe_orca(&live(row(H1), vec![failed(1)], vec![]));
    assert!(frames(&mut rx).is_empty());
    // Not history: no event log entry, no history event.
    assert_eq!(log(&core), log_before);
    assert_eq!(
        item(&mut core, id)["history"].as_array().map(Vec::len),
        ev_count
    );
    // Terminal gone: one more line, distinct identity, and the record ends (R6.6 as amended).
    core.observe_orca(&live(vec![], vec![failed(1)], vec![]));
    let got = frames(&mut rx);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0]["detail"]["attention"]["reason"], "terminal-gone");
    assert_ne!(got[0]["id"]["group"], e["id"]["group"]);
    assert_eq!(
        got[1]["detail"]["op"]["assignment-ended"]["reason"],
        "dropped"
    );
    ack_all(&mut core, sid, &got);
    // Ended: flapping repeats nothing.
    core.observe_orca(&live(row(H1), vec![], vec![]));
    core.observe_orca(&live(vec![], vec![failed(1)], vec![]));
    assert!(frames(&mut rx).is_empty());
    drop(rx);

    // A board watcher with no live stream: nothing sent; the note and its cycle journaled.
    let b = started(&mut core, "b", 2, H2);
    let board = WatchArgs {
        board: BoardArg::Set(pernix_model::wire::BoardQuery {
            project: Some(parse_project_key("proj").unwrap()),
            repo: None,
        }),
        ..WatchArgs::default()
    };
    let (_, rx, _) = watcher(&mut core, &board);
    drop(rx);
    let journal = env.s.root.join("data/watch.jsonl");
    let before = std::fs::read(&journal).unwrap_or_default();
    core.observe_orca(&live(row(H2), vec![failed(2)], vec![]));
    assert_eq!(
        flag(&core, b, FlagKind::Attention),
        Some(FlagReason::DispatchFailed)
    );
    // The board watcher and the worker's own auto-watch key (assignee of `b`).
    let mut keys = [
        key_of(&core, "term_00000000-0000-4000-8000-0000000000aa"),
        key_of(&core, H2),
    ];
    keys.sort_unstable();
    note_and_bell_only(&before, &std::fs::read(&journal).unwrap_or_default(), &keys);
}

/// R-3c (D3a): an `outcome_unknown` record flags `Attention` / `NoHeartbeat` from the record
/// time; `starting` waits for the grace; a heartbeat at or after the start clears it.
#[test]
fn outcome_unknown_start_flags_attention() {
    let env = Env::new();
    let mut core = env.core();
    let fm = Actor::Agent(agent_actor(H3, true));
    let record = |core: &mut Core, k: &str, n: u8, hd: &str, state: &str| {
        let id = create(core, k, Status::Planned);
        let receipt = pernix_model::wire::StartReceipt {
            dispatch: d(n),
            task: parse_task_id(&format!("task_{n:012}")).unwrap(),
            terminal: parse_handle(hd).unwrap(),
            state: state.into(),
            role: None,
            created_worktree: None,
        };
        core.start_record(
            id,
            parse_idem_key(&format!("{k}-rec")).unwrap(),
            None,
            None,
            &receipt,
            "/wt".into(),
            &fm,
            None,
            None,
            &mut render(),
            &mut Vec::new(),
        )
        .unwrap_or_else(|e| panic!("{k}: {e:?}"));
        id
    };
    let attention = |core: &mut Core, id| {
        item(core, id)["flags"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == "attention")
            .map(|f| f["reason"].clone())
    };
    let unknown = record(&mut core, "u", 1, H1, "outcome_unknown");
    let starting = record(&mut core, "s", 2, H2, "starting");
    assert_eq!(
        attention(&mut core, unknown),
        Some(Value::from("no-heartbeat"))
    );
    assert_eq!(attention(&mut core, starting), None);
    // Still before the grace end: only the unknown one.
    env.clock.0.fetch_add(1_000, Ordering::Relaxed);
    let silent = |out| {
        vec![
            term(H1, "tab1:leaf1", "pty1", out),
            term(H2, "tab2:leaf2", "pty2", None),
        ]
    };
    core.observe_orca(&live(silent(None), vec![], vec![]));
    assert_eq!(
        attention(&mut core, unknown),
        Some(Value::from("no-heartbeat"))
    );
    assert_eq!(attention(&mut core, starting), None);
    // First heartbeat at or after the start clears it.
    core.observe_orca(&live(silent(Some(NOW)), vec![], vec![]));
    assert_eq!(attention(&mut core, unknown), None);
}
