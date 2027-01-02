//! `pernix chat` over a started service (Help chats 1, design sections 3 and 6; R7, R9.1, R9.2):
//! one run through the commands, the refusals the service gives, and the rule of `HELP_COMMANDS`
//! that a help agent only reads. Help is not set up here, so no help terminal runs.

mod common;

use std::process::Output;

use common::{pernix, pernix_stdin, world};
use pernix_cli::forms::FORMS;
use pernix_rules::help::HELP_COMMANDS;
use serde_json::Value;

fn code(o: &Output) -> Option<i32> {
    o.status.code()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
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
    assert!(out(&status).starts_with("state: "), "{}", out(&status));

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
