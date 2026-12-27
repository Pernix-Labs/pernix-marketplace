//! CI recorder through `Core` with the `Scripted` port and a test clock: eligibility (R1),
//! recording (R3.1, R3.3, D5), write-volume bound (A1), billing, idle (R4.1), clock (R4.7),
//! failures (R5.5, R5.6).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

use pernix_engine::board::IndexBoard;
use pernix_engine::ci::testing::Scripted;
use pernix_engine::ci::{Fail, GitHub};
use pernix_engine::core::RepoState;
use pernix_engine::events::Since;
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{parse_idem_key, parse_repo_key};
use pernix_model::{
    Actor, ActorRef, AgentActor, Channel, Ci, Command, CreateItem, FlagKind, FlagReason, Item,
    ItemId, ItemType, Millis, PreFailure, RedCause, Status,
};
use pernix_model::{history::Op, text};
use pernix_store::GitEnv;
use serde_json::{Value, json};
use testutil::Scratch;

const REPO: &str = "pernix";
const SEC: i64 = 1_000;
const MIN: i64 = 60 * SEC;
/// Head of the committed `fixtures/gh` responses.
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HEAD_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const AGENT: &str = "term_a1";

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        0
    }
}

/// Counter bytes: unique item ids and keys, deterministic jitter.
#[derive(Default)]
struct SeqEntropy(AtomicU64);
impl Entropy for SeqEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x77][..chunk.len()]);
        }
    }
}

struct World {
    s: Scratch,
    clock: Arc<TestClock>,
    gh: Arc<Scripted>,
}

impl World {
    fn new() -> World {
        World {
            s: Scratch::new(),
            clock: Arc::new(TestClock(AtomicI64::new(1_000_000))),
            gh: Arc::new(Scripted::default()),
        }
    }

    fn now(&self) -> Millis {
        self.clock.now()
    }

    fn set(&self, t: Millis) {
        self.clock.0.store(t.0, Ordering::Relaxed);
    }

    fn advance(&self, ms: i64) -> Millis {
        Millis(self.clock.0.fetch_add(ms, Ordering::Relaxed) + ms)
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
            entropy: Arc::new(SeqEntropy::default()) as Arc<dyn Entropy>,
            github: Arc::clone(&self.gh) as Arc<dyn GitHub>,
        }
    }

    /// Core over `main` with Orca remote `remote`, data dir `<root>/<data>`, bound to `alpha`.
    fn open(&self, main: &Path, remote: Option<&str>, data: &str) -> Core {
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: main.to_path_buf(),
            folder: false,
            remote: remote.map(Into::into),
        };
        let mut core = Core::open(self.config(&self.s.root.join(data)), &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, "alpha", None).unwrap();
        }
        assert!(core.slots()[0].repo.is_some());
        core
    }

    /// One item in Draft over a repo with Orca remote `remote`.
    fn item(&self, remote: Option<&str>) -> (Core, ItemId) {
        let mut core = self.open(&self.s.repo("r"), remote, "data");
        let id = create(&mut core, "c1");
        (core, id)
    }

    /// `item` taken to PR #7 at `HEAD` through real commands (start -> push -> PR).
    fn pr(&self, remote: Option<&str>) -> (Core, ItemId) {
        let (mut core, id) = self.item(remote);
        for (n, step) in to_pr().into_iter().enumerate() {
            step.run(&mut core, id, n);
        }
        (core, id)
    }

    /// Runs the round due at `ci_due` (clock moved there) with `reply`; returns its time.
    fn poll(&self, core: &mut Core, reply: Result<Vec<u8>, Fail>) -> Millis {
        let due = core.ci_due().expect("a round is due");
        self.set(Millis(due.0.max(self.now().0)));
        let now = self.now();
        let job = core.ci_job(now).expect("ci job");
        self.gh.push("alpha", reply);
        core.fold_ci(job.run(&AtomicBool::new(false)), now);
        now
    }
}

/// A Draft Task in slot 0 of `core`, created with key `k`; QA skipped by declaration (R4.4).
fn create(core: &mut Core, k: &str) -> ItemId {
    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(false),
        status: Status::Draft,
        title: "CI".into(),
        description: "Body".into(),
        project: text::parse_project_key("proj").unwrap(),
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
    };
    core.create(
        c,
        key(k),
        &Actor::Human,
        Channel::Ui,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap()
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn key(s: &str) -> pernix_model::IdemKey {
    parse_idem_key(s).unwrap()
}

struct Step {
    by_agent: bool,
    kind: Value,
}

impl Step {
    fn run(self, core: &mut Core, id: ItemId, n: usize) {
        let (who, ch) = if self.by_agent {
            (
                Actor::Agent(AgentActor {
                    handle: text::parse_handle(AGENT).unwrap(),
                    agent: text::parse_agent_name("claude").unwrap(),
                    model: Some(text::parse_model_name("opus-5").unwrap()),
                    foreman: false,
                }),
                Channel::CliTerminal,
            )
        } else {
            (Actor::Human, Channel::Ui)
        };
        let cmd = Command {
            key: key(&format!("p{n}-{}", core.log().boot())),
            kind: serde_json::from_value(self.kind).unwrap(),
        };
        let mut out = Vec::new();
        core.command(id, cmd, &who, ch, &mut render(), &mut out)
            .unwrap_or_else(|e| panic!("step {n}: {e:?}"));
    }
}

fn human(kind: Value) -> Step {
    Step {
        by_agent: false,
        kind,
    }
}

fn agent(kind: Value) -> Step {
    Step {
        by_agent: true,
        kind,
    }
}

fn mv(to: &str, pr: Option<u32>) -> Value {
    json!({"kind": "move", "to": to, "reason": null, "quote": null, "supersededBy": null, "pr": pr})
}

fn push(sha: &str) -> Step {
    agent(json!({"kind": "record-push", "sha": sha}))
}

fn to_pr() -> Vec<Step> {
    vec![
        human(json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"})),
        human(json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"})),
        human(mv("planned", None)),
        human(
            json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
            "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
            "actor": {"handle": AGENT, "agent": "claude", "model": "opus-5", "foreman": false}}}}),
        ),
        agent(json!({"kind": "record-branch", "branch": "feat/ci"})),
        push(HEAD),
        agent(mv("pr", Some(7))),
    ]
}

fn load(core: &Core, id: ItemId) -> Item {
    let dir = core.item_path(id).unwrap();
    pernix_store::testing::load_dir(&dir, &mut Vec::new())
        .unwrap()
        .0
}

fn pr_ci_lines(core: &Core, id: ItemId) -> usize {
    load(core, id)
        .history
        .as_slice()
        .iter()
        .filter(|e| matches!(e.op, Op::PrCi { .. }))
        .count()
}

fn log_len(core: &Core) -> usize {
    match core.log().since(core.log().boot(), 0) {
        Since::Replay(it) => it.count(),
        Since::Resync => 0,
    }
}

fn fixture(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/gh/{name}.json"));
    std::fs::read(p).unwrap()
}

/// One required check run as GitHub reports it.
type Job<'a> = (&'a str, &'a str, Option<&'a str>);

/// Open PR #7 at `head` with `jobs` (`name`, `status`, `conclusion`), all `isRequired`.
fn body(head: &str, jobs: &[Job<'_>]) -> Vec<u8> {
    let nodes: Vec<Value> = jobs
        .iter()
        .map(|(name, status, conclusion)| {
            let mut n = json!({
                "__typename": "CheckRun", "name": name, "status": status, "conclusion": conclusion,
                "detailsUrl": format!("https://github.com/o/r/actions/runs/1/job/{name}"),
                "startedAt": "2026-11-25T15:00:00Z", "isRequired": true,
                "checkSuite": {"workflowRun": {"url": "https://github.com/o/r/actions/runs/1"}}
            });
            if conclusion.is_some() {
                n["completedAt"] = json!("2026-11-25T15:05:00Z");
            }
            n
        })
        .collect();
    serde_json::to_vec(&json!({"data": {
        "rateLimit": {"limit": 5000, "remaining": 4990, "resetAt": "2026-11-25T16:00:00Z"},
        "i0": {
            "pullRequest": {"state": "OPEN", "headRefOid": head, "mergeable": "MERGEABLE"},
            "object": {"statusCheckRollup": {"contexts": {"nodes": nodes}}}
        }
    }}))
    .unwrap()
}

const PASS: Job<'static> = ("build", "COMPLETED", Some("SUCCESS"));
const RUN: Job<'static> = ("build", "IN_PROGRESS", None);

/// Polls 24 h in 1 min steps: never a due round, never a job (an unscripted port call panics).
fn never_polled(w: &World, core: &mut Core) {
    for _ in 0..24 * 60 {
        let now = w.advance(MIN);
        assert!(core.ci_job(now).is_none());
    }
    assert_eq!(core.ci_due(), None);
}

#[test]
fn eligible_only_open_pr_own_login_github_remote() {
    let w = World::new();
    let (mut core, id) = w.item(Some("github.com/o/r"));
    // Each step before the push leaves the item ineligible (no head); the push makes it a
    // branch lookup (E8), the PR move a PR poll.
    for (n, step) in to_pr().into_iter().enumerate() {
        if n < 6 {
            assert_eq!(core.ci_due(), None, "before step {n}");
        }
        step.run(&mut core, id, n);
    }
    let t = w.now();
    assert_eq!(core.ci_due(), Some(Millis(t.0 + 15 * SEC)));
    assert_eq!(core.ci_status(0).unwrap().items, 1);
    w.set(Millis(t.0 + 15 * SEC));
    let job = core.ci_job(w.now()).expect("eligible item polled");
    assert_eq!(&*job.round.login, "alpha");
    let ask = &job.round.asks[0];
    assert_eq!(
        (
            ask.id,
            &*ask.owner,
            &*ask.repo,
            ask.number,
            ask.head.to_string()
        ),
        (id, "o", "r", 7, HEAD.to_owned())
    );
}

#[test]
fn ineligible_branches_never_polled() {
    // Remote not `github.com/<owner>/<repo>`, and no remote.
    for remote in [Some("gitlab.com/o/r"), Some("github.com/o"), None] {
        let w = World::new();
        let (mut core, _) = w.pr(remote);
        never_polled(&w, &mut core);
        assert_eq!(core.ci_status(0), None, "{remote:?}");
    }
    // Not an own login: alpha's item read by a clone bound to beta.
    let w = World::new();
    let (core, _) = w.pr(Some("github.com/o/r"));
    let main = core.slots()[0].path.clone();
    drop(core);
    w.s.ok(&main, &["config", "pernix.user", "beta"]);
    let mut core = w.open(&main, Some("github.com/o/r"), "data2");
    assert_eq!(core.own_logins(), [Box::from("beta")]);
    never_polled(&w, &mut core);
    // Merged recorded.
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let cmd = Command {
        key: key("m1"),
        kind: serde_json::from_value(json!({"kind": "record-merged", "sha": HEAD})).unwrap(),
    };
    core.command(
        id,
        cmd,
        &Actor::System,
        Channel::System,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap();
    never_polled(&w, &mut core);
    assert!(w.gh.calls().is_empty());
}

#[test]
fn first_poll_15s_after_eligible_or_new_head() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let t = w.now();
    assert!(core.ci_job(Millis(t.0 + 15 * SEC - 1)).is_none());
    assert_eq!(
        w.poll(&mut core, Ok(body(HEAD, &[PASS]))),
        Millis(t.0 + 15 * SEC)
    );
    // A new head re-plans the first poll 15 s after it.
    let t = w.advance(MIN);
    push(HEAD_B).run(&mut core, id, 100);
    assert_eq!(core.ci_due(), Some(Millis(t.0 + 15 * SEC)));
    assert!(core.ci_job(Millis(t.0 + 15 * SEC - 1)).is_none());
    let now = w.poll(&mut core, Ok(body(HEAD_B, &[PASS])));
    assert_eq!(now, Millis(t.0 + 15 * SEC));
    assert_eq!(w.gh.calls().len(), 2);
}

#[test]
fn stops_polling_after_ineligible() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    w.poll(&mut core, Ok(body(HEAD, &[RUN])));
    assert!(core.ci_due().is_some());
    let mut abandon = mv("abandoned", None);
    abandon["reason"] = json!("not needed");
    human(abandon).run(&mut core, id, 100);
    assert_eq!(core.ci_status(0), None);
    never_polled(&w, &mut core);
    assert_eq!(w.gh.calls().len(), 1);
}

#[test]
fn closed_pr_not_polled_again_until_new_head() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let before = log_len(&core);
    w.poll(&mut core, Ok(fixture("closed")));
    // The closed fact is recorded once; the PR stays unmerged (it_a420aa4cb8).
    assert_eq!(log_len(&core), before + 1, "closed unmerged: one record");
    let pr = load(&core, id).pr.unwrap();
    assert_eq!((pr.merged, pr.closed_at.is_some()), (None, true));
    never_polled(&w, &mut core);
    let t = w.now();
    push(HEAD_B).run(&mut core, id, 100);
    assert_eq!(core.ci_due(), Some(Millis(t.0 + 15 * SEC)));
    assert_eq!(w.gh.calls().len(), 1);
}

/// Merge commit of the committed `fixtures/gh/merged.json`.
const MERGE: &str = "cccccccccccccccccccccccccccccccccccccccc";

fn merged_lines(core: &Core, id: ItemId) -> usize {
    load(core, id)
        .history
        .as_slice()
        .iter()
        .filter(|e| matches!(e.op, Op::Merged(_)))
        .count()
}

fn try_cmd(core: &mut Core, id: ItemId, k: &str, who: &Actor, kind: Value) -> Result<(), String> {
    let ch = if matches!(who, Actor::Human) {
        Channel::Ui
    } else {
        Channel::CliTerminal
    };
    let cmd = Command {
        key: key(k),
        kind: serde_json::from_value(kind).unwrap(),
    };
    core.command(id, cmd, who, ch, &mut render(), &mut Vec::new())
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

fn foreman() -> Actor {
    Actor::Agent(AgentActor {
        handle: text::parse_handle("term_f1").unwrap(),
        agent: text::parse_agent_name("claude").unwrap(),
        model: Some(text::parse_model_name("opus-5").unwrap()),
        foreman: true,
    })
}

#[test]
fn merged_pr_recorded_once_as_system() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let mut rx = core.log().subscribe();
    let before = log_len(&core);
    w.poll(&mut core, Ok(fixture("merged")));
    let item = load(&core, id);
    assert_eq!(
        item.pr
            .as_ref()
            .unwrap()
            .merged
            .map(|s| s.to_string())
            .as_deref(),
        Some(MERGE)
    );
    assert_eq!(merged_lines(&core, id), 1);
    assert_eq!(pr_ci_lines(&core, id), 0, "a merge is not a CI record");
    let last = item.history.as_slice().last().unwrap();
    assert_eq!(
        (last.actor, last.channel),
        (ActorRef::System, Channel::System)
    );
    let sha = pernix_model::GitSha::parse(MERGE).unwrap();
    assert_eq!(last.key, pernix_engine::ci::merged_key(id, 7, sha));
    assert!(last.key.as_str().starts_with("mrg-"));
    assert_eq!(log_len(&core), before + 1, "one item event");
    let ev = rx.try_recv().unwrap();
    let frame = std::str::from_utf8(&ev.frame).unwrap();
    assert!(frame.contains(r#""kind":"pr""#), "{frame}");
    assert!(frame.contains("merged at ccccccc"), "{frame}");
    assert!(rx.try_recv().is_err(), "exactly one event");

    // Second poll: the PR is no longer polled, nothing more is recorded.
    never_polled(&w, &mut core);
    assert_eq!(w.gh.calls().len(), 1);
    // The same merge seen again (another clone, a raced round): same key, replayed.
    let again = json!({"kind": "record-merged", "sha": MERGE});
    let k = pernix_engine::ci::merged_key(id, 7, sha);
    let cmd = Command {
        key: k,
        kind: serde_json::from_value(again).unwrap(),
    };
    core.command(
        id,
        cmd,
        &Actor::System,
        Channel::System,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(merged_lines(&core, id), 1, "replay writes no line");
    assert_eq!(log_len(&core), before + 1, "replay wakes no watcher");

    // Restart: the merged item is not eligible, no poll, still one line.
    let main = core.slots()[0].path.clone();
    drop(core);
    let mut core = w.open(&main, Some("github.com/o/r"), "data");
    assert_eq!(core.ci_due(), None);
    never_polled(&w, &mut core);
    assert_eq!(merged_lines(&core, id), 1);
    assert_eq!(w.gh.calls().len(), 1);
}

#[test]
fn merged_pr_reaches_done() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    try_cmd(&mut core, id, "e1", &Actor::Human, end).unwrap();
    let clean = json!({"kind": "record-cleanup", "fates": ["removed"]});
    try_cmd(&mut core, id, "e2", &Actor::Human, clean).unwrap();
    let e = try_cmd(&mut core, id, "e3", &foreman(), mv("done", None)).unwrap_err();
    assert!(
        e.contains("row: T14") && e.contains("primary: NotMerged"),
        "{e}"
    );
    // Nobody but the system may record the merge.
    let rec = json!({"kind": "record-merged", "sha": MERGE});
    for who in [Actor::Human, foreman()] {
        let e = try_cmd(&mut core, id, "e4", &who, rec.clone()).unwrap_err();
        assert!(e.contains("ActorNotAllowed"), "{e}");
    }
    w.poll(&mut core, Ok(fixture("merged")));
    try_cmd(&mut core, id, "e5", &foreman(), mv("done", None)).unwrap();
    let item = load(&core, id);
    assert_eq!(item.status, Status::Done);
    assert_eq!(
        item.outcome.map(|o| format!("{o:?}")).as_deref(),
        Some("Merged")
    );
}

/// Edges resolve when the target is Done (model-rules D1), and a PR item reaches Done only once
/// its merge is recorded (T14). So a dependent waiting on the PR starts only after the recorder
/// records the merge and the item moves to Done.
#[test]
fn dependent_starts_after_merge_and_done() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let dep = create(&mut core, "c2");
    let edge = json!({"kind": "add-dependency", "target": id.to_string(), "until": "start"});
    try_cmd(&mut core, dep, "d1", &Actor::Human, edge).unwrap();
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    try_cmd(&mut core, dep, "d2", &Actor::Human, am).unwrap();
    try_cmd(&mut core, dep, "d3", &Actor::Human, mv("planned", None)).unwrap();
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/b1",
        "actor": {"handle": "term_b1", "agent": "claude", "model": "opus-5", "foreman": false}}}});
    let e = try_cmd(&mut core, dep, "d4", &Actor::Human, start.clone()).unwrap_err();
    assert!(e.contains("DependencyUnresolved"), "{e}");
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    try_cmd(&mut core, id, "e1", &Actor::Human, end).unwrap();
    let clean = json!({"kind": "record-cleanup", "fates": ["removed"]});
    try_cmd(&mut core, id, "e2", &Actor::Human, clean).unwrap();
    w.poll(&mut core, Ok(fixture("merged")));
    try_cmd(&mut core, id, "e3", &foreman(), mv("done", None)).unwrap();
    try_cmd(&mut core, dep, "d5", &Actor::Human, start).unwrap();
    assert_eq!(load(&core, dep).status, Status::InProgress);
}

#[test]
fn records_ci_checks_run_url_as_system() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let test = ("test", "COMPLETED", Some("SUCCESS"));
    w.poll(&mut core, Ok(body(HEAD, &[test, PASS])));
    let item = load(&core, id);
    let pr = item.pr.as_ref().unwrap();
    assert_eq!(pr.ci, Ci::Green);
    let checks: Vec<_> = pr
        .checks
        .as_deref()
        .unwrap()
        .iter()
        .map(|c| &*c.name)
        .collect();
    assert_eq!(checks, ["build", "test"]);
    assert_eq!(
        pr.checks.as_deref().unwrap()[0].url.as_deref(),
        Some("https://github.com/o/r/actions/runs/1/job/build")
    );
    assert_eq!(
        pr.run_url.as_deref(),
        Some("https://github.com/o/r/actions/runs/1")
    );
    let last = item.history.as_slice().last().unwrap();
    assert!(matches!(last.op, Op::PrCi { .. }), "{:?}", last.op);
    assert_eq!(
        (last.actor, last.channel),
        (ActorRef::System, Channel::System)
    );
    assert!(last.key.as_str().starts_with("ci-"));
}

#[test]
fn equal_poll_writes_nothing() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let now = w.poll(&mut core, Ok(body(HEAD, &[PASS])));
    assert_eq!(pr_ci_lines(&core, id), 1);
    core.commit_due(now, true);
    assert_eq!(core.due(0).unwrap().commit, None);
    let (log, item) = (log_len(&core), load(&core, id));
    for _ in 0..3 {
        w.poll(&mut core, Ok(body(HEAD, &[PASS])));
        assert_eq!(log_len(&core), log, "no item event");
        assert_eq!(load(&core, id), item, "no history line");
        assert_eq!(core.due(0).unwrap().commit, None, "no commit due");
    }
    assert_eq!(w.gh.calls().len(), 4);
}

/// Poll `k` of 15: job `j` queued before poll `j / 2`, in progress until poll `3 + j`, then
/// completed (`FAILURE` for jobs in `fail`). Job 11 completes at the last poll (14).
fn run_12_jobs(fail: &[usize]) -> usize {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let names: Vec<String> = (0..12).map(|j| format!("job-{j:02}")).collect();
    let mut prev = None;
    let mut lines = Vec::new();
    for k in 0..15 {
        let jobs: Vec<Job<'_>> = names
            .iter()
            .enumerate()
            .map(|(j, name)| match k {
                _ if k < j / 2 => (name.as_str(), "QUEUED", None),
                _ if k < 3 + j => (name.as_str(), "IN_PROGRESS", None),
                _ if fail.contains(&j) => (name.as_str(), "COMPLETED", Some("FAILURE")),
                _ => (name.as_str(), "COMPLETED", Some("SUCCESS")),
            })
            .collect();
        let now = w.poll(&mut core, Ok(body(HEAD, &jobs)));
        if let Some(p) = prev {
            assert_eq!(now.0 - p, MIN, "poll {k} 60 s after the last");
        }
        prev = Some(now.0);
        lines.push(pr_ci_lines(&core, id));
    }
    assert_eq!(w.gh.calls().len(), 15);
    // All terminal: slow cadence.
    assert_eq!(core.ci_due(), Some(Millis(prev.unwrap() + 10 * MIN)));
    let n = *lines.last().unwrap();
    assert!(n <= 4, "{lines:?}");
    // Lines appear only on the polls that bring a new failing job or the final list.
    let mut want = 0;
    for (k, got) in lines.iter().enumerate() {
        want += usize::from(fail.iter().any(|j| 3 + j == k)) + usize::from(k == 14);
        assert_eq!(*got, want, "after poll {k}: {lines:?}");
    }
    let ci = load(&core, id).pr.unwrap().ci;
    let red = Ci::Red(RedCause::Own);
    assert_eq!(ci, if fail.is_empty() { Ci::Green } else { red });
    n
}

#[test]
fn ci_run_record_count_bound() {
    // One job failing mid-run: first fail, final list.
    assert_eq!(run_12_jobs(&[3]), 2);
    // Same shape all green: the final list only.
    assert_eq!(run_12_jobs(&[]), 1);
    // A second job failing in a later poll: exactly 1 more.
    assert_eq!(run_12_jobs(&[3, 7]), 3);
}

#[test]
fn billing_all_fail_is_red_not_merge_ready() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    w.poll(&mut core, Ok(fixture("billing")));
    let item = load(&core, id);
    assert_eq!(item.pr.as_ref().unwrap().ci, Ci::Red(RedCause::Own));
    let board = IndexBoard {
        index: core.index(),
        matrix: core.matrix(),
        ci: &pernix_engine::ci::Recorder::default(),
        in_progress: core.in_progress(),
        auto_merge_default: false,
        auto_approve_default: true,
        roles: Default::default(),
    };
    let report = pernix_rules::merge_ready(&item, &board).unwrap_err();
    assert_eq!(report.primary, PreFailure::CiNotGreen);
    let flags = core.derived(id).unwrap().flags;
    assert!(
        !flags
            .iter()
            .any(|f| f.reason == FlagReason::MergePermission),
        "{flags:?}"
    );
}

#[test]
fn head_mismatch_clears_stale_green() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    w.poll(&mut core, Ok(body(HEAD, &[PASS])));
    assert_eq!(load(&core, id).pr.unwrap().ci, Ci::Green);
    // GitHub reports another head: the stored green is cleared to pending, no checks.
    w.poll(&mut core, Ok(body(HEAD_B, &[PASS])));
    let pr = load(&core, id).pr.unwrap();
    assert_eq!((pr.ci, pr.checks, pr.run_url), (Ci::Pending, None, None));
    assert_eq!(pr_ci_lines(&core, id), 2);
    assert_eq!(core.ci_status(0).unwrap().head_mismatch, 1);
    // Equal mismatch again: nothing more.
    w.poll(&mut core, Ok(body(HEAD_B, &[PASS])));
    assert_eq!(pr_ci_lines(&core, id), 2);
}

#[test]
fn idle_24h_no_calls_no_due() {
    let w = World::new();
    // An item with a branch but no push is not eligible.
    let (mut core, id) = w.item(Some("github.com/o/r"));
    for (n, step) in to_pr().into_iter().take(5).enumerate() {
        step.run(&mut core, id, n);
    }
    assert_eq!(core.ci_due(), None);
    never_polled(&w, &mut core);
    assert!(w.gh.calls().is_empty());
}

#[test]
fn cadence_driven_by_test_clock() {
    let w = World::new();
    // An arbitrary clock value: every due follows it, not wall time.
    w.set(Millis(5_000_000_000_000));
    let (mut core, _) = w.pr(Some("github.com/o/r"));
    let t = w.now();
    assert_eq!(core.ci_due(), Some(Millis(t.0 + 15 * SEC)));
    let now = w.poll(&mut core, Ok(body(HEAD, &[RUN])));
    assert_eq!(core.ci_due(), Some(Millis(now.0 + MIN)), "running: fast");
    assert!(core.ci_job(Millis(now.0 + MIN - 1)).is_none());
    let now = w.poll(&mut core, Ok(body(HEAD, &[PASS])));
    assert_eq!(
        core.ci_due(),
        Some(Millis(now.0 + 10 * MIN)),
        "terminal: slow"
    );
    let now = w.poll(&mut core, Err(Fail::Offline));
    let wait = core.ci_due().unwrap().0 - now.0;
    assert!(
        (54 * SEC..=66 * SEC).contains(&wait),
        "first backoff ~1 min: {wait}"
    );
}

#[test]
fn failures_write_nothing() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let now = w.poll(&mut core, Ok(body(HEAD, &[PASS])));
    core.commit_due(now, true);
    let (log, item) = (log_len(&core), load(&core, id));
    let flags = core.derived(id).unwrap().flags;
    let fails = [
        Err(Fail::Offline),
        Err(Fail::Auth),
        Err(Fail::TokenStall),
        Err(Fail::GhMissing),
        Err(Fail::RateLimited { until: None }),
        Err(Fail::BadOutput),
        Ok(fixture("garbage")),
        Ok(fixture("rate_limited")),
        Ok(fixture("not_found")),
    ];
    for reply in fails {
        let label = format!("{:?}", reply.as_ref().map(Vec::len));
        w.poll(&mut core, reply);
        assert_eq!(log_len(&core), log, "{label}: no item event");
        assert_eq!(load(&core, id), item, "{label}: PrState and history kept");
        assert_eq!(core.derived(id).unwrap().flags, flags, "{label}: no flag");
        assert_eq!(core.due(0).unwrap().commit, None, "{label}: no commit");
    }
}

/// E8: a pushed branch with no PR on the board is looked up; its open PR is linked as `system`
/// without a move, and the lookup stops. No PR yet: no write, asked again later.
#[test]
fn open_pr_of_pushed_branch_linked_as_system() {
    let w = World::new();
    let (mut core, id) = w.item(Some("github.com/o/r"));
    for (n, step) in to_pr().into_iter().take(6).enumerate() {
        step.run(&mut core, id, n);
    }
    let found = |nodes: Value| {
        serde_json::to_vec(&json!({"data": {
            "rateLimit": {"limit": 5000, "remaining": 4990, "resetAt": "2026-11-25T16:00:00Z"},
            "i0": {"pullRequests": {"nodes": nodes}}
        }}))
        .unwrap()
    };
    let before = log_len(&core);
    let t = w.poll(&mut core, Ok(found(json!([]))));
    assert!(load(&core, id).pr.is_none());
    assert_eq!(log_len(&core), before);
    assert_eq!(core.ci_due(), Some(Millis(t.0 + 2 * MIN)));
    let call = String::from_utf8(w.gh.calls()[0].1.clone()).unwrap();
    assert!(call.contains("headRefName"), "{call}");
    assert!(call.contains("feat/ci"), "{call}");
    // F2: a fork PR from a same-named branch, or one at another head, is not the item's PR.
    let pr = |number: u32, fork: bool, head: &str| json!({"number": number, "isCrossRepository": fork, "headRefOid": head});
    w.poll(
        &mut core,
        Ok(found(json!([pr(5, true, HEAD), pr(6, false, HEAD_B)]))),
    );
    assert!(load(&core, id).pr.is_none(), "fork or other head linked");
    assert_eq!(log_len(&core), before);
    w.poll(
        &mut core,
        Ok(found(json!([pr(5, true, HEAD), pr(7, false, HEAD)]))),
    );
    let item = load(&core, id);
    assert_eq!(item.pr.as_ref().map(|p| p.number), Some(7));
    assert_eq!(item.status, Status::InProgress);
    let last = item.history.as_slice().last().unwrap();
    assert_eq!(last.actor, pernix_model::ActorRef::System);
    // R3-7: the linked PR is read from now on, though the item is not in PR.
    assert!(core.ci_due().is_some());
}

/// R3-7: an item with a linked open PR has its CI and conflict read at any stage, here Code
/// Review: GitHub's green checks and `CONFLICTING` are recorded, the stage stays.
#[test]
fn linked_pr_read_before_pr_stage() {
    let w = World::new();
    let (mut core, id) = w.item(Some("github.com/o/r"));
    let mut steps = to_pr();
    steps[1] = human(json!({"kind": "set-skips", "skips": ["qa"], "reason": "test"}));
    steps.pop();
    steps.push(agent(json!({"kind": "record-pr", "number": 7})));
    steps.push(agent(mv("code-review", None)));
    for (n, step) in steps.into_iter().enumerate() {
        step.run(&mut core, id, n);
    }
    assert_eq!(load(&core, id).status, Status::CodeReview);
    let mut reply: Value = serde_json::from_slice(&body(HEAD, &[PASS])).unwrap();
    reply["data"]["i0"]["pullRequest"]["mergeable"] = json!("CONFLICTING");
    w.poll(&mut core, Ok(serde_json::to_vec(&reply).unwrap()));
    let item = load(&core, id);
    let pr = item.pr.as_ref().unwrap();
    assert_eq!((pr.number, pr.ci, pr.conflict), (7, Ci::Green, true));
    assert_eq!(item.status, Status::CodeReview);
}

/// F2: a PR merged on GitHub while its item is In Progress is read, but the merge cannot be
/// recorded before the PR stage. When the item enters PR, the PR is read again and the merge
/// recorded.
#[test]
fn merge_seen_before_pr_stage_recorded_at_pr() {
    let w = World::new();
    let (mut core, id) = w.item(Some("github.com/o/r"));
    let mut steps = to_pr();
    steps.pop();
    steps.push(agent(json!({"kind": "record-pr", "number": 7})));
    let n = steps.len();
    for (n, step) in steps.into_iter().enumerate() {
        step.run(&mut core, id, n);
    }
    w.poll(&mut core, Ok(fixture("merged")));
    assert_eq!(merged_lines(&core, id), 0);
    assert_eq!(load(&core, id).status, Status::InProgress);
    agent(mv("pr", Some(7))).run(&mut core, id, n);
    assert_eq!(load(&core, id).status, Status::Pr);
    w.poll(&mut core, Ok(fixture("merged")));
    assert_eq!(merged_lines(&core, id), 1);
}

// ---------------------------------------------------------------- merge executor (design P3)

fn sys(core: &mut Core, id: ItemId, k: &str, kind: Value) {
    let cmd = Command {
        key: key(k),
        kind: serde_json::from_value(kind).unwrap(),
    };
    core.command(
        id,
        cmd,
        &Actor::System,
        Channel::System,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap();
}

/// PR #7 at `HEAD` over `remote`, CI green, verdict approved on `HEAD`, Auto Merge `auto`.
fn ready(w: &World, remote: Option<&str>, auto: bool) -> (Core, ItemId) {
    let (mut core, id) = w.pr(remote);
    let am = json!({"kind": "set-auto-merge", "on": auto});
    try_cmd(&mut core, id, "m0", &Actor::Human, am).unwrap();
    sys(
        &mut core,
        id,
        "m1",
        json!({"kind": "record-ci", "head": HEAD, "ci": "green", "checks": [{"name": "build", "state": "pass", "at": 0}]}),
    );
    let v = json!({"kind": "record-verdict", "verdict": "approved"});
    try_cmd(&mut core, id, "m2", &foreman(), v).unwrap();
    (core, id)
}

fn request(core: &mut Core, id: ItemId, k: &str) {
    try_cmd(core, id, k, &foreman(), json!({"kind": "request-merge"})).unwrap();
}

/// Round 1 answer: PR #7 `state` at `head`.
fn pr_round(state: &str, head: &str) -> Vec<u8> {
    let pr = json!({"id": "PR_7", "state": state, "headRefOid": head, "mergeCommit": null});
    serde_json::to_vec(&json!({"data": {"repository": {"pullRequest": pr}}})).unwrap()
}

/// Round 2 answer: merged as `sha`.
fn merged_round(sha: &str) -> Vec<u8> {
    let pr = json!({"mergeCommit": {"oid": sha}});
    serde_json::to_vec(&json!({"data": {"mergePullRequest": {"pullRequest": pr}}})).unwrap()
}

/// Runs the merge job due now against `replies`; `false` when none is due.
fn run_merge(w: &World, core: &mut Core, replies: Vec<Result<Vec<u8>, Fail>>) -> bool {
    let now = w.now();
    let Some(job) = core.merge_job(now) else {
        return false;
    };
    for r in replies {
        w.gh.push("alpha", r);
    }
    core.fold_merge(job.run(&AtomicBool::new(false)), now);
    true
}

fn refusals(core: &Core, id: ItemId) -> usize {
    load(core, id)
        .history
        .as_slice()
        .iter()
        .filter(|e| matches!(e.op, Op::MergeRefused(_)))
        .count()
}

fn refused(core: &Core, id: ItemId) -> Option<Box<str>> {
    load(core, id)
        .pr
        .and_then(|p| p.merge_refused)
        .map(|r| r.message)
}

#[test]
fn request_merges_once_with_two_rounds() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    assert!(core.merge_job(w.now()).is_none(), "no merge before request");
    request(&mut core, id, "m3");
    let job = core.merge_job(w.now()).expect("merge job");
    assert_eq!(
        (&*job.login, &*job.owner, &*job.repo, job.number),
        ("alpha", "o", "r", 7)
    );
    assert_eq!(job.head.to_string(), HEAD);
    assert!(core.merge_job(w.now()).is_none(), "one merge in flight");
    w.gh.push("alpha", Ok(pr_round("OPEN", HEAD)));
    w.gh.push("alpha", Ok(merged_round(MERGE)));
    core.fold_merge(job.run(&AtomicBool::new(false)), w.now());
    let item = load(&core, id);
    assert_eq!(
        item.pr.unwrap().merged.map(|s| s.to_string()).as_deref(),
        Some(MERGE)
    );
    assert_eq!(merged_lines(&core, id), 1);
    let last = item.history.as_slice().last().unwrap();
    let sha = pernix_model::GitSha::parse(MERGE).unwrap();
    assert_eq!(last.key, pernix_engine::ci::merged_key(id, 7, sha));
    assert_eq!(last.actor, ActorRef::System);
    let calls = w.gh.calls();
    assert_eq!(calls.len(), 2, "two GraphQL rounds");
    let m = String::from_utf8(calls[1].1.clone()).unwrap();
    assert!(m.contains("mergePullRequest") && m.contains(HEAD), "{m}");
    assert!(!m.contains("commitHeadline") && !m.contains("commitBody"));
    assert!(core.merge_job(w.now()).is_none(), "merged: nothing wanted");
}

/// R8.6: the poller records the merge while the executor's job runs; both use `merged_key`.
#[test]
fn poller_and_executor_same_sha_one_line() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    let job = core.merge_job(w.now()).expect("merge job");
    w.poll(&mut core, Ok(fixture("merged")));
    assert_eq!(merged_lines(&core, id), 1);
    w.gh.push("alpha", Ok(pr_round("OPEN", HEAD)));
    w.gh.push("alpha", Ok(merged_round(MERGE)));
    core.fold_merge(job.run(&AtomicBool::new(false)), w.now());
    assert_eq!(merged_lines(&core, id), 1, "replayed on merged_key");
    assert_eq!(refusals(&core, id), 0);
}

/// R8.5: Auto Merge off waits for the human's grant; granting starts the merge.
#[test]
fn auto_merge_off_waits_for_grant() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), false);
    request(&mut core, id, "m3");
    assert!(core.merge_job(w.now()).is_none(), "no permission, no merge");
    w.advance(10 * MIN);
    assert!(core.merge_job(w.now()).is_none());
    try_cmd(
        &mut core,
        id,
        "m4",
        &Actor::Human,
        json!({"kind": "grant-merge"}),
    )
    .unwrap();
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(merged_round(MERGE))]));
    assert_eq!(merged_lines(&core, id), 1);
}

/// R8.7: a refusal is recorded with GitHub's message, raises Attention and stops retries until
/// an input changes.
#[test]
fn refusal_flags_and_waits_for_an_input() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    let err = br#"{"data":{"mergePullRequest":null},"errors":[{"message":"Required status check \"e2e\" is expected."}]}"#;
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(err.to_vec())]));
    assert_eq!(
        refused(&core, id).as_deref(),
        Some(r#"Required status check "e2e" is expected."#)
    );
    assert_eq!(refusals(&core, id), 1);
    let flags = core.derived(id).unwrap().flags;
    assert!(flags.iter().any(|f| f.reason == FlagReason::MergeRefused));
    for _ in 0..30 {
        w.advance(MIN);
        assert!(
            core.merge_job(w.now()).is_none(),
            "no retry without an input"
        );
    }
    // A new CI record clears the refusal and the merge is tried again.
    sys(
        &mut core,
        id,
        "m5",
        json!({"kind": "record-ci", "head": HEAD, "ci": "green", "checks": [{"name": "build", "state": "pass", "at": 0}]}),
    );
    assert_eq!(refused(&core, id), None);
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(merged_round(MERGE))]));
    assert_eq!(merged_lines(&core, id), 1);
    assert_eq!(w.gh.calls().len(), 4);
}

/// Head moved at GitHub, a missing gh and a bad answer are refusals at once; no second round.
#[test]
fn head_moved_gh_missing_refuse() {
    for (k, reply, want) in [
        ("h", Ok(pr_round("OPEN", HEAD_B)), "head moved"),
        ("c", Ok(pr_round("CLOSED", HEAD)), "head moved"),
        ("g", Err(Fail::GhMissing), "gh not found"),
        (
            "b",
            Ok(b"not json".to_vec()),
            "unexpected answer from GitHub",
        ),
    ] {
        let w = World::new();
        let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
        request(&mut core, id, "m3");
        assert!(run_merge(&w, &mut core, vec![reply]), "{k}");
        assert_eq!(refused(&core, id).as_deref(), Some(want), "{k}");
        assert_eq!(w.gh.calls().len(), 1, "{k}: round 1 only");
        assert_eq!(merged_lines(&core, id), 0, "{k}");
    }
}

fn view(core: &mut Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    core.item(id, &Actor::Human, Channel::Ui, &mut render(), &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

/// Merge mutations sent so far.
fn mutations(w: &World) -> usize {
    let m = |b: &[u8]| String::from_utf8_lossy(b).contains("mergePullRequest");
    w.gh.calls().iter().filter(|c| m(&c.1)).count()
}

/// it_abec27b9b0: a failed token read or a gh call without a usable answer is tried again after
/// 1, 2, 4 and 8 minutes; the item says the merge waits; the 5th failure refuses with the count.
#[test]
fn brief_gh_failures_retry_then_refuse() {
    for (fail, why) in [
        (Fail::Auth, "gh could not read a token for the login"),
        (Fail::BadOutput, "gh failed without a usable answer"),
    ] {
        let w = World::new();
        let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
        request(&mut core, id, "m3");
        assert_eq!(view(&mut core, id).get("mergeWaiting"), None, "{why}");
        let first = w.now();
        for pause in [1, 2, 4, 8] {
            assert!(run_merge(&w, &mut core, vec![Err(fail)]), "{why}");
            assert_eq!(refused(&core, id), None, "{why}: tried again");
            assert_eq!(view(&mut core, id)["mergeWaiting"], json!(first.0), "{why}");
            w.advance(pause * MIN - 1);
            assert!(
                core.merge_job(w.now()).is_none(),
                "{why}: waits {pause} min"
            );
            w.advance(1);
        }
        assert!(run_merge(&w, &mut core, vec![Err(fail)]), "{why}");
        let want = format!("{why}, tried 5 times in 15 minutes");
        assert_eq!(refused(&core, id).as_deref(), Some(want.as_str()));
        assert_eq!(refusals(&core, id), 1);
        assert_eq!(view(&mut core, id).get("mergeWaiting"), None, "{why}");
        assert_eq!((w.gh.calls().len(), mutations(&w)), (5, 0), "{why}");
        w.advance(60 * MIN);
        assert!(
            core.merge_job(w.now()).is_none(),
            "{why}: refused, no more tries"
        );
    }
}

/// A brief failure, then GitHub answers: merged, no refusal.
#[test]
fn brief_failure_then_merges() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    assert!(run_merge(&w, &mut core, vec![Err(Fail::BadOutput)]));
    w.advance(MIN);
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(merged_round(MERGE))]));
    assert_eq!(merged_lines(&core, id), 1);
    assert_eq!((refusals(&core, id), mutations(&w)), (0, 1));
    assert_eq!(view(&mut core, id).get("mergeWaiting"), None);
}

/// Goal 4: GitHub merged, but the answer to the merge call was lost. The next try reads the PR
/// first, records the merge and never sends a second merge.
#[test]
fn lost_merge_answer_reads_merged_pr() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    let open = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![open, Err(Fail::BadOutput)]));
    assert_eq!((refused(&core, id), mutations(&w)), (None, 1));
    w.advance(MIN);
    let pr =
        json!({"id": "PR_7", "state": "MERGED", "headRefOid": HEAD, "mergeCommit": {"oid": MERGE}});
    let merged = serde_json::to_vec(&json!({"data": {"repository": {"pullRequest": pr}}})).unwrap();
    assert!(run_merge(&w, &mut core, vec![Ok(merged)]));
    assert_eq!(merged_lines(&core, id), 1);
    assert_eq!(
        (refusals(&core, id), mutations(&w)),
        (0, 1),
        "one merge call"
    );
    assert_eq!(w.gh.calls().len(), 3);
    assert!(core.merge_job(Millis(w.now().0 + 60 * MIN)).is_none());
}

/// Goal 4: the head moved at GitHub between two tries: refused, never merged on that head.
#[test]
fn retry_never_merges_another_head() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    assert!(run_merge(&w, &mut core, vec![Err(Fail::Auth)]));
    w.advance(MIN);
    assert!(run_merge(&w, &mut core, vec![Ok(pr_round("OPEN", HEAD_B))]));
    assert_eq!(refused(&core, id).as_deref(), Some("head moved"));
    assert_eq!((merged_lines(&core, id), mutations(&w)), (0, 0));
}

/// Goal 5 for the failures of the incident: offline, a token stall and a rate limit show the
/// waiting text from the first failure, stay unbounded, and a mix with counted failures does
/// not refuse before the 5th counted one. A CI lane that is gone clears the waiting text.
#[test]
fn unbounded_failures_wait_and_mix_does_not_refuse_early() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    let first = w.now();
    let (off, st) = (Fail::Offline, Fail::TokenStall);
    let (rl, auth, bad) = (
        Fail::RateLimited { until: None },
        Fail::Auth,
        Fail::BadOutput,
    );
    let fails = [off, st, rl, st, st, st, auth, st, bad, rl, auth, bad];
    for f in fails {
        assert!(run_merge(&w, &mut core, vec![Err(f)]), "{f:?}");
        assert_eq!(refused(&core, id), None, "{f:?}");
        assert_eq!(view(&mut core, id)["mergeWaiting"], json!(first.0), "{f:?}");
        w.advance(8 * MIN);
    }
    core.ci_off();
    assert_eq!(view(&mut core, id).get("mergeWaiting"), None);
}

/// Offline, rate limit, token stall and cancel requeue without a record.
#[test]
fn transient_failures_requeue() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    assert!(run_merge(&w, &mut core, vec![Err(Fail::Offline)]));
    assert!(core.merge_job(w.now()).is_none(), "backs off");
    w.advance(MIN);
    assert!(run_merge(&w, &mut core, vec![Err(Fail::TokenStall)]));
    w.advance(MIN);
    let until = Millis(w.now().0 + 5 * MIN);
    let rl = Err(Fail::RateLimited { until: Some(until) });
    assert!(run_merge(&w, &mut core, vec![rl]));
    w.advance(MIN);
    assert!(core.merge_job(w.now()).is_none(), "waits for the reset");
    w.set(until);
    assert!(run_merge(&w, &mut core, vec![Err(Fail::Cancelled)]));
    assert_eq!(refusals(&core, id), 0);
    assert_eq!(refused(&core, id), None);
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(merged_round(MERGE))]));
    assert_eq!(merged_lines(&core, id), 1);
}

/// R8.8: a non-GitHub remote refuses with a fixed message and never calls GitHub.
#[test]
fn non_github_remote_refuses_without_a_call() {
    let w = World::new();
    let (mut core, id) = ready(&w, None, true);
    request(&mut core, id, "m3");
    assert!(core.merge_job(w.now()).is_none());
    assert_eq!(
        refused(&core, id).as_deref(),
        Some("the repo remote is not github.com/<owner>/<repo>")
    );
    assert!(w.gh.calls().is_empty());
}

/// Merges go first when a merge and a CI round are both due; a fresh daemon learns wanted
/// merges from its first CI fold.
#[test]
fn lane_merge_first_and_restart() {
    use pernix_engine::core::GhJob;
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    let main = core.slots()[0].path.clone();
    drop(core);
    let mut core = w.open(&main, Some("github.com/o/r"), "data");
    assert!(
        core.merge_job(w.now()).is_none(),
        "nothing wanted before a fold"
    );
    w.poll(&mut core, Ok(body(HEAD, &[PASS])));
    let due = core.ci_due().expect("next poll");
    w.set(due);
    assert!(
        core.gh_due().is_some_and(|d| d < due),
        "merge due since the fold"
    );
    let Some(GhJob::Merge(job)) = core.gh_job(w.now()) else {
        panic!("merge first");
    };
    assert_eq!(job.id, id);
    assert!(matches!(core.gh_job(w.now()), Some(GhJob::Ci(_))));
}

/// R2-4 (ci-recorder R3.8): GitHub's `mergeable: CONFLICTING` is recorded as `pr.conflict`
/// by `system`, wakes the item's watchers and raises an attention flag; a later `MERGEABLE`
/// clears both. `UNKNOWN` changes nothing.
#[test]
fn conflicting_pr_recorded_and_flagged() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let mergeable = |m: &str| {
        let mut b: Value = serde_json::from_slice(&body(HEAD, &[])).unwrap();
        b["data"]["i0"]["pullRequest"]["mergeable"] = json!(m);
        serde_json::to_vec(&b).unwrap()
    };
    let conflict = |core: &Core| load(core, id).pr.unwrap().conflict;
    let flagged = |core: &Core| {
        core.derived(id)
            .unwrap()
            .flags
            .iter()
            .any(|f| f.kind == FlagKind::Attention && f.reason == FlagReason::PrConflict)
    };
    let mut rx = core.log().subscribe();
    w.poll(&mut core, Ok(mergeable("CONFLICTING")));
    assert!(conflict(&core));
    assert!(flagged(&core));
    let last = load(&core, id);
    let line = last
        .history
        .as_slice()
        .iter()
        .find(|e| e.op == Op::PrConflict(true))
        .expect("pr-conflict line");
    assert_eq!(line.actor, ActorRef::System);
    let ev = rx.try_recv().expect("an item event");
    assert!(
        std::str::from_utf8(&ev.frame)
            .unwrap()
            .contains(r#""kind":"pr""#)
    );

    w.poll(&mut core, Ok(mergeable("UNKNOWN")));
    assert!(conflict(&core), "UNKNOWN keeps the stored conflict");
    w.poll(&mut core, Ok(mergeable("MERGEABLE")));
    assert!(!conflict(&core));
    assert!(!flagged(&core));
}

/// R2-12 (model-rules R11.3): verdict `approved` and merge permission wait for CI green on the
/// current head; the refusal makes a CI read due now, and its green lets both through.
#[test]
fn approval_needs_green_ci_and_reads_it_now() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let approve = json!({"kind": "record-verdict", "verdict": "approved"});
    let grant = json!({"kind": "grant-merge"});
    assert!(core.ci_due() > Some(w.now()));
    let e = try_cmd(&mut core, id, "v1", &foreman(), approve.clone()).unwrap_err();
    assert!(e.contains("CiNotGreen"), "{e}");
    assert_eq!(core.ci_due(), Some(w.now()), "the refusal reads CI now");
    let e = try_cmd(&mut core, id, "g1", &Actor::Human, grant.clone()).unwrap_err();
    assert!(e.contains("CiNotGreen"), "{e}");
    let changes = json!({"kind": "record-verdict", "verdict": "changes"});
    try_cmd(&mut core, id, "v0", &foreman(), changes).unwrap();
    w.poll(&mut core, Ok(body(HEAD, &[PASS])));
    try_cmd(&mut core, id, "v2", &foreman(), approve).unwrap();
    try_cmd(&mut core, id, "g2", &Actor::Human, grant).unwrap();
}

/// PF26: `repo sync` makes every PR/CI read of the repo due now.
#[test]
fn repo_sync_reads_ci_now() {
    let w = World::new();
    let (mut core, _) = w.pr(Some("github.com/o/r"));
    assert!(core.ci_due() > Some(w.now()));
    assert_eq!(core.ci_read_now(0), (1, None));
    assert_eq!(core.ci_due(), Some(w.now()));
}

/// Review: turning the Auto Merge default on queues a waiting merge without a CI round.
#[test]
fn default_on_queues_merge_at_once() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let green = json!({"kind": "record-ci", "head": HEAD, "ci": "green", "checks": [{"name": "build", "state": "pass", "at": 0}]});
    sys(&mut core, id, "m1", green);
    let v = json!({"kind": "record-verdict", "verdict": "approved"});
    try_cmd(&mut core, id, "m2", &foreman(), v).unwrap();
    request(&mut core, id, "m3");
    assert!(core.merge_job(w.now()).is_none(), "default off: no merge");
    core.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    assert_eq!(w.gh.calls().len(), 0, "no CI round");
    assert!(core.merge_job(w.now()).is_some(), "default on: merge job");
}

/// Review: when B merges and reaches Done, A (merge edge on B) gets its merge job at once.
#[test]
fn merge_edge_target_merged_queues_dependent() {
    let w = World::new();
    let (mut core, b) = ready(&w, Some("github.com/o/r"), true);
    let a = create(&mut core, "c2");
    let who = Actor::Agent(AgentActor {
        handle: text::parse_handle("term_b1").unwrap(),
        agent: text::parse_agent_name("claude").unwrap(),
        model: Some(text::parse_model_name("opus-5").unwrap()),
        foreman: false,
    });
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/b1",
        "actor": {"handle": "term_b1", "agent": "claude", "model": "opus-5", "foreman": false}}}});
    let steps = [
        (
            &Actor::Human,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (
            &Actor::Human,
            json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        ),
        (&Actor::Human, json!({"kind": "set-auto-merge", "on": true})),
        (
            &Actor::Human,
            json!({"kind": "add-dependency", "target": b.to_string(), "until": "merge"}),
        ),
        (&Actor::Human, mv("planned", None)),
        (&Actor::Human, start),
        (&who, json!({"kind": "record-branch", "branch": "feat/a"})),
        (&who, json!({"kind": "record-push", "sha": HEAD_B})),
        (&who, mv("pr", Some(8))),
    ];
    for (n, (by, kind)) in steps.into_iter().enumerate() {
        try_cmd(&mut core, a, &format!("a{n}"), by, kind).unwrap_or_else(|e| panic!("a{n}: {e}"));
    }
    let green = json!({"kind": "record-ci", "head": HEAD_B, "ci": "green", "checks": [{"name": "build", "state": "pass", "at": 0}]});
    sys(&mut core, a, "a9", green);
    let v = json!({"kind": "record-verdict", "verdict": "approved"});
    try_cmd(&mut core, a, "a10", &foreman(), v).unwrap();
    request(&mut core, a, "a11");
    assert!(core.merge_job(w.now()).is_none(), "edge on B holds A");
    request(&mut core, b, "m3");
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(merged_round(MERGE))]));
    assert_eq!(merged_lines(&core, b), 1);
    assert!(
        core.merge_job(w.now()).is_none(),
        "edge resolves at Done (D1)"
    );
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    try_cmd(&mut core, b, "e1", &Actor::Human, end).unwrap();
    let clean = json!({"kind": "record-cleanup", "fates": ["removed"]});
    try_cmd(&mut core, b, "e2", &Actor::Human, clean).unwrap();
    try_cmd(&mut core, b, "e3", &foreman(), mv("done", None)).unwrap();
    let job = core.merge_job(w.now()).expect("A's merge job");
    assert_eq!(job.id, a);
}

/// Review: a verdict on an older head does not merge, even with CI green on the new head.
#[test]
fn stale_verdict_no_merge() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    push(HEAD_B).run(&mut core, id, 90);
    let green = json!({"kind": "record-ci", "head": HEAD_B, "ci": "green", "checks": [{"name": "build", "state": "pass", "at": 0}]});
    sys(&mut core, id, "m4", green);
    request(&mut core, id, "m5");
    assert!(core.merge_job(w.now()).is_none(), "verdict on H1, head H2");
}

/// R5-1: one auth failure or killed token read retries on the short ladder (~1 min), not 30 min;
/// `repo sync` reads now even while the login backs off.
#[test]
fn auth_failure_retries_soon_and_sync_overrides_backoff() {
    for fail in [Fail::Auth, Fail::TokenStall] {
        let w = World::new();
        let (mut core, _) = w.pr(Some("github.com/o/r"));
        let now = w.poll(&mut core, Err(fail));
        let wait = core.ci_due().unwrap().0 - now.0;
        assert!(
            (54 * SEC..=66 * SEC).contains(&wait),
            "{fail:?}: first retry ~1 min: {wait}"
        );
        w.poll(&mut core, Err(fail));
        let t = w.advance(SEC);
        assert!(core.ci_due() > Some(t), "{fail:?}: backing off");
        assert_eq!(core.ci_read_now(0), (1, None), "{fail:?}");
        assert!(
            core.ci_due() <= Some(t),
            "{fail:?}: repo sync reads now despite the backoff"
        );
        assert!(core.ci_job(t).is_some());
    }
}

/// R5-1: auth failing on three rounds in a row raises Attention `ci-auth` from the first
/// failure; the next good read clears it.
#[test]
fn persistent_auth_failure_flags_until_good_read() {
    let w = World::new();
    let (mut core, id) = w.pr(Some("github.com/o/r"));
    let flag = |core: &Core| {
        core.derived(id)
            .unwrap()
            .flags
            .iter()
            .find(|f| f.reason == FlagReason::CiAuth)
    };
    let first = w.poll(&mut core, Err(Fail::Auth));
    w.poll(&mut core, Err(Fail::TokenStall));
    w.poll(&mut core, Err(Fail::Auth));
    assert_eq!(flag(&core), None, "two sign-in failures: transient");
    w.poll(&mut core, Err(Fail::Auth));
    let f = flag(&core).expect("ci-auth flag");
    assert_eq!((f.kind, f.raised_at), (FlagKind::Attention, first));
    w.poll(&mut core, Ok(body(HEAD, &[PASS])));
    assert_eq!(flag(&core), None, "a good read clears it");
}

/// O3: three killed token reads in a row raise the flag too, from the first one, without the
/// sign-in advice. It clears once `gh` answers the token read, also when GitHub then fails.
#[test]
fn repeated_stalls_flag_until_gh_answers() {
    for answer in [Ok(body(HEAD, &[PASS])), Err(Fail::Offline)] {
        let w = World::new();
        let (mut core, id) = w.pr(Some("github.com/o/r"));
        let flag = |core: &Core| {
            core.derived(id)
                .unwrap()
                .flags
                .iter()
                .find(|f| f.reason == FlagReason::CiStalled)
        };
        let first = w.poll(&mut core, Err(Fail::TokenStall));
        w.poll(&mut core, Err(Fail::TokenStall));
        assert_eq!(flag(&core), None, "two stalls: a busy machine");
        w.poll(&mut core, Err(Fail::TokenStall));
        let f = flag(&core).expect("flag after three stalls");
        assert_eq!((f.kind, f.raised_at), (FlagKind::Attention, first));
        assert!(!core.ci_status(0).unwrap().sign_in, "no sign-in advice");
        w.poll(&mut core, answer);
        assert_eq!(flag(&core), None, "gh answered");
    }
}

/// F1: the ci-auth flag is per login: an item of the login not in the failing rounds (B, slow
/// cadence) is flagged too, and cleared by a good round that reads only A.
#[test]
fn ci_auth_flag_reaches_every_item_of_the_login() {
    let w = World::new();
    let (mut core, a) = w.pr(Some("github.com/o/r"));
    let b = create(&mut core, "c2");
    let who = Actor::Agent(AgentActor {
        handle: text::parse_handle("term_b1").unwrap(),
        agent: text::parse_agent_name("claude").unwrap(),
        model: Some(text::parse_model_name("opus-5").unwrap()),
        foreman: false,
    });
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/b1",
        "actor": {"handle": "term_b1", "agent": "claude", "model": "opus-5", "foreman": false}}}});
    let steps = [
        (
            &Actor::Human,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (
            &Actor::Human,
            json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        ),
        (&Actor::Human, mv("planned", None)),
        (&Actor::Human, start),
        (&who, json!({"kind": "record-branch", "branch": "feat/b"})),
        (&who, json!({"kind": "record-push", "sha": HEAD_B})),
        (&who, mv("pr", Some(8))),
    ];
    for (n, (by, kind)) in steps.into_iter().enumerate() {
        try_cmd(&mut core, b, &format!("b{n}"), by, kind).unwrap_or_else(|e| panic!("b{n}: {e}"));
    }
    // One round: A's checks run (fast cadence), B's passed (slow); returns the round's items.
    let round = |core: &mut Core, fail: Option<Fail>| {
        let due = core.ci_due().expect("a round is due");
        w.set(Millis(due.0.max(w.now().0)));
        let now = w.now();
        let job = core.ci_job(now).expect("ci job");
        let ids: Vec<_> = job.round.asks.iter().map(|q| q.id).collect();
        let reply = match fail {
            Some(f) => Err(f),
            None => {
                let mut data = serde_json::Map::new();
                for (i, &id) in ids.iter().enumerate() {
                    let (head, job) = if id == a { (HEAD, RUN) } else { (HEAD_B, PASS) };
                    let one: Value = serde_json::from_slice(&body(head, &[job])).unwrap();
                    data.insert(format!("i{i}"), one["data"]["i0"].clone());
                }
                Ok(serde_json::to_vec(&json!({ "data": data })).unwrap())
            }
        };
        w.gh.push("alpha", reply);
        core.fold_ci(job.run(&AtomicBool::new(false)), now);
        ids
    };
    let mut seen = Vec::new();
    while !(seen.contains(&a) && seen.contains(&b)) {
        seen.extend(round(&mut core, None));
    }
    let flagged = |core: &Core, id| {
        core.derived(id)
            .unwrap()
            .flags
            .iter()
            .any(|f| f.reason == FlagReason::CiAuth)
    };
    for _ in 0..3 {
        assert_eq!(round(&mut core, Some(Fail::Auth)), [a], "only A due");
    }
    assert!(
        flagged(&core, a) && flagged(&core, b),
        "both items of the login"
    );
    assert_eq!(round(&mut core, None), [a], "good round reads only A");
    assert!(!flagged(&core, a) && !flagged(&core, b), "cleared on both");
}

/// R5-3: a merge GitHub refuses for conflicts records `pr.conflict` and raises `pr-conflict`
/// at once, without waiting for the next poll.
#[test]
fn merge_refused_for_conflicts_records_conflict() {
    let w = World::new();
    let (mut core, id) = ready(&w, Some("github.com/o/r"), true);
    request(&mut core, id, "m3");
    let err = br#"{"data":{"mergePullRequest":null},"errors":[{"message":"Pull Request has merge conflicts"}]}"#;
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(err.to_vec())]));
    assert!(load(&core, id).pr.unwrap().conflict);
    assert_eq!(
        refused(&core, id).as_deref(),
        Some("Pull Request has merge conflicts")
    );
    let flags = core.derived(id).unwrap().flags;
    assert!(flags.iter().any(|f| f.reason == FlagReason::PrConflict));
}

/// R5-3: `mergeable: UNKNOWN` (GitHub still computing after the base moved) reads again on the
/// fast cadence, not 10 min later.
#[test]
fn unknown_mergeable_reads_again_soon() {
    let w = World::new();
    let (mut core, _) = w.pr(Some("github.com/o/r"));
    let mut b: Value = serde_json::from_slice(&body(HEAD, &[PASS])).unwrap();
    b["data"]["i0"]["pullRequest"]["mergeable"] = json!("MERGEABLE");
    let now = w.poll(&mut core, Ok(serde_json::to_vec(&b).unwrap()));
    assert_eq!(
        core.ci_due(),
        Some(Millis(now.0 + 10 * MIN)),
        "settled: slow"
    );
    b["data"]["i0"]["pullRequest"]["mergeable"] = json!("UNKNOWN");
    let now = w.poll(&mut core, Ok(serde_json::to_vec(&b).unwrap()));
    assert_eq!(core.ci_due(), Some(Millis(now.0 + MIN)), "unknown: fast");
}

/// Runs the round due at `ci_due` (clock moved there): every ask open at its head, CI green,
/// `mergeable` of its item. Returns the items read.
fn poll_each(
    w: &World,
    core: &mut Core,
    mergeable: impl Fn(ItemId) -> &'static str,
) -> Vec<ItemId> {
    let due = core.ci_due().expect("a round is due");
    w.set(Millis(due.0.max(w.now().0)));
    let now = w.now();
    let job = core.ci_job(now).expect("ci job");
    let mut data = serde_json::Map::new();
    for (i, a) in job.round.asks.iter().enumerate() {
        let mut b: Value = serde_json::from_slice(&body(&a.head.to_string(), &[PASS])).unwrap();
        b["data"]["i0"]["pullRequest"]["mergeable"] = json!(mergeable(a.id));
        data.insert(format!("i{i}"), b["data"]["i0"].take());
    }
    w.gh.push(
        "alpha",
        Ok(serde_json::to_vec(&json!({ "data": data })).unwrap()),
    );
    let read = job.round.asks.iter().map(|a| a.id).collect();
    core.fold_ci(job.run(&AtomicBool::new(false)), now);
    read
}

/// `a` ready to merge and another open PR `b`, both read once: the next read is far off.
fn merge_beside_open_pr(w: &World) -> (Core, ItemId, ItemId) {
    let (mut core, a) = ready(w, Some("github.com/o/r"), true);
    let b = create(&mut core, "c2");
    let mut steps = to_pr();
    steps[3] = human(
        json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/b1",
        "actor": {"handle": AGENT, "agent": "claude", "model": "opus-5", "foreman": false}}}}),
    );
    steps[4] = agent(json!({"kind": "record-branch", "branch": "feat/ci2"}));
    steps[5] = push(HEAD_B);
    steps[6] = agent(mv("pr", Some(8)));
    for (n, step) in steps.into_iter().enumerate() {
        step.run(&mut core, b, 100 + n);
    }
    // Both PRs read once: mergeable, next read in the slow cadence.
    let mut read = Vec::new();
    while read.len() < 2 {
        read.extend(poll_each(w, &mut core, |_| "MERGEABLE"));
    }
    assert!(core.ci_due().unwrap().0 - w.now().0 >= 5 * MIN);
    (core, a, b)
}

/// R6-4: a daemon merge into the base re-reads the repo's other open PRs a minute later (GitHub
/// has recomputed mergeability by then), so `CONFLICTING` raises `pr.conflict` without a `repo sync`.
#[test]
fn merge_rereads_other_open_prs() {
    let w = World::new();
    let (mut core, a, b) = merge_beside_open_pr(&w);
    request(&mut core, a, "m3");
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(merged_round(MERGE))]));
    assert_eq!(merged_lines(&core, a), 1);
    let due = core.ci_due().expect("the other PR is read again");
    assert_eq!(
        due.0 - w.now().0,
        MIN,
        "a minute after the merge, not at it"
    );
    let read = poll_each(&w, &mut core, |id| {
        if id == b { "CONFLICTING" } else { "MERGEABLE" }
    });
    assert_eq!(read, [b]);
    assert!(load(&core, b).pr.unwrap().conflict);
    assert!(
        core.derived(b)
            .unwrap()
            .flags
            .iter()
            .any(|f| f.reason == FlagReason::PrConflict)
    );
}

/// F1: a sync within the minute after a merge reads at once; the read a minute after the merge
/// still comes, since the first may see GitHub's cached `MERGEABLE`.
#[test]
fn sync_after_merge_reads_now_and_again_a_minute_after_it() {
    let w = World::new();
    let (mut core, a, b) = merge_beside_open_pr(&w);
    request(&mut core, a, "m3");
    let merged = w.now();
    let ok = Ok(pr_round("OPEN", HEAD));
    assert!(run_merge(&w, &mut core, vec![ok, Ok(merged_round(MERGE))]));
    let synced = w.advance(5 * SEC);
    assert_eq!(core.ci_read_now(0), (1, None), "the sync reads at once");
    assert_eq!(core.ci_due(), Some(synced));
    assert_eq!(poll_each(&w, &mut core, |_| "MERGEABLE"), [b]);
    assert!(!load(&core, b).pr.unwrap().conflict);
    assert_eq!(core.ci_due(), Some(Millis(merged.0 + MIN)), "read again");
    assert_eq!(poll_each(&w, &mut core, |_| "CONFLICTING"), [b]);
    assert!(load(&core, b).pr.unwrap().conflict);
}
