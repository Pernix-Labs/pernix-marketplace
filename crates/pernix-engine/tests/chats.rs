//! Help chats 1, task 3 (design sections 4 and 5): chat files, turns, search and seen. Every
//! test runs on its own scratch data dir; no terminal, no clock but the injected one.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use pernix_engine::chats::{Unreadable, search};
use pernix_engine::core::CoreError;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::chat::{
    Author, ChatEntry, ChatId, ChatRefusal, ChatReply, HitWhere, ReplySource, TurnState,
};
use pernix_model::text::{parse_agent_name, parse_idem_key};
use pernix_model::wire::WaitKind;
use pernix_model::{Actor, Millis, RoleAgent, RuleError};
use pernix_store::GitEnv;
use testutil::Scratch;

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
        for chunk in buf.chunks_mut(8) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&n[..chunk.len()]);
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
        let env = Env {
            s: Scratch::new(),
            clock: Arc::new(TestClock(AtomicI64::new(1_000_000))),
            ent: Arc::default(),
        };
        std::fs::create_dir_all(env.data()).unwrap();
        env
    }

    fn data(&self) -> PathBuf {
        self.s.root.join("data")
    }

    /// Sets the injected time (ms).
    fn at(&self, ms: i64) {
        self.clock.0.store(ms, Ordering::Relaxed);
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
            clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
            entropy: Arc::clone(&self.ent) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        };
        Core::open(cfg, &[], 7)
    }

    /// Folder of chat `id` in the data dir.
    fn chat_dir(&self, id: ChatId) -> PathBuf {
        self.data().join("chats").join(id.to_string())
    }
}

/// Every file of a chat folder with its bytes, sorted by name.
fn snapshot(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

fn human() -> Actor {
    Actor::Human
}

fn agent(name: &str) -> RoleAgent {
    RoleAgent {
        agent: parse_agent_name(name).unwrap(),
        model: None,
        effort: None,
    }
}

fn key(k: &str) -> pernix_model::text::IdemKey {
    parse_idem_key(k).unwrap()
}

/// The refusal of a failed chat action; panics on any other outcome.
fn refusal<T: std::fmt::Debug>(r: Result<T, CoreError>) -> ChatRefusal {
    match r {
        Err(CoreError::Rule(RuleError::Chat(c))) => *c,
        other => panic!("not a chat refusal: {other:?}"),
    }
}

fn note(text: &str, question: u32) -> ChatReply {
    ChatReply {
        question,
        note: true,
        text: text.into(),
        sources: Vec::new(),
        items: Vec::new(),
    }
}

fn answer(text: &str, question: u32) -> ChatReply {
    ChatReply {
        question,
        note: false,
        text: text.into(),
        sources: vec![ReplySource::Page {
            path: "/settings".into(),
        }],
        items: Vec::new(),
    }
}

/// A chat with one question, started and running: turn 1 is `working`.
fn running_chat(c: &mut Core, text: &str) -> ChatId {
    let head = c
        .chat_new(&human(), None, Some(text), key("k-new"))
        .unwrap();
    c.chat_turn_state(head.id, 1, TurnState::Working, None)
        .unwrap();
    head.id
}

#[test]
fn round_trip_and_restart() {
    let env = Env::new();
    let mut c = env.core();
    let head = c
        .chat_new(
            &human(),
            None,
            Some("Where is the limit of open items?"),
            key("k-1"),
        )
        .unwrap();
    assert_eq!(&*head.title, "Where is the limit of open items?");
    assert_eq!(head.last_entry, 1);
    assert_eq!(head.state, Some(TurnState::WaitingToStart));
    let id = head.id;
    c.chat_turn_state(id, 1, TurnState::Working, None).unwrap();
    env.at(1_000_500);
    c.chat_reply(id, &answer("In Settings.", 1)).unwrap();
    let before = c.chat_view(id, None, 50).unwrap();
    assert_eq!(before.entries.len(), 1);
    match &before.entries[0] {
        ChatEntry::Turn(t) => {
            assert_eq!(t.state, TurnState::Answered);
            assert_eq!(t.answer.as_ref().unwrap().text.as_ref(), "In Settings.");
            assert_eq!(t.answer.as_ref().unwrap().by, Author::Help);
        }
        other => panic!("{other:?}"),
    }
    assert!(before.chat.new_answer);
    c.chat_seen(&human(), id, 1).unwrap();
    assert!(!c.chat_head(id).unwrap().new_answer);

    // The same chat after a restart: same head, same entries.
    let again = env.core();
    assert_eq!(
        again.chat_view(id, None, 50).unwrap().entries,
        before.entries
    );
    let listed = again.chat_list(false);
    assert_eq!(listed.chats.len(), 1);
    assert_eq!(listed.chats[0].changed_at, before.chat.changed_at);
    assert!(listed.unreadable.is_empty());
}

#[test]
fn damaged_chat_beside_a_good_one() {
    let env = Env::new();
    let mut c = env.core();
    let bad = c
        .chat_new(&human(), None, Some("broken"), key("k-a"))
        .unwrap()
        .id;
    let good = c
        .chat_new(&human(), None, Some("fine"), key("k-b"))
        .unwrap()
        .id;
    drop(c);
    std::fs::write(env.chat_dir(bad).join("000001.json"), b"{ not json").unwrap();
    let bad_files = snapshot(&env.chat_dir(bad));

    let mut c = env.core();
    let list = c.chat_list(false);
    assert_eq!(
        list.unreadable,
        vec![Unreadable {
            id: bad,
            archived: false
        }]
    );
    assert_eq!(list.chats.len(), 1);
    assert_eq!(list.chats[0].id, good);
    assert!(c.chat_head(bad).is_err());
    // Serving the good chat never writes into the damaged one.
    c.chat_send(&human(), good, "more", key("k-c")).unwrap_err();
    c.chat_turn_state(good, 1, TurnState::Working, None)
        .unwrap();
    c.chat_archive(&human(), good).unwrap();
    c.chat_activate(&human(), good).unwrap();
    assert_eq!(snapshot(&env.chat_dir(bad)), bad_files);
    assert_eq!(c.chat_view(good, None, 50).unwrap().entries.len(), 1);
}

#[test]
fn failed_write_changes_nothing() {
    let env = Env::new();
    // A file stands where the chats folder should be.
    std::fs::write(env.data().join("chats"), b"x").unwrap();
    let mut c = env.core();
    let r = c.chat_new(&human(), None, Some("first"), key("k-1"));
    assert!(matches!(r, Err(CoreError::Unavailable("chats"))));
    assert!(c.chat_list(false).chats.is_empty());
    drop(c);

    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "question");
    c.chat_stop(&human(), id, 1).unwrap();
    // A folder stands where the second entry file should be: the rename fails.
    std::fs::create_dir(env.chat_dir(id).join("000002.json")).unwrap();
    let r = c.chat_send(&human(), id, "second", key("k-2"));
    assert!(matches!(r, Err(CoreError::Unavailable("chats"))));
    // Memory is as before the failed write: the stopped turn is still the newest entry.
    let head = c.chat_head(id).unwrap();
    assert_eq!(head.last_entry, 1);
    assert_eq!(head.state, Some(TurnState::Stopped));
}

#[test]
fn search_table() {
    let env = Env::new();
    let mut c = env.core();
    env.at(1_000_100);
    let a = c
        .chat_new(&human(), None, Some("Limits of open items"), key("k-a"))
        .unwrap()
        .id;
    c.chat_turn_state(a, 1, TurnState::Working, None).unwrap();
    env.at(1_000_200);
    c.chat_reply(a, &answer("In Settings.", 1)).unwrap();

    env.at(1_000_300);
    let b = c
        .chat_new(&human(), None, Some("Weather notes"), key("k-b"))
        .unwrap()
        .id;
    c.chat_turn_state(b, 1, TurnState::Working, None).unwrap();
    env.at(1_000_400);
    c.chat_reply(b, &note("LIMIT page is old", 1)).unwrap();
    env.at(1_000_500);
    let archived = c.chat_archive(&human(), b).unwrap();
    assert_eq!(archived.archived_at, Some(Millis(1_000_500)));

    env.at(1_000_600);
    let d = c
        .chat_new(&human(), None, Some("limit in weather"), key("k-d"))
        .unwrap()
        .id;

    let plan = c.chat_search_plan(false);
    let got = search(&plan, "LIMIT");
    assert!(got.unreadable.is_empty());
    let mut rows: Vec<(ChatId, HitWhere, Option<u32>)> = got
        .hits
        .iter()
        .map(|h| (h.chat, h.place, h.entry))
        .collect();
    rows.sort_by_key(|r| (r.0, r.1 as u8, r.2));
    let mut want = vec![
        (a, HitWhere::Title, None),
        (a, HitWhere::Question, Some(1)),
        (d, HitWhere::Title, None),
        (d, HitWhere::Question, Some(1)),
    ];
    want.sort_by_key(|r| (r.0, r.1 as u8, r.2));
    assert_eq!(rows, want);

    // Archived chats join only when asked; the archived note hit carries its times.
    let plan = c.chat_search_plan(true);
    let all = search(&plan, "limit");
    let note_hit = all
        .hits
        .iter()
        .find(|h| h.chat == b)
        .expect("archived note hit");
    assert_eq!(note_hit.place, HitWhere::Note);
    assert_eq!(note_hit.entry, Some(1));
    assert!(note_hit.archived);
    assert_eq!(note_hit.archived_at, Some(Millis(1_000_500)));
    assert_eq!(note_hit.changed_at, c.chat_head(b).unwrap().changed_at);
    assert_eq!(all.hits.len(), 5);

    // No match is an empty result, not an error.
    assert!(
        search(&c.chat_search_plan(true), "nothing here")
            .hits
            .is_empty()
    );
    assert!(search(&c.chat_search_plan(true), "   ").hits.is_empty());
}

#[test]
fn unknown_author_reads_as_other() {
    let env = Env::new();
    let mut c = env.core();
    let id = c
        .chat_new(&human(), None, Some("who"), key("k-1"))
        .unwrap()
        .id;
    drop(c);
    let path = env.chat_dir(id).join("000001.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text.replacen(r#""by":{"kind":"human"}"#, r#""by":{"kind":"robot"}"#, 1);
    assert!(text.contains("robot"));
    std::fs::write(&path, text).unwrap();

    let c = env.core();
    assert!(c.chat_list(false).unreadable.is_empty());
    match &c.chat_view(id, None, 50).unwrap().entries[0] {
        ChatEntry::Turn(t) => assert_eq!(t.question.by, Author::Other),
        other => panic!("{other:?}"),
    }
}

#[test]
fn stop_against_answer_one_wins() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    c.chat_reply(id, &answer("done", 1)).unwrap();
    assert_eq!(refusal(c.chat_stop(&human(), id, 1)), ChatRefusal::NoTurn);
    assert_eq!(
        c.chat_view(id, None, 50).unwrap().chat.state,
        Some(TurnState::Answered)
    );

    let id = running_chat(&mut c, "second");
    let stopped = c.chat_stop(&human(), id, 1).unwrap();
    assert_eq!(stopped.state, TurnState::Stopped);
    assert_eq!(
        refusal(c.chat_reply(id, &answer("late", 1))),
        ChatRefusal::Late
    );
    assert_eq!(
        refusal(c.chat_reply(id, &note("late", 1))),
        ChatRefusal::Late
    );
}

#[test]
fn turn_rules_while_a_turn_runs_and_after() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    assert_eq!(
        refusal(c.chat_send(&human(), id, "x", key("k-2"))),
        ChatRefusal::TurnRuns
    );
    assert_eq!(
        refusal(c.chat_again(&human(), id, 1, key("k-3"))),
        ChatRefusal::TurnRuns
    );
    assert_eq!(
        refusal(c.chat_set_agent(&human(), id, agent("opencode"), key("k-4"))),
        ChatRefusal::TurnRuns
    );
    assert_eq!(c.chat_view(id, None, 50).unwrap().chat.last_entry, 1);

    c.chat_stop(&human(), id, 1).unwrap();
    let again = c.chat_again(&human(), id, 1, key("k-5")).unwrap();
    assert_eq!(again.n, 2);
    assert_eq!(again.question.again, Some(1));
    assert_eq!(
        refusal(c.chat_again(&human(), id, 1, key("k-6"))),
        ChatRefusal::TurnRuns
    );
    assert_eq!(refusal(c.chat_stop(&human(), id, 1)), ChatRefusal::NoTurn);
}

#[test]
fn stop_and_reply_clear_the_wait_and_notes_keep_order() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    c.chat_turn_state(
        id,
        1,
        TurnState::WaitingAtComputer,
        Some(WaitKind::Permission),
    )
    .unwrap();
    assert_eq!(c.chat_head(id).unwrap().wait, Some(WaitKind::Permission));
    c.chat_reply(id, &note("one", 1)).unwrap();
    c.chat_reply(id, &note("two", 1)).unwrap();
    let head = c.chat_head(id).unwrap();
    assert_eq!(head.wait, None);
    assert_eq!(head.state, Some(TurnState::Working));
    match &c.chat_view(id, None, 50).unwrap().entries[0] {
        ChatEntry::Turn(t) => {
            let texts: Vec<&str> = t.notes.iter().map(|n| &*n.text).collect();
            assert_eq!(texts, ["one", "two"]);
        }
        other => panic!("{other:?}"),
    }
    assert!(
        c.chat_turn_state(id, 1, TurnState::WaitingAtComputer, None)
            .is_err()
    );
}

#[test]
fn reply_to_an_older_question_is_late() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    c.chat_stop(&human(), id, 1).unwrap();
    c.chat_again(&human(), id, 1, key("k-2")).unwrap();
    c.chat_turn_state(id, 2, TurnState::Working, None).unwrap();
    assert_eq!(
        refusal(c.chat_reply(id, &answer("old", 1))),
        ChatRefusal::Late
    );
    c.chat_reply(id, &answer("new", 2)).unwrap();
}

#[test]
fn archive_of_a_running_turn_stops_first() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    let head = c.chat_archive(&human(), id).unwrap();
    assert!(head.archived_at.is_some());
    match &c.chat_view(id, None, 50).unwrap().entries[0] {
        ChatEntry::Turn(t) => {
            assert_eq!(t.state, TurnState::Stopped);
            assert_eq!(t.wait, None);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(c.chat_list(true).chats.len(), 1);
    assert!(c.chat_list(false).chats.is_empty());
    // A message makes the chat active again (R7.6).
    c.chat_send(&human(), id, "again", key("k-2")).unwrap();
    assert!(c.chat_head(id).unwrap().archived_at.is_none());
}

#[test]
fn agent_change_seen_and_delete() {
    let env = Env::new();
    let mut c = env.core();
    let id = c.chat_new(&human(), None, None, key("k-1")).unwrap().id;
    let head = c
        .chat_set_agent(&human(), id, agent("opencode"), key("k-2"))
        .unwrap();
    assert_eq!(head.agent.agent.as_str(), "opencode");
    assert_eq!(head.last_entry, 1);
    assert!(matches!(
        c.chat_view(id, None, 50).unwrap().entries[0],
        ChatEntry::Agent { n: 1, .. }
    ));
    assert!(matches!(
        c.chat_seen(&human(), id, 9),
        Err(CoreError::BadValue { .. })
    ));
    assert_eq!(
        refusal(c.chat_delete(&human(), id).map(|()| 0)),
        ChatRefusal::NotArchived
    );
    c.chat_archive(&human(), id).unwrap();
    c.chat_delete(&human(), id).unwrap();
    assert!(c.chat_head(id).is_err());
    assert!(!env.chat_dir(id).exists());
    assert!(search(&c.chat_search_plan(true), "limit").hits.is_empty());
}

#[test]
fn bad_item_source_is_refused() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    let req = ChatReply {
        question: 1,
        note: false,
        text: "ok".into(),
        sources: vec![ReplySource::File {
            path: "/no/such/repo/file.md".into(),
            line: Some(3),
        }],
        items: vec![pernix_model::ItemId::from_raw([1, 2, 3, 4, 5])],
    };
    assert!(matches!(
        refusal(c.chat_reply(id, &req)),
        ChatRefusal::BadSource { .. }
    ));
    assert_eq!(c.chat_head(id).unwrap().state, Some(TurnState::Working));
}

#[test]
fn unknown_chat_is_not_found() {
    let env = Env::new();
    let mut c = env.core();
    let id = ChatId::from_raw([9, 9, 9, 9, 9]);
    assert!(matches!(
        c.chat_send(&human(), id, "x", key("k-1")),
        Err(CoreError::NoEntry("chat"))
    ));
    assert!(matches!(
        c.chat_view(id, None, 50),
        Err(CoreError::NoEntry("chat"))
    ));
}
