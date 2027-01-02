//! Chat titles (Help chats 1, section 8, R8.6, R8.7) through the Hook's fake claude: the answer
//! to a first question does not wait for its title run, a title the run gives is stored, and a
//! failed run keeps the first words with no error in the chat. Help is ready from the fake Orca
//! world of `help_world.rs`. The steered fake takes its reply and exit code from the run's folder,
//! and a `hold` file keeps it open. No sleeps: the tests block on the run's done report.

#![cfg(unix)]

mod support;

#[allow(dead_code)]
#[path = "support/help_world.rs"]
mod help_world;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use help_world::World;
use pernix_store::assist::{Agent, CLAUDE};
use serde_json::{Value, json};
use support::world::{idem, ok, text};

/// The first question; short, so its first words are the whole question.
const FIRST: &str = "How do I tune the retry budget for flaky CI";

/// A world with Help ready, whose Form help is a steered fake claude reading `dir`, and the done
/// report of its title runs.
async fn ready(tag: &str) -> (World, PathBuf, Receiver<PathBuf>) {
    let mut w = World::new(tag);
    let dir = w.d.scratch.root.join("title");
    std::fs::create_dir_all(&dir).expect("title dir");
    let (done_tx, done) = std::sync::mpsc::channel();
    let fake = Agent {
        spec: &CLAUDE,
        exe: support::fake_claude_exe(),
        env: vec![(
            OsString::from("FAKE_ASSIST_DIR"),
            dir.clone().into_os_string(),
        )],
    };
    w.d.running
        .as_ref()
        .expect("running")
        .assist_hook(pernix_api::assist::Hook {
            agents: vec![fake],
            limit: None,
            done: done_tx,
        });
    w.finish_setup().await;
    (w, dir, done)
}

/// What the steered run answers: its stdout and exit code.
fn answer(dir: &Path, stdout: &Value, code: u8) {
    std::fs::write(dir.join("reply"), format!("{stdout}\n")).expect("reply");
    std::fs::write(dir.join("code"), code.to_string()).expect("code");
}

/// Claude's result line with `title` as its structured output.
fn titled(title: &str) -> Value {
    json!({"type": "result", "is_error": false, "structured_output": {"title": title}})
}

/// The first question as the human, with key `key`: the creation answer and the chat's id.
async fn ask(h: &support::Client, key: &str) -> (Value, String) {
    let r = idem(h, key)
        .post_json("/api/chats", &json!({"text": FIRST}))
        .await;
    assert_eq!(r.status, 201, "{}", text(&r));
    let v = r.json();
    let id = v["chat"]["id"].as_str().expect("chat id").to_owned();
    (v, id)
}

/// The chat as `GET /api/chats/{id}` answers it.
async fn chat(h: &support::Client, id: &str) -> Value {
    ok(&h.get(&format!("/api/chats/{id}")).await)
}

#[tokio::test(flavor = "current_thread")]
async fn title_run_stores_the_title_and_the_answer_does_not_wait_for_it() {
    let (w, dir, done) = ready("title-ok").await;
    let h = w.human();
    // The run is held: the answer must come back while it still runs.
    std::fs::write(dir.join("hold"), "").expect("hold");
    let (created, id) = ask(&h, "k-title-ok").await;
    assert_eq!(created["chat"]["title"], FIRST, "first words at once");

    answer(&dir, &titled("Retry budget for flaky CI"), 0);
    std::fs::remove_file(dir.join("hold")).expect("release");
    done.recv().expect("title run done");

    let c = chat(&h, &id).await;
    assert_eq!(c["chat"]["title"], "Retry budget for flaky CI", "{c}");
    assert_eq!(c["entries"].as_array().map(Vec::len), Some(1), "{c}");
}

#[tokio::test(flavor = "current_thread")]
async fn failed_title_run_keeps_the_first_words_without_an_error_in_the_chat() {
    let (w, dir, done) = ready("title-fail").await;
    let h = w.human();
    answer(&dir, &titled("Never stored"), 1);
    let (_, id) = ask(&h, "k-title-fail").await;
    done.recv().expect("title run done");

    let c = chat(&h, &id).await;
    assert_eq!(c["chat"]["title"], FIRST, "{c}");
    assert_eq!(c["entries"].as_array().map(Vec::len), Some(1), "{c}");
    assert!(!c.to_string().contains("Never stored"), "{c}");
}
