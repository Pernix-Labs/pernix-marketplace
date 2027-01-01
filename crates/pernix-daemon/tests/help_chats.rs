//! Help chats web API (Help chats 1, design section 3, R13): Help's state before setup, the chat
//! routes of the human (new, page with `before`, archive, delete, seen, agent change), the
//! refusals of Windows (R4.6) and the UI live events with reconnect (R13.3, R13.4, R13.6).

mod support;

#[cfg(unix)]
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
#[cfg(unix)]
use pernix_api::peer::ExecEnv;
use serde_json::{Value, json};
use support::world::{Sse, err, human, idem, ok, parse_frame, seed_session, text};
#[cfg(unix)]
use support::world::{agent, fixture, handle, one_repo};
#[cfg(unix)]
use support::{Chain, Hop, chain};
use support::{Client, Daemon, Reply};

const WAIT: Duration = Duration::from_millis(200);
#[cfg(unix)]
const A: &str = "a1";

/// A started daemon with a UI session; `windows` plays Windows (R4.6).
fn world(tag: &str, windows: bool) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.help_windows = windows;
    let session = seed_session(&d);
    d.start();
    (d, session)
}

/// `POST /api/chats` with a key, as the human.
async fn new_chat(c: &Client, key: &str, body: Value) -> Reply {
    idem(c, key).post_json("/api/chats", &body).await
}

/// The id of a chat from its creation answer.
fn chat_of(v: &Value) -> String {
    v["chat"]["id"].as_str().expect("chat id").to_owned()
}

/// `GET /api/chats`: the ids of the listed chats.
async fn listed(c: &Client, query: &str) -> Vec<String> {
    let v = ok(&c.get(&format!("/api/chats{query}")).await);
    v["chats"]
        .as_array()
        .expect("chats")
        .iter()
        .map(|h| h["id"].as_str().expect("id").to_owned())
        .collect()
}

/// R3.3, R13.1: the state of Help before any setup is `not-set-up`, for every read.
#[tokio::test(flavor = "current_thread")]
async fn help_reads_not_set_up_and_refuses_questions() {
    let (d, session) = world("help-read", false);
    let h = human(&d, &session);
    let v = ok(&h.get("/api/help").await);
    assert_eq!(v["state"], "not-set-up", "{v}");
    assert_eq!(v["text"], "Set up Help.", "{v}");
    assert_eq!(v["terminal"], Value::Null);
    assert_eq!(v["agents"], json!([]));

    // Nothing stored: a chat without a question is created, one with a question is refused.
    let c = ok_created(&new_chat(&h, "k-new", json!({})).await);
    assert_eq!(c["chat"]["state"], Value::Null);
    let r = new_chat(&h, "k-text", json!({"text": "Where is the limit?"})).await;
    let e = err(&r, 409);
    assert_eq!(
        e["detail"]["rule"]["chat"]["code"],
        "help-not-ready",
        "{}",
        text(&r)
    );
    assert_eq!(e["detail"]["rule"]["chat"]["help"]["state"], "not-set-up");
    assert_eq!(listed(&h, "").await, vec![chat_of(&c)]);
}

/// R3.1: setup is refused like a question until the lane exists; the refusal is the state.
#[tokio::test(flavor = "current_thread")]
async fn setup_is_refused_until_help_is_ready() {
    let (d, session) = world("help-setup", false);
    let h = human(&d, &session);
    let r = idem(&h, "k-setup")
        .post_json("/api/help/setup", &json!({}))
        .await;
    let e = err(&r, 409);
    assert_eq!(
        e["detail"]["rule"]["chat"]["code"],
        "help-not-ready",
        "{}",
        text(&r)
    );
    let v = ok(&h.get("/api/help").await);
    assert_eq!(v["state"], "not-set-up");
}

/// R7.1, R13.1: the human reads a chat, pages it with `before`, archives, activates and deletes.
#[tokio::test(flavor = "current_thread")]
async fn read_page_archive_and_delete() {
    let (d, session) = world("help-chats", false);
    let h = human(&d, &session);
    let id = chat_of(&ok_created(&new_chat(&h, "k-1", json!({})).await));

    // Six agent changes make six entries, without a question.
    // Only claude can run in this test, so the changes alternate its model.
    for n in 0..6 {
        let model = if n % 2 == 0 { "opus-5.5" } else { "sonnet-5.5" };
        let r = idem(&h, &format!("k-agent-{n}"))
            .send(
                "PUT",
                &format!("/api/chats/{id}/agent"),
                Bytes::from(json!({"agent": "claude", "model": model}).to_string()),
            )
            .await;
        ok_head(&r);
    }
    let first = ok(&h.get(&format!("/api/chats/{id}?limit=2")).await);
    let ns: Vec<u64> = first["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|e| e["n"].as_u64().expect("n"))
        .collect();
    assert_eq!(ns, vec![5, 6], "{first}");
    assert_eq!(first["earlier"], true);
    let before = ok(&h.get(&format!("/api/chats/{id}?before=5&limit=2")).await);
    let ns: Vec<u64> = before["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|e| e["n"].as_u64().expect("n"))
        .collect();
    assert_eq!(ns, vec![3, 4], "{before}");

    // An active chat can't be deleted; archived, it can.
    assert_eq!(listed(&h, "").await, vec![id.clone()]);
    let r = idem(&h, "k-w")
        .send("DELETE", &format!("/api/chats/{id}"), Bytes::new())
        .await;
    assert_eq!(
        err(&r, 409)["detail"]["rule"]["chat"]["code"],
        "not-archived",
        "{}",
        text(&r)
    );
    ok_head(
        &idem(&h, "k-w")
            .send("POST", &format!("/api/chats/{id}/archive"), Bytes::new())
            .await,
    );
    assert!(listed(&h, "").await.is_empty());
    assert_eq!(listed(&h, "?archived=true").await, vec![id.clone()]);
    ok_head(
        &idem(&h, "k-w")
            .send("POST", &format!("/api/chats/{id}/activate"), Bytes::new())
            .await,
    );
    assert_eq!(listed(&h, "").await, vec![id.clone()]);
    ok_head(
        &idem(&h, "k-w")
            .send("POST", &format!("/api/chats/{id}/archive"), Bytes::new())
            .await,
    );
    let r = idem(&h, "k-w")
        .send("DELETE", &format!("/api/chats/{id}"), Bytes::new())
        .await;
    assert_eq!(r.status, 204, "{}", text(&r));
    assert!(listed(&h, "?archived=true").await.is_empty());
    let gone = h.get(&format!("/api/chats/{id}")).await;
    assert_eq!(gone.status, 404, "{}", text(&gone));
}

/// R13.5, R13.8: `seen` is the human's; a read changes nothing.
#[tokio::test(flavor = "current_thread")]
async fn seen_is_set_by_the_human_only_on_a_write() {
    let (d, session) = world("help-seen", false);
    let h = human(&d, &session);
    let id = chat_of(&ok_created(&new_chat(&h, "k-seen", json!({})).await));
    let r = idem(&h, "k-seen-1")
        .send(
            "PUT",
            &format!("/api/chats/{id}/agent"),
            Bytes::from(json!({"agent": "claude"}).to_string()),
        )
        .await;
    ok_head(&r);
    let r = idem(&h, "k-w")
        .send(
            "POST",
            &format!("/api/chats/{id}/seen"),
            Bytes::from(json!({"entry": 1}).to_string()),
        )
        .await;
    assert_eq!(r.status, 204, "{}", text(&r));
    let r = idem(&h, "k-w")
        .send(
            "POST",
            &format!("/api/chats/{id}/seen"),
            Bytes::from(json!({"entry": 9}).to_string()),
        )
        .await;
    assert_eq!(r.status, 400, "{}", text(&r));
    let search = ok(&h.get("/api/chats/search?text=nothing").await);
    assert_eq!(search["hits"], json!([]));
    assert_eq!(search["unreadable"], json!([]));
}

/// R13.3, R13.4: a chat change is a `chat` event on the UI stream; a reconnect with
/// `Last-Event-ID` gets the change it missed.
#[tokio::test(flavor = "current_thread")]
async fn chat_events_reach_the_ui_and_reconnect_gets_the_missed_ones() {
    let (d, session) = world("help-events", false);
    let h = human(&d, &session);
    let mut s = Sse::open(&d, &session, None).await;
    let id1 = chat_of(&ok_created(&new_chat(&h, "k-ev-1", json!({})).await));
    let first = chat_frames(&mut s).await;
    let (first_id, _) = first
        .iter()
        .find(|(_, e)| e["chat"] == json!(id1))
        .expect("chat event of the new chat");
    assert!(!first_id.is_empty(), "frame id");
    drop(s);

    let id2 = chat_of(&ok_created(&new_chat(&h, "k-ev-2", json!({})).await));
    let mut again = Sse::open(&d, &session, Some(first_id.as_str())).await;
    let missed = chat_frames(&mut again).await;
    assert!(
        missed
            .iter()
            .any(|(_, e)| e["chat"] == json!(id2) && e["change"] == "created"),
        "{missed:?}"
    );
}

/// The `chat` frames of a stream until `WAIT` passes without one: frame id and data JSON.
async fn chat_frames(s: &mut Sse) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    while let Some(f) = s.next(WAIT).await {
        if f.lines().any(|l| l == "event: chat") {
            let (id, data) = parse_frame(&f);
            out.push((id, data));
        }
    }
    out
}

/// R4.6: on Windows, the four questions and setup answer `windows` and store nothing. `GET /api/help`
/// answers `unsupported` with its sentence. Decided by `help_windows` alone, on every system.
#[tokio::test(flavor = "current_thread")]
async fn help_refused_on_windows() {
    let (d, session) = world("help-windows", true);
    let h = human(&d, &session);

    let v = ok(&h.get("/api/help").await);
    assert_eq!(v["state"], "unsupported");
    assert_eq!(v["text"], "Help doesn't work on Windows yet.");

    let setup = idem(&h, "k-w-setup")
        .post_json("/api/help/setup", &json!({}))
        .await;
    assert_eq!(
        err(&setup, 409)["detail"]["rule"]["chat"]["code"],
        "windows",
        "{}",
        text(&setup)
    );
    let create = new_chat(&h, "k-w-new", json!({"text": "Where?"})).await;
    assert_eq!(
        err(&create, 409)["detail"]["rule"]["chat"]["code"],
        "windows",
        "{}",
        text(&create)
    );
    let plain = new_chat(&h, "k-w-plain", json!({})).await;
    assert_eq!(
        err(&plain, 409)["detail"]["rule"]["chat"]["code"],
        "windows",
        "{}",
        text(&plain)
    );
    // A chat id of the right form: the Windows check comes before the chat is looked at.
    let chat = "ch_0a1b2c3d4e";
    let msg = idem(&h, "k-w-msg")
        .post_json(
            &format!("/api/chats/{chat}/messages"),
            &json!({"text": "Where?"}),
        )
        .await;
    assert_eq!(
        err(&msg, 409)["detail"]["rule"]["chat"]["code"],
        "windows",
        "{}",
        text(&msg)
    );
    let again = idem(&h, "k-w-again")
        .post_json(&format!("/api/chats/{chat}/again"), &json!({"question": 1}))
        .await;
    assert_eq!(
        err(&again, 409)["detail"]["rule"]["chat"]["code"],
        "windows",
        "{}",
        text(&again)
    );

    // Nothing was stored.
    assert!(listed(&h, "").await.is_empty());
    assert!(listed(&h, "?archived=true").await.is_empty());
}

/// K2, R4.4: an agent with a known reason from section 6 is refused with that reason, nothing is
/// stored. An unknown sign-in passes. Two known reasons are checked: `Not installed` and the
/// Codex gate, and one unknown: Claude here, whose program the service can't find.
#[tokio::test(flavor = "current_thread")]
async fn chat_agent_with_a_known_reason_is_refused_and_nothing_stored() {
    let (d, session) = world("help-agent-reason", false);
    let h = human(&d, &session);
    let id = chat_of(&ok_created(&new_chat(&h, "k-ar-new", json!({})).await));
    let default_agent = ok(&h.get(&format!("/api/chats/{id}")).await)["chat"]["agent"].clone();
    for (agent, reason) in [
        ("opencode", "Not installed"),
        ("codex", "Can't use Pernix yet"),
    ] {
        let r = put_agent(&h, &id, agent, &format!("k-ar-{agent}")).await;
        let e = err(&r, 409);
        assert_eq!(
            e["detail"]["rule"]["chat"]["code"],
            "agent-unusable",
            "{}",
            text(&r)
        );
        assert_eq!(
            e["detail"]["rule"]["chat"]["reason"],
            reason,
            "{}",
            text(&r)
        );
        let create = new_chat(
            &h,
            &format!("k-ar-new-{agent}"),
            json!({"agent": {"agent": agent}}),
        )
        .await;
        assert_eq!(
            err(&create, 409)["detail"]["rule"]["chat"]["code"],
            "agent-unusable"
        );
    }
    // Nothing stored: the chat keeps its agent, and only the first chat exists.
    let head = ok(&h.get(&format!("/api/chats/{id}")).await);
    assert_eq!(head["chat"]["agent"], default_agent, "{head}");
    assert_eq!(listed(&h, "").await, vec![id.clone()]);
    // The unknown sign-in passes.
    let r = put_agent(&h, &id, "claude", "k-ar-claude").await;
    ok_head(&r);
}

/// R7.4, R13.8: the foreman reads and searches a chat, and its head stays as it was. A write is
/// refused `actor-not-allowed`.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn foreman_reads_and_searches_and_writes_nothing() {
    let (d, _c, s) = roles("help-foreman");
    let h = human(&d, &s);
    let id = chat_of(&ok_created(&new_chat(&h, "k-fm", json!({})).await));
    let before = ok(&h.get(&format!("/api/chats/{id}")).await)["chat"].clone();
    let fm = agent(&d, "00");
    assert_eq!(
        ok(&fm.get(&format!("/api/chats/{id}")).await)["chat"],
        before
    );
    assert_eq!(listed(&fm, "").await, vec![id.clone()]);
    let hits = ok(&fm.get("/api/chats/search?text=nothing").await);
    assert_eq!(hits["hits"], json!([]));
    let r = idem(&fm, "k-fm-seen")
        .post_json(&format!("/api/chats/{id}/seen"), &json!({"entry": 1}))
        .await;
    assert_actor_not_allowed(&r, "FM");
    assert_eq!(
        ok(&h.get(&format!("/api/chats/{id}")).await)["chat"],
        before
    );
}

/// R7.5: another agent is refused on a read and on a write with `actor-not-allowed`, never with
/// `read-only`.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn agent_is_refused_on_chat_reads_and_writes() {
    let (d, c, _s) = roles("help-agent-refused");
    c.set(agent_hops(A));
    let a = agent(&d, A);
    assert_actor_not_allowed(&a.get("/api/chats").await, "AG");
    let r = idem(&a, "k-ag-new")
        .post_json("/api/chats", &json!({}))
        .await;
    assert_actor_not_allowed(&r, "AG");
}

/// K3: the writes that take an `Idempotency-Key` refuse a request without one (400).
#[tokio::test(flavor = "current_thread")]
async fn writes_need_the_idempotency_key() {
    let (d, session) = world("help-keys", false);
    let h = human(&d, &session);
    let id = chat_of(&ok_created(&new_chat(&h, "k-key", json!({})).await));
    for path in [
        format!("/api/chats/{id}/stop"),
        format!("/api/chats/{id}/archive"),
        format!("/api/chats/{id}/activate"),
        format!("/api/chats/{id}/seen"),
    ] {
        let r = h
            .post_json(&path, &json!({"question": 1, "entry": 1}))
            .await;
        assert_eq!(r.status, 400, "{path}: {}", text(&r));
    }
    let r = h
        .send("DELETE", &format!("/api/chats/{id}"), Bytes::new())
        .await;
    assert_eq!(r.status, 400, "{}", text(&r));
}

/// A refusal `actor-not-allowed` for `role` (`FM`, `AG`), and never `read-only`.
#[cfg(unix)]
fn assert_actor_not_allowed(r: &Reply, role: &str) {
    let e = err(r, 403);
    assert!(
        e["detail"]["rule"]["actor-not-allowed"]["role"] == role,
        "{}",
        text(r)
    );
}

/// `PUT /api/chats/{id}/agent` with `agent`.
async fn put_agent(h: &Client, id: &str, agent: &str, key: &str) -> Reply {
    idem(h, key)
        .send(
            "PUT",
            &format!("/api/chats/{id}/agent"),
            Bytes::from(json!({ "agent": agent }).to_string()),
        )
        .await
}

/// Hop of a process of this test: its image, and the handle it holds.
#[cfg(unix)]
fn hop(image: &'static str, handle: Option<&str>) -> Hop {
    Hop {
        image,
        env: Some(ExecEnv {
            handle: handle.map(Into::into),
            pane: None,
            launch: false,
        }),
        path: None,
        start: 1,
    }
}

/// A login shell with no Orca variables.
#[cfg(unix)]
fn hidden(image: &'static str) -> Hop {
    Hop {
        image,
        env: None,
        path: None,
        start: 1,
    }
}

/// `pernix` and `claude` holding the handle of `n`, each under a hidden login shell.
#[cfg(unix)]
fn agent_hops(n: &str) -> Vec<Hop> {
    vec![
        hop("pernix", Some(&handle(n))),
        hidden("zsh"),
        hop("claude", Some(&handle(n))),
        hidden("zsh"),
    ]
}

/// A daemon with terminals `00` and `a1`, where `00` coordinates a run, and this process
/// running as `00`'s agent. Callers set the chain to another agent as they need.
#[cfg(unix)]
fn roles(tag: &str) -> (Daemon, Arc<Chain>, String) {
    let mut d = Daemon::new(tag);
    let c = chain(agent_hops("00"));
    d.procs = Some(Arc::clone(&c) as _);
    one_repo(&d, "alice", &["00", "a1"]);
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle("00"));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .expect("runs");
    let s = seed_session(&d);
    d.start();
    (d, c, s)
}

/// Unwraps a `201` chat creation.
fn ok_created(r: &Reply) -> Value {
    assert_eq!(r.status, 201, "{}", text(r));
    r.json()
}

/// Unwraps a `200` chat head.
fn ok_head(r: &Reply) -> Value {
    assert_eq!(r.status, 200, "{}", text(r));
    r.json()
}
