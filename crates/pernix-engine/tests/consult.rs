//! experts task 3: pernixd records consultation lines, saves turn ends from `worktree.ps`,
//! reads closed terminals only from good `terminal.list` reads, closes idle expert terminals
//! whose asker is gone, and raises `ExpertWaiting` (D6a 3-5a, D11, D16 4).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Duration;

use pernix_engine::core::RepoState;
use pernix_engine::events::Since;
use pernix_engine::orca::Published;
use pernix_engine::roots::Root;
use pernix_engine::watch::{CHANNEL, KeyRef, SLICE, WatchArgs};
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    ContentHash, parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key,
    parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::wire::ProjectCommand;
use pernix_model::{
    Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, ConsultFile, ConsultId,
    ConsultLine, ConsultPost, CreateItem, ExpertRef, FailReason, FlagKind, FlagReason, ItemId,
    ItemType, Millis, ProjectEventId, StartArgs, StartAssignee, Status, TurnOutcome,
};
use pernix_orca::fake::{FakeRuntime, Script};
use pernix_orca::{CliEnv, Method, Project, Reader, Sections, Snapshot, Timeouts};
use serde_json::{Value, json};
use testutil::Scratch;
use tokio::sync::mpsc;

/// The expert's terminal and the asker's.
const E: &str = "term_00000000-0000-4000-8000-0000000000e1";
const A: &str = "term_00000000-0000-4000-8000-0000000000a1";
/// `submit.enteredAt` of the send (Orca wall clock).
const SENT: i64 = 1_766_660_000_000;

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
struct Counter(AtomicU64);
impl Entropy for Counter {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x5a][..chunk.len()]);
        }
    }
}

struct Env {
    s: Scratch,
    main: PathBuf,
    clock: Arc<TestClock>,
    ent: Arc<Counter>,
    /// Fixture dir the fake serves: `terminal.list.json`, `worktree.ps.json`.
    fx: PathBuf,
    fake: FakeRuntime,
    reader: Reader,
    /// Reader clock: each `read` is a forced read 10 s after the last.
    mono: u64,
}

fn term(handle: &str, leaf: &str) -> Value {
    json!({"handle": handle, "tabId": "tab-1", "leafId": leaf, "worktreeId": "r1::/w",
        "connected": true, "writable": true, "orphaned": false})
}

fn agent_row(state: &str, started_at: i64, answer: &str, permission: bool) -> Value {
    let mut r = json!({"paneKey": "tab-1:leaf-e", "state": state, "agentType": "claude",
        "agentWait": null, "address": E, "stateStartedAt": started_at,
        "lastAssistantMessage": answer});
    if permission {
        r["programStatus"] = json!({"state": "blocked", "kind": "permission",
            "message": "approve Bash: touch /tmp/x"});
    }
    r
}

impl Env {
    fn new() -> Env {
        let s = Scratch::new();
        let main = s.repo("r");
        let fx = s.root.join("orca-fx");
        fs::create_dir_all(&fx).unwrap();
        let recorded =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orca/1.4.259");
        for e in fs::read_dir(&recorded).unwrap() {
            let p = e.unwrap().path();
            if p.is_file() {
                fs::copy(&p, fx.join(p.file_name().unwrap())).unwrap();
            }
        }
        let fake = FakeRuntime::start(&fx);
        let reader = Reader::new(pernix_orca::Config {
            user_data_dir: Some(fake.user_data_dir().to_owned()),
            orca_cli: Some(s.root.join("no-orca")),
            cli_env: CliEnv::default(),
            timeouts: Timeouts {
                socket: Duration::from_secs(2),
                worker_list: Duration::from_secs(2),
                cli: Duration::from_secs(2),
            },
        });
        let env = Env {
            s,
            main,
            clock: Arc::new(TestClock(AtomicI64::new(1_000_000))),
            ent: Arc::new(Counter::default()),
            fx,
            fake,
            reader,
            mono: 0,
        };
        env.terminals(&[E, A]);
        env.rows(&[]);
        env
    }

    fn terminals(&self, handles: &[&str]) {
        let rows: Vec<Value> = handles
            .iter()
            .enumerate()
            .map(|(i, h)| term(h, &format!("leaf-{i}")))
            .collect();
        fs::write(
            self.fx.join("terminal.list.json"),
            json!({ "terminals": rows }).to_string(),
        )
        .unwrap();
    }

    fn rows(&self, agents: &[Value]) {
        let ps = json!({"worktrees": [{"worktreeId": "r1::/w", "repoId": "r1", "path": "/w",
            "agents": agents}]});
        fs::write(self.fx.join("worktree.ps.json"), ps.to_string()).unwrap();
    }

    fn core(&self) -> Core {
        self.core_at(&self.main, "data")
    }

    /// A core over clone `main` with its own data dir: another computer of the same human.
    fn core_at(&self, main: &Path, data: &str) -> Core {
        let data = self.s.root.join(data);
        fs::create_dir_all(&data).unwrap();
        let (clear, set) = self.s.env();
        let cfg = Config {
            data: DataDir(data),
            cap: 2,
            git: pernix_store::GitEnv {
                clear,
                set,
                remove: Vec::new(),
                credential_filter: false,
            },
            orca: pernix_orca::Config {
                user_data_dir: Some(self.fake.user_data_dir().to_owned()),
                orca_cli: None,
                cli_env: CliEnv::default(),
                timeouts: Timeouts::default(),
            },
            orca_install_dir: None,
            clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
            entropy: Arc::clone(&self.ent) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        };
        let root = Root {
            orca_id: "pernix".into(),
            name: "".into(),
            path: main.to_owned(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(cfg, &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login("pernix", "alice", None).unwrap();
        }
        for (job, key) in core.first_jobs() {
            core.fold_first(&key, job.run(), self.clock.now());
        }
        let mut s = Snapshot::empty();
        s.projects.rows = vec![Project {
            id: "id-proj".into(),
            name: "proj".into(),
            repo_ids: vec!["pernix".into()].into(),
        }]
        .into();
        core.observe_projects(&Arc::new(s));
        core
    }

    /// One forced Orca read, applied as the API's `orca_changes` task does.
    fn read(&mut self, core: &mut Core) -> Published {
        self.mono += 10_000;
        self.reader.read_now(self.mono);
        self.reader.tick(self.mono);
        let p = Published::of(&self.reader, Sections::ALL, None, self.mono);
        core.watch_orca(&p.snap, &p.terms);
        p
    }

    /// `terminal.close` calls the fake received, with their handle.
    fn closes(&self) -> Vec<String> {
        self.fake
            .calls()
            .into_iter()
            .filter(|(m, _)| &**m == pernix_orca::CLOSE)
            .map(|(_, p)| serde_json::from_slice::<Value>(&p).unwrap()["terminal"].to_string())
            .collect()
    }

    /// `closes` once it holds `n`, waiting up to 5 s: closes run on their own thread.
    fn closes_wait(&self, n: usize) -> Vec<String> {
        for _ in 0..250 {
            if self.closes().len() >= n {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.closes()
    }
}

fn asker() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(A).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        foreman: false,
    })
}

/// A project expert and a Task item.
fn setup(core: &mut Core) -> (ItemId, ProjectEventId) {
    setup_as(core, Status::Draft)
}

fn setup_as(core: &mut Core, status: Status) -> (ItemId, ProjectEventId) {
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
            parse_idem_key("x1").unwrap(),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap()
        .id;
    let mut out = Vec::new();
    let id = core
        .create(
            CreateItem {
                priority: None,
                size: None,
                category: None,
                ty: ItemType::Task,
                needs_qa: Some(true),
                status,
                title: "Item".into(),
                description: "Body".into(),
                project: parse_project_key("proj").unwrap(),
                repo: parse_repo_key("pernix").unwrap(),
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
            },
            parse_idem_key("i1").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut |s: &str, _| Arc::from(s),
            &mut out,
        )
        .unwrap();
    (id, pe)
}

fn started(cs: ConsultId, turn: u32, pe: ProjectEventId) -> ConsultPost {
    ConsultPost::Started {
        id: cs,
        turn,
        at: Millis(SENT - 100),
        expert: ExpertRef::Project(pe),
        rev: None,
        terminal: parse_handle(E).unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    }
}

/// Posts `p` as `by` under a fresh `Idempotency-Key`, as the CLI does.
fn post(
    core: &mut Core,
    id: ItemId,
    p: ConsultPost,
    by: &Actor,
) -> Result<ConsultLine, pernix_engine::CoreError> {
    static N: AtomicU64 = AtomicU64::new(0);
    let key = format!("k{}", N.fetch_add(1, Ordering::Relaxed));
    core.consult_post(id, parse_idem_key(&key).unwrap(), p, by)
}

fn sent(cs: ConsultId, turn: u32) -> ConsultLine {
    ConsultLine::Sent {
        id: cs,
        turn,
        sent_at: Millis(SENT),
        git: None,
    }
}

/// Opens session `cs_…` with turn 1 started and sent by the asker; returns its id.
fn ask(core: &mut Core, id: ItemId, pe: ProjectEventId) -> ConsultId {
    let cs = ConsultId::from_raw([7; 5]);
    post(core, id, started(cs, 1, pe), &asker()).unwrap();
    core.consult_append(id, sent(cs, 1)).unwrap();
    cs
}

/// The sessions as the CLI listener reads them.
fn sessions(core: &mut Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    core.consultations(id, None, true, &mut out).unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn ended(core: &mut Core, id: ItemId) -> Vec<TurnOutcome> {
    let mut out = Vec::new();
    core.consultations(id, None, true, &mut out).unwrap();
    let v: Value = serde_json::from_slice(&out).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["turns"].as_array().unwrap().clone())
        .filter(|t| !t["endedAt"].is_null())
        .map(|t| match t["answer"].as_str() {
            Some(a) => TurnOutcome::Answered {
                a: a.into(),
                cut: t["cut"].as_bool().unwrap(),
            },
            None => TurnOutcome::Failed {
                reason: serde_json::from_value(t["failed"].clone()).unwrap(),
            },
        })
        .collect()
}

/// The four fields task 8 added: `expertModel`, `askerRole` (the asker is the item's
/// coordinator), `files` and `stoppedBy`; task 5's `sentAt` and `sentGit`, only on the CLI
/// listener (review CTR-6), and the asker on each turn (CTR-1).
#[test]
fn sessions_carry_model_role_files_and_who_stopped() {
    let env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup_as(&mut core, Status::Planned);
    let Actor::Agent(me) = asker() else {
        unreachable!()
    };
    let start = CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: parse_task_id("task_000000000001").unwrap(),
            worktree: "/wt".into(),
            actor: me,
            once: None,
        }),
        capacity_override: None,
        quote: None,
    });
    let cmd = Command {
        key: parse_idem_key("st").unwrap(),
        kind: start,
    };
    core.command(
        id,
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut |s: &str, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap();
    let mut line = started(ConsultId::from_raw([0; 5]), 1, pe);
    if let ConsultPost::Started { files, .. } = &mut line {
        files.push(ConsultFile {
            name: "design.md".into(),
            bytes: 61_000,
            sha256: ContentHash([0; 32]),
        });
    }
    let cs = post(&mut core, id, line, &asker()).unwrap().id();
    let git = pernix_model::GitSnapshot {
        root: "/wt".into(),
        files: vec![pernix_model::GitFile {
            path: "src/a.rs".into(),
            sha256: Some(ContentHash([1; 32])),
        }],
    };
    let sent = ConsultLine::Sent {
        id: cs,
        turn: 1,
        sent_at: Millis(SENT),
        git: Some(git.clone()),
    };
    core.consult_append(id, sent).unwrap();
    let stop = ConsultLine::Stop {
        id: cs,
        turn: 1,
        at: Millis(SENT),
        by: Actor::Human,
    };
    core.consult_append(id, stop).unwrap();
    let v = sessions(&mut core, id);
    let s = &v[0];
    // CLI-only fields for `pernix expert wait` (task 5): sent time, sent snapshot.
    assert_eq!(s["turns"][0]["sentAt"], SENT, "{s}");
    assert_eq!(
        s["turns"][0]["sentGit"],
        serde_json::to_value(&git).unwrap()
    );
    let mut ui = Vec::new();
    core.consultations(id, None, false, &mut ui).unwrap();
    let ui: Value = serde_json::from_slice(&ui).unwrap();
    let t = ui[0]["turns"][0].as_object().unwrap();
    assert!(
        !t.contains_key("sentAt") && !t.contains_key("sentGit"),
        "{ui}"
    );
    assert_eq!(s["expertName"], "PostgreSQL DBA", "{s}");
    assert_eq!(s["expertAgent"], "claude", "{s}");
    assert_eq!(s["expertModel"], "opus", "{s}");
    assert_eq!(s["turns"][0]["askerRole"], "coordinator", "{s}");
    assert_eq!(s["turns"][0]["asker"]["agent"]["handle"], A, "{s}");
    assert_eq!(
        s["turns"][0]["files"],
        json!([{ "name": "design.md", "bytes": 61_000 }])
    );
    assert_eq!(
        s["turns"][0]["stoppedBy"],
        serde_json::to_value(pernix_model::wire::ActorView::Human).unwrap()
    );
}

fn waiting_flag(core: &Core, id: ItemId) -> Option<FlagReason> {
    core.derived(id)?
        .flags
        .get(FlagKind::WaitingHuman)
        .map(|f| f.reason)
}

/// Lines persist across a core reopen; `sessions` shows answering, waiting, stopping, the
/// answer and a failure. One `consultation` event per append reaches UI streams and nothing
/// reaches a subscribed `pernix watch` stream.
#[test]
fn lines_persist_stream_to_ui_only_and_show_each_state() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    let p = env.read(&mut core);

    // A watcher of the item, armed as the asker's terminal.
    let row = p
        .snap
        .terminals
        .rows
        .iter()
        .find(|t| &*t.handle == A)
        .unwrap()
        .clone();
    let me = asker();
    let a = WatchArgs {
        items: vec![id],
        ..WatchArgs::default()
    };
    let (tx, mut rx) = mpsc::channel(CHANNEL);
    let k = KeyRef {
        actor: &me,
        pane: Some(&row.pane_key),
        pty: row.pty_id.as_deref(),
        wt: Some(&row.worktree_id),
    };
    let sid = core
        .watch_arm_begin(k, &a, &p.snap, &p.terms, tx)
        .unwrap()
        .sid;
    while core.watch_arm_slice(sid, SLICE) {}
    core.watch_arm_finish(sid);
    let before = core.log().since(core.log().boot(), 0);
    let Since::Replay(it) = before else { panic!() };
    let from = it.last().map_or(0, |e| e.pos);

    let cs = ask(&mut core, id, pe);
    let s = sessions(&mut core, id);
    assert_eq!(s[0]["id"], cs.to_string());
    assert_eq!(s[0]["live"], "answering");
    assert_eq!(s[0]["turns"][0]["asker"]["agent"]["handle"], A);
    assert_eq!(s[0]["terminal"], E, "open on this machine");

    env.rows(&[agent_row("waiting", SENT + 300, "", true)]);
    env.read(&mut core);
    assert_eq!(sessions(&mut core, id)[0]["live"], "waiting");

    let stop = ConsultLine::Stop {
        id: cs,
        turn: 1,
        at: Millis(SENT + 400),
        by: Actor::Human,
    };
    core.consult_append(id, stop).unwrap();
    assert_eq!(sessions(&mut core, id)[0]["live"], "stopping");
    let end = ConsultLine::Ended {
        id: cs,
        turn: 1,
        at: Millis(SENT + 500),
        outcome: TurnOutcome::Failed {
            reason: FailReason::Stopped,
        },
        ms: 0,
        changed_while_working: None,
        whole_wait: false,
    };
    core.consult_append(id, end).unwrap();
    post(&mut core, id, started(cs, 2, pe), &asker()).unwrap();
    core.consult_append(id, sent(cs, 2)).unwrap();
    let answer = ConsultLine::Ended {
        id: cs,
        turn: 2,
        at: Millis(SENT + 900),
        outcome: TurnOutcome::Answered {
            a: "Use a partial index.".into(),
            cut: false,
        },
        ms: 9,
        changed_while_working: Some(vec!["src/a.rs".into()]),
        whole_wait: true,
    };
    core.consult_append(id, answer).unwrap();

    // Seven appends and the waiting row: eight `consultation` frames on the UI ring, none on
    // the watch stream.
    let Since::Replay(it) = core.log().since(core.log().boot(), from) else {
        panic!()
    };
    let kinds: Vec<String> = it
        .map(|e| {
            let t = std::str::from_utf8(&e.frame).unwrap();
            let d = t.lines().find_map(|l| l.strip_prefix("data: ")).unwrap();
            serde_json::from_str::<Value>(d).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    let n = kinds.iter().filter(|k| *k == "consultation").count();
    assert_eq!(n, 8, "{kinds:?}");
    assert_eq!(kinds.len(), 8, "no history line: {kinds:?}");
    let watched: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert!(
        !watched
            .iter()
            .any(|b| std::str::from_utf8(b).unwrap().contains("consultation")),
        "{watched:?}"
    );

    let want = sessions(&mut core, id);
    drop(core);
    let mut core = env.core();
    let got = sessions(&mut core, id);
    assert_eq!(got[0]["turns"], want[0]["turns"]);
    let t = &got[0]["turns"];
    assert_eq!(t[0]["failed"], "stopped");
    assert_eq!(t[1]["answer"], "Use a partial index.");
    assert_eq!(t[1]["changedWhileWorking"], json!(["src/a.rs"]));
    assert!(got[0]["live"].is_null(), "no open turn");
}

/// D6a 3: pernixd ends the turn from the `worktree.ps` row when no CLI posts it; the old
/// `done` row of the previous turn does not end it; a later `ended` adds only
/// its changed files list.
#[test]
fn pernixd_saves_the_answer_and_second_ended_adds_only_its_list() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    let cs = ask(&mut core, id, pe);
    env.rows(&[agent_row("done", SENT - 5, "old answer", false)]);
    env.read(&mut core);
    assert_eq!(ended(&mut core, id), []);
    env.rows(&[agent_row(
        "done",
        SENT + 3394,
        "Use a partial index.",
        false,
    )]);
    env.read(&mut core);
    let want = TurnOutcome::Answered {
        a: "Use a partial index.".into(),
        cut: false,
    };
    assert_eq!(ended(&mut core, id), std::slice::from_ref(&want));
    let late = ConsultLine::Ended {
        id: cs,
        turn: 1,
        at: Millis(SENT + 9000),
        outcome: TurnOutcome::Answered {
            a: "a later read".into(),
            cut: false,
        },
        ms: 1,
        changed_while_working: Some(Vec::new()),
        whole_wait: true,
    };
    let got = core.consult_append(id, late).unwrap();
    assert!(
        matches!(&got, ConsultLine::Ended { outcome, ms: 3394, .. } if *outcome == want),
        "{got:?}"
    );
    assert_eq!(ended(&mut core, id), [want]);
    // The late reader compared the snapshots: its list joins the recorded end.
    let s = sessions(&mut core, id);
    assert_eq!(s[0]["turns"][0]["changedWhileWorking"], json!([]));
}

/// D6a 4: a handle missing from a failed read or while Orca is unreachable decides nothing;
/// the next good read without it ends the turn `failed: closed`.
#[test]
fn closed_only_after_a_good_terminal_list() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.rows(&[agent_row("working", SENT + 10, "", false)]);
    env.read(&mut core);
    env.terminals(&[A]);
    env.rows(&[]);
    env.fake.script(
        Method::TerminalList,
        Script::Error {
            code: "internal".into(),
            message: "fake: failed read".into(),
        },
    );
    env.read(&mut core);
    assert_eq!(ended(&mut core, id), [], "failed read");
    env.fake.stop();
    env.read(&mut core);
    assert_eq!(ended(&mut core, id), [], "Orca unreachable");
    env.fake.resume();
    for _ in 0..20 {
        env.read(&mut core);
        if !ended(&mut core, id).is_empty() {
            break;
        }
    }
    assert_eq!(
        ended(&mut core, id),
        [TurnOutcome::Failed {
            reason: FailReason::Closed
        }]
    );
}

/// D6a 4: the last row seen ended the turn, then the handle went: the answer stands.
#[test]
fn done_row_then_handle_gone_is_answered() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.rows(&[agent_row("done", SENT + 50, "Yes.", false)]);
    env.read(&mut core);
    env.terminals(&[A]);
    env.rows(&[]);
    env.read(&mut core);
    assert_eq!(
        ended(&mut core, id),
        [TurnOutcome::Answered {
            a: "Yes.".into(),
            cut: false
        }]
    );
}

/// D8: a `done` row after the send with no text is `failed: no-answer`; the terminal stays.
#[test]
fn done_row_without_text_is_no_answer_and_keeps_the_terminal() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.rows(&[agent_row("done", SENT + 50, "", false)]);
    env.read(&mut core);
    assert_eq!(
        ended(&mut core, id),
        [TurnOutcome::Failed {
            reason: FailReason::NoAnswer
        }]
    );
    assert_eq!(env.closes(), Vec::<String>::new());
}

/// D16 4: the asker's terminal is gone and the expert's has no open turn: pernixd closes it
/// once; never while a turn is open.
#[test]
fn asker_gone_closes_the_idle_expert_terminal() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.terminals(&[E]);
    env.rows(&[agent_row("working", SENT + 10, "", false)]);
    env.read(&mut core);
    assert_eq!(env.closes(), Vec::<String>::new(), "turn open");
    env.rows(&[agent_row("done", SENT + 50, "Yes.", false)]);
    env.read(&mut core);
    env.terminals(&[E, "term_00000000-0000-4000-8000-0000000000b2"]);
    env.read(&mut core);
    assert_eq!(env.closes_wait(1), [format!("\"{E}\"")]);
    env.terminals(&[E]);
    env.read(&mut core);
    assert_eq!(env.closes().len(), 1, "once");
}

/// D16 2 and 4: a `terminal.close` that fails is tried again on the next publish.
#[test]
fn failed_close_is_retried() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.rows(&[agent_row("done", SENT + 50, "Yes.", false)]);
    env.read(&mut core);
    env.terminals(&[E]);
    env.fake.focus_error("internal");
    env.read(&mut core);
    assert_eq!(env.closes_wait(1).len(), 1, "failed close");
    // The failure comes back from the closer thread; a later publish sends it again.
    for _ in 0..250 {
        env.read(&mut core);
        if env.closes().len() >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(env.closes().len(), 2, "retried");
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(20));
        env.read(&mut core);
    }
    assert_eq!(env.closes().len(), 2, "once closed");
}

/// D6a 5a: a waiting row raises `WaitingHuman` `ExpertWaiting`; a `done` row clears it. Both
/// `consultation` events name the session.
#[test]
fn waiting_row_raises_expert_waiting_and_done_clears_it() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    let cs = ask(&mut core, id, pe);
    assert_eq!(waiting_flag(&core, id), None);
    let Since::Replay(it) = core.log().since(core.log().boot(), 0) else {
        panic!()
    };
    let from = it.last().map_or(0, |e| e.pos);
    env.rows(&[agent_row("waiting", SENT + 300, "", true)]);
    env.read(&mut core);
    assert_eq!(waiting_flag(&core, id), Some(FlagReason::ExpertWaiting(cs)));
    env.rows(&[agent_row("done", SENT + 900, "Approved and done.", false)]);
    env.read(&mut core);
    assert_eq!(waiting_flag(&core, id), None);
    let Since::Replay(it) = core.log().since(core.log().boot(), from) else {
        panic!()
    };
    let frames: Vec<String> = it
        .map(|e| String::from_utf8(e.frame.to_vec()).unwrap())
        .filter(|f| f.contains("\"kind\":\"consultation\""))
        .collect();
    assert_eq!(frames.len(), 3, "raise, end, clear: {frames:?}");
    for f in &frames {
        assert!(f.contains(&cs.to_string()), "{f}");
    }
}

/// Pause (#255): an expert turn in a paused project is refused as every agent start, nothing
/// written.
#[test]
fn started_in_a_paused_project_is_refused() {
    let env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup_as(&mut core, Status::Planned);
    let req = pernix_model::wire::PauseRequest {
        projects: vec!["proj".to_owned()],
        reason: None,
        quote: None,
    };
    core.pause(req, &Actor::Human).unwrap();
    let r = post(
        &mut core,
        id,
        started(ConsultId::from_raw([0; 5]), 1, pe),
        &asker(),
    );
    assert!(
        matches!(
            r,
            Err(pernix_engine::CoreError::Rule(
                pernix_model::RuleError::ProjectPaused { .. }
            ))
        ),
        "{r:?}"
    );
    assert_eq!(sessions(&mut core, id), json!([]));
}

fn expert_terminal() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(E).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        foreman: false,
    })
}

/// Review DATA-6: abandoning the item ends its open turn as stopped and closes the terminal;
/// nothing is left open on the sealed item.
#[test]
fn seal_ends_open_turns_as_stopped_and_closes() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.terminals(&[E, A]);
    env.read(&mut core);
    let abandon = CommandKind::Move(pernix_model::MoveArgs {
        to: Status::Abandoned,
        reason: Some("gone".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    let cmd = Command {
        key: parse_idem_key("ab").unwrap(),
        kind: abandon,
    };
    core.command(
        id,
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut |s: &str, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        ended(&mut core, id),
        [TurnOutcome::Failed {
            reason: FailReason::Stopped
        }]
    );
    assert!(sessions(&mut core, id)[0]["live"].is_null());
    assert_eq!(env.closes_wait(1), [format!("\"{E}\"")]);
}

/// Review DATA-6 with T19 (it_a420aa4cb8): Done without a pull request seals the item, so its
/// open expert turn ends as stopped and the expert's terminal closes.
#[test]
fn done_without_a_pr_ends_open_turns() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.terminals(&[E, A]);
    env.read(&mut core);
    let done = CommandKind::Move(pernix_model::MoveArgs {
        to: Status::Done,
        reason: Some("done by hand".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    let cmd = Command {
        key: parse_idem_key("t19").unwrap(),
        kind: done,
    };
    core.command(
        id,
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut |s: &str, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        ended(&mut core, id),
        [TurnOutcome::Failed {
            reason: FailReason::Stopped
        }]
    );
    assert!(sessions(&mut core, id)[0]["live"].is_null());
    assert_eq!(env.closes_wait(1), [format!("\"{E}\"")]);
}

/// Review API-5: an expert terminal of one item cannot start an expert on another item.
#[test]
fn expert_terminal_cannot_start_an_expert_on_another_item() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    ask(&mut core, id, pe);
    env.read(&mut core);
    let other = core
        .create(
            CreateItem {
                priority: None,
                size: None,
                category: None,
                ty: ItemType::Task,
                needs_qa: Some(true),
                status: Status::Draft,
                title: "Other".into(),
                description: "Body".into(),
                project: parse_project_key("proj").unwrap(),
                repo: parse_repo_key("pernix").unwrap(),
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
            },
            parse_idem_key("i2").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut |s: &str, _| Arc::from(s),
            &mut Vec::new(),
        )
        .unwrap();
    let r = core.expert_start(other, "PostgreSQL DBA", None, &expert_terminal());
    assert!(
        matches!(
            r,
            Err(pernix_engine::CoreError::Rule(
                pernix_model::RuleError::Consult {
                    code: pernix_model::ConsultRefusal::ExpertAsksExpert
                }
            ))
        ),
        "{r:?}"
    );
    assert!(
        core.expert_start(other, "PostgreSQL DBA", None, &asker())
            .is_ok()
    );
}

/// Review CTR-3: pernixd records the expert's name, rev and unit; a follow-up into the live
/// terminal keeps those of the last turn after an edit, a new terminal takes the edit.
#[test]
fn follow_up_into_the_live_terminal_keeps_the_rev() {
    let env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    let cs = ask(&mut core, id, pe);
    let edit = ProjectCommand::EditExpert {
        expert: pe,
        name: None,
        description: None,
        instructions: Some("You are a careful DBA.".into()),
        agent: None,
        reason: None,
    };
    let rev2 = core
        .project_command(
            &parse_project_key("proj").unwrap(),
            &edit,
            parse_idem_key("x2").unwrap(),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap()
        .id;
    let answer = |turn| ConsultLine::Ended {
        id: cs,
        turn,
        at: Millis(SENT + 10),
        outcome: TurnOutcome::Answered {
            a: "Yes.".into(),
            cut: false,
        },
        ms: 1,
        changed_while_working: None,
        whole_wait: false,
    };
    core.consult_append(id, answer(1)).unwrap();
    let rev_of = |l: &ConsultLine| match l {
        ConsultLine::Started { rev, name, .. } => {
            assert_eq!(&**name, "PostgreSQL DBA");
            *rev
        }
        _ => unreachable!(),
    };
    let same = post(&mut core, id, started(cs, 2, pe), &asker()).unwrap();
    assert_eq!(rev_of(&same), Some(pe), "same terminal keeps the rev");
    core.consult_append(id, answer(2)).unwrap();
    let mut fresh = started(cs, 3, pe);
    if let ConsultPost::Started { terminal, .. } = &mut fresh {
        *terminal = parse_handle("term_00000000-0000-4000-8000-0000000000e2").unwrap();
    }
    let new = post(&mut core, id, fresh.clone(), &asker()).unwrap();
    assert_eq!(rev_of(&new), Some(rev2), "a new terminal takes the edit");
    core.consult_append(id, answer(3)).unwrap();
    // Review CTR-2: a new terminal records the definition it got, the posted rev, not the newest.
    let with_rev = |turn, r, t: &str| match fresh.clone() {
        ConsultPost::Started {
            id,
            at,
            expert,
            q,
            files,
            ..
        } => ConsultPost::Started {
            id,
            turn,
            at,
            expert,
            rev: Some(r),
            terminal: parse_handle(t).unwrap(),
            q,
            files,
        },
        _ => unreachable!(),
    };
    let old = post(
        &mut core,
        id,
        with_rev(4, pe, "term_00000000-0000-4000-8000-0000000000e3"),
        &asker(),
    )
    .unwrap();
    assert_eq!(rev_of(&old), Some(pe), "the posted rev is recorded");
    core.consult_append(id, answer(4)).unwrap();
    let other = ProjectCommand::AddExpert {
        name: "Mongo DBA".into(),
        description: "Documents".into(),
        instructions: "You know Mongo.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    let other = core
        .project_command(
            &parse_project_key("proj").unwrap(),
            &other,
            parse_idem_key("x3").unwrap(),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap()
        .id;
    assert!(
        post(
            &mut core,
            id,
            with_rev(5, other, "term_00000000-0000-4000-8000-0000000000e4"),
            &asker()
        )
        .is_err(),
        "a rev of another expert is refused"
    );
}

/// `from` commits and pushes, `to` fetches and merges.
fn sync(env: &Env, from: &mut Core, to: &mut Core) {
    env.clock.0.fetch_add(1_000, Ordering::Relaxed);
    let now = env.clock.now();
    from.commit_due(now, true);
    let (job, key) = from.push_job(0).expect("push");
    from.fold_push(&key, job.run(), now);
    let (job, key) = to.fetch_job(0).expect("fetch");
    to.fold_fetch(&key, job.run(), now);
}

/// This computer (`mac-a`, the expert's) and another one (`mac-b`) of one remote.
fn two_computers(env: &Env) -> (Core, Core) {
    let bare = env.s.bare("remote.git");
    env.s.ok(
        &env.main,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    env.s.ok(&env.main, &["push", "-q", "origin", "main"]);
    env.s.ok(&env.main, &["config", "pernix.machine", "mac-a"]);
    let other = env.s.clone(&bare, "b");
    env.s.ok(&other, &["config", "pernix.machine", "mac-b"]);
    let mut a = env.core();
    assert!(a.set_push("pernix", true).unwrap());
    let mut b = env.core_at(&other, "data-b");
    assert!(b.set_push("pernix", true).unwrap());
    (a, b)
}

/// Review DATA-3: a stop line another computer recorded reaches this computer's watch through
/// the merge, and the expert's terminal closes here.
#[test]
fn merged_stop_closes_the_expert_terminal() {
    let mut env = Env::new();
    let (mut a, mut b) = two_computers(&env);
    let (id, pe) = setup(&mut a);
    let cs = ask(&mut a, id, pe);
    env.read(&mut a);
    sync(&env, &mut a, &mut b);
    b.consult_stop(id, cs, &Actor::Human, None).unwrap();
    sync(&env, &mut b, &mut a);
    assert_eq!(
        ended(&mut a, id),
        [TurnOutcome::Failed {
            reason: FailReason::Stopped
        }]
    );
    env.read(&mut a);
    assert_eq!(env.closes_wait(1), [format!("\"{E}\"")]);
}

/// Review DATA-3, R2-1: another computer seals the item while the expert's terminal here is
/// idle; the merge closes it, and so does a restart while Orca still lists it.
#[test]
fn merged_seal_closes_the_idle_expert_terminal_also_after_a_restart() {
    let mut env = Env::new();
    let (mut a, mut b) = two_computers(&env);
    let (id, pe) = setup(&mut a);
    ask(&mut a, id, pe);
    env.rows(&[agent_row("done", SENT + 50, "Yes.", false)]);
    env.read(&mut a);
    assert!(matches!(
        ended(&mut a, id)[..],
        [TurnOutcome::Answered { .. }]
    ));
    sync(&env, &mut a, &mut b);
    let abandon = CommandKind::Move(pernix_model::MoveArgs {
        to: Status::Abandoned,
        reason: Some("gone".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    let cmd = Command {
        key: parse_idem_key("ab").unwrap(),
        kind: abandon,
    };
    b.command(
        id,
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut |s: &str, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap();
    sync(&env, &mut b, &mut a);
    env.read(&mut a);
    assert_eq!(env.closes_wait(1), [format!("\"{E}\"")]);
    drop(a);
    let mut a = env.core();
    env.read(&mut a);
    assert_eq!(env.closes_wait(2).len(), 2, "after a restart");
}

/// Review R2-4: a question that did not reach the live terminal ends `not-sent`; the watch keeps
/// the terminal for the next question.
#[test]
fn not_sent_keeps_the_expert_terminal() {
    let mut env = Env::new();
    let mut core = env.core();
    let (id, pe) = setup(&mut core);
    let cs = ask(&mut core, id, pe);
    let end = ConsultLine::Ended {
        id: cs,
        turn: 1,
        at: Millis(SENT + 5),
        outcome: TurnOutcome::Failed {
            reason: FailReason::NotSent,
        },
        ms: 0,
        changed_while_working: None,
        whole_wait: false,
    };
    core.consult_append(id, end).unwrap();
    for _ in 0..3 {
        env.read(&mut core);
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(env.closes(), Vec::<String>::new());
}

/// Computer `a` asks its global expert "Mongo DBA" on item `id` (one turn, answered) and syncs
/// the record to computer `b`, which has no global expert. Returns the post `a` made.
fn ask_global_then_sync(env: &Env, a: &mut Core, b: &mut Core) -> (ItemId, ConsultPost) {
    let (id, _) = setup(a);
    let add = ProjectCommand::AddExpert {
        name: "Mongo DBA".into(),
        description: "Documents".into(),
        instructions: "You are a Mongo DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    a.global_expert_command(
        &add,
        parse_idem_key("g1").unwrap(),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    let start = a.expert_start(id, "Mongo DBA", None, &asker()).unwrap();
    assert_eq!(start.expert, ExpertRef::Global);
    let cs = ConsultId::from_raw([9; 5]);
    let p = ConsultPost::Started {
        id: cs,
        turn: 1,
        at: Millis(SENT - 100),
        expert: start.expert,
        rev: Some(start.rev),
        terminal: parse_handle(E).unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    };
    let line = post(a, id, p.clone(), &asker()).unwrap();
    assert!(
        matches!(&line, ConsultLine::Started { expert: ExpertRef::Global, rev, .. }
            if *rev == Some(start.rev)),
        "{line:?}"
    );
    a.consult_append(id, sent(cs, 1)).unwrap();
    let end = ConsultLine::Ended {
        id: cs,
        turn: 1,
        at: Millis(SENT + 10),
        outcome: TurnOutcome::Answered {
            a: "Use a compound index.".into(),
            cut: false,
        },
        ms: 1,
        changed_while_working: None,
        whole_wait: true,
    };
    a.consult_append(id, end).unwrap();
    sync(env, a, b);
    (id, p)
}

/// Global-experts R4.2, R4.3, R4.6: on the other computer the lookup gives the expert as
/// elsewhere with the computer, the chat carries `from` and reads in full; here it has no `from`.
#[test]
fn global_chat_from_another_computer_is_elsewhere_and_readable() {
    let env = Env::new();
    let (mut a, mut b) = two_computers(&env);
    let (id, _) = ask_global_then_sync(&env, &mut a, &mut b);
    let mut out = Vec::new();
    b.experts_lookup(
        &pernix_engine::project::ExpertScope::Item(id),
        false,
        &mut out,
    )
    .unwrap();
    let rows: Value = serde_json::from_slice(&out).unwrap();
    let mongo: Vec<&Value> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["name"] == "Mongo DBA")
        .collect();
    assert_eq!(mongo.len(), 1, "{rows}");
    assert_eq!(mongo[0]["scope"], "elsewhere");
    assert_eq!(mongo[0]["machine"], "mac-a");
    let there = sessions(&mut b, id);
    assert_eq!(there[0]["from"], "mac-a", "{there}");
    assert_eq!(there[0]["expertName"], "Mongo DBA");
    assert_eq!(there[0]["turns"][0]["q"], "Which index?");
    assert_eq!(there[0]["turns"][0]["answer"], "Use a compound index.");
    assert!(sessions(&mut a, id)[0].get("from").is_none());
}

/// Global-experts R4.4: an ask of an expert only on another computer is refused, by name and
/// by a raw post of its rev, and no line is written.
#[test]
fn ask_of_an_expert_elsewhere_is_refused() {
    let env = Env::new();
    let (mut a, mut b) = two_computers(&env);
    let (id, p) = ask_global_then_sync(&env, &mut a, &mut b);
    let before = sessions(&mut b, id);
    let r = b.expert_start(id, "Mongo DBA", None, &asker());
    assert!(
        matches!(r, Err(pernix_engine::CoreError::NoEntry("expert"))),
        "{r:?}"
    );
    let mut again = p;
    if let ConsultPost::Started { id: cs, .. } = &mut again {
        *cs = ConsultId::from_raw([8; 5]);
    }
    let r = post(&mut b, id, again, &asker());
    assert!(
        matches!(r, Err(pernix_engine::CoreError::NoEntry("expert"))),
        "{r:?}"
    );
    assert_eq!(sessions(&mut b, id), before);
}

/// Creates a Planned Task item and starts it for the agent on terminal `E`, as the human.
fn start_agent(core: &mut Core) -> ItemId {
    let mut out = Vec::new();
    let create = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(true),
        status: Status::Planned,
        title: "Agent".into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key("pernix").unwrap(),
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
    let id = core
        .create(
            create,
            parse_idem_key("ia").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut |s: &str, _| Arc::from(s),
            &mut out,
        )
        .unwrap();
    let assignee = StartAssignee::Agent(AssignmentStart {
        dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
        task: parse_task_id("task_000000000001").unwrap(),
        worktree: "/wt".into(),
        actor: AgentActor {
            handle: parse_handle(E).unwrap(),
            agent: parse_agent_name("claude").unwrap(),
            model: None,
            foreman: false,
        },
        once: None,
    });
    let start = StartArgs {
        assignee,
        capacity_override: None,
        quote: None,
    };
    let cmd = Command {
        key: parse_idem_key("is").unwrap(),
        kind: CommandKind::Start(start),
    };
    core.command(
        id,
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut |s: &str, _| Arc::from(s),
        &mut Vec::new(),
    )
    .unwrap();
    id
}

fn item_json(core: &mut Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    core.item(
        id,
        &Actor::Human,
        Channel::CliHuman,
        &mut |s: &str, _| Arc::from(s),
        &mut out,
    )
    .unwrap();
    serde_json::from_slice(&out).unwrap()
}

/// Reads Orca on `core` 20 times with the agent's terminal gone; returns the reasons of the
/// `attention` lines a watcher of `id` got.
fn gone_lines(env: &mut Env, core: &mut Core, id: ItemId) -> Vec<Value> {
    env.terminals(&[A]);
    let p = env.read(core);
    let a = WatchArgs {
        items: vec![id],
        ..WatchArgs::default()
    };
    let (tx, mut rx) = mpsc::channel(CHANNEL);
    let me = asker();
    let k = KeyRef {
        actor: &me,
        pane: None,
        pty: None,
        wt: None,
    };
    let sid = core
        .watch_arm_begin(k, &a, &p.snap, &p.terms, tx)
        .unwrap()
        .sid;
    while core.watch_arm_slice(sid, SLICE) {}
    core.watch_arm_finish(sid);
    for _ in 0..20 {
        let p = env.read(core);
        core.observe_orca(&p);
    }
    std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|b| {
            let t = std::str::from_utf8(&b).unwrap();
            let d = t.lines().find_map(|l| l.strip_prefix("data: "))?;
            let v: Value = serde_json::from_str(d).unwrap();
            (v["kind"] == "attention").then(|| v["detail"]["attention"]["reason"].clone())
        })
        .collect()
}

/// F18 (R12.2, R12.3): `mac-a` starts an agent, and `mac-b`'s Orca has no such terminal. `mac-b`
/// keeps the record open, ends nothing, raises no flag and sends no dead-worker line. In 40 more
/// minutes it does not judge the item either: no line, no `standing`, no red.
#[test]
fn second_computer_keeps_the_agent_it_cannot_see() {
    let mut env = Env::new();
    let (mut a, mut b) = two_computers(&env);
    let id = start_agent(&mut a);
    sync(&env, &mut a, &mut b);
    let lines = gone_lines(&mut env, &mut b, id);
    assert!(lines.is_empty(), "{lines:?}");
    for _ in 0..80 {
        env.clock.0.fetch_add(30_000, Ordering::Relaxed);
        b.bell_job(env.clock.now());
    }
    let v = item_json(&mut b, id);
    assert!(v["standing"].is_null(), "{v}");
    assert_eq!(v["flags"], serde_json::json!([]));
    assert!(v["assignments"][0]["end"].is_null(), "{v}");
    assert!(
        v["history"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["actor"] != "system"),
        "{v}"
    );
    assert!(
        b.derived(id)
            .unwrap()
            .flags
            .get(FlagKind::Attention)
            .is_none()
    );
}

/// Counter-check of F18 (R12.1): the computer that started the agent ends its record when the
/// terminal is gone.
#[test]
fn this_computer_ends_the_agent_whose_terminal_is_gone() {
    let mut env = Env::new();
    let (mut a, _b) = two_computers(&env);
    let id = start_agent(&mut a);
    env.terminals(&[A]);
    for _ in 0..20 {
        let p = env.read(&mut a);
        a.observe_orca(&p);
        if item_json(&mut a, id)["assignments"][0]["end"]["reason"] == "dropped" {
            break;
        }
    }
    let v = item_json(&mut a, id);
    assert_eq!(v["assignments"][0]["end"]["reason"], "dropped", "{v}");
    assert_eq!(
        v["history"].as_array().unwrap().last().unwrap()["actor"],
        "system"
    );
}

/// Counter-check of F18 (R12.5): the same record without a computer name, as an older pernixd
/// wrote it, still ends on `mac-b`.
#[test]
fn second_computer_ends_the_agent_of_a_record_without_a_computer() {
    let mut env = Env::new();
    let (mut a, mut b) = two_computers(&env);
    let id = start_agent(&mut a);
    env.clock.0.fetch_add(1_000, Ordering::Relaxed);
    let now = env.clock.now();
    a.commit_due(now, true);
    let (job, key) = a.push_job(0).expect("push");
    a.fold_push(&key, job.run(), now);
    // Take the name out of the pushed record before `mac-b` fetches it.
    let old = env.s.clone(&env.s.root.join("remote.git"), "old");
    env.s.ok(&old, &["checkout", "-q", "pernix"]);
    let files = env.s.ok(&old, &["ls-files", "*assignments.jsonl"]);
    let file = old.join(files.trim());
    let text = fs::read_to_string(&file).unwrap();
    let bare = text.replace(r#""m":"mac-a","#, "");
    assert_ne!(bare, text, "the record names mac-a");
    fs::write(&file, bare).unwrap();
    env.s.ok(&old, &["commit", "-qam", "older pernixd"]);
    env.s.ok(&old, &["push", "-q", "origin", "pernix"]);
    let (job, key) = b.fetch_job(0).expect("fetch");
    b.fold_fetch(&key, job.run(), now);
    let v = item_json(&mut b, id);
    assert!(v["assignments"][0]["end"].is_null(), "{v}");

    assert_eq!(gone_lines(&mut env, &mut b, id), ["terminal-gone"]);
    let v = item_json(&mut b, id);
    assert_eq!(v["assignments"][0]["end"]["reason"], "dropped", "{v}");
    assert_eq!(
        v["history"].as_array().unwrap().last().unwrap()["actor"],
        "system"
    );
}
