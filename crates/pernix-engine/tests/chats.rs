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
        .chat_new(&human(), None, Some(text), key(&format!("k-{text}")))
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
    c.chat_reply(id, &answer("In Settings.", 1), key("r-1"))
        .unwrap();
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
    assert!(matches!(
        c.chat_head(bad),
        Err(CoreError::Unavailable("chats"))
    ));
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
    c.chat_reply(a, &answer("In Settings.", 1), key("r-2"))
        .unwrap();

    env.at(1_000_300);
    let b = c
        .chat_new(&human(), None, Some("Weather notes"), key("k-b"))
        .unwrap()
        .id;
    c.chat_turn_state(b, 1, TurnState::Working, None).unwrap();
    env.at(1_000_400);
    c.chat_reply(b, &note("LIMIT page is old", 1), key("r-3"))
        .unwrap();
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
    c.chat_reply(id, &answer("done", 1), key("r-4")).unwrap();
    assert_eq!(refusal(c.chat_stop(&human(), id, 1)), ChatRefusal::NoTurn);
    assert_eq!(
        c.chat_view(id, None, 50).unwrap().chat.state,
        Some(TurnState::Answered)
    );

    let id = running_chat(&mut c, "second");
    let stopped = c.chat_stop(&human(), id, 1).unwrap();
    assert_eq!(stopped.state, TurnState::Stopped);
    assert_eq!(
        refusal(c.chat_reply(id, &answer("late", 1), key("r-5"))),
        ChatRefusal::Late
    );
    assert_eq!(
        refusal(c.chat_reply(id, &note("late", 1), key("r-6"))),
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
    c.chat_reply(id, &note("one", 1), key("r-7")).unwrap();
    c.chat_reply(id, &note("two", 1), key("r-8")).unwrap();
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
        refusal(c.chat_reply(id, &answer("old", 1), key("r-9"))),
        ChatRefusal::Late
    );
    c.chat_reply(id, &answer("new", 2), key("r-10")).unwrap();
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
        refusal(c.chat_reply(id, &req, key("r-11"))),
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

/// A retry with the same key gives the first result and stores nothing twice; another request
/// under the key is a conflict. Also after a restart (R14.3).
#[test]
fn a_retry_with_the_same_key_returns_the_first_result() {
    let env = Env::new();
    let mut c = env.core();
    let first = c
        .chat_new(&human(), None, Some("same"), key("n-1"))
        .unwrap();
    let again = c
        .chat_new(&human(), None, Some("same"), key("n-1"))
        .unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(c.chat_list(false).chats.len(), 1);
    assert!(matches!(
        c.chat_new(&human(), None, Some("other"), key("n-1")),
        Err(CoreError::Rule(RuleError::IdempotencyConflict))
    ));
    let id = first.id;
    c.chat_turn_state(id, 1, TurnState::Working, None).unwrap();
    c.chat_reply(id, &answer("done", 1), key("r-1")).unwrap();
    let replay = c.chat_reply(id, &answer("done", 1), key("r-1")).unwrap();
    assert_eq!(replay.state, TurnState::Answered);
    assert!(matches!(
        c.chat_reply(id, &note("x", 1), key("r-1")),
        Err(CoreError::Rule(RuleError::IdempotencyConflict))
    ));
    c.chat_set_agent(&human(), id, agent("opencode"), key("a-1"))
        .unwrap();
    c.chat_set_agent(&human(), id, agent("opencode"), key("a-1"))
        .unwrap();
    assert_eq!(c.chat_head(id).unwrap().last_entry, 2);
    let sent = c.chat_send(&human(), id, "next", key("s-1")).unwrap();
    let sent_again = c.chat_send(&human(), id, "next", key("s-1")).unwrap();
    assert_eq!((sent.n, sent_again.n), (3, 3));
    assert!(matches!(
        c.chat_send(&human(), id, "other", key("s-1")),
        Err(CoreError::Rule(RuleError::IdempotencyConflict))
    ));
    assert_eq!(c.chat_head(id).unwrap().last_entry, 3);
    drop(c);

    let mut c = env.core();
    assert_eq!(
        c.chat_new(&human(), None, Some("same"), key("n-1"))
            .unwrap()
            .id,
        id
    );
    assert_eq!(c.chat_send(&human(), id, "next", key("s-1")).unwrap().n, 3);
    c.chat_set_agent(&human(), id, agent("opencode"), key("a-1"))
        .unwrap();
    assert_eq!(c.chat_head(id).unwrap().last_entry, 3);
}

/// The title is made by the first question, also when an agent change came before it (R8.5).
#[test]
fn first_question_makes_the_title_after_an_agent_change() {
    let env = Env::new();
    let mut c = env.core();
    let id = c.chat_new(&human(), None, None, key("t-1")).unwrap().id;
    assert_eq!(&*c.chat_head(id).unwrap().title, "");
    c.chat_set_agent(&human(), id, agent("opencode"), key("t-2"))
        .unwrap();
    let turn = c
        .chat_send(&human(), id, "Where is the limit?\nmore", key("t-3"))
        .unwrap();
    assert_eq!(turn.n, 2);
    assert_eq!(&*c.chat_head(id).unwrap().title, "Where is the limit?");
    let text = std::fs::read_to_string(env.chat_dir(id).join("chat.json")).unwrap();
    assert!(text.contains(r#""titleBy":"first-words""#));
    drop(c);
    let c = env.core();
    assert_eq!(&*c.chat_head(id).unwrap().title, "Where is the limit?");
}

/// R8.5: the agent's title is stored only while the title is still the first words of the first
/// question. Otherwise, and for a chat that does not exist, nothing changes: not the title, the
/// change time or the file.
#[test]
fn late_title_is_stored_only_over_the_first_words() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    let head = c.chat_head(id).unwrap();
    assert_eq!(&*head.title, "first");
    let file = || std::fs::read(env.chat_dir(id).join("chat.json")).unwrap();
    let before = file();

    env.at(1_000_900);
    assert!(matches!(c.chat_set_title(id, "other", "Limit"), Ok(false)));
    let now = c.chat_head(id).unwrap();
    assert_eq!(&*now.title, "first");
    assert_eq!(now.changed_at, head.changed_at);
    assert_eq!(file(), before);

    let unknown = ChatId::from_raw([9, 9, 9, 9, 9]);
    assert!(matches!(
        c.chat_set_title(unknown, "first", "Limit"),
        Ok(false)
    ));

    assert!(matches!(c.chat_set_title(id, "first", "Limit"), Ok(true)));
    let done = c.chat_head(id).unwrap();
    assert_eq!(&*done.title, "Limit");
    assert_eq!(done.changed_at, head.changed_at);
    assert_ne!(file(), before);
}

/// A hit shows at most 120 characters with the match inside, also when the match is far back.
#[test]
fn snippet_keeps_a_match_further_back() {
    let env = Env::new();
    let mut c = env.core();
    let long = format!("{}needle here{}", "word ".repeat(60), " end".repeat(40));
    let id = c
        .chat_new(&human(), None, Some(&long), key("q-1"))
        .unwrap()
        .id;
    let got = search(&c.chat_search_plan(false), "NEEDLE");
    let hit = got
        .hits
        .iter()
        .find(|h| h.chat == id && h.place == HitWhere::Question)
        .expect("question hit");
    assert!(hit.snippet.chars().count() <= 120);
    assert!(hit.snippet.contains("needle here"));
}

/// The answer's html stays empty in the file; the API fills it at each read (C4).
#[test]
fn answer_html_is_left_empty_in_the_file() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    c.chat_reply(id, &answer("**bold** <x>", 1), key("r-x"))
        .unwrap();
    let file = std::fs::read_to_string(env.chat_dir(id).join("000001.json")).unwrap();
    assert!(file.contains(r#""html":"""#));
    match &c.chat_view(id, None, 50).unwrap().entries[0] {
        ChatEntry::Turn(t) => assert_eq!(t.answer.as_ref().unwrap().html.as_ref(), ""),
        other => panic!("{other:?}"),
    }
}

/// The time of a stop and of making a chat active survives a restart (C5).
#[test]
fn changed_at_survives_a_restart() {
    let env = Env::new();
    let mut c = env.core();
    env.at(1_000_100);
    let id = running_chat(&mut c, "first");
    env.at(1_000_300);
    c.chat_stop(&human(), id, 1).unwrap();
    env.at(1_000_500);
    c.chat_archive(&human(), id).unwrap();
    env.at(1_000_600);
    c.chat_activate(&human(), id).unwrap();
    assert_eq!(c.chat_head(id).unwrap().changed_at, Millis(1_000_600));
    drop(c);
    let c = env.core();
    assert_eq!(c.chat_head(id).unwrap().changed_at, Millis(1_000_600));
    match &c.chat_view(id, None, 50).unwrap().entries[0] {
        ChatEntry::Turn(t) => assert_eq!(t.state, TurnState::Stopped),
        other => panic!("{other:?}"),
    }
}

/// Ask again works on the newest question after an agent change, and on no other (C6).
#[test]
fn ask_again_after_an_agent_change_uses_the_new_agent() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    c.chat_turn_state(id, 1, TurnState::NoAnswer, None).unwrap();
    c.chat_set_agent(&human(), id, agent("opencode"), key("a-1"))
        .unwrap();
    let again = c.chat_again(&human(), id, 1, key("g-1")).unwrap();
    assert_eq!((again.n, again.question.again), (3, Some(1)));
    c.chat_turn_state(id, 3, TurnState::Working, None).unwrap();
    c.chat_reply(id, &answer("new", 3), key("r-new")).unwrap();
    match &c.chat_view(id, None, 50).unwrap().entries[2] {
        ChatEntry::Turn(t) => {
            assert_eq!(t.answer.as_ref().unwrap().agent.agent.as_str(), "opencode")
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        refusal(c.chat_again(&human(), id, 1, key("g-2"))),
        ChatRefusal::NotRepeatable
    ));
}

/// A failed archive leaves the stop in place: the stop is a change of its own (F2).
#[test]
fn a_failed_archive_keeps_the_stop() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    // A folder stands where the head file is written: the archiving fails.
    std::fs::create_dir(env.chat_dir(id).join("chat.json.tmp")).unwrap();
    assert!(matches!(
        c.chat_archive(&human(), id),
        Err(CoreError::Unavailable("chats"))
    ));
    let view = c.chat_view(id, None, 50).unwrap();
    assert_eq!(view.chat.archived_at, None);
    assert_eq!(view.chat.state, Some(TurnState::Stopped));
}

/// A failed head write removes the new entry and leaves the head as it was (F4).
#[test]
fn failed_head_write_removes_the_new_entry() {
    let env = Env::new();
    let mut c = env.core();
    // An untitled chat: the first question writes the head (the title).
    let id = c.chat_new(&human(), None, None, key("k-1")).unwrap().id;
    c.chat_set_agent(&human(), id, agent("opencode"), key("k-2"))
        .unwrap();
    let head_before = std::fs::read(env.chat_dir(id).join("chat.json")).unwrap();
    std::fs::create_dir(env.chat_dir(id).join("chat.json.tmp")).unwrap();
    assert!(matches!(
        c.chat_send(&human(), id, "second", key("s-2")),
        Err(CoreError::Unavailable("chats"))
    ));
    assert!(!env.chat_dir(id).join("000002.json").exists());
    assert_eq!(
        std::fs::read(env.chat_dir(id).join("chat.json")).unwrap(),
        head_before
    );
    assert_eq!(c.chat_head(id).unwrap().last_entry, 1);
    assert_eq!(&*c.chat_head(id).unwrap().title, "");
}

/// A crash between the entry and the head: the agent is the `to` of the last change (F3).
#[test]
fn crash_before_the_head_keeps_the_last_agent() {
    let env = Env::new();
    let mut c = env.core();
    let id = c.chat_new(&human(), None, None, key("k-1")).unwrap().id;
    let head_before = std::fs::read(env.chat_dir(id).join("chat.json")).unwrap();
    c.chat_set_agent(&human(), id, agent("opencode"), key("k-2"))
        .unwrap();
    std::fs::write(env.chat_dir(id).join("chat.json"), head_before).unwrap();
    drop(c);
    let c = env.core();
    assert_eq!(c.chat_head(id).unwrap().agent.agent.as_str(), "opencode");
}

/// A crash between the first question and the head with its title: the title is its first words,
/// also after a later question, and no title run starts (CR1 F2).
#[test]
fn crash_before_the_title_keeps_the_first_words() {
    let env = Env::new();
    let mut c = env.core();
    let id = c.chat_new(&human(), None, None, key("k-1")).unwrap().id;
    let head_before = std::fs::read(env.chat_dir(id).join("chat.json")).unwrap();
    c.chat_send(&human(), id, "Where is it?", key("k-2"))
        .unwrap();
    std::fs::write(env.chat_dir(id).join("chat.json"), head_before).unwrap();
    drop(c);
    let mut c = env.core();
    assert_eq!(&*c.chat_head(id).unwrap().title, "Where is it?");
    c.chat_stop(&human(), id, 1).unwrap();
    c.chat_send(&human(), id, "And then?", key("k-3")).unwrap();
    assert_eq!(&*c.chat_head(id).unwrap().title, "Where is it?");
    assert_eq!(c.chat_next_title(), None);
}

/// A crash after a turn began on an archived chat: the chat loads as active (F3).
#[test]
fn turn_after_the_archiving_loads_as_active() {
    let env = Env::new();
    let mut c = env.core();
    env.at(1_000_100);
    let id = c
        .chat_new(&human(), None, Some("first"), key("k-1"))
        .unwrap()
        .id;
    env.at(1_000_200);
    c.chat_archive(&human(), id).unwrap();
    let archived_head = std::fs::read(env.chat_dir(id).join("chat.json")).unwrap();
    env.at(1_000_300);
    c.chat_send(&human(), id, "second", key("k-2")).unwrap();
    std::fs::write(env.chat_dir(id).join("chat.json"), archived_head).unwrap();
    drop(c);
    let c = env.core();
    let head = c.chat_head(id).unwrap();
    assert_eq!(head.archived_at, None);
    assert_eq!(head.last_entry, 2);
}

/// A stored fingerprint is a short hash: it holds no text of a long question, and replay and
/// conflict still work after a restart (G1).
#[test]
fn long_question_stores_a_short_fingerprint() {
    let env = Env::new();
    let mut c = env.core();
    let long = "Question text, long and repeated. ".repeat(150);
    assert!(long.len() > 4000);
    let id = c.chat_new(&human(), None, None, key("f-1")).unwrap().id;
    c.chat_set_agent(&human(), id, agent("opencode"), key("f-2"))
        .unwrap();
    let sent = c.chat_send(&human(), id, &long, key("f-3")).unwrap();
    assert_eq!(sent.n, 2);
    let file = std::fs::read_to_string(env.chat_dir(id).join("000002.json")).unwrap();
    let value: serde_json::Value = serde_json::from_str(&file).unwrap();
    let fp = value["fp"].as_str().unwrap();
    assert!(fp.len() < 64, "{fp}");
    assert!(!fp.contains("Question text"), "fingerprint holds text");
    drop(c);

    let mut c = env.core();
    assert_eq!(c.chat_send(&human(), id, &long, key("f-3")).unwrap().n, 2);
    assert!(matches!(
        c.chat_send(&human(), id, "other", key("f-3")),
        Err(CoreError::Rule(RuleError::IdempotencyConflict))
    ));
    assert_eq!(c.chat_head(id).unwrap().last_entry, 2);
}

/// A replayed `again` stores no second turn, also after a restart (R14.3, C1).
#[test]
fn again_replay_after_a_restart_stores_nothing_twice() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    c.chat_stop(&human(), id, 1).unwrap();
    assert_eq!(c.chat_again(&human(), id, 1, key("g-1")).unwrap().n, 2);
    let before = snapshot(&env.chat_dir(id));
    assert_eq!(c.chat_again(&human(), id, 1, key("g-1")).unwrap().n, 2);
    assert_eq!(c.chat_head(id).unwrap().last_entry, 2);
    assert_eq!(snapshot(&env.chat_dir(id)), before);
    drop(c);

    let mut c = env.core();
    assert_eq!(c.chat_again(&human(), id, 1, key("g-1")).unwrap().n, 2);
    assert_eq!(c.chat_head(id).unwrap().last_entry, 2);
    assert_eq!(snapshot(&env.chat_dir(id)), before);
}

/// A replayed note is stored once, also after a restart (R14.3, C1).
#[test]
fn note_replay_after_a_restart_stores_nothing_twice() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    let req = note("one", 1);
    c.chat_reply(id, &req, key("r-1")).unwrap();
    let before = snapshot(&env.chat_dir(id));
    assert_eq!(c.chat_reply(id, &req, key("r-1")).unwrap().notes.len(), 1);
    assert_eq!(snapshot(&env.chat_dir(id)), before);
    drop(c);

    let mut c = env.core();
    assert_eq!(c.chat_reply(id, &req, key("r-1")).unwrap().notes.len(), 1);
    assert_eq!(snapshot(&env.chat_dir(id)), before);
}

/// The time of a stop survives a restart when no later change moved the chat (C5).
#[test]
fn stop_time_survives_a_restart_alone() {
    let env = Env::new();
    let mut c = env.core();
    env.at(1_000_100);
    let id = running_chat(&mut c, "first");
    env.at(1_000_300);
    c.chat_stop(&human(), id, 1).unwrap();
    assert_eq!(c.chat_head(id).unwrap().changed_at, Millis(1_000_300));
    drop(c);
    let c = env.core();
    assert_eq!(c.chat_head(id).unwrap().changed_at, Millis(1_000_300));
}

/// Removes the given keys from a JSON file, as files written before they were kept look.
fn strip(path: &std::path::Path, keys: &[&str]) {
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for k in keys {
        v.as_object_mut().unwrap().remove(*k);
    }
    std::fs::write(path, serde_json::to_vec(&v).unwrap()).unwrap();
}

/// A chat file without `changedAt`, `fp` and `replies` still loads and serves (C5).
#[test]
fn a_chat_file_without_the_later_fields_still_loads() {
    let env = Env::new();
    let mut c = env.core();
    env.at(1_000_100);
    let id = running_chat(&mut c, "first");
    env.at(1_000_300);
    c.chat_stop(&human(), id, 1).unwrap();
    drop(c);
    strip(&env.chat_dir(id).join("chat.json"), &["changedAt", "fp"]);
    strip(
        &env.chat_dir(id).join("000001.json"),
        &["changedAt", "fp", "replies"],
    );

    let c = env.core();
    assert!(c.chat_list(false).unreadable.is_empty());
    let view = c.chat_view(id, None, 50).unwrap();
    assert_eq!(view.chat.changed_at, Millis(1_000_100));
    match &view.entries[0] {
        ChatEntry::Turn(t) => assert_eq!(t.state, TurnState::Stopped),
        other => panic!("{other:?}"),
    }
}

/// An archived chat that cannot be read is deleted, and the list of unreadable chats empties (F1).
#[test]
fn an_unreadable_archived_chat_can_be_deleted() {
    let env = Env::new();
    let mut c = env.core();
    let id = c
        .chat_new(&human(), None, Some("gone"), key("d-1"))
        .unwrap()
        .id;
    c.chat_archive(&human(), id).unwrap();
    drop(c);
    std::fs::write(env.chat_dir(id).join("000001.json"), b"{ not json").unwrap();

    let mut c = env.core();
    assert_eq!(
        c.chat_list(true).unreadable,
        vec![Unreadable { id, archived: true }]
    );
    c.chat_delete(&human(), id).unwrap();
    assert!(!env.chat_dir(id).exists());
    assert!(c.chat_list(true).unreadable.is_empty());
}

/// K5: a stop for question 1 that arrives again while question 2 runs answers `no-turn`, and
/// question 2 goes on unchanged.
#[test]
fn stop_of_an_older_question_while_the_newer_runs() {
    let env = Env::new();
    let mut c = env.core();
    let id = running_chat(&mut c, "first");
    c.chat_stop(&human(), id, 1).unwrap();
    let again = c.chat_again(&human(), id, 1, key("k-again")).unwrap();
    assert_eq!(again.n, 2);
    let before = c.chat_view(id, None, 50).unwrap();
    assert_eq!(refusal(c.chat_stop(&human(), id, 1)), ChatRefusal::NoTurn);
    let after = c.chat_view(id, None, 50).unwrap();
    assert_eq!(after.chat.last_entry, 2);
    assert_ne!(after.chat.state, Some(TurnState::Stopped));
    assert_eq!(after.chat.state, before.chat.state);
    assert_eq!(after.entries, before.entries);
}
