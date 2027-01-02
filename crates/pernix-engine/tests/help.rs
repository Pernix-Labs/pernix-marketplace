//! Help chats 1, task 7 (design section 5): what core decides about turns, help terminals and
//! setup. Orca views, results of jobs, times and the boot id are made by hand; nothing starts.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Duration;

use pernix_engine::chats::search;
use pernix_engine::core::CoreError;
use pernix_engine::help::{
    Found, HelpCtx, HelpJob, HelpResult, IDLE_MS, Origin, StartFail, Typed, typed_text,
};
use pernix_engine::identity::Identities;
use pernix_engine::orca::{NEVER, Published};
use pernix_engine::verify::TermIndex;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::chat::{
    ChatEntry, ChatId, ChatRefusal, ChatReply, HelpState, NoAnswerReason, Taken, Turn, TurnState,
};
use pernix_model::text::{parse_agent_name, parse_idem_key};
use pernix_model::wire::WaitKind;
use pernix_model::{Actor, Handle, Millis, RoleAgent, RuleError};
use pernix_orca::{
    Agent, OrcaState, Path as ReadPath, Repo, Run, Sections, Snapshot, Terminal, Worker, Worktree,
};
use pernix_store::GitEnv;
use testutil::Scratch;

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed) + 1_000_000)
    }
    fn mono_ms(&self) -> u64 {
        self.0.load(Ordering::Relaxed).unsigned_abs()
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

/// An agent as Orca shows it.
#[derive(Clone, Copy, Debug)]
enum A {
    /// A terminal without an agent row.
    None,
    Works,
    /// Idle since now, with this last message.
    Idle(&'static str),
    /// Asks; Orca's source and reason.
    Asks(&'static str, &'static str),
}

struct Row {
    handle: String,
    inc: String,
    agent: A,
    since: i64,
    help: bool,
}

/// A core, its scratch data dir and an Orca made by hand. Each `see` is one newer read.
struct World {
    s: Scratch,
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
    core: Core,
    ids: Arc<Identities>,
    rows: Vec<Row>,
    runs: Vec<Run>,
    workers: Vec<Worker>,
    repos: Vec<String>,
    up: bool,
    boot: &'static str,
    made: u32,
    /// The terminal list is cut.
    cut: bool,
    /// A section that was never read.
    unread: Option<Sections>,
    no_worktrees: bool,
    /// Orca gives no time with the state of an agent.
    timeless: bool,
}

const ASK: (&str, &str) = ("hook", "agent-approval-prompt");

impl World {
    fn new() -> World {
        let s = Scratch::new();
        std::fs::create_dir_all(s.root.join("data")).unwrap();
        let clock = Arc::new(TestClock(AtomicI64::new(1_000)));
        let ent = Arc::default();
        let core = open(&s, &clock, &ent);
        let ids = ids(&s);
        let mut w = World {
            s,
            clock,
            ent,
            core,
            ids,
            // The person's own terminal: a list is never empty.
            rows: Vec::new(),
            runs: Vec::new(),
            workers: Vec::new(),
            repos: Vec::new(),
            up: true,
            boot: "boot-1",
            made: 0,
            cut: false,
            unread: None,
            no_worktrees: false,
            timeless: false,
        };
        w.row("term_00", "inc-own", A::None, false);
        w
    }

    /// The service starts again on the same data dir.
    fn restart(&mut self) {
        self.core = open(&self.s, &self.clock, &self.ent);
        self.ids = ids(&self.s);
    }

    fn pass(&self, ms: i64) {
        self.clock.0.fetch_add(ms, Ordering::Relaxed);
    }

    fn folder(&self) -> PathBuf {
        self.s.root.join("pernix-help")
    }

    fn row(&mut self, handle: &str, inc: &str, agent: A, help: bool) {
        let since = self.clock.now().0;
        self.rows.push(Row {
            handle: handle.into(),
            inc: inc.into(),
            agent,
            since,
            help,
        });
    }

    fn view(&self) -> Published {
        let mut snap = Snapshot::empty();
        let wt = |help: bool| if help { "wt-help" } else { "wt-own" };
        let rows = self.rows.iter().map(|r| Terminal {
            handle: (*r.handle).into(),
            tab_id: (*r.inc).into(),
            leaf_id: "l".into(),
            pane_key: format!("{}:l", r.inc).into(),
            pty_id: None,
            recorded_pane_key: None,
            worktree_id: wt(r.help).into(),
            agent_identity: None,
            connected: true,
            writable: true,
            orphaned: false,
            last_output_at: None,
            incarnation: Some((*r.inc).into()),
        });
        snap.terminals.rows = rows.collect();
        snap.terminals.partial = self.cut.then_some(pernix_orca::Partial {
            shown: 2,
            total: Some(3),
            truncated: true,
            omitted_hosts: 0,
        });
        let agents = self.rows.iter().filter(|r| !matches!(r.agent, A::None));
        snap.agents.rows = agents
            .map(|r| {
                let (source, reason) = match r.agent {
                    A::Asks(s, x) => (Some(s.into()), Some(x.into())),
                    _ => (None, None),
                };
                Agent {
                    worktree_id: wt(r.help).into(),
                    pane_key: format!("{}:l", r.inc).into(),
                    parent_pane_key: None,
                    state: if matches!(r.agent, A::Idle(_)) {
                        "done"
                    } else {
                        "working"
                    }
                    .into(),
                    agent_type: Some("claude".into()),
                    blocked: Some(source.is_some()),
                    blocked_source: None,
                    address: None,
                    state_started_at: (!self.timeless).then_some(r.since),
                    last_assistant_message: match r.agent {
                        A::Idle(m) if !m.is_empty() => Some(m.into()),
                        _ => None,
                    },
                    program_kind: None,
                    program_message: None,
                    wait_source: source,
                    wait_reason: reason,
                    wait_since: None,
                }
            })
            .collect();
        snap.worktrees.rows = vec![Worktree {
            id: "wt-help".into(),
            repo_id: "r-help".into(),
            path: self.folder().to_string_lossy().into(),
            branch: None,
            parent: None,
            main: None,
        }]
        .into();
        if self.no_worktrees {
            snap.worktrees.rows = Vec::new().into();
        }
        let repos = self.repos.iter().map(|p| Repo {
            id: (**p).into(),
            name: (**p).into(),
            path: (**p).into(),
            kind: None,
            remote: None,
        });
        snap.repos.rows = repos.collect();
        snap.runs.rows = self.runs.clone().into();
        snap.workers.rows = self.workers.clone().into();
        let mut terms = TermIndex::build(&snap.terminals.rows, &self.runs, &self.workers);
        terms.set_ids(Arc::clone(&self.ids));
        let read = self.clock.mono_ms();
        let mut paths = [(Sections::STATUS, ReadPath::Socket); 9];
        paths[1].0 = Sections::TERMINALS;
        paths[3].0 = Sections::WORKTREES;
        paths[4].0 = Sections::AGENTS;
        Published {
            snap: Arc::new(snap),
            state: if self.up {
                OrcaState::Connected {
                    app_version: "1".into(),
                    runtime_id: "rt".into(),
                    protocol: None,
                    unread_hosts: 0,
                    last_read: 0,
                }
            } else {
                OrcaState::Unavailable {
                    reason: pernix_orca::Reason::NotRunning,
                    since: 0,
                    last_good_read: None,
                }
            },
            paths,
            fresh: Arc::new(std::array::from_fn(|i| {
                let never = Some(paths[i].0) == self.unread;
                AtomicU64::new(if never { NEVER } else { read })
            })),
            terms: Arc::new(terms),
            at: read,
            endpoint: None,
        }
    }

    fn fold(&mut self, done: Option<HelpResult>, p: &Published) {
        let folder = self.folder();
        let c = HelpCtx {
            p,
            boot: self.boot,
            folder: &folder,
        };
        self.core.fold_help(done, &c);
    }

    /// One newer read of Orca.
    fn see(&mut self) {
        self.pass(10);
        let p = self.view();
        self.fold(None, &p);
    }

    fn done(&mut self, r: HelpResult) {
        let p = self.view();
        self.fold(Some(r), &p);
    }

    fn job(&mut self) -> Option<HelpJob> {
        self.pass(1);
        let (p, folder) = (self.view(), self.folder());
        let c = HelpCtx {
            p: &p,
            boot: self.boot,
            folder: &folder,
        };
        self.core.help_job(&c)
    }

    /// The next job must be a start: for whom.
    fn starts(&mut self) -> Box<str> {
        match self.job() {
            Some(HelpJob::Start { owner, .. }) => owner,
            other => panic!("no start: {other:?}"),
        }
    }

    /// The service ended in a start that left the terminal `term_e2`.
    fn orphan(&mut self) {
        self.see();
        self.ask("q");
        self.starts();
        self.row("term_e2", "inc-lost", A::Idle(""), true);
        self.restart();
    }

    /// Orca gives the terminal another handle.
    fn moved(&mut self, from: Handle, to: &str) {
        let mut rows = self.rows.iter_mut();
        rows.find(|r| r.handle == from.as_str()).unwrap().handle = to.into();
    }

    /// The next job must be a start: does it, with an agent that does `a`.
    fn start(&mut self, a: A) -> Handle {
        let Some(HelpJob::Start { owner, .. }) = self.job() else {
            panic!("no start");
        };
        self.made += 1;
        let h = format!("term_a{}", self.made);
        let inc = format!("inc-{}", self.made);
        self.row(&h, &inc, a, true);
        let h = Handle::new(&h).unwrap();
        self.done(HelpResult::Started {
            owner,
            result: Ok(h),
        });
        self.see();
        h
    }

    /// The next job must type: reports `result`, returns the text.
    fn types(&mut self, result: Typed) -> String {
        let job = self.job();
        let Some(HelpJob::Type { chat, n, text, .. }) = job else {
            panic!("no typing: {job:?}");
        };
        self.done(HelpResult::Typed { chat, n, result });
        text.into()
    }

    /// The next job must close `h`: does it.
    fn closes(&mut self, h: Handle) {
        assert_eq!(self.job(), Some(HelpJob::Close { handle: h }));
        self.rows.retain(|r| r.handle != h.as_str());
        self.done(HelpResult::Closed {
            handle: h,
            ok: true,
        });
    }

    /// The agent in `h` does `a` from now on, and Orca shows it.
    fn agent(&mut self, h: Handle, a: A) {
        self.pass(10);
        let since = self.clock.now().0;
        let r = self
            .rows
            .iter_mut()
            .find(|r| r.handle == h.as_str())
            .unwrap();
        (r.agent, r.since) = (a, since);
        self.see();
    }

    fn gone(&mut self, h: Handle) {
        self.rows.retain(|r| r.handle != h.as_str());
        self.see();
    }

    /// A chat with its first question.
    fn ask(&mut self, text: &str) -> ChatId {
        self.pass(1);
        let k = parse_idem_key(&format!("k-{}", self.clock.now().0)).unwrap();
        self.core
            .chat_new(&Actor::Human, None, Some(text), k)
            .unwrap()
            .id
    }

    fn send(&mut self, id: ChatId, text: &str) -> Turn {
        self.pass(1);
        let k = parse_idem_key(&format!("k-{}", self.clock.now().0)).unwrap();
        self.core.chat_send(&Actor::Human, id, text, k).unwrap()
    }

    fn reply(&mut self, id: ChatId, n: u32, note: bool, text: &str) -> Result<Turn, CoreError> {
        self.pass(1);
        let k = parse_idem_key(&format!("r-{}", self.clock.now().0)).unwrap();
        let r = ChatReply {
            question: n,
            note,
            text: text.into(),
            sources: Vec::new(),
            items: Vec::new(),
        };
        self.core.chat_reply(id, &r, k)
    }

    fn turn(&self, id: ChatId, n: u32) -> Turn {
        let v = self.core.chat_view(id, Some(n + 1), 1).unwrap();
        match v.entries.into_iter().next() {
            Some(ChatEntry::Turn(t)) => t,
            other => panic!("no turn: {other:?}"),
        }
    }

    /// State, reason and wait of turn `n`.
    fn is(&self, id: ChatId, n: u32) -> (TurnState, Option<NoAnswerReason>, Option<WaitKind>) {
        let t = self.turn(id, n);
        (t.state, t.reason, t.wait)
    }

    /// A chat whose first question is typed and worked on.
    fn working(&mut self, text: &str) -> (ChatId, Handle) {
        self.see();
        let id = self.ask(text);
        let h = self.start(A::Idle(""));
        self.types(Typed::Done);
        self.agent(h, A::Works);
        (id, h)
    }

    fn setup_file(&self) -> serde_json::Value {
        let b = std::fs::read(self.s.root.join("data/help/setup.json")).unwrap();
        serde_json::from_slice(&b).unwrap()
    }

    fn help(&self) -> HelpState {
        self.core.help_view().state
    }

    /// The setup runs, its folder is made.
    fn setup(&mut self) {
        self.see();
        self.core.help_setup(agent("claude")).unwrap();
        assert!(matches!(self.job(), Some(HelpJob::Setup { .. })));
        self.done(HelpResult::Setup(Ok("r-help".into())));
    }
}

fn open(s: &Scratch, clock: &Arc<TestClock>, ent: &Arc<TestEntropy>) -> Core {
    let (clear, set) = s.env();
    let cfg = Config {
        data: DataDir(s.root.join("data")),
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
        clock: Arc::clone(clock) as Arc<dyn Clock>,
        entropy: Arc::clone(ent) as Arc<dyn Entropy>,
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
    };
    Core::open(cfg, &[], 7)
}

fn ids(s: &Scratch) -> Arc<Identities> {
    let data = DataDir(s.root.join("data"));
    Arc::new(pernix_engine::identity::load(
        &data,
        Millis(1),
        Arc::new(|_| Ok(1)),
    ))
}

fn agent(name: &str) -> RoleAgent {
    RoleAgent {
        agent: parse_agent_name(name).unwrap(),
        model: None,
        effort: None,
    }
}

fn started(owner: Box<str>, h: &str) -> Option<HelpResult> {
    let result = Ok(Handle::new(h).unwrap());
    Some(HelpResult::Started { owner, result })
}

fn late<T: std::fmt::Debug>(r: Result<T, CoreError>) {
    match r {
        Err(CoreError::Rule(RuleError::Chat(c))) if *c == ChatRefusal::Late => {}
        other => panic!("not late: {other:?}"),
    }
}

use NoAnswerReason as R;
use TurnState::{Answered, NoAnswer, Stopped, WaitingAtComputer, WaitingToStart, Working};

type Case = (&'static str, fn(&mut World));

/// Runs every case in its own world, then fails with the names of those that failed.
fn run(cases: &[Case]) {
    let failed = cases.iter().filter(|(name, case)| {
        let done = std::panic::catch_unwind(|| case(&mut World::new()));
        done.inspect_err(|_| eprintln!("failed: {name}")).is_err()
    });
    let failed: Vec<_> = failed.map(|(name, _)| name).collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Every row of the table "Turn" and "Help terminal" of design section 5, each in its own world.
#[test]
fn turn_table() {
    let cases: &[Case] = &[
        (
            "question, start, sent before the typing, answer, same terminal again",
            |w| {
                w.see();
                let id = w.ask("one");
                assert_eq!(w.is(id, 1), (WaitingToStart, None, None));
                w.start(A::Idle(""));
                let job = w.job();
                assert!(matches!(job, Some(HelpJob::Type { .. })));
                // Before the result is known the turn holds `sent`, and nothing types it again.
                let f =
                    w.s.root
                        .join("data/chats")
                        .join(id.to_string())
                        .join("000001.json");
                assert!(
                    std::fs::read_to_string(f)
                        .unwrap()
                        .contains(r#""sent":{"at":"#)
                );
                assert_eq!(w.job(), None);
                w.done(HelpResult::Typed {
                    chat: id,
                    n: 1,
                    result: Typed::Done,
                });
                w.reply(id, 1, false, "yes").unwrap();
                assert_eq!(w.is(id, 1).0, Answered);
                w.send(id, "two");
                let text = w.types(Typed::Done);
                assert!(
                    text.starts_with(&format!("Chat {id}, question 2.\n")) && !text.contains("one")
                );
            },
        ),
        (
            "limit: queued, oldest first, the one idle longest makes room",
            |w| {
                let (a, ha) = w.working("a");
                let (_b, hb) = w.working("b");
                let (_c, hc) = w.working("c");
                let (d, e) = (w.ask("d"), w.ask("e"));
                assert_eq!(w.job(), None);
                assert!(w.turn(d, 1).queued && w.turn(e, 1).queued);
                // A permission counts as work: never closed for the limit or the idle time.
                w.agent(hb, A::Asks(ASK.0, ASK.1));
                w.agent(hc, A::Asks(ASK.0, ASK.1));
                w.pass(IDLE_MS.cast_signed() * 2);
                assert_eq!(w.job(), None);
                w.reply(a, 1, false, "done").unwrap();
                w.agent(ha, A::Idle("done"));
                w.closes(ha);
                let Some(HelpJob::Start { owner, .. }) = w.job() else {
                    panic!()
                };
                assert_eq!(*owner, *d.to_string());
                assert!(!w.turn(d, 1).queued && w.turn(e, 1).queued);
            },
        ),
        ("idle time closes, the next question replays", |w| {
            let (id, h) = w.working("first words");
            w.reply(id, 1, false, "the answer").unwrap();
            w.agent(h, A::Idle("x"));
            assert_eq!(w.job(), None);
            w.pass(IDLE_MS.cast_signed());
            w.closes(h);
            w.send(id, "next");
            w.start(A::Idle(""));
            let text = w.types(Typed::Done);
            let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s} in {text}"));
            assert!(at("first words") < at("the answer") && at("the answer") < at("next"));
        }),
        ("agent known to be missing or signed out", |w| {
            w.see();
            for (f, r) in [
                (StartFail::Missing, R::AgentMissing),
                (StartFail::SignedOut, R::NotSignedIn),
            ] {
                let id = w.ask("q");
                let Some(HelpJob::Start { owner, .. }) = w.job() else {
                    panic!()
                };
                w.done(HelpResult::Started {
                    owner,
                    result: Err(f),
                });
                assert_eq!(w.is(id, 1), (NoAnswer, Some(r), None));
                assert_eq!(w.job(), None);
            }
        }),
        ("start fails: one retry, then no answer", |w| {
            w.see();
            for (f, r) in [
                (StartFail::Failed, R::CouldNotStart),
                (StartFail::Unreachable, R::OrcaUnreachable),
            ] {
                let id = w.ask("q");
                for want in [WaitingToStart, NoAnswer] {
                    let Some(HelpJob::Start { owner, .. }) = w.job() else {
                        panic!()
                    };
                    w.done(HelpResult::Started {
                        owner,
                        result: Err(f),
                    });
                    assert_eq!(w.is(id, 1).0, want);
                }
                assert_eq!(w.is(id, 1).1, Some(r));
                assert_eq!(w.job(), None);
            }
        }),
        (
            "unclear start: what it left open is closed before the retry",
            |w| {
                w.see();
                w.ask("q");
                let Some(HelpJob::Start { owner, .. }) = w.job() else {
                    panic!()
                };
                w.done(HelpResult::Started {
                    owner,
                    result: Err(StartFail::Unclear),
                });
                assert_eq!(w.job(), None);
                w.row("term_e2", "inc-lost", A::Idle(""), true);
                w.see();
                w.closes(Handle::new("term_e2").unwrap());
                assert!(matches!(w.job(), Some(HelpJob::Start { .. })));
            },
        ),
        ("typing definitely failed: once more, then no answer", |w| {
            w.see();
            let id = w.ask("q");
            let h = w.start(A::Idle(""));
            w.types(Typed::Failed);
            assert_eq!(w.is(id, 1).0, WaitingToStart);
            w.types(Typed::Failed);
            assert_eq!(w.is(id, 1), (NoAnswer, Some(R::CouldNotStart), None));
            w.closes(h);
        }),
        (
            "unclear typing: never typed again, and no answer once it never began",
            |w| {
                w.see();
                let id = w.ask("q");
                let h = w.start(A::Idle(""));
                w.types(Typed::Unclear);
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
                w.see();
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
                w.see();
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::CouldNotStart), None));
                w.closes(h);
            },
        ),
        ("the folder question before the typing", |w| {
            w.see();
            let id = w.ask("q");
            let h = w.start(A::Asks("hook", "claude-trust-workspace"));
            assert_eq!(w.is(id, 1).0, WaitingAtComputer);
            assert_eq!((w.turn(id, 1).terminal, w.job()), (Some(h), None));
            w.agent(h, A::Idle(""));
            assert_eq!(w.is(id, 1), (WaitingToStart, None, None));
            w.types(Typed::Done);
        }),
        ("the folder question, declined: not started again", |w| {
            w.see();
            let id = w.ask("q");
            let h = w.start(A::Asks("hook", "claude-trust-workspace"));
            w.gone(h);
            assert_eq!(w.is(id, 1), (NoAnswer, Some(R::TerminalClosed), None));
            assert_eq!(w.job(), None);
        }),
        (
            "wait: set, another kind, cleared by work, answer, stop and end",
            |w| {
                let (id, h) = w.working("q");
                let mut events = w.core.log().subscribe();
                w.agent(h, A::Asks(ASK.0, ASK.1));
                let first = w.turn(id, 1);
                assert_eq!(first.state, WaitingAtComputer);
                assert!(
                    first.wait.is_some() && first.detail.is_some() && first.terminal == Some(h)
                );
                let head = w.core.chat_head(id).unwrap();
                assert_eq!((head.wait, head.terminal), (first.wait, Some(h)));
                while events.try_recv().is_ok() {}
                w.see();
                assert!(events.try_recv().is_err(), "no event without a change");
                w.agent(h, A::Asks("other", "something"));
                assert_ne!(w.turn(id, 1).wait, first.wait);
                let frame = events.try_recv().expect("an event").frame;
                assert!(String::from_utf8_lossy(&frame).contains(r#""change":"turn","entry":1"#));
                w.agent(h, A::Works);
                let t = w.turn(id, 1);
                assert_eq!(
                    (t.state, t.wait, t.detail, t.terminal),
                    (Working, None, None, None)
                );
                w.agent(h, A::Asks(ASK.0, ASK.1));
                w.reply(id, 1, false, "yes").unwrap();
                assert_eq!(w.is(id, 1), (Answered, None, None));
                w.agent(h, A::Idle("yes"));
                w.send(id, "two");
                w.types(Typed::Done);
                w.agent(h, A::Asks(ASK.0, ASK.1));
                w.core.chat_stop(&Actor::Human, id, 2).unwrap();
                assert_eq!(w.is(id, 2), (Stopped, None, None));
            },
        ),
        ("no reply: the last message, whole, cut and none", |w| {
            let long: &'static str = Box::leak("x".repeat(8000).into_boxed_str());
            for (m, taken) in [
                ("so", Some(Taken::LastMessage)),
                (long, Some(Taken::LastMessageCut)),
                ("", None),
            ] {
                let (id, h) = w.working("q");
                w.agent(h, A::Idle(m));
                let t = w.turn(id, 1);
                match taken {
                    Some(_) => {
                        let a = t.answer.unwrap();
                        assert_eq!((t.state, &*a.text, a.taken), (Answered, m, taken));
                    }
                    None => assert_eq!((t.state, t.reason), (NoAnswer, Some(R::NoText))),
                }
            }
        }),
        (
            "terminal gone: closed, or ended by itself; never typed again",
            |w| {
                let (id, h) = w.working("q");
                w.gone(h);
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::TerminalClosed), None));
                let (id, h) = w.working("q");
                w.agent(h, A::None);
                w.gone(h);
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::Ended), None));
                assert_eq!(w.job(), None);
            },
        ),
        ("a missing program ends its terminal at once", |w| {
            w.see();
            let id = w.ask("q");
            let h = w.start(A::None);
            w.gone(h);
            assert_eq!(w.is(id, 1), (NoAnswer, Some(R::Ended), None));
        }),
        (
            "a list read before the terminal opened doesn't drop it",
            |w| {
                w.see();
                w.ask("q");
                let old = w.view();
                let h = w.start(A::Idle(""));
                w.fold(None, &old);
                w.ids.help().fold(&old);
                let Some(HelpJob::Type { handle, .. }) = w.job() else {
                    panic!()
                };
                assert_eq!(handle, h);
            },
        ),
        (
            "a terminal no list ever had is gone after two newer lists",
            |w| {
                w.see();
                let id = w.ask("q");
                let Some(HelpJob::Start { owner, .. }) = w.job() else {
                    panic!()
                };
                let h = Handle::new("term_e3").unwrap();
                w.done(HelpResult::Started {
                    owner,
                    result: Ok(h),
                });
                assert_eq!(w.is(id, 1).0, WaitingToStart);
                w.see();
                w.see();
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::Ended), None));
            },
        ),
        (
            "Orca away: unchanged; back with a new handle: the answer and the next question",
            |w| {
                let (id, h) = w.working("q");
                w.up = false;
                let own = std::mem::take(&mut w.rows);
                w.see();
                w.see();
                assert_eq!(w.is(id, 1).0, Working);
                (w.up, w.rows) = (true, own);
                let r = w.rows.iter_mut().find(|r| r.handle == h.as_str()).unwrap();
                r.handle = "term_e4".into();
                let new = Handle::new("term_e4").unwrap();
                w.see();
                assert_eq!(w.is(id, 1).0, Working);
                w.reply(id, 1, false, "yes").unwrap();
                w.agent(new, A::Idle("yes"));
                w.send(id, "two");
                let Some(HelpJob::Type { handle, .. }) = w.job() else {
                    panic!()
                };
                assert_eq!(handle, new);
            },
        ),
        (
            "service restart: a typed question goes on and is not typed again",
            |w| {
                let (id, h) = w.working("q");
                w.restart();
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
                w.see();
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
                w.agent(h, A::Idle("late but here"));
                assert_eq!(w.is(id, 1).0, Answered);
            },
        ),
        (
            "service restart: one not typed is started, after the first list, and typed once",
            |w| {
                w.see();
                let id = w.ask("q");
                w.restart();
                assert_eq!(w.job(), None);
                w.see();
                w.start(A::Idle(""));
                w.types(Typed::Done);
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
            },
        ),
        ("other boot: typed ends, not typed starts once", |w| {
            let (a, _) = w.working("a");
            w.see();
            let b = w.ask("b");
            w.start(A::Asks("hook", "claude-trust-workspace"));
            w.boot = "boot-2";
            w.rows.truncate(1);
            w.restart();
            w.see();
            assert_eq!(w.is(a, 1), (NoAnswer, Some(R::ComputerRestarted), None));
            assert_eq!(w.is(b, 1), (WaitingToStart, None, None));
            w.start(A::Idle(""));
            w.types(Typed::Done);
            assert_eq!(w.job(), None);
        }),
        ("the agent ends, its terminal stays at a shell", |w| {
            // Typed, and never typed: no answer after two agent reads, not after one.
            let (id, h) = w.working("q");
            w.agent(h, A::None);
            w.see();
            assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
            w.see();
            assert_eq!(w.is(id, 1), (NoAnswer, Some(R::Ended), None));
            w.closes(h);
            let id = w.ask("q");
            let h = w.start(A::Asks("hook", "claude-trust-workspace"));
            w.agent(h, A::None);
            w.see();
            w.see();
            assert_eq!(w.is(id, 1), (NoAnswer, Some(R::Ended), None));
            w.closes(h);
            // One that never appeared stays, whatever the time.
            let id = w.ask("q");
            w.start(A::None);
            w.pass(IDLE_MS.cast_signed() * 2);
            w.see();
            w.see();
            w.see();
            assert_eq!((w.is(id, 1).0, w.job()), (WaitingToStart, None));
        }),
        (
            "the agent ended while the service was down: waits for the terminal or a stop",
            |w| {
                let (id, h) = w.working("q");
                w.restart();
                w.agent(h, A::None);
                for _ in 0..3 {
                    w.see();
                }
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
                w.gone(h);
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::TerminalClosed), None));
            },
        ),
        (
            "Orca restarts, then the service: an agent not shown yet has not ended",
            |w| {
                let (id, h) = w.working("q");
                w.moved(h, "term_e4");
                w.rows.last_mut().unwrap().agent = A::None;
                w.see();
                w.restart();
                for _ in 0..3 {
                    w.see();
                }
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
                let h = Handle::new("term_e4").unwrap();
                w.agent(h, A::Idle("here it is"));
                assert_eq!(w.is(id, 1).0, Answered);
            },
        ),
        (
            "Orca restart: an agent it doesn't show yet has not ended",
            |w| {
                let (id, h) = w.working("q");
                let r = w.rows.iter_mut().find(|r| r.handle == h.as_str());
                let r = r.unwrap();
                (r.handle, r.agent) = ("term_e4".into(), A::None);
                w.see();
                w.see();
                w.see();
                assert_eq!((w.is(id, 1).0, w.job()), (Working, None));
            },
        ),
        (
            "work after a stop: Escape only at the first look after a service start",
            |w| {
                let (id, h) = w.working("q");
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                w.job();
                w.done(HelpResult::Escaped { handle: h });
                w.agent(h, A::Idle(""));
                w.see();
                // The person types in it.
                w.agent(h, A::Works);
                w.see();
                assert_eq!(w.job(), None);
                w.restart();
                w.see();
                assert!(matches!(w.job(), Some(HelpJob::Escape { .. })));
                w.done(HelpResult::Escaped { handle: h });
                w.agent(h, A::Idle(""));
                w.see();
                w.agent(h, A::Works);
                assert_eq!(w.job(), None);
            },
        ),
        ("a turn that can't be read starts nothing", |w| {
            w.see();
            let id = w.ask("q");
            let dir = w.s.root.join("data/chats").join(id.to_string());
            std::fs::write(dir.join("000001.json"), "{").unwrap();
            assert_eq!((w.job(), w.job()), (None, None));
        }),
        (
            "unclear start: its agent is listed later than its terminal",
            |w| {
                w.see();
                w.ask("q");
                let Some(HelpJob::Start { owner, .. }) = w.job() else {
                    panic!()
                };
                w.done(HelpResult::Started {
                    owner,
                    result: Err(StartFail::Unclear),
                });
                w.row("term_e2", "inc-lost", A::None, true);
                w.see();
                assert!(matches!(caller(w, "term_e2"), Some(Found::Help { .. })));
                w.start(A::Idle(""));
                let h = Handle::new("term_e2").unwrap();
                w.agent(h, A::Idle(""));
                w.closes(h);
            },
        ),
        (
            "service start: the person's terminal in the folder stays, a marked orphan goes",
            |w| {
                w.row("term_e1", "inc-own2", A::Works, true);
                w.restart();
                w.see();
                assert_eq!((w.job(), caller(w, "term_e1")), (None, None));
                // A start that the service did not survive: the mark has term_e1 in `before`.
                w.ask("q");
                assert!(matches!(w.job(), Some(HelpJob::Start { .. })));
                w.row("term_e2", "inc-lost", A::Idle(""), true);
                w.restart();
                w.see();
                w.closes(Handle::new("term_e2").unwrap());
                assert!(matches!(w.job(), Some(HelpJob::Start { .. })));
                assert_eq!(caller(w, "term_e1"), None);
            },
        ),
        (
            "damaged list: its terminals stay open as Help, without a place",
            |w| {
                w.row("term_e1", "inc-x", A::Works, true);
                let f = w.s.root.join("data/help/terminals.json");
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, "{").unwrap();
                for _ in 0..2 {
                    w.restart();
                    w.see();
                    // Help without a chat: the service refuses its changes and replies.
                    let found = caller(w, "term_e1");
                    assert!(matches!(found, Some(Found::Help { chat: None, .. })));
                    assert_eq!(w.job(), None);
                }
                for q in ["a", "b", "c"] {
                    w.working(q);
                }
                let h = Handle::new("term_e1").unwrap();
                w.agent(h, A::None);
                w.see();
                w.see();
                assert_eq!(w.job(), None);
                w.gone(h);
                assert_eq!(caller(w, "term_e1"), None);
            },
        ),
        (
            "rows read before the start, published after it, say nothing",
            |w| {
                w.see();
                let id = w.ask("q");
                let owner = w.starts();
                // The handle named another terminal when the rows were read.
                w.row("term_a9", "inc-before", A::None, false);
                let listed = w.view();
                w.rows.pop();
                let without = w.view();
                w.pass(5);
                w.fold(started(owner, "term_a9"), &without);
                w.pass(5);
                for mut p in [without, listed] {
                    p.at = w.clock.mono_ms();
                    w.fold(None, &p);
                    let all = w.ids.help().entries();
                    assert_eq!((all.len(), &all[0].incarnation), (1, &None));
                }
                assert_eq!(w.is(id, 1), (WaitingToStart, None, None));
            },
        ),
        (
            "a late result of a start leaves the next question alone",
            |w| {
                w.see();
                for f in [StartFail::Missing, StartFail::SignedOut, StartFail::Folder] {
                    let id = w.ask("one");
                    let owner = w.starts();
                    w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                    let k = parse_idem_key(&format!("k-{f:?}")).unwrap();
                    w.core
                        .chat_set_agent(&Actor::Human, id, agent("opencode"), k)
                        .unwrap();
                    let n = w.send(id, "two").n;
                    w.done(HelpResult::Started {
                        owner,
                        result: Err(f),
                    });
                    let t = w.turn(id, n);
                    assert_eq!((t.state, t.detail), (WaitingToStart, None));
                    assert_eq!(w.help(), HelpState::NotSetUp);
                    assert_eq!(w.core.help_view().reason, None);
                    w.core.chat_stop(&Actor::Human, id, n).unwrap();
                }
            },
        ),
        (
            "a late result, same agent: the next question has its own start",
            |w| {
                w.see();
                let id = w.ask("one");
                let owner = w.starts();
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                w.send(id, "two");
                w.done(HelpResult::Started {
                    owner,
                    result: Err(StartFail::Missing),
                });
                assert_eq!(w.is(id, 2), (WaitingToStart, None, None));
                w.starts();
            },
        ),
        (
            "the end of an unclear start leaves the next question alone",
            |w| {
                w.see();
                let id = w.ask("one");
                for n in 1..=2 {
                    let owner = w.starts();
                    w.done(HelpResult::Started {
                        owner,
                        result: Err(StartFail::Unclear),
                    });
                    if n == 2 {
                        w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                        w.send(id, "two");
                    }
                    w.see();
                }
                assert_eq!(w.is(id, 2), (WaitingToStart, None, None));
                w.starts();
            },
        ),
        (
            "a terminal started for the question before is used: two tries, not three",
            |w| {
                w.see();
                let id = w.ask("one");
                let owner = w.starts();
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                w.send(id, "two");
                w.row("term_a9", "inc-9", A::Idle(""), true);
                let p = w.view();
                w.fold(started(owner, "term_a9"), &p);
                w.see();
                w.types(Typed::Failed);
                w.types(Typed::Failed);
                assert_eq!(w.is(id, 2), (NoAnswer, Some(R::CouldNotStart), None));
                w.closes(Handle::new("term_a9").unwrap());
            },
        ),
        (
            "a late result of a typing leaves the next question alone",
            |w| {
                w.see();
                let id = w.ask("one");
                let h = w.start(A::Idle(""));
                assert!(matches!(w.job(), Some(HelpJob::Type { .. })));
                w.gone(h);
                w.send(id, "two");
                w.start(A::Idle(""));
                assert!(matches!(w.job(), Some(HelpJob::Type { n: 2, .. })));
                w.done(HelpResult::Typed {
                    chat: id,
                    n: 1,
                    result: Typed::Failed,
                });
                for _ in 0..3 {
                    w.see();
                }
                assert_eq!((w.is(id, 2).0, w.job()), (Working, None));
            },
        ),
        ("a close names the terminal that was asked to close", |w| {
            let (a, ha) = w.working("a");
            // Its terminal had the handle that the one of b gets.
            for h in ["term_b9", "term_c9"] {
                let now = w.ids.help().entries()[0].clone();
                w.moved(now.later.last().copied().unwrap_or(ha), h);
                w.see();
            }
            let b = w.ask("b");
            let owner = w.starts();
            w.row("term_b9", "inc-b9", A::Idle(""), true);
            let p = w.view();
            w.fold(started(owner, "term_b9"), &p);
            w.see();
            w.core.chat_stop(&Actor::Human, b, 1).unwrap();
            w.core.chat_archive(&Actor::Human, b).unwrap();
            w.core.chat_delete(&Actor::Human, b).unwrap();
            w.closes(Handle::new("term_b9").unwrap());
            let left = w.ids.help().entries();
            assert_eq!((left.len(), &*left[0].owner), (1, &*a.to_string()));
        }),
        (
            "a handle that names another terminal: no Escape, no close, until a list tells",
            |w| {
                let (id, h) = w.working("q");
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                let own = w.rows.pop().unwrap();
                w.row(h.as_str(), "inc-foreign", A::Works, false);
                w.cut = true;
                w.see();
                assert_eq!(w.job(), None);
                w.core.chat_archive(&Actor::Human, id).unwrap();
                w.core.chat_delete(&Actor::Human, id).unwrap();
                assert_eq!(w.job(), None);
                w.cut = false;
                w.rows.push(own);
                w.rows.last_mut().unwrap().handle = "term_e4".into();
                w.see();
                let handle = Handle::new("term_e4").unwrap();
                assert_eq!(w.job(), Some(HelpJob::Close { handle }));
            },
        ),
        (
            "the service ends in each start: two starts, then no answer",
            |w| {
                w.see();
                let id = w.ask("q");
                for _ in 0..2 {
                    w.starts();
                    w.restart();
                    w.see();
                }
                assert_eq!(w.job(), None);
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::CouldNotStart), None));
            },
        ),
        (
            "an orphan is found once terminals, worktrees and agents are read whole",
            |w| {
                w.orphan();
                let own = std::mem::take(&mut w.rows);
                // Nothing listed yet, then the worktrees missing, then a cut list.
                w.see();
                w.rows = own;
                for unread in [Sections::WORKTREES, Sections::AGENTS] {
                    w.unread = Some(unread);
                    w.see();
                    w.see();
                }
                w.unread = None;
                w.cut = true;
                w.see();
                w.see();
                w.cut = false;
                assert_eq!((caller(w, "term_e2"), w.job()), (None, None));
                w.see();
                w.closes(Handle::new("term_e2").unwrap());
            },
        ),
        (
            "two unclear starts, no sweep between them: both terminals are recorded",
            |w| {
                w.see();
                w.unread = Some(Sections::WORKTREES);
                for (q, h, i) in [("a", "term_a1", "inc-a"), ("b", "term_b1", "inc-b")] {
                    w.ask(q);
                    let owner = w.starts();
                    w.done(HelpResult::Started {
                        owner,
                        result: Err(StartFail::Unclear),
                    });
                    w.row(h, i, A::Idle(""), true);
                }
                w.unread = None;
                w.see();
                assert!(caller(w, "term_b1").is_some(), "b1 not recorded");
                assert!(caller(w, "term_a1").is_some(), "a1 not recorded");
            },
        ),
        (
            "an unclear start, the service ends in the next: both terminals are recorded",
            |w| {
                w.see();
                w.ask("a");
                let owner = w.starts();
                w.done(HelpResult::Started {
                    owner,
                    result: Err(StartFail::Unclear),
                });
                w.row("term_a1", "inc-a", A::Idle(""), true);
                w.ask("b");
                w.starts();
                w.row("term_b1", "inc-b", A::Idle(""), true);
                w.restart();
                w.see();
                assert!(caller(w, "term_b1").is_some(), "b1 not recorded");
                assert!(caller(w, "term_a1").is_some(), "a1 not recorded");
            },
        ),
        (
            "a terminal in `before` of every mark stays open and unrecorded",
            |w| {
                w.row("term_own", "inc-own", A::Idle(""), true);
                w.see();
                w.ask("a");
                let owner = w.starts();
                w.done(HelpResult::Started {
                    owner,
                    result: Err(StartFail::Unclear),
                });
                w.row("term_a1", "inc-a", A::Idle(""), true);
                w.ask("b");
                w.starts();
                w.restart();
                assert_eq!(w.ids.help().starting().len(), 2);
                w.see();
                assert!(caller(w, "term_a1").is_some(), "a1 not recorded");
                assert_eq!(caller(w, "term_own"), None);
                w.closes(Handle::new("term_a1").unwrap());
                assert!(!matches!(w.job(), Some(HelpJob::Close { .. })));
            },
        ),
        ("terminals listed, worktrees empty: one read waits", |w| {
            w.orphan();
            w.no_worktrees = true;
            w.see();
            w.no_worktrees = false;
            w.see();
            assert!(matches!(caller(w, "term_e2"), Some(Found::Help { .. })));
        }),
        ("no terminal at all: the second empty list counts", |w| {
            w.orphan();
            w.rows.clear();
            w.see();
            assert_eq!(w.job(), None);
            // The same read again is not a second one.
            let p = w.view();
            w.fold(None, &p);
            w.fold(None, &p);
            w.starts();
        }),
        (
            "a list during the start of another: its terminal is no orphan",
            |w| {
                w.see();
                w.ask("a");
                let a = w.starts();
                w.done(HelpResult::Started {
                    owner: a,
                    result: Err(StartFail::Unclear),
                });
                w.ask("b");
                let b = w.starts();
                w.row("term_a1", "inc-lost", A::Idle(""), true);
                w.row("term_b9", "inc-b9", A::Idle(""), true);
                w.see();
                assert_eq!(w.ids.help().entries().len(), 0);
                let p = w.view();
                w.fold(started(b.clone(), "term_b9"), &p);
                w.see();
                let mut all = w.ids.help().entries();
                all.retain(|e| e.handle.as_str() == "term_b9");
                assert_eq!((all.len(), &all[0].owner), (1, &b));
                w.closes(Handle::new("term_a1").unwrap());
            },
        ),
        (
            "seen working, then idle without a time: its turn is over",
            |w| {
                w.timeless = true;
                for (m, want) in [("words", Answered), ("", NoAnswer)] {
                    let (id, h) = w.working("q");
                    w.agent(h, A::Idle(m));
                    assert_eq!(w.is(id, 1).0, want);
                    let reason = (want == NoAnswer).then_some(R::NoText);
                    assert_eq!(w.is(id, 1).1, reason);
                }
                // Never seen working: it did not begin.
                w.see();
                let id = w.ask("q");
                w.start(A::Idle("old words"));
                w.types(Typed::Done);
                w.see();
                w.see();
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::CouldNotStart), None));
            },
        ),
        ("limit: a start without a clear end takes a place", |w| {
            w.working("a");
            w.working("b");
            w.ask("c");
            let owner = w.starts();
            w.done(HelpResult::Started {
                owner,
                result: Err(StartFail::Unclear),
            });
            let d = w.ask("d");
            assert_eq!((w.job(), w.turn(d, 1).queued), (None, true));
        }),
        (
            "limit: of two idle ones the one idle longest is closed",
            |w| {
                let (a, ha) = w.working("a");
                let (b, hb) = w.working("b");
                w.working("c");
                for (id, h) in [(b, hb), (a, ha)] {
                    w.reply(id, 1, false, "done").unwrap();
                    w.agent(h, A::Idle("done"));
                }
                w.ask("d");
                w.closes(hb);
                w.starts();
            },
        ),
        ("the next question waits while a stop is not through", |w| {
            let (id, h) = w.working("q");
            w.core.chat_stop(&Actor::Human, id, 1).unwrap();
            assert!(matches!(w.job(), Some(HelpJob::Escape { .. })));
            w.send(id, "two");
            // Idle already, and Escape not pressed yet: it would hit the new question.
            w.agent(h, A::Idle(""));
            assert_eq!(w.job(), None);
            w.done(HelpResult::Escaped { handle: h });
            assert_eq!(w.job(), None);
            w.see();
            w.see();
            w.types(Typed::Done);
        }),
        ("stop: OpenCode needs two Escapes", |w| {
            w.see();
            let k = parse_idem_key("k-oc").unwrap();
            let oc = Some(agent("opencode"));
            let chat = w.core.chat_new(&Actor::Human, oc, Some("q"), k).unwrap();
            let handle = w.start(A::Idle(""));
            w.types(Typed::Done);
            w.core.chat_stop(&Actor::Human, chat.id, 1).unwrap();
            assert_eq!(w.job(), Some(HelpJob::Escape { handle, times: 2 }));
        }),
        ("a deleted chat: its terminal is closed", |w| {
            let (id, h) = w.working("q");
            w.core.chat_archive(&Actor::Human, id).unwrap();
            w.core.chat_delete(&Actor::Human, id).unwrap();
            w.closes(h);
        }),
        (
            "change of agent: the old terminal goes, the new one gets the chat",
            |w| {
                let (id, h) = w.working("old words");
                w.reply(id, 1, false, "yes").unwrap();
                w.agent(h, A::Idle("yes"));
                let k = parse_idem_key("k-agent").unwrap();
                w.core
                    .chat_set_agent(&Actor::Human, id, agent("opencode"), k)
                    .unwrap();
                w.send(id, "two");
                w.closes(h);
                w.start(A::Idle(""));
                assert!(w.types(Typed::Done).contains("old words"));
            },
        ),
        (
            "Antigravity: a new project folder needs a new terminal",
            |w| {
                w.see();
                w.repos = vec!["/p/a".into()];
                let k = parse_idem_key("k-agy").unwrap();
                let id = w
                    .core
                    .chat_new(&Actor::Human, Some(agent("antigravity")), Some("q"), k)
                    .unwrap()
                    .id;
                let h = w.start(A::Idle(""));
                w.types(Typed::Done);
                w.reply(id, 1, false, "yes").unwrap();
                w.agent(h, A::Idle("yes"));
                w.repos.push("/p/b".into());
                w.send(id, "two");
                w.closes(h);
                let Some(HelpJob::Start { folders, .. }) = w.job() else {
                    panic!()
                };
                assert_eq!(folders, [PathBuf::from("/p/a"), PathBuf::from("/p/b")]);
            },
        ),
        ("stop before the typing: never typed", |w| {
            w.see();
            let id = w.ask("q");
            w.start(A::Idle(""));
            w.core.chat_stop(&Actor::Human, id, 1).unwrap();
            assert_eq!((w.is(id, 1).0, w.job()), (Stopped, None));
        }),
        (
            "stop: Escape, and the next question waits for the idle agent",
            |w| {
                let (id, h) = w.working("q");
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                w.send(id, "two");
                assert_eq!(
                    w.job(),
                    Some(HelpJob::Escape {
                        handle: h,
                        times: 1
                    })
                );
                assert_eq!(w.job(), None);
                w.done(HelpResult::Escaped { handle: h });
                w.agent(h, A::Idle(""));
                w.see();
                late(w.reply(id, 1, false, "too late"));
                assert!(w.types(Typed::Done).contains("question 2."));
                assert_eq!(w.is(id, 2).0, Working);
                assert_eq!(w.job(), None);
            },
        ),
        (
            "stop: still working in two later reads, closed; the next one gets a new terminal",
            |w| {
                let (id, h) = w.working("q");
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                assert!(matches!(w.job(), Some(HelpJob::Escape { .. })));
                w.done(HelpResult::Escaped { handle: h });
                w.send(id, "two");
                w.see();
                assert_eq!(w.job(), None);
                w.see();
                w.closes(h);
                assert_eq!(w.is(id, 2).0, WaitingToStart);
                assert!(matches!(w.job(), Some(HelpJob::Start { .. })));
            },
        ),
        (
            "stop while the folder question is open or the typing runs: closed at once",
            |w| {
                w.see();
                let id = w.ask("q");
                let h = w.start(A::Asks("hook", "claude-trust-workspace"));
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                w.closes(h);
                let id = w.ask("q");
                let h = w.start(A::Idle(""));
                assert!(matches!(w.job(), Some(HelpJob::Type { .. })));
                w.core.chat_stop(&Actor::Human, id, 1).unwrap();
                w.closes(h);
                w.done(HelpResult::Typed {
                    chat: id,
                    n: 1,
                    result: Typed::Failed,
                });
                assert_eq!((w.is(id, 1).0, w.job()), (Stopped, None));
            },
        ),
        (
            "terminals.json can't be written: no terminal without a record",
            |w| {
                w.see();
                let id = w.ask("q");
                // A folder in its place.
                let f = w.s.root.join("data/help/terminals.json");
                let _ = std::fs::remove_file(&f);
                std::fs::create_dir_all(f.join("x")).unwrap();
                w.job();
                w.job();
                assert_eq!(w.is(id, 1), (NoAnswer, Some(R::CouldNotStart), None));
                assert_eq!(w.job(), None);
            },
        ),
    ];
    run(cases);
}

/// Every row of "Setup" of design section 5, restarts included.
#[test]
fn setup_table() {
    let cases: &[Case] = &[
        ("no question: starting, then ready, terminal closed", |w| {
            assert_eq!(w.help(), HelpState::NotSetUp);
            let mut events = w.core.log().subscribe();
            w.setup();
            assert!(events.try_recv().is_ok());
            assert_eq!(w.help(), HelpState::Starting);
            // One that runs is answered, its agent stays.
            let v = w.core.help_setup(agent("opencode")).unwrap();
            assert_eq!(v.agent, Some(agent("claude").agent));
            let h = w.start(A::Idle(""));
            assert_eq!(w.setup_file()["state"], "ready");
            w.closes(h);
            assert_eq!((w.help(), w.job()), (HelpState::Ready, None));
        }),
        ("question about the folder: waiting, ready", |w| {
            w.setup();
            let h = w.start(A::Asks("hook", "claude-trust-workspace"));
            let v = w.core.help_view();
            assert_eq!((v.state, v.terminal), (HelpState::Waiting, Some(h)));
            w.agent(h, A::Works);
            assert_eq!(w.help(), HelpState::Waiting);
            w.agent(h, A::Idle(""));
            assert_eq!(w.help(), HelpState::Ready);
        }),
        ("declined: not set up with a reason, and again", |w| {
            w.setup();
            let h = w.start(A::Asks("hook", "claude-trust-workspace"));
            w.gone(h);
            let v = w.core.help_view();
            assert_eq!(v.state, HelpState::NotSetUp);
            assert_eq!(
                v.reason.as_deref(),
                Some("Claude was closed before it was ready.")
            );
            w.setup();
            assert_eq!(w.help(), HelpState::Starting);
        }),
        ("\"No, exit\" leaves a shell: not set up, closed", |w| {
            w.setup();
            let h = w.start(A::Asks("hook", "claude-trust-workspace"));
            w.agent(h, A::None);
            assert_eq!(w.help(), HelpState::Waiting);
            w.see();
            w.see();
            let v = w.core.help_view();
            assert_eq!(v.state, HelpState::NotSetUp);
            assert_eq!(
                v.reason.as_deref(),
                Some("Claude was closed before it was ready.")
            );
            w.closes(h);
            assert_eq!(w.job(), None);
        }),
        ("the folder fails", |w| {
            w.see();
            w.core.help_setup(agent("claude")).unwrap();
            w.job();
            w.done(HelpResult::Setup(Err("In a git repository.".into())));
            let v = w.core.help_view();
            assert_eq!(
                (v.state, v.reason.as_deref()),
                (HelpState::NotSetUp, Some("In a git repository."))
            );
            assert_eq!(w.job(), None);
        }),
        (
            "the start fails twice; tries are on disk before each",
            |w| {
                w.setup();
                for (tries, want) in [(1, HelpState::Starting), (2, HelpState::NotSetUp)] {
                    let Some(HelpJob::Start { owner, .. }) = w.job() else {
                        panic!()
                    };
                    assert_eq!(w.setup_file()["tries"], tries);
                    w.done(HelpResult::Started {
                        owner,
                        result: Err(StartFail::Failed),
                    });
                    assert_eq!(w.help(), want);
                }
                assert!(w.core.help_view().reason.is_some());
            },
        ),
        ("no free place: starting until there is one", |w| {
            for q in ["a", "b", "c"] {
                w.working(q);
            }
            w.setup();
            assert_eq!((w.job(), w.help()), (None, HelpState::Starting));
            let h = Handle::new("term_a1").unwrap();
            w.gone(h);
            assert!(matches!(w.job(), Some(HelpJob::Start { .. })));
        }),
        (
            "ready, service restart, again: not ready from the old terminal",
            |w| {
                w.setup();
                let owner = w.starts();
                w.row("term_a9", "inc-9", A::Idle(""), true);
                let p = w.view();
                w.fold(started(owner, "term_a9"), &p);
                let old = Handle::new("term_a9").unwrap();
                // The service ends before the next look.
                assert_eq!(w.help(), HelpState::Ready);
                w.restart();
                w.core.help_setup(agent("opencode")).unwrap();
                w.see();
                assert_eq!(w.help(), HelpState::Starting);
                w.closes(old);
            },
        ),
        (
            "again while the old terminal closes: it says nothing about the new setup",
            |w| {
                w.setup();
                let old = w.start(A::Idle(""));
                assert_eq!(w.job(), Some(HelpJob::Close { handle: old }));
                w.core.help_setup(agent("opencode")).unwrap();
                w.see();
                assert_eq!(w.help(), HelpState::Starting);
                // Also after a restart before it is closed.
                w.restart();
                w.see();
                assert_eq!(w.help(), HelpState::Starting);
                w.closes(old);
                assert!(matches!(w.job(), Some(HelpJob::Setup { .. })));
                w.done(HelpResult::Setup(Ok("r-help".into())));
                w.start(A::Idle(""));
                assert_eq!(w.help(), HelpState::Ready);
            },
        ),
        (
            "restart, its terminal lives: goes on, no second start",
            |w| {
                w.setup();
                let h = w.start(A::Asks("hook", "claude-trust-workspace"));
                w.restart();
                // Before the first list: the sentence of `other`.
                let v = w.core.help_view();
                assert_eq!(v.state, HelpState::Waiting);
                assert!(v.text.contains("waits for an answer"));
                assert_eq!(w.job(), None);
                w.see();
                assert!(w.core.help_view().text.contains("Choose Yes"));
                assert_eq!((w.help(), w.job()), (HelpState::Waiting, None));
                w.agent(h, A::Idle(""));
                assert_eq!(w.help(), HelpState::Ready);
            },
        ),
        ("restart, its terminal is gone", |w| {
            w.setup();
            let h = w.start(A::Asks("hook", "claude-trust-workspace"));
            w.restart();
            w.up = false;
            w.see();
            assert_eq!(w.help(), HelpState::Waiting);
            w.up = true;
            w.gone(h);
            assert_eq!(w.help(), HelpState::NotSetUp);
        }),
        ("restart, other boot", |w| {
            w.setup();
            w.start(A::Asks("hook", "claude-trust-workspace"));
            w.boot = "boot-2";
            w.restart();
            w.see();
            let v = w.core.help_view();
            assert_eq!((v.state, v.reason.is_some()), (HelpState::NotSetUp, true));
        }),
        (
            "restart in the start, tries below 2: orphan closed, again from the folder",
            |w| {
                w.setup();
                assert!(matches!(w.job(), Some(HelpJob::Start { .. })));
                w.row("term_e1", "inc-left", A::Idle(""), true);
                w.restart();
                assert_eq!((w.help(), w.job()), (HelpState::Starting, None));
                w.see();
                w.closes(Handle::new("term_e1").unwrap());
                assert!(matches!(w.job(), Some(HelpJob::Setup { .. })));
                assert_eq!(w.help(), HelpState::Starting);
            },
        ),
        ("restart in the second start: not set up", |w| {
            w.setup();
            let Some(HelpJob::Start { owner, .. }) = w.job() else {
                panic!()
            };
            w.done(HelpResult::Started {
                owner,
                result: Err(StartFail::Failed),
            });
            assert!(matches!(w.job(), Some(HelpJob::Start { .. })));
            w.restart();
            w.see();
            assert_eq!(w.help(), HelpState::NotSetUp);
        }),
        (
            "setup.json can't be written in a run: memory keeps it, the next change writes it",
            |w| {
                w.setup();
                let f = w.s.root.join("data/help/setup.json");
                std::fs::remove_file(&f).unwrap();
                std::fs::create_dir_all(f.join("x")).unwrap();
                let h = w.start(A::Asks("hook", "claude-trust-workspace"));
                assert_eq!(w.help(), HelpState::Waiting);
                std::fs::remove_dir_all(&f).unwrap();
                w.agent(h, A::Idle(""));
                assert_eq!(w.setup_file()["state"], "ready");
            },
        ),
    ];
    run(cases);
}

/// The text follows what the agent asks; "Choose Yes" stands only in the one of `trust`.
#[test]
fn waiting_texts() {
    let mut w = World::new();
    w.setup();
    let h = w.start(A::Asks("hook", "claude-trust-workspace"));
    let mut events = w.core.log().subscribe();
    let trust = "Claude asks once whether it may work in this folder. Choose Yes at the computer.";
    assert_eq!(&*w.core.help_view().text, trust);
    for (source, reason, want) in [
        (
            "hook",
            "agent-approval-prompt",
            "Claude asks for a permission. Answer it at the computer.",
        ),
        (
            "hook",
            "agent-sign-in-prompt",
            "Claude needs you to sign in. Sign in at the computer.",
        ),
        (
            "other",
            "something",
            "Claude waits for an answer. Look at its terminal at the computer.",
        ),
    ] {
        w.agent(h, A::Asks(source, reason));
        assert_eq!(&*w.core.help_view().text, want, "{source} {reason}");
        let frame = events.try_recv().expect("an event").frame;
        assert!(String::from_utf8_lossy(&frame).contains("event: help"));
        assert!(!want.contains("Choose Yes"));
    }
}

/// A short line that arrives after the answer: refused, and nothing of the turn changes.
#[test]
fn note_after_the_answer_is_late() {
    let mut w = World::new();
    let (id, _) = w.working("q");
    w.reply(id, 1, true, "looking").unwrap();
    w.reply(id, 1, false, "the answer").unwrap();
    let before = w.turn(id, 1);
    late(w.reply(id, 1, true, "too late"));
    assert_eq!(w.turn(id, 1), before);
    assert_eq!((before.state, before.notes.len()), (Answered, 1));
}

/// The same line after the next question began, with the old number: the new turn stays untouched.
#[test]
fn note_for_the_question_before_is_late() {
    let mut w = World::new();
    let (id, h) = w.working("q");
    w.reply(id, 1, false, "the answer").unwrap();
    w.agent(h, A::Idle("the answer"));
    w.send(id, "two");
    w.types(Typed::Done);
    let before = (w.turn(id, 1), w.turn(id, 2));
    late(w.reply(id, 1, true, "too late"));
    assert_eq!((w.turn(id, 1), w.turn(id, 2)), before);
}

/// Two short lines that arrive in another order: both stay, as they arrived.
#[test]
fn notes_stay_in_the_order_of_arrival() {
    let mut w = World::new();
    let (id, _) = w.working("q");
    w.reply(id, 1, true, "second").unwrap();
    w.reply(id, 1, true, "first").unwrap();
    let notes = w.turn(id, 1).notes;
    let texts: Vec<&str> = notes.iter().map(|n| &*n.text).collect();
    assert_eq!(texts, ["second", "first"]);
}

fn worker(run: &str, handle: &str, inc: Option<&str>) -> Worker {
    Worker {
        dispatch_id: "ctx_1".into(),
        task_id: None,
        run_id: Some(run.into()),
        terminal_handle: Some(handle.into()),
        terminal_state: None,
        dispatch_status: None,
        worktree_id: None,
        liveness: None,
        liveness_source: None,
        observed_at: None,
        outcome: None,
        requires_action: None,
        incarnation: inc.map(Into::into),
    }
}

/// A help agent coordinates `run_h`, whose worker runs in `term_b1`.
fn with_worker(inc: Option<&str>) -> World {
    let mut w = World::new();
    let (_, h) = w.working("q");
    w.row("term_b1", "inc-w", A::Works, false);
    w.runs = vec![Run {
        id: "run_h".into(),
        coordinator_handle: Some(h.as_str().into()),
    }];
    w.workers = vec![worker("run_h", "term_b1", inc)];
    w.see();
    w
}

/// What Help has to do with a caller in the terminal `h`.
fn caller(w: &World, h: &str) -> Option<Found> {
    let h = [Handle::new(h).unwrap()];
    let o = Origin {
        handles: &h,
        procs: &[],
        claim: None,
    };
    w.ids.help().find(&o, &w.view(), &w.ids)
}

/// A worker of Help has its normal rights again once Orca lists its run no more, and so has the
/// next agent in its terminal; the same when the terminal is gone and its handle is used again.
#[test]
fn a_worker_of_help_is_released() {
    let is_worker = |w: &World| matches!(caller(w, "term_b1"), Some(Found::Worker { .. }));
    let mut w = with_worker(Some("inc-w"));
    assert!(is_worker(&w));
    // Its row alone goes: it stays one while the run is listed.
    w.workers.clear();
    w.see();
    assert!(is_worker(&w));
    w.runs = vec![Run {
        id: "run_other".into(),
        coordinator_handle: None,
    }];
    w.see();
    assert_eq!(caller(&w, "term_b1"), None);

    let mut w = with_worker(Some("inc-w"));
    w.workers.clear();
    w.gone(Handle::new("term_b1").unwrap());
    w.row("term_b1", "inc-next", A::Works, false);
    w.see();
    assert_eq!(caller(&w, "term_b1"), None);
}

/// A row without an incarnation may hold an old handle that names another terminal now: it is
/// matched while it is listed, never kept.
#[test]
fn a_worker_row_without_incarnation_is_not_kept() {
    let mut w = with_worker(None);
    assert!(matches!(caller(&w, "term_b1"), Some(Found::Worker { .. })));
    w.workers.clear();
    w.see();
    assert_eq!(caller(&w, "term_b1"), None);
}

/// Control characters go, line ends and tabs stay, and the newest messages up to 64 KB are typed.
#[test]
fn typed_text_is_clean_and_bounded() {
    let id = ChatId::parse("ch_0a1b2c3d4e").unwrap();
    let text = typed_text(id, 3, "!ls\u{1b}[A\r\n\tb\u{7}", std::iter::empty());
    assert_eq!(&*text, "Chat ch_0a1b2c3d4e, question 3.\n\n!ls[A\n\tb");
    let big = "y".repeat(40 << 10);
    let earlier = [("Help", "newest"), ("Person", &*big), ("Help", &*big)];
    let text = typed_text(id, 4, "q", earlier.into_iter());
    assert!(text.contains("newest") && text.contains("pernix chat read ch_0a1b2c3d4e"));
    assert_eq!(text.matches(&*big).count(), 1);
}

impl World {
    fn entry(&self, id: ChatId, n: u32) -> PathBuf {
        let chats = self.s.root.join("data/chats");
        chats.join(id.to_string()).join(format!("{n:06}.json"))
    }

    /// Entry `n` as a file of the chat, `None` while there is none.
    fn stored(&self, id: ChatId, n: u32) -> Option<serde_json::Value> {
        let text = std::fs::read(self.entry(id, n)).ok()?;
        serde_json::from_slice(&text).ok()
    }

    /// A folder stands where entry `n` is written first: its writes fail until `heal`.
    fn block(&self, id: ChatId, n: u32) {
        std::fs::create_dir(self.entry(id, n).with_extension("json.tmp")).unwrap();
    }

    fn heal(&self, id: ChatId, n: u32) {
        std::fs::remove_dir(self.entry(id, n).with_extension("json.tmp")).unwrap();
    }

    fn due(&self) -> Option<Duration> {
        let (p, folder) = (self.view(), self.folder());
        self.core.help_due(&HelpCtx {
            p: &p,
            boot: self.boot,
            folder: &folder,
        })
    }

    /// A chat whose answer, the agent's last message, could not be written. Its terminal is gone.
    fn held(&mut self) -> ChatId {
        let (id, h) = self.working("one");
        self.block(id, 1);
        self.agent(h, A::Idle("It is there."));
        self.gone(h);
        self.see();
        assert_eq!(self.stored(id, 1).unwrap()["state"], "working");
        id
    }
}

fn send(w: &mut World, id: ChatId, key: &str) -> Result<Turn, CoreError> {
    let key = parse_idem_key(key).unwrap();
    w.core.chat_send(&Actor::Human, id, "two", key)
}

/// CR1 F1: the lane writes a held answer once it can, and that is no change of the chat.
#[test]
fn the_lane_writes_a_held_answer() {
    let mut w = World::new();
    w.see();
    assert_eq!(w.due(), None);
    let id = w.held();
    assert_eq!(w.due(), Some(Duration::from_secs(5)));
    let head = w.core.chat_head(id).unwrap();
    let shown = w.turn(id, 1);
    assert_eq!(&*shown.answer.as_ref().unwrap().text, "It is there.");
    let hits = search(&w.core.chat_search_plan(false), "it is there").hits;
    assert_eq!(hits.len(), 1, "the search reads the held answer");

    let mut events = w.core.log().subscribe();
    w.pass(60_000);
    w.see();
    assert_eq!(w.stored(id, 1).unwrap()["state"], "working");
    w.heal(id, 1);
    w.see();
    let file = w.stored(id, 1).unwrap();
    assert_eq!(file["answer"]["text"], "It is there.");
    assert_eq!(w.due(), None);
    assert!(events.try_recv().is_err(), "a retry is no change");
    assert_eq!(w.core.chat_head(id).unwrap(), head);
    w.restart();
    assert_eq!(w.turn(id, 1), shown);
    assert_eq!(w.core.chat_head(id).unwrap().changed_at, head.changed_at);
}

/// CR1 F1: a question is stored only after the held answer, which the next terminal is given.
#[test]
fn a_held_answer_goes_before_the_next_question() {
    let mut w = World::new();
    let id = w.held();
    assert!(matches!(
        send(&mut w, id, "s-1"),
        Err(CoreError::Unavailable("chats"))
    ));
    assert_eq!(w.stored(id, 2), None);
    assert_eq!(w.core.chat_head(id).unwrap().last_entry, 1);
    w.heal(id, 1);
    send(&mut w, id, "s-1").unwrap();
    assert_eq!(w.stored(id, 1).unwrap()["state"], "answered");
    w.restart();
    w.see();
    w.start(A::Idle(""));
    assert!(w.types(Typed::Done).contains("It is there."));
}

/// CR1 F1: a head is stored after the held answer too.
#[test]
fn a_held_answer_goes_before_the_head() {
    let mut w = World::new();
    let id = w.held();
    assert!(w.core.chat_archive(&Actor::Human, id).is_err());
    w.heal(id, 1);
    w.core.chat_archive(&Actor::Human, id).unwrap();
    assert_eq!(w.stored(id, 1).unwrap()["state"], "answered");
}

/// A chat with two answered questions, the first one open on disk as an old write left it.
fn left_open(w: &mut World) -> ChatId {
    let (id, h) = w.working("one");
    w.reply(id, 1, false, "first answer").unwrap();
    w.agent(h, A::Idle("first answer"));
    w.send(id, "two");
    w.types(Typed::Done);
    w.reply(id, 2, false, "second answer").unwrap();
    w.gone(h);
    w.see();
    let mut file = w.stored(id, 1).unwrap();
    (file["state"], file["answer"]) = ("working".into(), serde_json::Value::Null);
    std::fs::write(w.entry(id, 1), file.to_string()).unwrap();
    id
}

/// CR1 F1: an older question that is open on disk ends at the start, and is not typed again.
#[test]
fn an_older_open_question_ends_at_the_start() {
    let mut w = World::new();
    let id = left_open(&mut w);
    let head = w.core.chat_head(id).unwrap();
    w.restart();
    let want = (NoAnswer, Some(NoAnswerReason::NoText), None);
    assert_eq!(w.is(id, 1), want);
    assert_eq!(w.core.chat_head(id).unwrap(), head);
    w.see();
    assert_eq!(w.stored(id, 1).unwrap()["reason"], "no-text");
    assert_eq!(w.job(), None);
}

/// CR1 F1: a deleted chat takes its held turns with it.
#[test]
fn a_deleted_chat_drops_its_held_turns() {
    let mut w = World::new();
    let id = left_open(&mut w);
    w.core.chat_archive(&Actor::Human, id).unwrap();
    w.restart();
    w.core.chat_delete(&Actor::Human, id).unwrap();
    w.see();
    assert_eq!(w.due(), None);
    assert!(!w.entry(id, 1).parent().unwrap().exists());
}
