//! Foreman right against the board's open assignments (R4.6, item it_9c1c88ca3a).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use pernix_engine::core::RepoState;
use pernix_engine::roots::Root;
use pernix_engine::verify::{Assignees, TermIndex};
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_project_key,
    parse_repo_key, parse_task_id,
};
use pernix_model::{
    Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, CreateItem, EndReason,
    ItemId, ItemType, Millis, StartArgs, StartAssignee, Status,
};
use pernix_orca::Run;
use pernix_store::GitEnv;
use testutil::Scratch;

const REPO: &str = "pernix";
const COORD: &str = "term_00000000-0000-4000-8000-0000000000c1";
const FOREMAN: &str = "term_00000000-0000-4000-8000-0000000000f1";

struct TestClock;
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(1_000_000)
    }
    fn mono_ms(&self) -> u64 {
        50_000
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

fn core(s: &Scratch) -> Core {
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
        clock: Arc::new(TestClock) as Arc<dyn Clock>,
        entropy: Arc::new(TestEntropy::default()) as Arc<dyn Entropy>,
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
    };
    let root = Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: s.repo("r"),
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

fn agent(h: &str, foreman: bool) -> AgentActor {
    AgentActor {
        handle: parse_handle(h).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        foreman,
    }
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
    core.command(
        id,
        cmd,
        actor,
        ch,
        &mut |s, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap_or_else(|e| panic!("{k}: {e:?}"));
}

/// A run coordinator with an open assignment whose dispatch is in no worker list is no foreman;
/// `item end` gives the right back, the real foreman keeps it throughout.
#[test]
fn coordinator_with_open_assignment_is_no_foreman() {
    let s = Scratch::new();
    let mut core = core(&s);
    // As pernixd wires it: one set shared by `Core` and every `TermIndex`.
    let assignees = Assignees::default();
    core.set_assignees(Arc::clone(&assignees));
    let runs = [COORD, FOREMAN].map(|h| Run {
        id: format!("run_{}", &h[h.len() - 2..]).into(),
        coordinator_handle: Some(h.into()),
    });
    let mut t = TermIndex::build(&Arc::from(Vec::new()), &runs, &[]);
    t.set_assignees(assignees);
    assert!(t.is_foreman(COORD), "no assignment yet");

    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(false),
        status: Status::Planned,
        title: "t".into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
        agent: parse_agent_name("claude").ok(),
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
    let key = parse_idem_key("c").unwrap();
    let id = core
        .create(
            c,
            key,
            &Actor::Human,
            Channel::Ui,
            &mut |s, _| Arc::from(s),
            &mut Vec::new(),
        )
        .unwrap();
    let start = StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id("ctx_c0000000c001").unwrap(),
            task: parse_task_id("task_c0000000c001").unwrap(),
            worktree: "/wt".into(),
            actor: agent(COORD, false),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    };
    run(
        &mut core,
        id,
        "st",
        CommandKind::Start(start),
        &Actor::Human,
    );
    assert!(!t.is_foreman(COORD), "open assignment");
    assert!(t.is_foreman(FOREMAN), "the foreman keeps his right");

    let end = CommandKind::EndAssignment {
        reason: EndReason::Done,
        cause: None,
    };
    run(
        &mut core,
        id,
        "end",
        end,
        &Actor::Agent(agent(FOREMAN, true)),
    );
    assert!(t.is_foreman(COORD), "assignment ended");
    assert!(t.is_foreman(FOREMAN), "the foreman keeps his right");
}
