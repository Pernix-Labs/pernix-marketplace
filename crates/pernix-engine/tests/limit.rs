//! In-progress item limit (R13.1-R13.3, R13.9; design C15, D18): stored value, actors and
//! range, count rule over the whole daemon, live start leases in the count.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_model_name,
    parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::wire::StartReceipt;
use pernix_model::{
    Action, Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, CreateItem,
    EndReason, ItemId, ItemType, Millis, PreFailure, Role, RuleError, StartArgs, StartAssignee,
    Status,
};
use pernix_store::GitEnv;
use testutil::Scratch;

const NOW: i64 = 1_000_000;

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
        for chunk in buf.chunks_mut(5) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x55][..chunk.len()]);
        }
    }
}

struct Env {
    s: Scratch,
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
    repos: Vec<(&'static str, std::path::PathBuf)>,
}

impl Env {
    fn new(repos: &[&'static str]) -> Env {
        let s = Scratch::new();
        let repos = repos.iter().map(|r| (*r, s.repo(r))).collect();
        Env {
            s,
            clock: Arc::new(TestClock(AtomicI64::new(NOW))),
            ent: Arc::new(TestEntropy::default()),
            repos,
        }
    }

    fn data(&self) -> std::path::PathBuf {
        self.s.root.join("data")
    }

    /// Core with daemon `--cap` `cap` over every repo of the env.
    fn core(&self, cap: u16) -> Core {
        let data = self.data();
        std::fs::create_dir_all(&data).unwrap();
        let (clear, set) = self.s.env();
        let cfg = Config {
            data: DataDir(data),
            cap,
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
        let roots: Vec<Root> = self
            .repos
            .iter()
            .map(|(id, path)| Root {
                orca_id: (*id).into(),
                name: "".into(),
                path: path.clone(),
                folder: false,
                remote: None,
            })
            .collect();
        let mut core = Core::open(cfg, &roots, 7);
        for (id, _) in &self.repos {
            let i = core
                .slots()
                .iter()
                .position(|s| &*s.orca_id == *id)
                .unwrap();
            if core.slots()[i].state == RepoState::NeedsLogin {
                core.bind_login(id, "alice", None).unwrap();
            }
        }
        assert!(core.slots().iter().all(|s| s.repo.is_some()));
        core
    }
}

fn agent(hd: &str, foreman: bool) -> AgentActor {
    AgentActor {
        handle: parse_handle(hd).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman,
    }
}

fn handle(n: u8) -> String {
    format!("term_00000000-0000-4000-8000-0000000000{n:02x}")
}

fn fm() -> Actor {
    Actor::Agent(agent(&handle(0xf0), true))
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn run(core: &mut Core, id: ItemId, k: &str, kind: CommandKind, actor: &Actor) {
    try_run(core, id, k, kind, actor).unwrap_or_else(|e| panic!("{k}: {e:?}"));
}

fn try_run(
    core: &mut Core,
    id: ItemId,
    k: &str,
    kind: CommandKind,
    actor: &Actor,
) -> Result<(), CoreError> {
    let ch = match actor {
        Actor::Agent(_) => Channel::CliTerminal,
        _ => Channel::Ui,
    };
    let cmd = Command {
        key: parse_idem_key(k).unwrap(),
        kind,
    };
    core.command(id, cmd, actor, ch, &mut render(), &mut Vec::new())
}

fn create(core: &mut Core, k: &str, ty: ItemType, repo: &str) -> ItemId {
    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty,
        needs_qa: (ty == ItemType::Task).then_some(true),
        status: Status::Planned,
        title: k.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(repo).unwrap(),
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
    .unwrap_or_else(|e| panic!("{k}: {e:?}"))
}

fn start_kind(n: u8) -> CommandKind {
    CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id(&format!("ctx_{n:012}")).unwrap(),
            task: parse_task_id(&format!("task_{n:012}")).unwrap(),
            worktree: "/wt".into(),
            actor: agent(&handle(n), false),
            once: None,
        }),
        capacity_override: None,
    })
}

/// A Planned item of `ty` in `repo`, started by the human for dispatch `n`.
fn started(core: &mut Core, k: &str, ty: ItemType, repo: &str, n: u8) -> ItemId {
    let id = create(core, k, ty, repo);
    run(core, id, &format!("{k}-st"), start_kind(n), &Actor::Human);
    id
}

fn settings(env: &Env) -> Option<String> {
    std::fs::read_to_string(env.data().join("settings.json")).ok()
}

/// R13.1: absent file -> `--cap`; a set value is stored and survives restart; a file that is
/// not JSON is renamed `.bad-<ms>` and the default applies; an unreadable limit reads as absent
/// and the file stays (G10).
#[test]
fn limit_default_set_and_restart() {
    let env = Env::new(&["r"]);
    let mut core = env.core(3);
    assert_eq!(core.limit(), 3);
    assert_eq!(settings(&env), None);
    assert_eq!(core.set_limit(5, &Actor::Human).unwrap(), 5);
    assert_eq!(core.limit(), 5);
    let v: serde_json::Value = serde_json::from_str(&settings(&env).unwrap()).unwrap();
    assert_eq!(v, serde_json::json!({"inProgressLimit": 5}));
    drop(core);

    let core = env.core(3);
    assert_eq!(core.limit(), 5, "stored value survives restart");
    drop(core);

    let bad = "{";
    std::fs::write(env.data().join("settings.json"), bad).unwrap();
    let core = env.core(3);
    assert_eq!(core.limit(), 3);
    assert_eq!(
        settings(&env).as_deref(),
        Some(r#"{"autoApproveDefault":{"on":false}}"#),
        "renamed away, Auto Approve off kept (auto-approve-default R2.5)"
    );
    let bad_name = format!("settings.json.bad-{NOW}");
    assert_eq!(
        std::fs::read_to_string(env.data().join(&bad_name)).unwrap(),
        bad
    );
    std::fs::remove_file(env.data().join(bad_name)).unwrap();
    drop(core);

    for bad in [r#"{"inProgressLimit":0}"#, r#"{"inProgressLimit":"4"}"#] {
        std::fs::write(env.data().join("settings.json"), bad).unwrap();
        let core = env.core(3);
        assert_eq!(core.limit(), 3, "{bad}");
        assert_eq!(settings(&env).as_deref(), Some(bad), "{bad}: file kept");
    }
}

/// R13.2 (engine part): H and FM set; any other actor is refused `ActorNotAllowed { action:
/// Override }`; outside 1..=99 is `BadRequest`; nothing changes on refusal.
#[test]
fn set_limit_actors_and_range() {
    let env = Env::new(&["r"]);
    let mut core = env.core(3);
    assert_eq!(core.set_limit(7, &fm()).unwrap(), 7);
    let stored = settings(&env);
    let refused = [
        (Actor::Agent(agent(&handle(0xee), false)), Role::AG),
        (Actor::System, Role::SYS),
    ];
    for (actor, role) in refused {
        assert!(
            matches!(
                core.set_limit(4, &actor),
                Err(CoreError::Rule(RuleError::ActorNotAllowed { role: r, action: Action::Override })) if r == role
            ),
            "{actor:?}"
        );
    }
    for n in [0, 100, u16::MAX] {
        assert!(
            matches!(
                core.set_limit(n, &Actor::Human),
                Err(CoreError::BadRequest(_))
            ),
            "{n}"
        );
    }
    assert_eq!(core.limit(), 7);
    assert_eq!(settings(&env), stored);
    assert_eq!(core.set_limit(1, &Actor::Human).unwrap(), 1);
    assert_eq!(core.set_limit(99, &Actor::Human).unwrap(), 99);
}

/// R13.3: Specifying or In Progress with an open agent assignment, over every repo.
#[test]
fn count_rule() {
    let env = Env::new(&["r", "other"]);
    let mut core = env.core(9);
    assert_eq!(core.in_progress(), 0);
    started(&mut core, "a", ItemType::Task, "r", 1); // In Progress, open: counts
    started(&mut core, "s", ItemType::Spec, "r", 2); // Specifying, open: counts
    started(&mut core, "o", ItemType::Task, "other", 3); // other repo: counts (global)
    create(&mut core, "p", ItemType::Task, "r"); // Planned: no
    let h = create(&mut core, "h", ItemType::Task, "r");
    let human = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Human,
        capacity_override: None,
    });
    run(&mut core, h, "h-st", human, &Actor::Human); // human assignee: no
    let e = started(&mut core, "e", ItemType::Task, "r", 4);
    assert_eq!(core.in_progress(), 4);
    let end = CommandKind::EndAssignment {
        reason: EndReason::Failed,
        cause: Some("gone".into()),
    };
    run(&mut core, e, "e-end", end, &fm()); // In Progress, assignment ended: no
    assert_eq!(core.in_progress(), 3);

    // At the limit, the next agent start is refused with the global count.
    core.set_limit(3, &Actor::Human).unwrap();
    let next = create(&mut core, "n", ItemType::Task, "other");
    let r = try_run(&mut core, next, "n-st", start_kind(5), &Actor::Human);
    let Err(CoreError::Rule(RuleError::Preconditions(rep))) = r else {
        panic!("{r:?}");
    };
    assert_eq!(rep.primary, PreFailure::CapacityFull { running: 3, cap: 3 });
}

/// R13.9 (D18): a live start lease of another item counts; the record phase excludes its
/// own lease; an expired lease stops counting.
#[test]
fn leases_count_toward_limit() {
    let env = Env::new(&["r"]);
    let mut core = env.core(2);
    started(&mut core, "a", ItemType::Task, "r", 1);
    let b = create(&mut core, "b", ItemType::Task, "r");
    let c = create(&mut core, "c", ItemType::Task, "r");
    let ready = core.start_check(b, &fm(), None, None, None).unwrap();
    assert_eq!(core.in_progress(), 2, "b's lease counts");
    // Board-read moves of the leased item exclude its own lease, as its item read does.
    let viewer = fm();
    assert_eq!(
        board_moves(&mut core, b, &viewer),
        item_moves(&mut core, b, &viewer)
    );
    let r = core.start_check(c, &fm(), None, None, None);
    let Err(CoreError::Rule(RuleError::Preconditions(rep))) = r else {
        panic!("{:?}", r.err());
    };
    assert_eq!(rep.primary, PreFailure::CapacityFull { running: 2, cap: 2 });
    let receipt = StartReceipt {
        dispatch: parse_dispatch_id("ctx_000000000009").unwrap(),
        task: parse_task_id("task_000000000009").unwrap(),
        terminal: parse_handle(&handle(9)).unwrap(),
        state: "starting".into(),
        role: None,
        created_worktree: None,
    };
    core.start_record(
        b,
        parse_idem_key("b-rec").unwrap(),
        None,
        None,
        &receipt,
        "/wt".into(),
        &fm(),
        Some(&ready.lease),
        None,
        &mut render(),
        &mut Vec::new(),
    )
    .expect("own lease excluded in the record phase");
    assert_eq!(core.in_progress(), 2, "b counted once, by its assignment");

    // An expired lease stops counting.
    core.set_limit(3, &Actor::Human).unwrap();
    core.start_check(c, &fm(), None, None, None).unwrap();
    assert_eq!(core.in_progress(), 3);
    let lease_ms = i64::try_from(pernix_engine::lease::START_LEASE.as_millis()).unwrap();
    env.clock.0.fetch_add(lease_ms, Ordering::Relaxed);
    assert_eq!(core.in_progress(), 2);
}

/// Board-read (agent viewer, sliced path) moves of `id`.
fn board_moves(core: &mut Core, id: ItemId, viewer: &Actor) -> serde_json::Value {
    let mut read = core.board_begin(&pernix_model::wire::BoardQuery::default(), viewer);
    while core.board_load(&mut read, pernix_engine::watch::SLICE) {
        read.compute();
    }
    let v: serde_json::Value = serde_json::from_slice(&read.finish()).unwrap();
    v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id.to_string())
        .unwrap()["moves"]
        .clone()
}

fn item_view(core: &mut Core, id: ItemId, viewer: &Actor) -> serde_json::Value {
    let mut out = Vec::new();
    core.item(id, viewer, Channel::CliHuman, &mut render(), &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn item_moves(core: &mut Core, id: ItemId, viewer: &Actor) -> serde_json::Value {
    item_view(core, id, viewer)["moves"].clone()
}

fn capacity_blocked(core: &mut Core, id: ItemId) -> bool {
    item_view(core, id, &Actor::Human)["flags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["kind"] == "blocked" && f["reason"] == "capacity")
}

/// C15, D18: a lease take or release that moves the count across the limit rederives
/// `blocked (capacity)` of Planned items.
#[test]
fn lease_flip_rederives_planned() {
    let env = Env::new(&["r"]);
    let mut core = env.core(2);
    started(&mut core, "a", ItemType::Task, "r", 1);
    let p = create(&mut core, "p", ItemType::Task, "r");
    let x = create(&mut core, "x", ItemType::Task, "r");
    assert!(!capacity_blocked(&mut core, p));
    let ready = core.start_check(x, &fm(), None, None, None).unwrap();
    assert!(capacity_blocked(&mut core, p), "x's lease fills the limit");
    let q = create(&mut core, "q", ItemType::Task, "r");
    assert!(
        capacity_blocked(&mut core, q),
        "derived in the lease window"
    );
    core.lease_release(x, pernix_engine::lease::LeaseRef::Token(&ready.lease));
    assert!(!capacity_blocked(&mut core, p));
    assert!(
        !capacity_blocked(&mut core, q),
        "spawn failed, lease released"
    );
}

/// Review round 1 F1: on boot a Planned item ahead of an open In Progress item in index
/// (scan) order still sees the full limit.
#[test]
fn boot_planned_before_open_is_capacity_blocked() {
    let env = Env::new(&["r"]);
    let mut core = env.core(1);
    // Scan order is the filesystem's: by name on NTFS, where test ids grow with creation, so
    // one Planned item comes first; on hashed orders add Planned items until one sits ahead.
    let mut ps = vec![create(&mut core, "p", ItemType::Task, "r")];
    let a = started(&mut core, "a", ItemType::Task, "r", 1);
    let mut ahead = None;
    for n in 0..64 {
        drop(core);
        core = env.core(1);
        ahead = ps
            .iter()
            .copied()
            .find(|&p| core.index().index(p) < core.index().index(a));
        if ahead.is_some() {
            break;
        }
        ps.push(create(&mut core, &format!("p{n}"), ItemType::Task, "r"));
    }
    let p = ahead.expect("a Planned item ahead of the open one");
    assert_eq!(core.in_progress(), 1);
    assert!(capacity_blocked(&mut core, p), "limit full at boot");
}

/// Review round 1 F2: an agent/model edit inside the lease window does not change what the
/// record phase records; the assignment carries the model checked (and spawned).
#[test]
fn record_keeps_model_of_the_check() {
    let env = Env::new(&["r"]);
    let mut core = env.core(3);
    let b = create(&mut core, "b", ItemType::Task, "r");
    let ready = core.start_check(b, &fm(), None, None, None).unwrap();
    let edit = CommandKind::EditAgentModel {
        agent: parse_agent_name("claude").ok(),
        model: parse_model_name("sonnet-5.5").ok(),
    };
    run(&mut core, b, "b-edit", edit, &Actor::Human);
    let receipt = StartReceipt {
        dispatch: parse_dispatch_id("ctx_000000000009").unwrap(),
        task: parse_task_id("task_000000000009").unwrap(),
        terminal: parse_handle(&handle(9)).unwrap(),
        state: "starting".into(),
        role: None,
        created_worktree: None,
    };
    core.start_record(
        b,
        parse_idem_key("b-rec").unwrap(),
        None,
        None,
        &receipt,
        "/wt".into(),
        &fm(),
        Some(&ready.lease),
        None,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap();
    let (_, model) = core.assignee_identity(&handle(9)).unwrap();
    assert_eq!(model.unwrap().as_str(), "opus-5.5");
}
