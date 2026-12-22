//! Foreman messages (foreman-messages C2): what survives a restart, retries by key, and the
//! steps each state allows.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use pernix_engine::core::CoreError;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{BoardArg, CHANNEL, KeyRef, SLICE, WatchArgs};
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{parse_agent_name, parse_handle, parse_idem_key, parse_project_key};
use pernix_model::wire::{
    AnswerMessage, AskMessage, BoardQuery, EventIdent, FinishMessage, MessageEvent, MessageView,
    SubmitMessage, WatchAck,
};
use pernix_model::{
    Actor, AgentActor, Channel, ItemId, MediaType, MessageId, MessageKind, MessageRefusal,
    MessageState, Millis, NewAttachment, RuleError,
};
use pernix_orca::{Run, Snapshot, Terminal};
use pernix_store::GitEnv;
use testutil::Scratch;
use tokio::sync::mpsc;

const A: &str = "term_00000000-0000-4000-8000-00000000000a";
const B: &str = "term_00000000-0000-4000-8000-00000000000b";

struct TestClock;
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(1_000_000)
    }
    fn mono_ms(&self) -> u64 {
        0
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

struct Env {
    s: Scratch,
    ent: Arc<TestEntropy>,
}

impl Env {
    fn new() -> Env {
        let env = Env {
            s: Scratch::new(),
            ent: Arc::default(),
        };
        std::fs::create_dir_all(env.data()).unwrap();
        env
    }

    fn data(&self) -> PathBuf {
        self.s.root.join("data")
    }

    /// A core over the same data dir each time (a restart), no repos.
    fn core(&self) -> Core {
        let (clear, set) = self.s.env();
        let cfg = Config {
            data: DataDir(self.data()),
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
            clock: Arc::new(TestClock),
            entropy: Arc::clone(&self.ent) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        };
        Core::open(cfg, &[], 7)
    }

    /// Names in `messages/` but `staged`, sorted.
    fn folders(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.data().join("messages"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n != "staged")
            .collect();
        v.sort();
        v
    }
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn agent(h: &str, foreman: bool) -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(h).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        foreman,
    })
}

type Got = Result<MessageView, CoreError>;

fn submit(c: &mut Core, k: &str, req: &SubmitMessage) -> Got {
    let key = parse_idem_key(k).unwrap();
    c.message_submit(req.clone(), key, &Actor::Human, Channel::Ui, &mut render())
}

fn answer(c: &mut Core, id: MessageId, k: &str, ask: u32, text: &str) -> Got {
    let req = AnswerMessage {
        ask,
        text: text.into(),
    };
    let key = parse_idem_key(k).unwrap();
    c.message_answer(id, &req, key, &Actor::Human, Channel::Ui, &mut render())
}

fn ask(c: &mut Core, id: MessageId, k: &str, text: &str) -> Got {
    let req = AskMessage { text: text.into() };
    let (key, ch) = (parse_idem_key(k).unwrap(), Channel::CliTerminal);
    c.message_ask(id, &req, key, &agent(A, true), ch, &mut render())
}

fn finish(c: &mut Core, id: MessageId, k: &str, text: &str, items: Vec<ItemId>) -> Got {
    let req = FinishMessage {
        text: text.into(),
        items,
    };
    let (key, ch) = (parse_idem_key(k).unwrap(), Channel::CliTerminal);
    c.message_finish(id, req, key, &agent(A, true), ch, &mut render())
}

fn rule(r: Got) -> RuleError {
    match r {
        Err(CoreError::Rule(e)) => e,
        other => panic!("{other:?}"),
    }
}

fn refusal(r: Got) -> MessageRefusal {
    match rule(r) {
        RuleError::Message { code } => code,
        other => panic!("{other:?}"),
    }
}

/// A foreman in terminal `h` drains the board and acks: the message events it printed.
fn drain(c: &mut Core, h: &str) -> Vec<(MessageId, u32)> {
    let row = Terminal {
        handle: h.into(),
        tab_id: "tab".into(),
        leaf_id: "leaf".into(),
        pane_key: h.into(),
        pty_id: None,
        recorded_pane_key: None,
        worktree_id: "wt1".into(),
        agent_identity: None,
        connected: true,
        writable: true,
        orphaned: false,
        last_output_at: None,
        incarnation: None,
    };
    let mut snap = Snapshot::empty();
    snap.terminals.rows = Arc::from(vec![row]);
    snap.runs.rows = Arc::from(vec![Run {
        id: "run_a1".into(),
        coordinator_handle: Some(h.into()),
    }]);
    let terms = TermIndex::build(&snap.terminals.rows, &snap.runs.rows, &snap.workers.rows);
    let actor = agent(h, true);
    let k = KeyRef {
        actor: &actor,
        pane: Some(h),
        pty: None,
        wt: Some("wt1"),
    };
    let a = WatchArgs {
        board: BoardArg::Set(BoardQuery::default()),
        drain: true,
        ..WatchArgs::default()
    };
    let (tx, _rx) = mpsc::channel(CHANNEL);
    let sid = c.watch_arm_begin(k, &a, &snap, &terms, tx).unwrap().sid;
    while c.watch_arm_slice(sid, SLICE) {}
    let mut got = Vec::new();
    for f in c.watch_arm_finish(sid) {
        let t = std::str::from_utf8(&f).unwrap();
        if let Some(d) = t.strip_prefix("event: msg\ndata: ") {
            got.push(serde_json::from_str::<MessageEvent>(d.trim_end()).unwrap());
        }
    }
    let ident = |e: &MessageEvent| EventIdent {
        item: pernix_engine::watch::NO_ITEM,
        key: parse_idem_key(&e.id.to_string()).unwrap(),
        group: u16::try_from(e.n).unwrap(),
    };
    let ack = WatchAck {
        watch: sid,
        events: got.iter().map(ident).collect::<Vec<_>>().into(),
        caught_up: true,
    };
    c.watch_ack(k, &ack, Millis(1_000_000)).unwrap();
    got.iter().map(|e| (e.id, e.n)).collect()
}

fn request(text: &str) -> SubmitMessage {
    SubmitMessage {
        kind: MessageKind::NewItem,
        text: text.into(),
        project: parse_project_key("proj").ok(),
        images: vec![],
    }
}

/// UT2 (R3.2, R3.4): a stored message survives a restart with its image; the same key returns
/// it, and an acknowledged event is not printed again.
#[test]
fn restart_keeps_message_key_and_ack() {
    let env = Env::new();
    let mut c = env.core();
    let up = c.message_stage(b"png bytes", &MediaType::Png).unwrap();
    let mut req = request("The board jumps\nwhen I scroll");
    req.images = vec![NewAttachment {
        name: "shot.png".into(),
        media: up.media,
        size: up.size,
        hash: up.hash,
        lines: up.lines,
    }];
    let first = submit(&mut c, "k1", &req).unwrap();
    assert_eq!(drain(&mut c, A), [(first.id, 0)]);
    drop(c);

    let mut c = env.core();
    assert_eq!(submit(&mut c, "k1", &req).unwrap(), first);
    let other = request("Something else");
    assert_eq!(
        rule(submit(&mut c, "k1", &other)),
        RuleError::IdempotencyConflict
    );
    assert_eq!(env.folders(), [first.id.to_string()]);
    let cli = c.message(first.id, Channel::CliTerminal, &mut render());
    let path = cli.unwrap().images[0].path.clone().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"png bytes");
    assert_eq!(drain(&mut c, A), []);
    assert_eq!(drain(&mut c, B), [(first.id, 0)]);
}

/// UT2: a submit cut short by a crash leaves nothing; its retry stores one message.
#[test]
fn leftover_submit_is_dropped() {
    let env = Env::new();
    let tmp = env.data().join("messages/tmp-ms_0123456789");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("image-1.png"), b"half").unwrap();
    let mut c = env.core();
    assert!(!tmp.exists());
    let m = submit(&mut c, "k1", &request("Retry")).unwrap();
    assert_eq!(env.folders(), [m.id.to_string()]);
}

/// it_621ae77177: finish deletes the message with its images, also after an answered
/// question; a done record left by an older pernixd or a crash goes at the next start.
#[test]
fn finish_deletes_the_message() {
    let env = Env::new();
    let mut c = env.core();
    let up = c.message_stage(b"png bytes", &MediaType::Png).unwrap();
    let mut req = request("Add a page");
    req.images = vec![NewAttachment {
        name: "shot.png".into(),
        media: up.media,
        size: up.size,
        hash: up.hash,
        lines: up.lines,
    }];
    let id = submit(&mut c, "k1", &req).unwrap().id;
    let kept = submit(&mut c, "k2", &request("Other")).unwrap().id;
    ask(&mut c, id, "q1", "Which page?").unwrap();
    answer(&mut c, id, "a1", 1, "Settings").unwrap();
    let f = finish(&mut c, id, "f1", "Created.", vec![]).unwrap();
    assert_eq!(f.images[0].path, None, "the file is gone");
    assert_eq!(f.result.unwrap().text, "Created.");
    assert_eq!(env.folders(), [kept.to_string()]);
    let open = c.messages(Channel::CliTerminal, &mut render()).messages;
    assert_eq!(open.iter().map(|m| m.id).collect::<Vec<_>>(), [kept]);
    assert!(matches!(
        c.message(id, Channel::Ui, &mut render()),
        Err(CoreError::NoEntry("message"))
    ));
    drop(c);

    let dir = env.data().join("messages").join(kept.to_string());
    let mut m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("message.json")).unwrap()).unwrap();
    m["result"] = serde_json::json!({ "key": "f2", "at": 1, "text": "Done.", "items": [] });
    std::fs::write(dir.join("message.json"), m.to_string()).unwrap();
    let c = env.core();
    assert!(env.folders().is_empty(), "{:?}", env.folders());
    assert!(c.messages(Channel::Ui, &mut render()).messages.is_empty());
}

/// UT3 (R6.3-R6.5): what each state allows, and key replay of every step.
#[test]
fn steps_by_state() {
    let env = Env::new();
    let mut c = env.core();
    let id = submit(&mut c, "k1", &request("Text")).unwrap().id;
    // Waiting: no answer. Ask opens a question, and its retry changes nothing.
    assert_eq!(
        refusal(answer(&mut c, id, "a0", 1, "x")),
        MessageRefusal::NoQuestion
    );
    let q = ask(&mut c, id, "q1", "Which page?").unwrap();
    assert_eq!(q.state, MessageState::Question);
    assert_eq!(ask(&mut c, id, "q1", "Which page?").unwrap(), q);
    assert_eq!(
        rule(ask(&mut c, id, "q1", "Other?")),
        RuleError::IdempotencyConflict
    );
    // Question: no second one, and only it takes an answer.
    assert_eq!(
        refusal(ask(&mut c, id, "q2", "And?")),
        MessageRefusal::QuestionOpen
    );
    assert_eq!(
        refusal(answer(&mut c, id, "a0", 2, "x")),
        MessageRefusal::NoQuestion
    );
    let a = answer(&mut c, id, "a1", 1, "The board").unwrap();
    assert_eq!(a.state, MessageState::Waiting);
    assert_eq!(answer(&mut c, id, "a1", 1, "The board").unwrap(), a);
    assert_eq!(
        rule(answer(&mut c, id, "a1", 1, "Settings")),
        RuleError::IdempotencyConflict
    );
    // The answer is an event of its own.
    assert_eq!(drain(&mut c, A), [(id, 0), (id, 1)]);
    // Finish works while a question is open; an unknown item leaves the message as it is.
    ask(&mut c, id, "q2", "Phone too?").unwrap();
    let none = ItemId::from_raw([9; 5]);
    assert_eq!(
        rule(finish(&mut c, id, "f1", "Done.", vec![none])),
        RuleError::UnknownItem(none)
    );
    assert_eq!(
        rule(finish(&mut c, id, "q2", "Done.", vec![])),
        RuleError::IdempotencyConflict
    );
    let f = finish(&mut c, id, "f1", "Done.", vec![]).unwrap();
    assert_eq!(f.state, MessageState::Done);
    // After the delete, every retry replays the finished message, a new step is refused.
    assert_eq!(finish(&mut c, id, "f1", "Done.", vec![]).unwrap(), f);
    assert_eq!(ask(&mut c, id, "q2", "Phone too?").unwrap(), f);
    assert_eq!(
        rule(finish(&mut c, id, "f1", "Other.", vec![])),
        RuleError::IdempotencyConflict
    );
    assert_eq!(
        submit(&mut c, "k1", &request("Text")).unwrap().state,
        MessageState::Done
    );
    for r in [
        ask(&mut c, id, "q3", "x"),
        answer(&mut c, id, "a2", 2, "x"),
        finish(&mut c, id, "f2", "Done.", vec![]),
    ] {
        assert_eq!(refusal(r), MessageRefusal::Done);
    }
    // Only the human in the web app sends, only the foreman asks and finishes.
    let key = parse_idem_key("z").unwrap();
    for (who, ch) in [
        (Actor::Human, Channel::CliHuman),
        (agent(A, true), Channel::CliTerminal),
    ] {
        let r = c.message_submit(request("x"), key, &who, ch, &mut render());
        assert!(matches!(rule(r), RuleError::ActorNotAllowed { .. }));
    }
    for who in [Actor::Human, agent(A, false)] {
        let req = AskMessage { text: "x".into() };
        let r = c.message_ask(id, &req, key, &who, Channel::CliTerminal, &mut render());
        assert!(matches!(rule(r), RuleError::ActorNotAllowed { .. }));
    }
}
