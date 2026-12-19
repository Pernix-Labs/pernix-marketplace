//! Spec DAG through `Core` over scratch git repos (spec-engine C7, D2-D5, "Leases", "Events"):
//! R3.5, R4.3, R4.4, R5.1, R5.11, R8.1, R8.3, R8.5, R8.7, R8.8, R11.1, R11.2, ruling (a).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use pernix_engine::ci::testing::Scripted;
use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    TextError, parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key, parse_task_id,
};
use pernix_model::wire::{
    CoordAction, CoordResult, DagOp, DagRecord, MaterializePlan, OrphanAction, OrphanResult,
};
use pernix_model::{
    Action, Actor, AgentActor, Channel, Command, CommandKind, Coord, CreateItem, DagCommand,
    DagRefusal, DagVerdict, DocKind, GitSha, ItemId, ItemType, MediaType, Millis, NewAttachment,
    RuleError, Status, TaskId, Via, parse_coord,
};
use pernix_store::GitEnv;
use serde_json::{Value, json};
use testutil::Scratch;

const REPO: &str = "pernix";
const AS: &str = "term_a1";
const FM: &str = "term_f1";

const TASKS: &str = "# Tasks\n\n\
- [ ] 1 First\n  - Agent: claude:opus-5.5\n  - Files: a.rs\n  Do a.\n\
- [ ] 2 Second\n  - Deps: 1\n  - Agent: claude\n  - Files: b.rs\n\
- [ ] 3 Third\n  - Deps: 1\n  - Agent: claude\n  - Verify: none\n  - Files: c.rs\n";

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
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x77][..chunk.len()]);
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
            cap: 4,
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
            github: Arc::new(Scripted::default()),
        }
    }

    fn core(&self, main: &Path) -> Core {
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: main.to_path_buf(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(self.config(&self.s.root.join("data")), &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, "alice", None).unwrap();
        }
        assert!(core.slots()[0].repo.is_some());
        core
    }

    fn advance(&self, ms: i64) {
        self.clock.0.fetch_add(ms, Ordering::Relaxed);
    }
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(format!("<p>{s}</p>"))
}

fn key(s: &str) -> pernix_model::IdemKey {
    parse_idem_key(s).unwrap()
}

fn agent_as(h: &str, foreman: bool) -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(h).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5.5").unwrap()),
        foreman,
    })
}

fn as_() -> Actor {
    agent_as(AS, false)
}

fn fm() -> Actor {
    agent_as(FM, true)
}

fn c(s: &str) -> Coord {
    parse_coord(s).unwrap()
}

fn task(n: u32) -> TaskId {
    parse_task_id(&format!("task_{n:012x}")).unwrap()
}

fn sha(n: u8) -> GitSha {
    GitSha::parse(&format!("{n:02x}").repeat(20)).unwrap()
}

fn new_item(ty: ItemType) -> CreateItem {
    CreateItem {
        priority: None,
        size: None,
        category: None,
        ty,
        needs_qa: (ty == ItemType::Task).then_some(true),
        status: Status::Draft,
        title: "Spec item".into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
        agent: None,
        model: None,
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

fn human(core: &mut Core, id: ItemId, k: &str, kind: CommandKind) -> Result<Value, CoreError> {
    run(core, id, k, kind, &Actor::Human, Channel::Ui)
}

fn run(
    core: &mut Core,
    id: ItemId,
    k: &str,
    kind: CommandKind,
    actor: &Actor,
    ch: Channel,
) -> Result<Value, CoreError> {
    let mut out = Vec::new();
    core.command(
        id,
        Command { key: key(k), kind },
        actor,
        ch,
        &mut render(),
        &mut out,
    )?;
    Ok(serde_json::from_slice(&out).unwrap())
}

fn kind(v: Value) -> CommandKind {
    serde_json::from_value(v).unwrap()
}

fn mv(to: &str) -> CommandKind {
    kind(
        json!({"kind": "move", "to": to, "reason": null, "quote": null, "supersededBy": null, "pr": null}),
    )
}

fn staged(core: &mut Core, id: ItemId, name: &str, text: &str) -> NewAttachment {
    let s = core
        .stage(id, text.as_bytes(), &MediaType::Markdown)
        .unwrap();
    NewAttachment {
        name: name.into(),
        media: MediaType::Markdown,
        size: s.size,
        hash: s.hash,
        lines: s.lines,
    }
}

fn upload(core: &mut Core, id: ItemId, k: &str, doc: DocKind, text: &str) -> Result<(), CoreError> {
    let file = staged(core, id, "doc.md", text);
    let hash = file.hash;
    human(
        core,
        id,
        &format!("{k}u"),
        CommandKind::UploadDoc {
            doc,
            file,
            cases: None,
        },
    )?;
    human(core, id, &format!("{k}s"), CommandKind::SubmitDoc { doc })?;
    let approve = CommandKind::ApproveDoc {
        doc,
        hash,
        via: Via::Ui,
        quote: None,
    };
    human(core, id, &format!("{k}a"), approve)?;
    Ok(())
}

/// A Spec item started for `AS` (Specifying).
fn specifying(core: &mut Core, k: &str) -> ItemId {
    let mut out = Vec::new();
    let id = core
        .create(
            new_item(ItemType::Spec),
            key(&format!("{k}c")),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    human(core, id, &format!("{k}m"), kind(am)).unwrap();
    human(core, id, &format!("{k}p"), mv("planned")).unwrap();
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_000000000001", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": {"handle": AS, "agent": "claude", "model": "opus-5.5", "foreman": false}}}});
    human(core, id, &format!("{k}s"), kind(start)).unwrap();
    id
}

/// Test cases of the R7.1 grammar (R3.3: a Spec's fourth doc).
const CASES: &str = "### TC1 One\nCovers: R1.1\n";

/// A Spec item In Progress with every doc approved, Tasks = `tasks`.
fn spec(core: &mut Core, k: &str, tasks: &str) -> ItemId {
    let id = specifying(core, k);
    upload(core, id, &format!("{k}r"), DocKind::Requirements, "# R\n").unwrap();
    upload(core, id, &format!("{k}d"), DocKind::Design, "# D\n").unwrap();
    upload(core, id, &format!("{k}c"), DocKind::TestCases, CASES).unwrap();
    upload(core, id, &format!("{k}t"), DocKind::Tasks, tasks).unwrap();
    human(core, id, &format!("{k}i"), mv("in-progress")).unwrap();
    id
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

fn check(
    core: &mut Core,
    id: ItemId,
    k: &str,
    op: DagOp,
    actor: &Actor,
) -> Result<Value, CoreError> {
    let mut out = Vec::new();
    core.dag_check(id, key(k), op, actor, &mut render(), &mut out)?;
    Ok(serde_json::from_slice(&out).unwrap())
}

fn record(
    core: &mut Core,
    id: ItemId,
    k: &str,
    lease: &str,
    rec: DagRecord,
    actor: &Actor,
) -> Result<Value, CoreError> {
    let mut out = Vec::new();
    core.dag_record(id, key(k), lease, rec, actor, &mut render(), &mut out)?;
    Ok(serde_json::from_slice(&out).unwrap())
}

fn plan_of(v: &Value) -> MaterializePlan {
    serde_json::from_value(v["plan"].clone()).unwrap()
}

fn mat(dry_run: bool) -> DagOp {
    DagOp::Materialize { dry_run }
}

fn impl_done(coord: &str, n: u8) -> DagOp {
    DagOp::ImplDone {
        coord: c(coord),
        sha: sha(n),
        note: None,
    }
}

fn verify_done(coord: &str, verdict: DagVerdict, requests: Option<&str>) -> DagOp {
    DagOp::VerifyDone {
        coord: c(coord),
        verdict,
        requests: requests.map(Into::into),
    }
}

/// Every plan coord created with task `base + n`, deps resolved in plan order.
fn create_all(plan: &MaterializePlan, base: u32) -> DagRecord {
    let mut made: HashMap<Coord, TaskId> = HashMap::new();
    let results = plan
        .coords
        .iter()
        .zip(base..)
        .map(|(pc, n)| {
            let t = task(n);
            let deps = pc.deps.iter().map(|d| made[d]).collect();
            made.insert(pc.coord, t);
            CoordResult {
                coord: pc.coord,
                action: CoordAction::Create,
                task: Some(t),
                deps,
                blocked: None,
            }
        })
        .collect();
    DagRecord::Materialize {
        results,
        orphans: Vec::new(),
        failed: None,
        interrupted: false,
    }
}

/// Materialize by `AS`; returns the record's `Applied` and coord -> task.
fn materialize(core: &mut Core, id: ItemId, k: &str) -> (Value, HashMap<String, String>) {
    let v = check(core, id, &format!("{k}c"), mat(false), &as_()).unwrap();
    let p = plan_of(&v);
    let lease = p.lease.clone().unwrap();
    let applied = record(
        core,
        id,
        &format!("{k}r"),
        &lease,
        create_all(&p, 1),
        &as_(),
    )
    .unwrap();
    let tasks = tasks_of(&item(core, id));
    (applied, tasks)
}

fn tasks_of(view: &Value) -> HashMap<String, String> {
    view["dag"]["coords"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["coord"].as_str().unwrap().to_owned(),
                c["task"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// Check then record a mint with `task`; returns (check step, record Applied).
fn mint(core: &mut Core, id: ItemId, k: &str, op: DagOp, t: TaskId) -> (Value, Value) {
    let step = check(core, id, &format!("{k}c"), op, &as_()).unwrap();
    let lease = step["mint"]["lease"].as_str().unwrap().to_owned();
    let rec = DagRecord::Mint { task: t };
    let applied = record(core, id, &format!("{k}r"), &lease, rec, &as_()).unwrap();
    (step, applied)
}

fn summaries(applied: &Value) -> Vec<String> {
    applied["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            assert_eq!(e["kind"], "dag", "{e}");
            e["summary"].as_str().unwrap().to_owned()
        })
        .collect()
}

fn dag_ops(view: &Value) -> usize {
    view["history"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["op"].get("dag").is_some())
        .count()
}

fn refusal<T: std::fmt::Debug>(r: Result<T, CoreError>) -> DagRefusal {
    match r {
        Err(CoreError::Rule(RuleError::Dag(d))) => *d,
        other => panic!("not a DAG refusal: {other:?}"),
    }
}

fn coord_view<'v>(view: &'v Value, coord: &str) -> &'v Value {
    view["dag"]["coords"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["coord"] == coord)
        .unwrap()
}

/// Rejects the latest round of `coord` and mints rework `n` (task `t`).
fn reject(core: &mut Core, id: ItemId, k: &str, coord: &str, t: u32) -> Value {
    let op = verify_done(coord, DagVerdict::Reject, Some("1. fix a.rs:3"));
    mint(core, id, k, op, task(t)).1
}

#[test]
fn every_change_has_history() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    let (m, _) = materialize(&mut core, id, "m");
    let (_, r) = mint(&mut core, id, "i1", impl_done("1", 1), task(50));
    let v = reject(&mut core, id, "v1", "1", 51);
    let done = check(&mut core, id, "i3", impl_done("3", 2), &as_()).unwrap();
    let applied = &done["done"]["applied"];
    let mut all = summaries(&m);
    all.extend(summaries(&r));
    all.extend(summaries(&v));
    all.extend(summaries(applied));
    assert_eq!(
        all,
        [
            "DAG materialized: 3 created, 0 replaced, 0 orphaned, 0 unchanged, 0 warning(s)",
            "1 impl done at 0101010: verify round 1 minted",
            "1 round 1 reject",
            "1 rework 1 minted",
            "3 impl done at 0202020: approved (Verify none)",
        ]
    );
    assert_eq!(dag_ops(&item(&mut core, id)), 5);
}

#[test]
fn item_view_carries_dag() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    assert!(
        item(&mut core, id).get("dag").is_none(),
        "no key before materialize"
    );
    let (_, tasks) = materialize(&mut core, id, "m");
    mint(&mut core, id, "i1", impl_done("1", 1), task(50));
    check(&mut core, id, "i3", impl_done("3", 2), &as_()).unwrap();
    let v = item(&mut core, id);
    let tasks_doc = &v["docs"][3]["current"];
    let d = &v["dag"];
    assert_eq!(d["from"], *tasks_doc);
    assert_eq!(
        (d["approved"].as_u64(), d["total"].as_u64()),
        (Some(1), Some(3))
    );
    assert_eq!(d["lost"], json!([]));
    let one = coord_view(&v, "1");
    assert_eq!(one["state"], "verifying");
    assert_eq!(one["round"], 1);
    assert_eq!(one["title"], "First");
    assert_eq!(one["task"], tasks["1"]);
    assert_eq!(coord_view(&v, "2")["state"], "awaiting-impl");
    assert_eq!(coord_view(&v, "3")["state"], "approved");
    let order: Vec<_> = d["coords"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["coord"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["1", "2", "3"], "document order");
}

#[test]
fn materialize_preconditions() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    // Status: Specifying is not In Progress.
    let sp = specifying(&mut core, "s");
    assert!(matches!(
        check(&mut core, sp, "k1", mat(false), &as_()),
        Err(CoreError::Rule(RuleError::WrongStage {
            action: Action::SpecDag,
            status: Status::Specifying
        }))
    ));
    // Type: One-Off.
    let mut out = Vec::new();
    let one = core
        .create(
            new_item(ItemType::Task),
            key("o1"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    assert!(matches!(
        check(&mut core, one, "k2", mat(false), &as_()),
        Err(CoreError::Rule(RuleError::SpecOnly { .. }))
    ));
    let id = spec(&mut core, "a", TASKS);
    // Role: AS or FM only.
    assert!(matches!(
        check(&mut core, id, "k3", mat(false), &agent_as("term_b9", false)),
        Err(CoreError::Rule(RuleError::ActorNotAllowed {
            action: Action::SpecDag,
            ..
        }))
    ));
    // Dry run: a plan, no lease; FM may plan at once.
    let v = check(&mut core, id, "k4", mat(true), &as_()).unwrap();
    let p = plan_of(&v);
    assert_eq!((p.lease.as_deref(), p.lease_until), (None, None));
    let order: Vec<&str> = p.coords.iter().map(|c| c.coord.as_str()).collect();
    assert_eq!(order, ["1", "2", "3"]);
    assert!(
        p.coords[0].spec.contains("- [ ] 1 First"),
        "{}",
        p.coords[0].spec
    );
    assert_eq!(p.coords[1].deps.as_ref(), [c("1")]);
    let fm_plan = plan_of(&check(&mut core, id, "k5", mat(false), &fm()).unwrap());
    assert!(fm_plan.lease.is_some() && fm_plan.lease_until.is_some());
    // Lease = (1 + 2 * 3 coords + 0 orphans) * 30 s + 30 s.
    let until = fm_plan.lease_until.unwrap().0 - env.clock.now().0;
    assert_eq!(until, (1 + 2 * 3) * 30_000 + 30_000);
    // Tasks invalid against the matrix (agent hint grammar): no lease, nothing changes.
    let bad = TASKS.replace("claude:opus-5.5", "claude:opus-5.5:high:extra");
    let b = spec(&mut core, "b", &bad);
    let before = item(&mut core, b)["history"].as_array().unwrap().len();
    match refusal(check(&mut core, b, "k6", mat(false), &as_())) {
        DagRefusal::TasksInvalid { errors, first } => {
            assert!(errors >= 1 && !first.is_empty(), "{first:?}");
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(
        item(&mut core, b)["history"].as_array().unwrap().len(),
        before
    );
    check(&mut core, b, "k7", mat(true), &fm()).unwrap_err();
    // Tasks not approved: a new upload resets the approval.
    let file = staged(&mut core, id, "t2.md", TASKS);
    human(
        &mut core,
        id,
        "nt",
        CommandKind::UploadDoc {
            doc: DocKind::Tasks,
            file,
            cases: None,
        },
    )
    .unwrap();
    core.dag_abort(
        id,
        pernix_engine::lease::LeaseRef::Holder(&parse_handle(FM).unwrap()),
    );
    assert!(matches!(
        check(&mut core, id, "k8", mat(false), &as_()),
        Err(CoreError::Rule(RuleError::DocNotApproved {
            doc: DocKind::Tasks
        }))
    ));
}

#[test]
fn materialize_history_counts() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    let (m, tasks) = materialize(&mut core, id, "m");
    assert_eq!(summaries(&m).len(), 1, "one event per materialize (R5.11)");
    let ev = item(&mut core, id)["history"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find_map(|h| h["op"].get("dag").cloned())
        .unwrap();
    assert_eq!(
        ev["materialized"],
        json!({"from": item(&mut core, id)["docs"][3]["current"], "created": 3, "replaced": 0,
               "orphaned": 0, "unchanged": 0, "warned": 0})
    );
    // An unchanged rerun writes nothing.
    let p = plan_of(&check(&mut core, id, "u1", mat(false), &as_()).unwrap());
    assert!(p.coords.iter().all(|c| c.prev.is_some()));
    let t = |s: &str| parse_task_id(&tasks[s]).unwrap();
    let unchanged = |coord: &str, deps: Vec<TaskId>| CoordResult {
        coord: c(coord),
        action: CoordAction::Unchanged,
        task: None,
        deps: deps.into(),
        blocked: None,
    };
    // Wrong deps: the daemon's hash differs, `bad-request` field `plan`.
    let lie = DagRecord::Materialize {
        results: vec![unchanged("1", vec![]), unchanged("2", vec![task(99)])],
        orphans: Vec::new(),
        failed: None,
        interrupted: false,
    };
    let lease = p.lease.unwrap();
    assert!(matches!(
        record(&mut core, id, "u2", &lease, lie, &as_()),
        Err(CoreError::BadRequest("plan"))
    ));
    let p = plan_of(&check(&mut core, id, "u3", mat(false), &as_()).unwrap());
    let same = DagRecord::Materialize {
        results: vec![
            unchanged("1", vec![]),
            unchanged("2", vec![t("1")]),
            unchanged("3", vec![t("1")]),
        ],
        orphans: Vec::new(),
        failed: None,
        interrupted: false,
    };
    let before = dag_ops(&item(&mut core, id));
    let a = record(
        &mut core,
        id,
        "u4",
        p.lease.as_deref().unwrap(),
        same,
        &as_(),
    )
    .unwrap();
    assert!(summaries(&a).is_empty());
    assert_eq!(dag_ops(&item(&mut core, id)), before);
    // A partial run (interrupted after coord 1) keeps the rest as it was.
    let p = plan_of(&check(&mut core, id, "u5", mat(false), &as_()).unwrap());
    let part = DagRecord::Materialize {
        results: vec![unchanged("1", vec![])],
        orphans: Vec::new(),
        failed: None,
        interrupted: true,
    };
    let a = record(
        &mut core,
        id,
        "u6",
        p.lease.as_deref().unwrap(),
        part,
        &as_(),
    )
    .unwrap();
    assert!(summaries(&a).is_empty());
    assert_eq!(tasks_of(&item(&mut core, id)), tasks);
}

#[test]
fn impl_done_mints_verify_or_approves() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    materialize(&mut core, id, "m");
    let (step, applied) = mint(&mut core, id, "i1", impl_done("1", 1), task(50));
    let m = &step["mint"];
    assert_eq!(
        (m["kind"].as_str(), m["coord"].as_str(), m["round"].as_u64()),
        (Some("verify"), Some("1"), Some(1))
    );
    let spec = m["spec"].as_str().unwrap();
    assert!(
        spec.starts_with("ROLE: verifier. Task 1 of Pernix item"),
        "{spec}"
    );
    assert!(spec.contains(&format!("git show {}", sha(1))), "{spec}");
    assert_eq!(m["pick"]["agent"], "claude");
    assert_eq!(m["pick"]["model"], "opus-5.5");
    assert_eq!(summaries(&applied).len(), 1);
    // Same sha again: replay, no new task, no event.
    let r = check(&mut core, id, "i1b", impl_done("1", 1), &as_()).unwrap();
    assert_eq!(
        r["done"]["outcome"],
        json!({"replay-verify": {"task": task(50)}})
    );
    assert_eq!(r["done"]["applied"]["events"], json!([]));
    // `Verify: none`: approved in the check, no Orca call, no lease.
    let r = check(&mut core, id, "i3", impl_done("3", 2), &as_()).unwrap();
    assert_eq!(r["done"]["outcome"], "approved");
    assert_eq!(coord_view(&item(&mut core, id), "3")["state"], "approved");
    let r = check(&mut core, id, "i3b", impl_done("3", 2), &as_()).unwrap();
    assert_eq!(r["done"]["outcome"], "approved");
    assert_eq!(r["done"]["applied"]["events"], json!([]));
    // The verify spec route renders the same text; `Verify: none` has none.
    let s = core.dag_spec(id, c("1"), Some((&sha(1), None))).unwrap();
    assert_eq!(s, spec);
    assert!(
        core.dag_spec(id, c("1"), None)
            .unwrap()
            .contains("- [ ] 1 First")
    );
    assert_eq!(
        refusal(core.dag_spec(id, c("3"), Some((&sha(2), None)))),
        DagRefusal::VerifyNone { coord: c("3") }
    );
}

#[test]
fn verify_done_approve_reject_replay() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    materialize(&mut core, id, "m");
    mint(&mut core, id, "i1", impl_done("1", 1), task(50));
    let op = verify_done("1", DagVerdict::Reject, Some("1. fix a.rs:3"));
    let (step, applied) = mint(&mut core, id, "v1", op, task(51));
    let m = &step["mint"];
    assert_eq!(
        (m["kind"].as_str(), m["round"].as_u64()),
        (Some("rework"), Some(1))
    );
    assert!(m["spec"].as_str().unwrap().contains("REWORK 1"), "{m}");
    assert!(m["spec"].as_str().unwrap().contains("1. fix a.rs:3"));
    assert_eq!(
        summaries(&applied),
        ["1 round 1 reject", "1 rework 1 minted"]
    );
    // Repeat on the judged round: nothing changes (R8.3).
    let op = verify_done("1", DagVerdict::Reject, Some("again"));
    let r = check(&mut core, id, "v1b", op, &as_()).unwrap();
    assert_eq!(
        r["done"]["outcome"],
        json!({"replay-verdict": {"verdict": "reject"}})
    );
    let op = verify_done("1", DagVerdict::Approve, None);
    let r = check(&mut core, id, "v1c", op, &as_()).unwrap();
    assert_eq!(
        r["done"]["outcome"],
        json!({"replay-verdict": {"verdict": "reject"}})
    );
    let v = item(&mut core, id);
    let one = coord_view(&v, "1");
    assert_eq!(
        (one["rework"].as_u64(), one["reworkTask"].as_str()),
        (Some(1), Some(task(51).as_str()))
    );
    assert_eq!(one["state"], "awaiting-impl");
    // Next round approved.
    mint(&mut core, id, "i2", impl_done("1", 3), task(52));
    let r = check(
        &mut core,
        id,
        "v2",
        verify_done("1", DagVerdict::Approve, None),
        &as_(),
    )
    .unwrap();
    assert_eq!(r["done"]["outcome"], "approved");
    assert_eq!(summaries(&r["done"]["applied"]), ["1 round 2 approve"]);
    let r = check(
        &mut core,
        id,
        "v2b",
        verify_done("1", DagVerdict::Approve, None),
        &as_(),
    )
    .unwrap();
    assert_eq!(
        r["done"]["outcome"],
        json!({"replay-verdict": {"verdict": "approve"}})
    );
    assert_eq!(coord_view(&item(&mut core, id), "1")["state"], "approved");
}

#[test]
fn third_reject_escalates() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    materialize(&mut core, id, "m");
    for n in 1..=2u8 {
        mint(
            &mut core,
            id,
            &format!("i{n}"),
            impl_done("1", n),
            task(50 + u32::from(n)),
        );
        reject(&mut core, id, &format!("v{n}"), "1", 60 + u32::from(n));
    }
    mint(&mut core, id, "i3", impl_done("1", 3), task(53));
    let op = verify_done("1", DagVerdict::Reject, Some("still wrong"));
    let r = check(&mut core, id, "v3", op, &as_()).unwrap();
    assert_eq!(r["done"]["outcome"], json!({"escalated": {"rejects": 3}}));
    let s = summaries(&r["done"]["applied"]);
    assert_eq!(s[0], "1 round 3 reject");
    assert_eq!(
        s[1],
        format!(
            "1 escalated after 3 rejects | decide: pernix spec event {id} override --coord 1 --reason \"<text>\""
        )
    );
    let v = item(&mut core, id);
    assert_eq!(coord_view(&v, "1")["state"], "escalated");
    assert!(coord_view(&v, "1")["escalatedAt"].is_number());
    assert!(v["flags"].to_string().contains("dag-cap"), "{}", v["flags"]);
}

#[test]
fn event_refusals() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    assert_eq!(
        refusal(check(&mut core, id, "e0", impl_done("1", 1), &as_())),
        DagRefusal::NotMaterialized
    );
    assert_eq!(
        refusal(core.dag_spec(id, c("1"), None)),
        DagRefusal::NotMaterialized
    );
    materialize(&mut core, id, "m");
    assert_eq!(
        refusal(check(&mut core, id, "e1", impl_done("9", 1), &as_())),
        DagRefusal::UnknownCoord { coord: c("9") }
    );
    assert_eq!(
        refusal(core.dag_spec(id, c("9"), None)),
        DagRefusal::UnknownCoord { coord: c("9") }
    );
    assert_eq!(
        refusal(check(
            &mut core,
            id,
            "e2",
            verify_done("2", DagVerdict::Approve, None),
            &as_()
        )),
        DagRefusal::NoRound { coord: c("2") }
    );
    mint(&mut core, id, "i1", impl_done("1", 1), task(50));
    for req in [None, Some("  \n")] {
        assert_eq!(
            refusal(check(
                &mut core,
                id,
                "e3",
                verify_done("1", DagVerdict::Reject, req),
                &as_()
            )),
            DagRefusal::RequestsMissing
        );
    }
    check(&mut core, id, "i3", impl_done("3", 2), &as_()).unwrap();
    assert_eq!(
        refusal(check(
            &mut core,
            id,
            "e4",
            verify_done("3", DagVerdict::Approve, None),
            &as_()
        )),
        DagRefusal::VerifyNone { coord: c("3") }
    );
    reject(&mut core, id, "v1", "1", 51);
    mint(&mut core, id, "i2", impl_done("1", 2), task(52));
    reject(&mut core, id, "v2", "1", 53);
    mint(&mut core, id, "i4", impl_done("1", 4), task(54));
    let op = verify_done("1", DagVerdict::Reject, Some("no"));
    check(&mut core, id, "v3", op, &as_()).unwrap();
    assert_eq!(
        refusal(check(&mut core, id, "e5", impl_done("1", 5), &as_())),
        DagRefusal::CoordEscalated { coord: c("1") }
    );
    // Plain `/commands` carry only override (D7).
    let round = CommandKind::Dag(Box::new(DagCommand::Round {
        coord: c("2"),
        sha: sha(9),
        verify_task: Some(task(9)),
    }));
    assert!(matches!(
        run(&mut core, id, "e6", round, &as_(), Channel::CliTerminal),
        Err(CoreError::BadRequest("dag"))
    ));
}

#[test]
fn event_actor_and_status() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    materialize(&mut core, id, "m");
    assert!(matches!(
        check(
            &mut core,
            id,
            "e1",
            impl_done("1", 1),
            &agent_as("term_b9", false)
        ),
        Err(CoreError::Rule(RuleError::ActorNotAllowed {
            action: Action::SpecDag,
            ..
        }))
    ));
    // A human (H holds FM) runs no check: the CLI records under a verified terminal.
    assert!(matches!(
        check(&mut core, id, "e1h", impl_done("1", 1), &Actor::Human),
        Err(CoreError::BadRequest("actor"))
    ));
    // The foreman may run events too.
    let step = check(&mut core, id, "f1", impl_done("1", 1), &fm()).unwrap();
    let lease = step["mint"]["lease"].as_str().unwrap().to_owned();
    record(
        &mut core,
        id,
        "f2",
        &lease,
        DagRecord::Mint { task: task(50) },
        &fm(),
    )
    .unwrap();
    // Not In Progress: Specifying refuses with the item status.
    let sp = specifying(&mut core, "s");
    assert!(matches!(
        check(&mut core, sp, "e2", impl_done("1", 1), &as_()),
        Err(CoreError::Rule(RuleError::WrongStage {
            status: Status::Specifying,
            ..
        }))
    ));
}

fn override_cmd(coord: &str, reason: &str) -> CommandKind {
    CommandKind::Dag(Box::new(DagCommand::Override {
        coord: c(coord),
        reason: reason.into(),
    }))
}

/// Coord 1 escalated after three rejects.
fn escalated(core: &mut Core) -> ItemId {
    let id = spec(core, "a", TASKS);
    materialize(core, id, "m");
    for n in 1..=2u8 {
        mint(
            core,
            id,
            &format!("i{n}"),
            impl_done("1", n),
            task(50 + u32::from(n)),
        );
        reject(core, id, &format!("v{n}"), "1", 60 + u32::from(n));
    }
    mint(core, id, "i3", impl_done("1", 3), task(53));
    let op = verify_done("1", DagVerdict::Reject, Some("still wrong"));
    check(core, id, "v3", op, &as_()).unwrap();
    id
}

#[test]
fn override_grants_one_round() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = escalated(&mut core);
    assert!(matches!(
        run(
            &mut core,
            id,
            "o0",
            override_cmd("1", "ok"),
            &as_(),
            Channel::CliTerminal
        ),
        Err(CoreError::Rule(RuleError::ActorNotAllowed {
            action: Action::SpecDagOverride,
            ..
        }))
    ));
    let a = run(
        &mut core,
        id,
        "o1",
        override_cmd("1", "worth one more"),
        &fm(),
        Channel::CliTerminal,
    )
    .unwrap();
    assert_eq!(
        summaries(&a),
        ["1 override: one more round (worth one more)"]
    );
    assert_eq!(
        coord_view(&item(&mut core, id), "1")["state"],
        "awaiting-impl"
    );
    // C resends the reject of the escalating round: the granted rework is minted (DQ4).
    let applied = reject(&mut core, id, "v3b", "1", 70);
    assert_eq!(summaries(&applied), ["1 rework 3 minted"]);
    let one = coord_view(&item(&mut core, id), "1").clone();
    assert_eq!(
        (one["rework"].as_u64(), one["reworkTask"].as_str()),
        (Some(3), Some(task(70).as_str()))
    );
    // H may override too (UI).
    mint(&mut core, id, "i4", impl_done("1", 4), task(71));
    let op = verify_done("1", DagVerdict::Reject, Some("no"));
    let r = check(&mut core, id, "v4", op, &as_()).unwrap();
    assert_eq!(r["done"]["outcome"], json!({"escalated": {"rejects": 4}}));
    run(
        &mut core,
        id,
        "o2",
        override_cmd("1", "last one"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
}

#[test]
fn override_idempotent() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = escalated(&mut core);
    // Without a grant a repeat reject changes nothing.
    let before = dag_ops(&item(&mut core, id));
    let op = verify_done("1", DagVerdict::Reject, Some("still"));
    assert_eq!(
        refusal(check(&mut core, id, "v3c", op, &as_())),
        DagRefusal::CoordEscalated { coord: c("1") }
    );
    assert_eq!(dag_ops(&item(&mut core, id)), before);
    let a = run(
        &mut core,
        id,
        "o1",
        override_cmd("1", "go"),
        &fm(),
        Channel::CliTerminal,
    )
    .unwrap();
    assert_eq!(a["replayed"], false);
    let a = run(
        &mut core,
        id,
        "o1",
        override_cmd("1", "go"),
        &fm(),
        Channel::CliTerminal,
    )
    .unwrap();
    assert_eq!(a["replayed"], true);
    assert_eq!(dag_ops(&item(&mut core, id)), before + 1);
    assert_eq!(
        refusal(run(
            &mut core,
            id,
            "o2",
            override_cmd("1", "go"),
            &fm(),
            Channel::CliTerminal
        )),
        DagRefusal::NotEscalated { coord: c("1") }
    );
    // One grant = one rework: a second resend after the mint replays.
    reject(&mut core, id, "v3b", "1", 70);
    let op = verify_done("1", DagVerdict::Reject, Some("again"));
    let r = check(&mut core, id, "v3d", op, &as_()).unwrap();
    assert_eq!(
        r["done"]["outcome"],
        json!({"replay-verdict": {"verdict": "reject"}})
    );
}

#[test]
fn submit_and_approve_check_tasks() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = specifying(&mut core, "a");
    upload(&mut core, id, "r", DocKind::Requirements, "# R\n").unwrap();
    upload(&mut core, id, "d", DocKind::Design, "# D\n").unwrap();
    // R4-2: tasks wait for the approved test cases on a Spec with QA.
    upload(&mut core, id, "c", DocKind::TestCases, CASES).unwrap();
    let cycle = "- [ ] 1 A\n  - Deps: 2\n- [ ] 2 B\n  - Deps: 1\n";
    let file = staged(&mut core, id, "tasks.md", cycle);
    let hash = file.hash;
    human(
        &mut core,
        id,
        "u1",
        CommandKind::UploadDoc {
            doc: DocKind::Tasks,
            file,
            cases: None,
        },
    )
    .unwrap();
    let before = item(&mut core, id)["history"].as_array().unwrap().len();
    let submit = CommandKind::SubmitDoc {
        doc: DocKind::Tasks,
    };
    match refusal(human(&mut core, id, "s1", submit)) {
        DagRefusal::TasksInvalid { errors, first } => {
            assert!(errors >= 1);
            assert!(
                first.iter().any(|i| i.message.contains("ycle")),
                "{first:?}"
            );
        }
        r => panic!("{r:?}"),
    }
    let approve = CommandKind::ApproveDoc {
        doc: DocKind::Tasks,
        hash,
        via: Via::Ui,
        quote: None,
    };
    assert!(matches!(
        refusal(human(&mut core, id, "a1", approve)),
        DagRefusal::TasksInvalid { .. }
    ));
    assert_eq!(
        item(&mut core, id)["history"].as_array().unwrap().len(),
        before
    );
    // A valid plan (warnings allowed) passes.
    upload(&mut core, id, "t", DocKind::Tasks, TASKS).unwrap();
}

#[test]
fn dag_lease_busy_restart_pending_expiry() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = escalated(&mut core);
    let in_progress = core.in_progress();
    let p = plan_of(&check(&mut core, id, "k1", mat(false), &as_()).unwrap());
    let until = p.lease_until.unwrap();
    assert_eq!(core.in_progress(), in_progress, "DAG lease never counts");
    for (k, op) in [("k2", mat(false)), ("k3", impl_done("2", 1))] {
        assert_eq!(
            refusal(check(&mut core, id, k, op, &fm())),
            DagRefusal::Busy { until }
        );
    }
    assert_eq!(
        refusal(run(
            &mut core,
            id,
            "o1",
            override_cmd("1", "x"),
            &Actor::Human,
            Channel::Ui
        )),
        DagRefusal::Busy { until }
    );
    // A dry run takes no lease: the holder may run one.
    check(&mut core, id, "k4", mat(true), &as_()).unwrap();
    // Expiry is lazy: at `until` the lease is gone.
    env.advance(until.0 - env.clock.now().0);
    check(&mut core, id, "k5", mat(true), &fm()).unwrap();
    assert_eq!(
        refusal(record(
            &mut core,
            id,
            "k6",
            p.lease.as_deref().unwrap(),
            create_all(&p, 80),
            &as_()
        )),
        DagRefusal::LeaseLost
    );
    // A live start lease (restart in flight) refuses every DAG check.
    core.lease_take(id, &parse_handle("term_c1").unwrap())
        .unwrap();
    assert_eq!(
        refusal(check(&mut core, id, "k7", mat(true), &as_())),
        DagRefusal::RestartPending
    );
}

#[test]
fn record_replay_without_lease() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    let p = plan_of(&check(&mut core, id, "m1", mat(false), &as_()).unwrap());
    let lease = p.lease.clone().unwrap();
    let first = record(&mut core, id, "m2", &lease, create_all(&p, 1), &as_()).unwrap();
    assert_eq!(first["replayed"], false);
    // Transport retry after commit: lease released, same key replays.
    let again = record(&mut core, id, "m2", &lease, create_all(&p, 1), &as_()).unwrap();
    assert_eq!(again["replayed"], true);
    let ids = |v: &Value| -> Vec<Value> {
        v["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].clone())
            .collect()
    };
    assert_eq!(ids(&again), ids(&first));
    // Another key without a live lease: refused.
    assert_eq!(
        refusal(record(
            &mut core,
            id,
            "m3",
            &lease,
            create_all(&p, 1),
            &as_()
        )),
        DagRefusal::LeaseLost
    );
    // Same for a mint.
    let step = check(&mut core, id, "i1", impl_done("1", 1), &as_()).unwrap();
    let lease = step["mint"]["lease"].as_str().unwrap().to_owned();
    record(
        &mut core,
        id,
        "i2",
        &lease,
        DagRecord::Mint { task: task(50) },
        &as_(),
    )
    .unwrap();
    let r = record(
        &mut core,
        id,
        "i2",
        &lease,
        DagRecord::Mint { task: task(50) },
        &as_(),
    )
    .unwrap();
    assert_eq!(r["replayed"], true);
    assert_eq!(dag_ops(&item(&mut core, id)), 2);
}

#[test]
fn lww_lost_tasks_surface_as_drift() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    let (_, tasks) = materialize(&mut core, id, "m");
    // A losing machine's `state.json` named task 0xf1 for coord 2 (LWW loss, ruling a).
    let dir = core.item_path(id).unwrap();
    let state = std::fs::read_to_string(dir.join("state.json")).unwrap();
    let lost = task(0xf1);
    let loser = state.replace(&tasks["2"], lost.as_str());
    assert_ne!(loser, state);
    let repo = core.slots()[0].path.clone();
    drop(core);
    {
        let mut r = open_repo(&env, &repo);
        let mut it = r.load(id).unwrap();
        let loss = pernix_model::LwwLoss {
            won_at: Millis(2),
            lost_at: Millis(1),
            item_md: "".into(),
            state: loser.into(),
            fields: None,
            won_on: None,
            lost_on: None,
        };
        it.history.append(
            env.clock.now(),
            pernix_model::ActorRef::System,
            Channel::System,
            key("lww1"),
            0,
            pernix_model::Op::Lww(Box::new(loss)),
        );
        r.save(&it, env.clock.now()).unwrap();
    }
    let mut core = env.core(&main);
    let v = item(&mut core, id);
    assert_eq!(v["dag"]["lost"], json!([{"coord": "2", "task": lost}]));
    // Materialize offers it as an orphan; blocking it records it under its coord.
    let p = plan_of(&check(&mut core, id, "d1", mat(false), &as_()).unwrap());
    assert_eq!(p.orphans, [(c("2"), lost)]);
    let t = |s: &str| parse_task_id(&tasks[s]).unwrap();
    let un = |coord: &str, deps: Vec<TaskId>| CoordResult {
        coord: c(coord),
        action: CoordAction::Unchanged,
        task: None,
        deps: deps.into(),
        blocked: None,
    };
    let rec = DagRecord::Materialize {
        results: vec![
            un("1", vec![]),
            un("2", vec![t("1")]),
            un("3", vec![t("1")]),
        ],
        orphans: vec![OrphanResult {
            coord: c("2"),
            task: lost,
            action: OrphanAction::Block,
        }],
        failed: None,
        interrupted: false,
    };
    let a = record(
        &mut core,
        id,
        "d2",
        p.lease.as_deref().unwrap(),
        rec,
        &as_(),
    )
    .unwrap();
    assert_eq!(
        summaries(&a),
        ["DAG materialized: 0 created, 0 replaced, 1 orphaned, 3 unchanged, 0 warning(s)"]
    );
    assert_eq!(item(&mut core, id)["dag"]["lost"], json!([]));
}

fn open_repo(env: &Env, main: &Path) -> pernix_store::Repo {
    struct Push;
    impl pernix_store::PushPolicy for Push {
        fn allows(&self, _r: &pernix_store::RemoteInfo<'_>) -> bool {
            false
        }
    }
    let (clear, set) = env.s.env();
    let o = pernix_store::RepoOpts {
        path: main,
        login: Some("alice"),
        own_logins: &[],
        policy: &Push,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    pernix_store::Repo::open(&o, env.clock.now()).unwrap().0
}

/// F1: a task title over 120 chars or empty materializes, records, and the item still loads.
/// The record clips (or takes the coord); the rendered spec keeps the full title.
#[test]
fn long_and_empty_titles_keep_item_loadable() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let long = "é".repeat(125);
    let tasks = format!(
        "# Tasks\n\n- [ ] 1 {long}\n  - Agent: claude\n  - Files: a.rs\n\
         - [ ] 2\n  - Agent: claude\n  - Files: b.rs\n"
    );
    let id = spec(&mut core, "a", &tasks);
    materialize(&mut core, id, "m");
    let v = item(&mut core, id);
    let clipped: String = long.chars().take(120).collect();
    assert_eq!(coord_view(&v, "1")["title"], clipped.as_str());
    assert_eq!(coord_view(&v, "2")["title"], "2");
    assert!(core.dag_spec(id, c("1"), None).unwrap().contains(&long));
}

/// F2: one caller's second minting check while its own DAG lease is live is refused `Busy`,
/// for impl-done on another coord and for materialize; released by the record.
#[test]
fn same_holder_second_check_busy() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    materialize(&mut core, id, "m");
    let busy = |r: Result<Value, CoreError>| matches!(refusal(r), DagRefusal::Busy { .. });
    let s1 = check(&mut core, id, "i1", impl_done("1", 1), &as_()).unwrap();
    let lease = s1["mint"]["lease"].as_str().unwrap().to_owned();
    assert!(busy(check(&mut core, id, "i2", impl_done("2", 2), &as_())));
    assert!(busy(check(&mut core, id, "m2", mat(false), &as_())));
    let rec = DagRecord::Mint { task: task(50) };
    record(&mut core, id, "i1r", &lease, rec, &as_()).unwrap();
    let p = plan_of(&check(&mut core, id, "m3", mat(false), &as_()).unwrap());
    assert!(busy(check(&mut core, id, "m4", mat(false), &as_())));
    assert!(busy(check(&mut core, id, "i3", impl_done("2", 2), &as_())));
    core.dag_abort(
        id,
        pernix_engine::lease::LeaseRef::Token(p.lease.as_deref().unwrap()),
    );
    check(&mut core, id, "i4", impl_done("2", 2), &as_()).unwrap();
}

/// F5: the daemon refuses verify-done requests or an impl-done note over 16 KiB; nothing
/// changes and no lease is taken.
#[test]
fn event_text_over_cap_refused() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let id = spec(&mut core, "a", TASKS);
    materialize(&mut core, id, "m");
    mint(&mut core, id, "i1", impl_done("1", 1), task(50));
    let before = item(&mut core, id);
    let big = "x".repeat((16 << 10) + 1);
    let too_long = |r: Result<Value, CoreError>| {
        matches!(
            r,
            Err(CoreError::Rule(RuleError::Text(TextError::TooLong { .. })))
        )
    };
    let op = verify_done("1", DagVerdict::Reject, Some(&big));
    assert!(too_long(check(&mut core, id, "v1", op, &as_())));
    let op = DagOp::ImplDone {
        coord: c("2"),
        sha: sha(2),
        note: Some(big.as_str().into()),
    };
    assert!(too_long(check(&mut core, id, "i2", op, &as_())));
    let after = item(&mut core, id);
    assert_eq!(after["history"], before["history"]);
    assert_eq!(after["dag"], before["dag"]);
    check(&mut core, id, "m2", mat(false), &fm()).unwrap();
}

/// R7.5: the approved Tasks' `## All tasks` section is folded into every task spec.
#[test]
fn all_tasks_folded() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main);
    let fold = "\nALL TASKS (spec-wide, binding):\n- Gate: `cargo test` green.\n";
    let id = spec(
        &mut core,
        "a",
        &format!("## All tasks\n- Gate: `cargo test` green.\n\n{TASKS}"),
    );
    let plan = plan_of(&check(&mut core, id, "p", mat(true), &as_()).unwrap());
    assert_eq!(plan.coords.len(), 3);
    for pc in plan.coords.iter() {
        assert!(pc.spec.contains(fold), "{}", pc.spec);
    }
    materialize(&mut core, id, "m");
    let imp = core.dag_spec(id, c("1"), None).unwrap();
    assert!(imp.contains(&format!("  Do a.\n{fold}")), "{imp}");
    let ver = core.dag_spec(id, c("1"), Some((&sha(1), None))).unwrap();
    assert!(ver.ends_with(&format!("  Do a.\n{fold}")), "{ver}");
}
