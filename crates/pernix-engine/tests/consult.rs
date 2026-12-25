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
    parse_machine_name, parse_model_name, parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::wire::ProjectCommand;
use pernix_model::{
    Actor, AgentActor, AssignmentStart, Channel, Command, CommandKind, ConsultFile, ConsultId,
    ConsultLine, CreateItem, ExpertRef, FailReason, FlagKind, FlagReason, ItemId, ItemType, Millis,
    ProjectEventId, RoleAgent, StartArgs, StartAssignee, Status, TurnOutcome,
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
        let data = self.s.root.join("data");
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
            path: self.main.clone(),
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
        persona: "You are a DBA.".into(),
        agent: None,
        reason: None,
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

fn started(cs: ConsultId, turn: u32, pe: ProjectEventId) -> ConsultLine {
    ConsultLine::Started {
        id: cs,
        turn,
        at: Millis(SENT - 100),
        by: Actor::Human,
        expert: ExpertRef::Project(pe),
        rev: Some(pe),
        name: "PostgreSQL DBA".into(),
        agent: RoleAgent::builtin(),
        machine: parse_machine_name("unset").unwrap(),
        terminal: parse_handle(E).unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    }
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
    let any = ConsultId::from_raw([0; 5]);
    let s = core
        .consult_append(id, started(any, 1, pe), true, &asker())
        .unwrap();
    core.consult_append(id, sent(s.id(), 1), false, &asker())
        .unwrap();
    s.id()
}

fn sessions(core: &mut Core, id: ItemId) -> Value {
    let mut out = Vec::new();
    core.consultations(id, &mut out).unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn ended(core: &mut Core, id: ItemId) -> Vec<TurnOutcome> {
    let mut out = Vec::new();
    core.consultations(id, &mut out).unwrap();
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
/// coordinator), `files` and `stoppedBy`; and task 5's `sentAt`, `sentGit` and `rev`.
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
    if let ConsultLine::Started { agent, files, .. } = &mut line {
        agent.model = Some(parse_model_name("opus").unwrap());
        files.push(ConsultFile {
            name: "design.md".into(),
            bytes: 61_000,
            sha256: ContentHash([0; 32]),
        });
    }
    let cs = core.consult_append(id, line, true, &asker()).unwrap().id();
    let git = pernix_model::GitSnapshot {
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
    core.consult_append(id, sent, false, &asker()).unwrap();
    let stop = ConsultLine::Stop {
        id: cs,
        turn: 1,
        at: Millis(SENT),
        by: Actor::Human,
    };
    core.consult_append(id, stop, false, &Actor::Human).unwrap();
    let v = sessions(&mut core, id);
    let s = &v[0];
    // CLI-only fields for `pernix expert wait` (task 5): sent time, sent snapshot, rev.
    assert_eq!(s["turns"][0]["sentAt"], SENT, "{s}");
    assert_eq!(
        s["turns"][0]["sentGit"],
        serde_json::to_value(&git).unwrap()
    );
    assert_eq!(s["turns"][0]["rev"], serde_json::to_value(pe).unwrap());
    assert_eq!(s["expertModel"], "opus", "{s}");
    assert_eq!(s["askerRole"], "coordinator", "{s}");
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
    assert_eq!(s[0]["asker"]["agent"]["handle"], A);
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
    core.consult_append(id, stop, false, &Actor::Human).unwrap();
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
    core.consult_append(id, end, false, &Actor::System).unwrap();
    core.consult_append(id, started(cs, 2, pe), false, &asker())
        .unwrap();
    core.consult_append(id, sent(cs, 2), false, &asker())
        .unwrap();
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
    core.consult_append(id, answer, false, &asker()).unwrap();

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
/// `done` row of the previous turn does not end it; a later `ended` is a no-op.
#[test]
fn pernixd_saves_the_answer_and_second_ended_is_a_no_op() {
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
    let got = core.consult_append(id, late, false, &asker()).unwrap();
    assert!(
        matches!(&got, ConsultLine::Ended { outcome, ms: 3394, .. } if *outcome == want),
        "{got:?}"
    );
    assert_eq!(ended(&mut core, id), [want]);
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
    assert_eq!(env.closes(), [format!("\"{E}\"")]);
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
    assert_eq!(env.closes().len(), 1, "failed close");
    env.read(&mut core);
    assert_eq!(env.closes().len(), 2, "retried");
    env.read(&mut core);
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
    let r = core.consult_append(
        id,
        started(ConsultId::from_raw([0; 5]), 1, pe),
        true,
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
