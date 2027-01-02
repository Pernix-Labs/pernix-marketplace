//! `pernix chat` over a started service (Help chats 1, design sections 3 and 6; R7, R9.1, R9.2):
//! one run through the commands, the refusals the service gives, and the rule of `HELP_COMMANDS`
//! that a help agent only reads. Help is not set up here, so no help terminal runs.

mod common;

use std::path::Path;
use std::process::Output;

use common::support::Daemon;
use common::{pernix, pernix_stdin, world, world_with};
use pernix_cli::forms::FORMS;
use pernix_rules::help::HELP_COMMANDS;
use serde_json::Value;
#[cfg(unix)]
use serde_json::json;

fn code(o: &Output) -> Option<i32> {
    o.status.code()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// The JSON of a command that must exit 0.
fn run_json(d: &Daemon, fakes: &Path, args: &[&str]) -> Value {
    let o = pernix(d, fakes, args, &[]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    serde_json::from_str(&out(&o)).expect("json")
}

#[test]
fn every_chat_command_has_help() {
    let (d, fakes) = world("chat-help", &[]);
    for words in [
        vec!["chat", "--help"],
        vec!["chat", "setup", "--help"],
        vec!["chat", "new", "--help"],
        vec!["chat", "send", "--help"],
        vec!["chat", "list", "--help"],
        vec!["chat", "read", "--help"],
        vec!["chat", "search", "--help"],
        vec!["chat", "archive", "--help"],
        vec!["chat", "activate", "--help"],
        vec!["chat", "stop", "--help"],
        vec!["chat", "again", "--help"],
        vec!["chat", "delete", "--help"],
        vec!["chat", "agent", "--help"],
        vec!["chat", "reply", "--help"],
    ] {
        let o = pernix(&d, &fakes, &words, &[]);
        assert_eq!(code(&o), Some(0), "{words:?}: {}", err(&o));
        assert!(out(&o).contains("Usage"), "{words:?}: {}", out(&o));
    }
}

#[test]
fn chat_commands_run_through_the_service() {
    let (d, fakes) = world("chat-run", &[]);
    let run = |args: &[&str]| pernix(&d, &fakes, args, &[]);

    let status = run(&["chat", "setup", "--status"]);
    assert_eq!(code(&status), Some(0), "{}", err(&status));
    assert!(out(&status).contains("agent: claude\n"), "{}", out(&status));

    let new = run(&["chat", "new", "--agent", "claude"]);
    assert_eq!(code(&new), Some(0), "{}", err(&new));
    let id = out(&new).trim().to_owned();
    assert!(id.starts_with("ch_"), "{id}");

    let list = run(&["chat", "list"]);
    assert!(out(&list).contains(&id), "{}", out(&list));
    let json = run(&["chat", "list", "--json"]);
    let v: Value = serde_json::from_str(&out(&json)).expect("list json");
    assert_eq!(v["chats"][0]["id"], id.as_str());

    // Help is not set up: a question is refused with the setup command.
    let send = run(&["chat", "send", &id, "Where is the limit?"]);
    assert_ne!(code(&send), Some(0), "{}", out(&send));
    assert!(err(&send).contains("chat setup"), "{}", err(&send));

    let read = run(&["chat", "read", &id]);
    assert_eq!(code(&read), Some(0), "{}", err(&read));
    assert_eq!(out(&read), "", "a chat without entries prints nothing");
    let read_json = run(&["chat", "read", &id, "--json"]);
    let v: Value = serde_json::from_str(&out(&read_json)).expect("read json");
    assert_eq!(v["chat"]["id"], id.as_str());

    let search = run(&["chat", "search", "zz-none"]);
    assert_eq!(code(&search), Some(0), "{}", err(&search));
    assert_eq!(out(&search), "", "no hit prints nothing");

    let archive = run(&["chat", "archive", &id]);
    assert_eq!(code(&archive), Some(0), "{}", err(&archive));
    assert!(
        out(&run(&["chat", "list"])).is_empty(),
        "archived chat listed as active"
    );
    assert!(out(&run(&["chat", "list", "--archived"])).contains(&id));

    // Delete asks on a terminal; without one and without --yes nothing is deleted.
    let refused = pernix_stdin(&d, &fakes, &["chat", "delete", &id], &[], b"");
    assert_eq!(code(&refused), Some(2), "{}", err(&refused));
    assert!(err(&refused).contains("--yes"), "{}", err(&refused));
    assert_eq!(
        code(&run(&["chat", "read", &id])),
        Some(0),
        "refused delete removed the chat"
    );

    let deleted = run(&["chat", "delete", &id, "--yes"]);
    assert_eq!(code(&deleted), Some(0), "{}", err(&deleted));
    assert_eq!(out(&deleted).trim(), format!("Deleted {id}."));
    assert_eq!(
        code(&run(&["chat", "read", &id])),
        Some(16),
        "deleted chat still read"
    );

    let unknown = run(&["chat", "archive", "ch_000000000000"]);
    assert_eq!(code(&unknown), Some(16), "{}", err(&unknown));
}

#[test]
fn reply_text_comes_from_stdin_only() {
    let (d, fakes) = world("chat-reply", &[]);
    let new = pernix(&d, &fakes, &["chat", "new"], &[]);
    let id = out(&new).trim().to_owned();

    // A text argument is a usage error: the text must come on stdin.
    let arg = pernix(
        &d,
        &fakes,
        &["chat", "reply", &id, "--question", "1", "Text"],
        &[],
    );
    assert_eq!(code(&arg), Some(2), "{}", err(&arg));

    // A person is not the help agent of the chat: the service refuses the reply.
    let person = pernix_stdin(
        &d,
        &fakes,
        &["chat", "reply", &id, "--question", "1"],
        &[],
        b"An answer.\n",
    );
    assert_eq!(code(&person), Some(10), "{}", err(&person));
}

#[test]
fn stop_and_again_without_a_turn_are_refused() {
    let (d, fakes) = world("chat-stop", &[]);
    let new = pernix(&d, &fakes, &["chat", "new"], &[]);
    let id = out(&new).trim().to_owned();
    let stop = pernix(&d, &fakes, &["chat", "stop", &id], &[]);
    assert_eq!(code(&stop), Some(10), "{}", err(&stop));
    assert!(
        err(&stop).contains("No answer is running"),
        "{}",
        err(&stop)
    );
    let again = pernix(&d, &fakes, &["chat", "again", &id], &[]);
    assert_ne!(code(&again), Some(0), "{}", out(&again));
}

/// Design section 3, TC14: a blank or over-long text ends with exit 10 and its reason, as an
/// argument or on stdin, for `new`, `send` and `reply`. Nothing is stored.
#[test]
fn a_blank_or_too_long_text_is_refused_with_exit_10_and_nothing_stored() {
    let (d, fakes) = world("chat-text", &[]);
    let new = pernix(&d, &fakes, &["chat", "new"], &[]);
    let id = out(&new).trim().to_owned();
    let long = "x".repeat(65537);
    let cases = [
        ("", "The text is empty."),
        ("  ", "The text is empty."),
        (long.as_str(), "The text is over 65536 bytes."),
    ];
    for (text, reason) in cases {
        // Windows starts no process with a command line over 32767 characters.
        if cfg!(unix) || text.len() < 32_000 {
            let arg = pernix(&d, &fakes, &["chat", "new", text], &[]);
            assert_eq!(code(&arg), Some(10), "new: {}", err(&arg));
            assert!(err(&arg).contains(reason), "new: {}", err(&arg));
            let arg = pernix(&d, &fakes, &["chat", "send", &id, text], &[]);
            assert_eq!(code(&arg), Some(10), "send: {}", err(&arg));
            assert!(err(&arg).contains(reason), "send: {}", err(&arg));
        }
        let stdin = pernix_stdin(&d, &fakes, &["chat", "new", "-"], &[], text.as_bytes());
        assert_eq!(code(&stdin), Some(10), "new stdin: {}", err(&stdin));
        assert!(err(&stdin).contains(reason), "new stdin: {}", err(&stdin));
        let stdin = pernix_stdin(
            &d,
            &fakes,
            &["chat", "send", &id, "-"],
            &[],
            text.as_bytes(),
        );
        assert_eq!(code(&stdin), Some(10), "send stdin: {}", err(&stdin));
        assert!(err(&stdin).contains(reason), "send stdin: {}", err(&stdin));
        let reply = pernix_stdin(
            &d,
            &fakes,
            &["chat", "reply", &id, "--question", "1"],
            &[],
            text.as_bytes(),
        );
        assert_eq!(code(&reply), Some(10), "reply: {}", err(&reply));
        assert!(err(&reply).contains(reason), "reply: {}", err(&reply));
    }
    // Nothing stored: the chat has no entries and no second chat exists.
    let read = run_json(&d, &fakes, &["chat", "read", &id, "--json"]);
    assert_eq!(read["entries"].as_array().map(Vec::len), Some(0), "{read}");
    let list = run_json(&d, &fakes, &["chat", "list", "--json"]);
    assert_eq!(list["chats"].as_array().map(Vec::len), Some(1), "{list}");
}

/// Design section 3: a model or effort the agent does not offer ends `chat new` and `chat agent`
/// with exit 10 and the reason. Nothing is stored; a right model passes.
#[test]
fn a_model_or_effort_not_offered_ends_with_exit_10_and_its_reason() {
    let (d, fakes) = world("chat-model", &[]);
    let new = pernix(&d, &fakes, &["chat", "new"], &[]);
    let id = out(&new).trim().to_owned();
    let bad_new = pernix(
        &d,
        &fakes,
        &["chat", "new", "--agent", "claude", "--model", "nope"],
        &[],
    );
    assert_eq!(code(&bad_new), Some(10), "{}", err(&bad_new));
    assert!(
        err(&bad_new)
            .contains(r#"Help can't run on this agent: claude doesn't offer the model "nope"."#),
        "{}",
        err(&bad_new)
    );
    let bad_agent = pernix(
        &d,
        &fakes,
        &[
            "chat", "agent", &id, "--agent", "claude", "--model", "opus-5.5", "--effort", "xhigh",
        ],
        &[],
    );
    assert_eq!(code(&bad_agent), Some(10), "{}", err(&bad_agent));
    assert!(
        err(&bad_agent).contains(
            r#"Help can't run on this agent: opus-5.5 doesn't offer the effort "xhigh"."#
        ),
        "{}",
        err(&bad_agent)
    );
    let list = run_json(&d, &fakes, &["chat", "list", "--json"]);
    assert_eq!(list["chats"].as_array().map(Vec::len), Some(1), "{list}");
    let right = pernix(
        &d,
        &fakes,
        &[
            "chat", "agent", &id, "--agent", "claude", "--model", "opus-5.5", "--effort", "high",
        ],
        &[],
    );
    assert_eq!(code(&right), Some(0), "{}", err(&right));
}

/// Each entry of `HELP_COMMANDS` is a read: the form it names is a `GET`, except `seen`, which
/// `chat read` sends after it prints and which the service refuses for Help. `chat reply` is the
/// one write a help agent may run.
#[test]
fn help_commands_only_read() {
    for rule in HELP_COMMANDS {
        if rule.starts_with("--") || rule.starts_with("* ") || *rule == "chat reply *" {
            continue;
        }
        let words: Vec<&str> = rule
            .split_whitespace()
            .filter(|w| *w != "*")
            .take_while(|w| !w.starts_with("--"))
            .collect();
        let same: Vec<_> = FORMS
            .iter()
            .filter(|f| f.words == words.as_slice())
            .collect();
        assert!(
            !same.is_empty(),
            "{rule}: no form of pernix with these words"
        );
        for f in same {
            let get = matches!(f.route, Some((m, _)) if m == "GET");
            assert!(
                get || f.group == Some("seen"),
                "{rule}: a write form {:?}",
                f.route
            );
        }
    }
}

/// A help terminal's process chain, as `help.rs` scripts it.
#[cfg(unix)]
fn hops(n: Option<&str>) -> Vec<common::support::Hop> {
    use common::support::world::handle;
    let hop = |image, env| common::support::Hop {
        image,
        env: Some(env),
        path: None,
        start: n.map_or(1, |n| u64::from_str_radix(n, 16).unwrap() + 2),
    };
    let env = || pernix_api::peer::ExecEnv {
        handle: n.map(handle).map(Into::into),
        pane: None,
        launch: false,
    };
    match n {
        Some(_) => vec![hop("pernix", env()), hop("claude", env())],
        None => vec![hop("pernix", env()), hop("zsh", env())],
    }
}

/// A service with one running question per chat, written by hand before it starts: chat `ch_<i>`
/// with a turn in state `working`, owned by help terminal `0<i>`.
#[cfg(unix)]
fn help_world(
    tag: &str,
    rounds: usize,
) -> (
    common::support::Daemon,
    std::sync::Arc<common::support::Chain>,
) {
    use common::support::world::{handle, one_repo};
    use std::sync::Arc;
    let mut d = common::support::Daemon::new(tag);
    let c = common::support::chain(hops(None));
    let helps: Vec<String> = (1..=rounds).map(|i| format!("{i:02}")).collect();
    let mut terms: Vec<&str> = vec!["00", "a1"];
    terms.extend(helps.iter().map(String::as_str));
    d.procs = Some(Arc::clone(&c) as _);
    // No help lane: it would close the terminals these tests write by hand.
    d.help_text = None;
    one_repo(&d, "alice", &terms);
    let mut list = Vec::new();
    for i in 1..=rounds {
        let (id, h) = (chat_id(i), format!("{i:02}"));
        let dir = d.data.join("chats").join(&id);
        std::fs::create_dir_all(&dir).unwrap();
        let head = json!({"v": 1, "id": id, "title": "Limit", "titleBy": "first-words",
            "openedBy": {"kind": "human"}, "createdAt": 1, "archivedAt": null,
            "agent": {"agent": "claude"}, "seen": 0, "key": format!("k-{i}"), "changedAt": 1});
        let turn = json!({"kind": "turn", "v": 1, "n": 1, "key": format!("q-{i}"),
            "question": {"by": {"kind": "human"}, "at": 1, "text": "Where is the limit?", "again": null},
            "state": "working", "sent": {"at": 1, "handle": handle(&h), "boot": "B"}, "tries": 1,
            "notes": [], "answer": null, "reason": null, "detail": null, "wait": null, "changedAt": 1});
        std::fs::write(dir.join("chat.json"), head.to_string()).unwrap();
        std::fs::write(dir.join("000001.json"), turn.to_string()).unwrap();
        list.push(
            json!({"for": id, "handle": handle(&h), "later": [], "incarnation": format!("inc-{h}"),
            "pane": format!("tab-{h}:leaf-{h}"), "procs": [], "folders": [], "boot": "B", "at": 1}),
        );
    }
    std::fs::create_dir_all(d.data.join("help")).unwrap();
    let file = json!({"v": 1, "terminals": list, "starting": [], "runs": []});
    std::fs::write(d.data.join("help/terminals.json"), file.to_string()).unwrap();
    d.start();
    (d, c)
}

#[cfg(unix)]
fn chat_id(i: usize) -> String {
    format!("ch_{i:010x}")
}

/// One `pernix` call from the help terminal `0<i>`, whose chain the service sees.
#[cfg(unix)]
fn as_help(
    d: &common::support::Daemon,
    c: &common::support::Chain,
    i: usize,
    args: &[&str],
    stdin: &[u8],
) -> Output {
    c.set(hops(Some(&format!("{i:02}"))));
    let env = common::claim_env(&format!("{i:02}"));
    let env = common::env_ref(&env);
    let (home, fakes) = (d.scratch.root.join("home"), d.scratch.root.join("fakes"));
    std::fs::create_dir_all(&fakes).unwrap();
    common::run_pernix(&d.data, &home, &fakes, args, &env, stdin)
}

/// One `pernix` call from the person outside Orca.
#[cfg(unix)]
fn as_person(d: &common::support::Daemon, c: &common::support::Chain, args: &[&str]) -> Output {
    c.set(hops(None));
    let (home, fakes) = (d.scratch.root.join("home"), d.scratch.root.join("fakes"));
    std::fs::create_dir_all(&fakes).unwrap();
    common::run_pernix(&d.data, &home, &fakes, args, &[], b"")
}

/// C1a and C4: the same answer twice with the same key is stored once, also across a restart;
/// Help's own read prints and stays silent about `seen`; the person's read clears `newAnswer`.
#[cfg(unix)]
#[test]
fn the_same_answer_with_the_same_key_is_stored_once_across_a_restart() {
    let (mut d, c) = help_world("chat-same", 1);
    let id = chat_id(1);
    let send = |d: &common::support::Daemon| {
        as_help(
            d,
            &c,
            1,
            &["chat", "reply", &id, "--question", "1", "--key", "reply-1"],
            b"An answer.\n",
        )
    };
    let first = send(&d);
    assert_eq!(code(&first), Some(0), "{}", err(&first));
    d.stop();
    d.start();
    let second = send(&d);
    assert_eq!(code(&second), Some(0), "{}", err(&second));
    assert_eq!(
        out(&second),
        out(&first),
        "the repeat is not the stored answer"
    );

    // C4: Help's read of its own chat: silent on stderr, exit 0, and no `seen` from Help.
    let help_read = as_help(&d, &c, 1, &["chat", "read", &id], b"");
    assert_eq!(code(&help_read), Some(0), "{}", err(&help_read));
    assert_eq!(err(&help_read), "", "Help's read is silent about seen");
    // The person's read prints the answer once and clears newAnswer.
    let person = as_person(&d, &c, &["chat", "read", &id]);
    assert_eq!(
        out(&person).matches("An answer.").count(),
        1,
        "{}",
        out(&person)
    );
    let list = as_person(&d, &c, &["chat", "list", "--json"]);
    let v: Value = serde_json::from_str(&out(&list)).expect("list json");
    assert_eq!(v["chats"][0]["newAnswer"], false);
}

/// C1b: a note and the answer sent at once by two processes, in several rounds: the answer is
/// stored every time; the note is stored or refused as late, nothing else.
#[cfg(unix)]
#[test]
fn a_note_and_the_answer_at_once_never_lose_the_answer() {
    const ROUNDS: usize = 3;
    let (d, c) = help_world("chat-race", ROUNDS);
    for i in 1..=ROUNDS {
        let id = chat_id(i);
        let (note, answer) = std::thread::scope(|s| {
            let note = s.spawn(|| {
                as_help(
                    &d,
                    &c,
                    i,
                    &["chat", "reply", &id, "--question", "1", "--note"],
                    b"Looking.\n",
                )
            });
            let answer = s.spawn(|| {
                as_help(
                    &d,
                    &c,
                    i,
                    &["chat", "reply", &id, "--question", "1"],
                    b"The limit is 5.\n",
                )
            });
            (note.join().unwrap(), answer.join().unwrap())
        });
        assert_eq!(code(&answer), Some(0), "round {i}: {}", err(&answer));
        let note_ok = code(&note) == Some(0);
        assert!(
            note_ok || (code(&note) == Some(10) && err(&note).contains("This answer is over")),
            "round {i}: {}",
            err(&note)
        );
        let read = as_person(&d, &c, &["chat", "read", &id]);
        assert_eq!(
            out(&read).matches("The limit is 5.").count(),
            1,
            "round {i}: {}",
            out(&read)
        );
        assert_eq!(
            out(&read).contains("note: Looking."),
            note_ok,
            "round {i}: {}",
            out(&read)
        );
    }
}

/// C5: `chat setup --status` prints the sentence of the service's view first, as the JSON shows it.
#[test]
fn setup_status_prints_the_sentence_of_the_view() {
    let (d, fakes) = world("chat-setup-text", &[]);
    let json = pernix(&d, &fakes, &["chat", "setup", "--status", "--json"], &[]);
    assert_eq!(code(&json), Some(0), "{}", err(&json));
    let v: Value = serde_json::from_str(&out(&json)).expect("view json");
    let text = v["text"].as_str().expect("text").to_owned();
    let plain = pernix(&d, &fakes, &["chat", "setup", "--status"], &[]);
    assert_eq!(code(&plain), Some(0), "{}", err(&plain));
    assert!(
        out(&plain).starts_with(&format!("{text}\n")),
        "{}",
        out(&plain)
    );
}

/// A chat written by hand before the service starts: its head, and one answered question.
fn hand_chat(d: &common::support::Daemon, id: &str, title: &str, question: &str) {
    let dir = d.data.join("chats").join(id);
    std::fs::create_dir_all(&dir).expect("chat dir");
    let head = serde_json::json!({"v": 1, "id": id, "title": title, "titleBy": "first-words",
        "openedBy": {"kind": "human"}, "createdAt": 1, "archivedAt": null,
        "agent": {"agent": "claude"}, "seen": 1, "key": "k-1"});
    let turn = serde_json::json!({"kind": "turn", "v": 1, "n": 1, "key": "q-1",
        "question": {"by": {"kind": "human"}, "at": 1, "text": question, "again": null},
        "state": "answered", "sent": null, "tries": 1, "notes": [],
        "answer": {"by": {"kind": "help"}, "agent": {"agent": "claude"}, "at": 2, "text": "A.",
            "html": "", "taken": null, "sources": [], "items": []},
        "reason": null, "detail": null, "wait": null});
    std::fs::write(dir.join("chat.json"), head.to_string()).expect("head");
    std::fs::write(dir.join("000001.json"), turn.to_string()).expect("entry");
}

/// D2: a title in `list` and a snippet in `search` print with their escape sequences as text.
#[test]
fn list_and_search_print_escape_sequences_of_a_chat_as_text() {
    let id = "ch_00000000a1";
    let (d, fakes) = world_with("chat-escapes", &[], |d| {
        hand_chat(d, id, "Limit \u{1b}[31mred", "The limit \u{1b}[2J is 5");
    });
    let list = pernix(&d, &fakes, &["chat", "list"], &[]);
    assert_eq!(code(&list), Some(0), "{}", err(&list));
    assert!(
        out(&list).contains("Limit \\u{1b}[31mred"),
        "{}",
        out(&list)
    );
    assert!(!out(&list).contains('\u{1b}'), "{}", out(&list));
    let search = pernix(&d, &fakes, &["chat", "search", "limit"], &[]);
    assert_eq!(code(&search), Some(0), "{}", err(&search));
    assert!(out(&search).contains("\\u{1b}[2J"), "{}", out(&search));
    assert!(!out(&search).contains('\u{1b}'), "{}", out(&search));
}

/// D1: `--json` keeps the service's JSON; DEL and the C1 controls in a title come back as they were.
#[test]
fn json_keeps_the_title_of_a_chat_with_del_and_c1_controls() {
    let id = "ch_00000000a2";
    let title = "T\u{7f}\u{80}\u{9f}x";
    let (d, fakes) = world_with("chat-json-controls", &[], |d| hand_chat(d, id, title, "Q"));
    let json = pernix(&d, &fakes, &["chat", "list", "--json"], &[]);
    assert_eq!(code(&json), Some(0), "{}", err(&json));
    let text = out(&json);
    assert!(
        !text
            .chars()
            .any(|c| c == '\u{7f}' || ('\u{80}'..='\u{9f}').contains(&c))
    );
    let back: Value = serde_json::from_str(text.trim_end()).expect("parses");
    assert_eq!(back["chats"][0]["title"].as_str(), Some(title));
}

/// The rule `project context --project *` also matches the forms that write. The service refuses
/// them to Help, and the project stays as the person left it.
#[cfg(unix)]
#[test]
fn help_writes_no_project_context() {
    use common::support::world::{REPO, fixture};
    let (d, c) = help_world("chat-context", 1);
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    p["projects"][1]["sourceRepoIds"] = json!([]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    let on = ["project", "context", "--project", "project-1"];
    let add = ["add", "--link", "https://example.com/a", "--why", "w"];
    let t0 = std::time::Instant::now();
    // The first tries can come before Orca's projects are read and the repo is open.
    loop {
        let o = as_person(&d, &c, &[&on[..], &add].concat());
        if code(&o) == Some(0) {
            break;
        }
        assert!(t0.elapsed().as_secs() < 10, "{}", err(&o));
        as_person(&d, &c, &["orca", "read-now"]);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let stored = || {
        ["context", "history"].map(|verb| {
            let args = ["project", verb, "--project", "project-1", "--json"];
            let o = as_person(&d, &c, &args);
            assert_eq!(code(&o), Some(0), "{}", err(&o));
            out(&o)
        })
    };
    let before = stored();
    let history: Value = serde_json::from_str(&before[1]).expect("json");
    let text = history.to_string();
    let id = &text[text.find("pe_").expect("an entry")..][..13];
    for write in [
        &add[..],
        &["note", "--title", "t", "--text", "x"],
        &["rm", id],
    ] {
        let o = as_help(&d, &c, 1, &[&on[..], write].concat(), b"");
        assert_eq!(code(&o), Some(10), "{write:?}: {}", err(&o));
        assert!(err(&o).contains("Help"), "{write:?}: {}", err(&o));
    }
    let read = as_help(&d, &c, 1, &on, b"");
    assert_eq!(code(&read), Some(0), "{}", err(&read));
    assert_eq!(stored(), before);
}
