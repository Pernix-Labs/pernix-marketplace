//! Chat titles (Help chats 1, section 8, R8.6, R8.7) through the Hook's fake claude. Help is ready
//! from the fake Orca world of `help_world.rs`. A question's first line is the fake's port `-`, its
//! second the run's release file (a run blocks until it exists) and its third the exit code; the
//! rest is the reply. No sleeps: the tests wait for conditions and for the done report of a run.

#![cfg(unix)]

mod support;

#[allow(dead_code)]
#[path = "support/help_world.rs"]
mod help_world;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use bytes::Bytes;
use help_world::World;
use pernix_store::assist::{Agent, CLAUDE};
use serde_json::{Value, json};
use support::Client;
use support::Daemon;
use support::world::{idem, ok, text};

/// What a test holds: the world with Help ready, the steered folder, the hook's sender and the
/// done reports of the runs.
struct Fix {
    w: World,
    dir: PathBuf,
    tx: Sender<PathBuf>,
    done: Receiver<PathBuf>,
}

fn claude() -> Agent {
    Agent {
        spec: &CLAUDE,
        exe: support::fake_claude_exe(),
        env: Vec::new(),
    }
}

/// Sets the fakes `agents` of the run hook, reporting to `tx`.
fn set_hook(w: &World, agents: Vec<Agent>, tx: Sender<PathBuf>) {
    w.d.running
        .as_ref()
        .expect("running")
        .assist_hook(pernix_api::assist::Hook {
            agents,
            limit: None,
            done: tx,
        });
}

/// A world with Help ready and the fake claude as the only agent.
async fn ready(tag: &str) -> Fix {
    let mut w = World::new(tag);
    let dir = w.d.scratch.root.join("go");
    std::fs::create_dir_all(&dir).expect("go dir");
    let (tx, done) = std::sync::mpsc::channel();
    set_hook(&w, vec![claude()], tx.clone());
    w.finish_setup().await;
    Fix { w, dir, tx, done }
}

/// Claude's result line with `title` as its structured output.
fn titled(title: &str) -> Value {
    json!({"type": "result", "is_error": false, "structured_output": {"title": title}})
}

/// A question that runs its title run as `release` allows, which is `-` for no hold, and ends
/// with `code` and the reply `title`.
fn question(release: &str, code: u8, title: &str) -> String {
    format!("-\n{release}\n{code}\n{}\n", titled(title))
}

/// A question whose title run is not held.
fn quick(title: &str) -> String {
    question("-", 0, title)
}

/// A question whose title run waits for the file `name` in `dir`: create it to release the run.
fn held(dir: &Path, name: &str, title: &str) -> String {
    question(&dir.join(name).display().to_string(), 0, title)
}

/// Creates the file `name` in `dir`, releasing the run that waits for it.
fn release(dir: &Path, name: &str) {
    std::fs::write(dir.join(name), "").expect("release");
}

/// `POST /api/chats` as the human with key `key`: the creation answer, the chat's id.
async fn create(h: &Client, key: &str, body: Value) -> (Value, String) {
    let r = idem(h, key).post_json("/api/chats", &body).await;
    assert_eq!(r.status, 201, "{}", text(&r));
    let v = r.json();
    let id = v["chat"]["id"].as_str().expect("chat id").to_owned();
    (v, id)
}

/// The chat as `GET /api/chats/{id}` answers it.
async fn chat(h: &Client, id: &str) -> Value {
    ok(&h.get(&format!("/api/chats/{id}")).await)
}

/// The ids of the active chats in list order.
async fn list(h: &Client) -> Vec<String> {
    let v = ok(&h.get("/api/chats").await);
    v["chats"]
        .as_array()
        .expect("chats")
        .iter()
        .map(|c| c["id"].as_str().expect("id").to_owned())
        .collect()
}

/// Stops the open turn of chat `id`, the first question, so that a question can follow.
async fn stop(h: &Client, id: &str, key: &str) {
    let r = idem(h, key)
        .post_json(&format!("/api/chats/{id}/stop"), &json!({"question": 1}))
        .await;
    assert!(r.status < 300, "{}", text(&r));
}

/// An expert draft's request as the assist tests send it, HTTP/1.0 so the body ends with the
/// connection.
fn draft(d: &Daemon, session: &str, prompt: &str, form: &str) -> TcpStream {
    let addr: SocketAddr = d.running.as_ref().expect("running").ui_addr;
    let body = json!({"prompt": prompt, "form": form}).to_string();
    let mut http = TcpStream::connect(addr).expect("connect ui");
    http.set_read_timeout(Some(Duration::from_secs(60)))
        .expect("timeout");
    write!(
        http,
        "POST /api/experts/draft HTTP/1.0\r\nhost: {addr}\r\norigin: http://{addr}\r\n\
         cookie: pernix_session_{}={session}\r\ncontent-type: application/json\r\n\
         content-length: {}\r\n\r\n{body}",
        addr.port(),
        body.len()
    )
    .expect("send request");
    http
}

/// Status code and the last line of the body, read to the end of the response.
fn finish(mut http: TcpStream) -> (u16, Value) {
    let mut all = String::new();
    http.read_to_string(&mut all).expect("response");
    let code = all
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .expect("status code");
    let (_, body) = all.split_once("\r\n\r\n").expect("head end");
    let last = body
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .expect("a last line");
    (code, serde_json::from_str(last).expect("json line"))
}

/// An expert's reply of the fake claude, as the assist tests give it.
fn expert() -> Value {
    json!({"type": "result", "is_error": false, "structured_output": {
        "name": "PostgreSQL DBA", "description": "Postgres tuning and queries",
        "instructions": "You are a PostgreSQL DBA.", "agent": "claude"}})
}

/// An expert draft's prompt: the fake waits for `release`, then answers with the expert.
fn expert_prompt(release: &Path) -> String {
    format!("-\n{}\n0\n{}\n", release.display(), expert())
}

#[tokio::test(flavor = "current_thread")]
async fn title_run_stores_the_title_and_the_answer_does_not_wait_for_it() {
    let f = ready("title-ok").await;
    let h = f.w.human();
    // The run is held: the answer must come back while it still runs.
    let (created, id) = create(
        &h,
        "k-title-ok",
        json!({"text": held(&f.dir, "go", "Retry budget for flaky CI")}),
    )
    .await;
    assert_eq!(created["chat"]["title"], "-", "first words at once");
    release(&f.dir, "go");
    f.done.recv().expect("title run done");

    let c = chat(&h, &id).await;
    assert_eq!(c["chat"]["title"], "Retry budget for flaky CI", "{c}");
    assert_eq!(c["entries"].as_array().map(Vec::len), Some(1), "{c}");
}

#[tokio::test(flavor = "current_thread")]
async fn failed_title_run_keeps_the_first_words_without_an_error_in_the_chat() {
    let f = ready("title-fail").await;
    let h = f.w.human();
    let (_, id) = create(
        &h,
        "k-title-fail",
        json!({"text": question("-", 1, "Never stored")}),
    )
    .await;
    f.done.recv().expect("title run done");

    let c = chat(&h, &id).await;
    assert_eq!(c["chat"]["title"], "-", "{c}");
    assert_eq!(c["entries"].as_array().map(Vec::len), Some(1), "{c}");
    assert_eq!(c["entries"][0]["answer"], Value::Null, "{c}");
}

/// E1: a title that comes back late does not move its chat, before or after a restart. The help
/// lane may change an open question at any time, so the older one is stopped before the newer chat
/// is made.
#[tokio::test(flavor = "current_thread")]
async fn late_title_keeps_the_order_of_the_list_and_after_a_restart() {
    let mut f = ready("title-order").await;
    let h = f.w.human();
    let (_, x) = create(
        &h,
        "k-x",
        json!({"text": held(&f.dir, "go-x", "Older title")}),
    )
    .await;
    stop(&h, &x, "k-stop-x").await;
    f.w.d.clock.advance(1_000);
    let (_, y) = create(&h, "k-y", json!({"text": quick("Newer title")})).await;
    f.w.d.clock.advance(1_000);
    let order = vec![y.clone(), x.clone()];
    assert_eq!(list(&h).await, order);
    let x_changed = chat(&h, &x).await["chat"]["changedAt"].clone();

    // The older chat's title comes back after the newer chat got its question.
    release(&f.dir, "go-x");
    f.done.recv().expect("title of x done");
    let c = chat(&h, &x).await;
    assert_eq!(c["chat"]["title"], "Older title", "{c}");
    assert_eq!(c["chat"]["changedAt"], x_changed, "{c}");
    assert_eq!(list(&h).await, order);
    f.done.recv().expect("title of y done");
    assert_eq!(chat(&h, &y).await["chat"]["title"], "Newer title");
    assert_eq!(list(&h).await, order);

    f.w.d.stop();
    f.w.d.start();
    let h = f.w.human();
    assert_eq!(list(&h).await, order, "after a restart");
    let c = chat(&h, &x).await;
    assert_eq!(c["chat"]["title"], "Older title", "{c}");
    assert_eq!(c["chat"]["changedAt"], x_changed, "after a restart: {c}");
}

/// E2a: an expert form's run is open when a title run starts, and both go on side by side.
#[tokio::test(flavor = "current_thread")]
async fn expert_run_and_title_run_go_on_side_by_side() {
    let f = ready("title-side").await;
    let h = f.w.human();
    let session = f.w.session.clone();
    let data = f.w.d.data.clone();
    // The expert form starts first and waits for its own file.
    let form = draft(
        &f.w.d,
        &session,
        &expert_prompt(&f.dir.join("go-form")),
        "form-1",
    );
    f.w.until("expert record written", async |w| {
        w.d.data.join("assist.json").is_file()
    })
    .await;
    // The title run starts while the form's run is open, and is held.
    let (_, x) = create(
        &h,
        "k-x",
        json!({"text": held(&f.dir, "go-x", "Held title")}),
    )
    .await;
    f.w.until("title record written", async |w| {
        w.d.data.join("title.json").is_file()
    })
    .await;

    // The title run ends while the form's run goes on.
    release(&f.dir, "go-x");
    f.done.recv().expect("title run done");
    assert_eq!(chat(&h, &x).await["chat"]["title"], "Held title");
    assert!(data.join("assist.json").is_file(), "form record stays");

    release(&f.dir, "go-form");
    f.done.recv().expect("form run done");
    let (code, line) = finish(form);
    assert_eq!(code, 200, "{line}");
    assert_eq!(line["draft"]["name"], "PostgreSQL DBA", "{line}");
}

/// E2a, the other way round: the form's run starts and ends while the title run is held.
#[tokio::test(flavor = "current_thread")]
async fn title_run_held_while_the_expert_form_runs_to_its_end() {
    let f = ready("title-held").await;
    let h = f.w.human();
    let session = f.w.session.clone();
    let data = f.w.d.data.clone();
    let (_, x) = create(
        &h,
        "k-x",
        json!({"text": held(&f.dir, "go-x", "Later title")}),
    )
    .await;
    f.w.until("title record written", async |w| {
        w.d.data.join("title.json").is_file()
    })
    .await;
    release(&f.dir, "go-form");
    let form = draft(
        &f.w.d,
        &session,
        &expert_prompt(&f.dir.join("go-form")),
        "form-2",
    );
    let (code, line) = finish(form);
    assert_eq!(code, 200, "{line}");
    assert_eq!(line["draft"]["name"], "PostgreSQL DBA", "{line}");
    assert!(data.join("title.json").is_file(), "title still held");
    assert!(!data.join("assist.json").exists(), "form record gone");
    assert_eq!(chat(&h, &x).await["chat"]["title"], "-");

    release(&f.dir, "go-x");
    f.done.recv().expect("form run done");
    f.done.recv().expect("title run done");
    assert_eq!(chat(&h, &x).await["chat"]["title"], "Later title");
}

/// E2b: a second question while the title run is held: no second title run starts.
#[tokio::test(flavor = "current_thread")]
async fn second_question_starts_no_second_title_run() {
    let f = ready("title-second").await;
    let h = f.w.human();
    let (_, x) = create(
        &h,
        "k-x",
        json!({"text": held(&f.dir, "go-x", "First title")}),
    )
    .await;
    stop(&h, &x, "k-stop-x").await;
    let r = idem(&h, "k-second")
        .post_json(
            &format!("/api/chats/{x}/messages"),
            &json!({"text": quick("Second title")}),
        )
        .await;
    assert!(r.status < 300, "{}", text(&r));

    release(&f.dir, "go-x");
    f.done.recv().expect("title of the first question done");
    let (_, y) = create(&h, "k-y", json!({"text": quick("Third title")})).await;
    // Any run for the second question would report before this one.
    f.done.recv().expect("title of y done");
    assert_eq!(chat(&h, &x).await["chat"]["title"], "First title");
    assert_eq!(chat(&h, &y).await["chat"]["title"], "Third title");
}

/// A repeated `POST /api/chats` with the same key starts no second title run, before or after a
/// restart: the repeat answers the chat it made, and the next report is the one of the next chat.
#[tokio::test(flavor = "current_thread")]
async fn repeated_create_starts_no_second_title_run() {
    let mut f = ready("title-repeat-create").await;
    let h = f.w.human();
    let body = json!({"text": held(&f.dir, "go-x", "First title")});
    let (_, x) = create(&h, "k-x", body.clone()).await;
    let (_, again) = create(&h, "k-x", body.clone()).await;
    assert_eq!(again, x, "the repeat answers the same chat");
    assert_eq!(list(&h).await, vec![x.clone()]);

    release(&f.dir, "go-x");
    f.done.recv().expect("title of x done");
    f.w.d.stop();
    f.w.d.start();
    set_hook(&f.w, vec![claude()], f.tx.clone());
    let h = f.w.human();
    let (_, again) = create(&h, "k-x", body).await;
    assert_eq!(again, x, "after a restart");
    f.w.d.clock.advance(1_000);
    let (_, y) = create(&h, "k-y", json!({"text": quick("Third title")})).await;
    f.done.recv().expect("title of y done");
    assert!(f.done.try_recv().is_err(), "no second run");
    // No third chat. Without their order: the lane may still change the open question of x.
    let (mut got, mut want) = (list(&h).await, vec![x, y]);
    got.sort();
    want.sort();
    assert_eq!(got, want);
}

/// A repeated first `POST /messages` of an empty chat with the same key starts no second title
/// run, before or after a restart.
#[tokio::test(flavor = "current_thread")]
async fn repeated_first_message_starts_no_second_title_run() {
    let mut f = ready("title-repeat-msg").await;
    let h = f.w.human();
    let (_, z) = create(&h, "k-z", json!({})).await;
    let msg = json!({"text": quick("First message title")});
    let path = format!("/api/chats/{z}/messages");
    let r = idem(&h, "k-first").post_json(&path, &msg).await;
    assert!(r.status < 300, "{}", text(&r));
    f.done.recv().expect("title run done");

    f.w.d.stop();
    f.w.d.start();
    set_hook(&f.w, vec![claude()], f.tx.clone());
    let h = f.w.human();
    let r = idem(&h, "k-first").post_json(&path, &msg).await;
    assert!(r.status < 300, "{}", text(&r));
    let (_, y) = create(&h, "k-y", json!({"text": quick("Third title")})).await;
    f.done.recv().expect("title of y done");
    assert!(f.done.try_recv().is_err(), "no second run");
    assert_eq!(chat(&h, &z).await["chat"]["title"], "First message title");
    assert_eq!(chat(&h, &y).await["chat"]["title"], "Third title");
}

/// E2c: a chat deleted while its run is held: nothing is written and no folder comes back.
#[tokio::test(flavor = "current_thread")]
async fn deleted_chat_writes_nothing_when_its_run_ends() {
    let f = ready("title-delete").await;
    let h = f.w.human();
    let (_, x) = create(
        &h,
        "k-x",
        json!({"text": held(&f.dir, "go-x", "Gone title")}),
    )
    .await;
    stop(&h, &x, "k-stop-x").await;
    let r = idem(&h, "k-archive")
        .send("POST", &format!("/api/chats/{x}/archive"), Bytes::new())
        .await;
    assert!(r.status < 300, "{}", text(&r));
    let r = idem(&h, "k-del")
        .send("DELETE", &format!("/api/chats/{x}"), Bytes::new())
        .await;
    assert!(r.status < 300, "{}", text(&r));

    release(&f.dir, "go-x");
    f.done.recv().expect("title run done");
    assert_eq!(h.get(&format!("/api/chats/{x}")).await.status, 404);
    assert!(
        !f.w.d.data.join("chats").join(&x).exists(),
        "no folder back"
    );
    assert!(!list(&h).await.contains(&x));
    assert!(!f.w.d.data.join("title.json").exists());
}

/// E2d: a stop while the run is held ends the run, reaps it and keeps the first words.
#[tokio::test(flavor = "current_thread")]
async fn stop_ends_the_held_title_run_and_keeps_the_first_words() {
    let mut f = ready("title-stop").await;
    let h = f.w.human();
    let (_, x) = create(
        &h,
        "k-x",
        json!({"text": held(&f.dir, "go-x", "Never title")}),
    )
    .await;
    f.w.until("title record written", async |w| {
        w.d.data.join("title.json").is_file()
    })
    .await;
    let data = f.w.d.data.clone();
    f.w.d.stop();
    let run_dir = f.done.recv().expect("title run done");
    assert!(!run_dir.exists(), "run dir deleted after the reap");
    assert!(!data.join("title.json").exists(), "record gone");

    f.w.d.start();
    let h = f.w.human();
    assert_eq!(chat(&h, &x).await["chat"]["title"], "-", "first words stay");
}

/// A stop while one title run is held and two more wait: the held run is reaped and its record
/// deleted, the two waiting runs never start, and the first words of all three chats stay.
#[tokio::test(flavor = "current_thread")]
async fn stop_with_two_titles_waiting_starts_neither() {
    let mut f = ready("title-stop-three").await;
    let h = f.w.human();
    let (_, x) = create(
        &h,
        "k-x",
        json!({"text": held(&f.dir, "go-x", "Held title")}),
    )
    .await;
    f.w.until("title record written", async |w| {
        w.d.data.join("title.json").is_file()
    })
    .await;
    let (_, y) = create(
        &h,
        "k-y",
        json!({"text": held(&f.dir, "go-y", "Waiting title")}),
    )
    .await;
    let (_, z) = create(
        &h,
        "k-z",
        json!({"text": held(&f.dir, "go-z", "Waiting title")}),
    )
    .await;
    let data = f.w.d.data.clone();
    f.w.d.stop();
    let run_dir = f.done.recv().expect("held run done");
    assert!(!run_dir.exists(), "run dir deleted after the reap");
    assert!(!data.join("title.json").exists(), "record gone");
    assert!(
        f.done.try_recv().is_err(),
        "the two waiting runs never start"
    );

    f.w.d.start();
    let h = f.w.human();
    for id in [&x, &y, &z] {
        assert_eq!(chat(&h, id).await["chat"]["title"], "-", "first words stay");
    }
}

/// E2e: a chat opened without a question gets its title run from its first message.
#[tokio::test(flavor = "current_thread")]
async fn chat_without_a_question_gets_its_title_from_the_first_message() {
    let f = ready("title-empty").await;
    let h = f.w.human();
    let (created, z) = create(&h, "k-z", json!({})).await;
    assert_eq!(created["chat"]["title"], "", "no question, no title");
    let r = idem(&h, "k-first")
        .post_json(
            &format!("/api/chats/{z}/messages"),
            &json!({"text": quick("First message title")}),
        )
        .await;
    assert!(r.status < 300, "{}", text(&r));
    f.done.recv().expect("title run done");
    assert_eq!(chat(&h, &z).await["chat"]["title"], "First message title");
}

/// E2f: a Form help agent that is not found starts nothing and keeps the first words; the lane
/// goes on with the next title.
#[tokio::test(flavor = "current_thread")]
async fn missing_form_help_agent_starts_nothing_and_the_next_title_runs() {
    let f = ready("title-missing").await;
    let h = f.w.human();
    set_hook(&f.w, Vec::new(), f.tx.clone());
    let (_, a) = create(&h, "k-a", json!({"text": quick("Not found title")})).await;
    // A job that starts no run reports an empty path.
    let none = f.done.recv().expect("job done");
    assert!(none.as_os_str().is_empty(), "no run started");
    assert_eq!(chat(&h, &a).await["chat"]["title"], "-", "first words stay");

    set_hook(&f.w, vec![claude()], f.tx.clone());
    let (_, b) = create(&h, "k-b", json!({"text": quick("Next title")})).await;
    let ran = f.done.recv().expect("next title done");
    assert!(!ran.as_os_str().is_empty(), "a run started");
    assert_eq!(chat(&h, &b).await["chat"]["title"], "Next title");
}
