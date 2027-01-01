//! Help chats web API (Help chats 1, design section 3, R13): Help's state before setup, the chat
//! routes of the human (new, page with `before`, archive, delete, seen, agent change), the
//! refusals of Windows (R4.6) and the UI live events with reconnect (R13.3, R13.4, R13.6).

mod support;

use std::time::Duration;

use bytes::Bytes;
use serde_json::{Value, json};
use support::world::{Sse, err, human, idem, ok, parse_frame, seed_session, text};
use support::{Client, Daemon, Reply};

const WAIT: Duration = Duration::from_millis(200);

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
    for n in 0..6 {
        let agent = if n % 2 == 0 {
            "opencode"
        } else {
            "antigravity"
        };
        let r = idem(&h, &format!("k-agent-{n}"))
            .send(
                "PUT",
                &format!("/api/chats/{id}/agent"),
                Bytes::from(json!({"agent": agent}).to_string()),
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
    let r = h
        .send("DELETE", &format!("/api/chats/{id}"), Bytes::new())
        .await;
    assert_eq!(
        err(&r, 409)["detail"]["rule"]["chat"]["code"],
        "not-archived",
        "{}",
        text(&r)
    );
    ok_head(
        &h.send("POST", &format!("/api/chats/{id}/archive"), Bytes::new())
            .await,
    );
    assert!(listed(&h, "").await.is_empty());
    assert_eq!(listed(&h, "?archived=true").await, vec![id.clone()]);
    ok_head(
        &h.send("POST", &format!("/api/chats/{id}/activate"), Bytes::new())
            .await,
    );
    assert_eq!(listed(&h, "").await, vec![id.clone()]);
    ok_head(
        &h.send("POST", &format!("/api/chats/{id}/archive"), Bytes::new())
            .await,
    );
    let r = h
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
            Bytes::from(json!({"agent": "opencode"}).to_string()),
        )
        .await;
    ok_head(&r);
    let r = h
        .send(
            "POST",
            &format!("/api/chats/{id}/seen"),
            Bytes::from(json!({"entry": 1}).to_string()),
        )
        .await;
    assert_eq!(r.status, 204, "{}", text(&r));
    let r = h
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

    // Nothing was stored.
    assert!(listed(&h, "").await.is_empty());
    assert!(listed(&h, "?archived=true").await.is_empty());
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
