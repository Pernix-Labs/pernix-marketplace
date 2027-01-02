//! Pause agents per project (pause-agents C2, C3; R2.1, R2.3, R4.1, R4.3, R4.7, R5.6, R7.1-R7.3):
//! actors, all or nothing, blank reason, kept over a reopen, start refusal.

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
use pernix_model::wire::{BoardQuery, PauseBy, PauseRequest, ResumeRequest};
use pernix_model::{
    Action, Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, CreateItem, ItemId,
    ItemType, Millis, RuleError, StartArgs, StartAssignee, Status,
};
use pernix_store::GitEnv;
use serde_json::{Value, json};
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
    repo: std::path::PathBuf,
}

impl Env {
    fn new() -> Env {
        let s = Scratch::new();
        let repo = s.repo("r");
        Env {
            s,
            clock: Arc::new(TestClock(AtomicI64::new(NOW))),
            ent: Arc::new(TestEntropy::default()),
            repo,
        }
    }

    /// The file without `upgradeNews`, which every first start writes; `None` = nothing else.
    fn settings(&self) -> Option<String> {
        let mut s = std::fs::read_to_string(self.s.root.join("data").join("settings.json")).ok()?;
        if let Some(i) = s.find(r#""upgradeNews":{"#) {
            let end = i + s[i..].find('}').unwrap() + 1;
            s.replace_range(i..end, "");
            s = s.replace(",,", ",").replace("{,", "{").replace(",}", "}");
        }
        (s != "{}").then_some(s)
    }

    /// Core over repo `r`, with a fake Orca snapshot of projects `proj` and `api`.
    fn core(&self) -> Core {
        let data = self.s.root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let (clear, set) = self.s.env();
        let cfg = Config {
            data: DataDir(data),
            cap: 9,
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
            orca_id: "r".into(),
            name: "".into(),
            path: self.repo.clone(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(cfg, &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login("r", "alice", None).unwrap();
        }
        let mut snap = pernix_orca::Snapshot::empty();
        snap.projects.rows = vec![
            pernix_orca::Project {
                id: "p1".into(),
                name: "proj".into(),
                repo_ids: Box::new(["r".into()]),
            },
            pernix_orca::Project {
                id: "p2".into(),
                name: "api".into(),
                repo_ids: Box::new([]),
            },
        ]
        .into();
        core.observe_projects(&Arc::new(snap));
        core
    }
}

fn agent(n: u8, foreman: bool) -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(&format!("term_00000000-0000-4000-8000-0000000000{n:02x}")).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman,
    })
}

fn pause(projects: &[&str], reason: Option<&str>, quote: Option<&str>) -> PauseRequest {
    PauseRequest {
        projects: projects.iter().map(|p| (*p).to_owned()).collect(),
        reason: reason.map(str::to_owned),
        quote: quote.map(str::to_owned),
    }
}

fn resume(projects: &[&str]) -> ResumeRequest {
    ResumeRequest {
        projects: projects.iter().map(|p| (*p).to_owned()).collect(),
        quote: None,
    }
}

fn paused(core: &Core) -> Vec<(String, Option<String>)> {
    core.pause_views()
        .into_iter()
        .map(|v| (v.project, v.reason))
        .collect()
}

fn create(core: &mut Core, key: &str) -> ItemId {
    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(true),
        status: Status::Planned,
        title: "t".into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key("r").unwrap(),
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
    let k = parse_idem_key(key).unwrap();
    let mut out = Vec::new();
    core.create(
        c,
        k,
        &Actor::Human,
        Channel::Ui,
        &mut |s, _| Arc::from(s),
        &mut out,
    )
    .unwrap()
}

fn board(core: &Core) -> serde_json::Value {
    let mut out = Vec::new();
    core.board(&BoardQuery::default(), &Actor::Human, &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

/// R7.1-R7.4: the human without a quote, the foreman only with one, any other agent never.
/// A refusal changes nothing.
#[test]
fn actor_matrix() {
    let env = Env::new();
    let mut core = env.core();
    let coordinator = agent(1, false);
    let r = core.pause(pause(&["proj"], None, Some("pause it")), &coordinator);
    assert!(
        matches!(
            r,
            Err(CoreError::Rule(RuleError::HumanOnly {
                action: Action::PauseAgents
            }))
        ),
        "{r:?}"
    );
    let r = core.pause(pause(&["proj"], None, None), &agent(2, true));
    assert!(
        matches!(r, Err(CoreError::Rule(RuleError::HumanWordRequired))),
        "{r:?}"
    );
    assert_eq!(env.settings(), None, "nothing stored");
    assert!(paused(&core).is_empty());

    let r = core
        .pause(pause(&["proj"], None, Some("pause it")), &agent(2, true))
        .unwrap();
    assert_eq!(r.pauses.len(), 1);
    assert_eq!(r.pauses[0].by, PauseBy::Foreman);
    let r = core.resume(resume(&["proj"]), &coordinator);
    assert!(
        matches!(r, Err(CoreError::Rule(RuleError::HumanOnly { .. }))),
        "{r:?}"
    );
    let r = core.resume(resume(&["proj"]), &agent(2, true));
    assert!(
        matches!(r, Err(CoreError::Rule(RuleError::HumanWordRequired))),
        "{r:?}"
    );
    let r = core.resume(resume(&["proj"]), &Actor::Human).unwrap();
    assert!(r.pauses.is_empty());
    let r = core
        .pause(pause(&["api"], None, None), &Actor::Human)
        .unwrap();
    assert_eq!(r.pauses[0].by, PauseBy::Human);
}

/// R2.3, R5.6: one project already paused (or not paused) refuses the whole request.
/// A blank reason is stored as none (R1.10).
#[test]
fn all_or_nothing_and_blank_reason() {
    let env = Env::new();
    let mut core = env.core();
    core.pause(pause(&["api"], Some("  \n"), None), &Actor::Human)
        .unwrap();
    assert_eq!(paused(&core), [("api".to_owned(), None)]);
    let stored = env.settings();
    let r = core.pause(pause(&["proj", "api"], Some("x"), None), &Actor::Human);
    assert!(
        matches!(&r, Err(CoreError::Rule(RuleError::ProjectAlreadyPaused { project })) if &**project == "api"),
        "{r:?}"
    );
    let r = core.resume(resume(&["proj", "api"]), &Actor::Human);
    assert!(
        matches!(&r, Err(CoreError::Rule(RuleError::ProjectNotPaused { project })) if &**project == "proj"),
        "{r:?}"
    );
    assert_eq!(env.settings(), stored, "nothing changed");
    assert_eq!(paused(&core), [("api".to_owned(), None)]);
}

/// Foreman ruling (review round 1): resume works on the stored pause alone, no Orca lookup;
/// pause still needs a project Orca knows.
#[test]
fn resume_without_orca_project() {
    let env = Env::new();
    let mut core = env.core();
    core.pause(pause(&["api"], None, None), &Actor::Human)
        .unwrap();
    core.observe_projects(&Arc::new(pernix_orca::Snapshot::empty()));
    let r = core.pause(pause(&["proj"], None, None), &Actor::Human);
    assert!(matches!(r, Err(CoreError::NoEntry("project"))), "{r:?}");
    core.resume(resume(&["api"]), &Actor::Human).unwrap();
    assert_eq!(paused(&core), []);
}

/// R2.2: a pause is still there after the core reopens.
#[test]
fn pause_survives_reopen() {
    let env = Env::new();
    let mut core = env.core();
    core.pause(
        pause(&["proj"], Some(" Orca Restart "), None),
        &Actor::Human,
    )
    .unwrap();
    drop(core);
    let core = env.core();
    assert_eq!(
        paused(&core),
        [("proj".to_owned(), Some("Orca Restart".to_owned()))]
    );
    assert_eq!(board(&core)["pauses"][0]["project"], "proj");
}

/// R4.1, R4.7: `pernix item start` on a paused project is refused with the exact text, with and
/// without a reason; the item is unchanged. R4.3: a `--human` start is not refused.
#[test]
fn start_refused_while_paused() {
    let env = Env::new();
    let mut core = env.core();
    let id = create(&mut core, "t");
    let fm = agent(2, true);
    for (reason, text) in [
        (
            Some("Orca Restart"),
            "Agents are paused in proj: Orca Restart. Resume the project first.",
        ),
        (None, "Agents are paused in proj. Resume the project first."),
    ] {
        core.pause(pause(&["proj"], reason, None), &Actor::Human)
            .unwrap();
        let before = board(&core)["entries"].clone();
        let r = core.start_may_spawn(id, &fm);
        match r {
            Err(CoreError::Rule(e @ RuleError::ProjectPaused { .. })) => {
                assert_eq!(e.to_string(), text);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(board(&core)["entries"], before, "item unchanged");
        core.resume(resume(&["proj"]), &Actor::Human).unwrap();
    }
    core.start_may_spawn(id, &fm).unwrap();

    core.pause(pause(&["proj"], None, None), &Actor::Human)
        .unwrap();
    let human = Command {
        key: parse_idem_key("h-st").unwrap(),
        kind: CommandKind::Start(StartArgs {
            assignee: StartAssignee::Human,
            capacity_override: None,
            quote: None,
        }),
    };
    core.command(
        id,
        human,
        &Actor::Human,
        Channel::Ui,
        &mut |s, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap();
}

fn run(core: &mut Core, id: ItemId, k: &str, kind: CommandKind, actor: &Actor) {
    let cmd = Command {
        key: parse_idem_key(k).unwrap(),
        kind,
    };
    core.command(
        id,
        cmd,
        actor,
        Channel::Ui,
        &mut |s, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap();
}

/// The human starts `id` for agent `n`: an open agent assignment.
fn start_agent(core: &mut Core, id: ItemId, n: u8) {
    let Actor::Agent(actor) = agent(n, false) else {
        unreachable!()
    };
    let kind = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id(&format!("ctx_{n:012}")).unwrap(),
            task: parse_task_id(&format!("task_{n:012}")).unwrap(),
            worktree: "/wt".into(),
            actor,
            once: None,
        }),
        capacity_override: None,
        quote: None,
    });
    run(core, id, &format!("st{n}"), kind, &Actor::Human);
}

fn item(core: &mut Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    core.item(
        id,
        &Actor::Human,
        Channel::CliHuman,
        &mut |s, _| Arc::from(s),
        &mut out,
    )
    .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn paused_flag(core: &mut Core, id: ItemId) -> Option<Value> {
    item(core, id)["flags"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "paused")
        .cloned()
}

/// R6.1: the paused flag is on the item with an open agent assignment only, gone on resume.
#[test]
fn paused_flag_only_on_open_assignment() {
    let env = Env::new();
    let mut core = env.core();
    let a = create(&mut core, "a");
    let b = create(&mut core, "b");
    start_agent(&mut core, a, 1);
    core.pause(pause(&["proj"], Some("Orca Restart"), None), &Actor::Human)
        .unwrap();
    assert_eq!(
        paused_flag(&mut core, a),
        Some(json!({"kind": "paused", "reason": "paused", "raisedAt": NOW}))
    );
    assert_eq!(paused_flag(&mut core, b), None, "no open assignment");
    core.resume(resume(&["proj"]), &Actor::Human).unwrap();
    assert_eq!(paused_flag(&mut core, a), None, "gone after resume");
}

/// R6.3: the flag keeps the oldest reason, so an older assignment pause keeps its `raised_at`.
#[test]
fn older_assignment_pause_keeps_raised_at() {
    let env = Env::new();
    let mut core = env.core();
    let a = create(&mut core, "a");
    start_agent(&mut core, a, 1);
    env.clock.0.store(NOW + 1, Ordering::Relaxed);
    run(
        &mut core,
        a,
        "ap",
        CommandKind::Pause {
            sha: None,
            note: None,
        },
        &Actor::Human,
    );
    env.clock.0.store(NOW + 2, Ordering::Relaxed);
    core.pause(pause(&["proj"], None, None), &Actor::Human)
        .unwrap();
    assert_eq!(paused_flag(&mut core, a).unwrap()["raisedAt"], NOW + 1);
}
