//! Help chats web API (Help chats 1, design section 3, R13): Help's state before setup, the chat
//! routes of the human (new, page with `before`, archive, delete, seen, agent change), the
//! refusals of Windows (R4.6) and the UI live events with reconnect (R13.3, R13.4, R13.6). `lane`:
//! setup and questions with the fake Orca (design section 5).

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

/// Setup, questions and restarts with the running help lane. The test plays Orca: it writes the
/// terminals and agents the fake Orca lists. No agent runs, the fake `orca` only logs.
#[cfg(unix)]
mod lane {
    use std::path::PathBuf;
    use std::time::Instant;

    use pernix_store::assist::{Agent, CLAUDE, Spec};
    use support::world::{REPO, RepoRow, actor, cmd, create, mv, orca_world};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    use super::*;

    /// What the agent of a terminal shows.
    #[derive(Clone, Debug)]
    enum A {
        Idle(&'static str),
        Works,
        Asks,
        /// A shell without an agent.
        Shell,
    }

    struct Row {
        /// Names pane and incarnation.
        n: String,
        handle: String,
        agent: A,
        since: i64,
        help: bool,
    }

    struct World {
        d: Daemon,
        c: Arc<Chain>,
        session: String,
        rows: Vec<Row>,
        n: u32,
        /// The help folder as Orca lists it.
        listed: PathBuf,
    }

    fn person() -> Vec<Hop> {
        vec![hidden("pernix"), hidden("zsh")]
    }

    impl World {
        fn new(tag: &str) -> World {
            let mut d = Daemon::new(tag);
            let c = chain(person());
            d.procs = Some(Arc::clone(&c) as _);
            one_repo(&d, "alice", &["00", "a1"]);
            let main = d.scratch.root.join("main");
            let folder = d.help_folder.clone().expect("folder");
            let row = |id, path, kind| RepoRow { id, path, kind };
            orca_world(
                &d,
                &["00", "a1"],
                &[row(REPO, &main, "git"), row("r-help", &folder, "folder")],
            );
            let mut runs = fixture("orchestration.runList.json");
            runs["runs"] = json!([runs["runs"][0]]);
            runs["runs"][0]["coordinator_handle"] = json!(handle("00"));
            write(&d, "orchestration.runList.json", &runs);
            let mut workers = fixture("orchestration.workerList.json");
            workers["workers"] = json!([]);
            workers["page"]["total"] = json!(0);
            write(&d, "orchestration.workerList.json", &workers);
            let mut projects = fixture("project.list.json");
            projects["projects"][0]["displayName"] = json!("proj");
            projects["projects"][0]["sourceRepoIds"] = json!([REPO]);
            write(&d, "project.list.json", &projects);
            let session = seed_session(&d);
            let mut w = World {
                d,
                c,
                session,
                rows: Vec::new(),
                n: 0,
                listed: folder,
            };
            for n in ["00", "a1"] {
                w.row(n, A::Idle(""), false);
            }
            // Terminal `H<i>` of the i-th create has handle `c<i>`.
            let created: Vec<String> = (1..=9)
                .map(|i| {
                    let name = format!("create-{i}.json");
                    let v = json!({"ok": true, "result": {"terminal": {"handle": handle(&format!("c{i}"))}}});
                    std::fs::write(w.bin().join(&name), v.to_string()).expect("answer");
                    name
                })
                .collect();
            std::fs::write(w.bin().join("ok.json"), r#"{"ok":true}"#).expect("ok");
            let text = format!(
                "seq-prefix terminal create\t{}\t0\nseq-prefix repo\tok.json\t0\n{SENT}",
                created.join(",")
            );
            w.cfg(&text);
            w.d.start();
            w
        }

        /// Dir of the fake `orca`.
        fn bin(&self) -> PathBuf {
            self.d.orca_cli.parent().expect("bin").to_path_buf()
        }

        fn cfg(&self, text: &str) {
            std::fs::write(self.bin().join("fake-orca.cfg"), text).expect("cfg");
        }

        /// From now on every `terminal send` ends with `code` from Orca.
        fn sends_fail(&self, code: &str) {
            let v = json!({"ok": false, "error": {"code": code, "message": "m"}});
            std::fs::write(self.bin().join("bad.json"), v.to_string()).expect("answer");
            let p = self.bin().join("fake-orca.cfg");
            let text = std::fs::read_to_string(&p).expect("cfg");
            self.cfg(&text.replace(SENT, "seq-prefix terminal send\tbad.json\t1\n"));
        }

        fn row(&mut self, n: &str, agent: A, help: bool) {
            self.rows.push(Row {
                n: n.into(),
                handle: handle(n),
                agent,
                since: 0,
                help,
            });
            self.list();
        }

        /// The agent of terminal `n` now does `a`.
        fn agent(&mut self, n: &str, a: A) {
            self.d.clock.advance(10);
            let now = support::T0 + i64::try_from(self.mono()).expect("ms");
            let r = self.rows.iter_mut().find(|r| r.n == n).expect("row");
            (r.agent, r.since) = (a, now);
            self.list();
        }

        fn mono(&self) -> u64 {
            pernix_engine::Clock::mono_ms(&*self.d.clock) - 1_000
        }

        fn gone(&mut self, n: &str) {
            self.rows.retain(|r| r.n != n);
            self.list();
        }

        /// Writes what Orca lists.
        fn list(&self) {
            let p = self.d.fixtures.join("terminal.list.json");
            let mut t: Value =
                serde_json::from_slice(&std::fs::read(&p).expect("list")).expect("json");
            let like = t["terminals"][0].clone();
            let place = |r: &Row| {
                if r.help {
                    "wt-help".to_owned()
                } else {
                    format!("wt-{}", r.n)
                }
            };
            let terms = self.rows.iter().map(|r| {
                let mut x = like.clone();
                x["handle"] = json!(r.handle);
                x["tabId"] = json!(format!("tab-{}", r.n));
                x["leafId"] = json!(format!("leaf-{}", r.n));
                x["worktreeId"] = json!(place(r));
                x["ptyId"] = json!(format!("{}@@0", place(r)));
                x["incarnationId"] = json!(format!("inc-{}", r.n));
                x["agentIdentity"] = match r.agent {
                    A::Shell => Value::Null,
                    _ => json!("claude"),
                };
                x
            });
            t["terminals"] = terms.collect();
            std::fs::write(p, t.to_string()).expect("list");
            let folder = self.listed.clone();
            let trees = ["wt-00", "wt-a1", "wt-help"].map(|id| {
                let agents = self.rows.iter().filter(|r| place(r) == id && !matches!(r.agent, A::Shell));
                let agents = agents.map(|r| {
                    let (state, last, wait) = match r.agent {
                        A::Idle("") => ("done", Value::Null, Value::Null),
                        A::Idle(t) => ("done", json!(t), Value::Null),
                        A::Works | A::Shell => ("working", Value::Null, Value::Null),
                        A::Asks => (
                            "waiting",
                            Value::Null,
                            json!({"source": "prompt-text", "reason": "agent-trust-workspace", "since": r.since}),
                        ),
                    };
                    json!({"paneKey": format!("tab-{0}:leaf-{0}", r.n), "parentPaneKey": null,
                        "state": state, "agentType": "claude", "stateStartedAt": r.since,
                        "lastAssistantMessage": last, "agentWait": wait})
                });
                let path = if id == "wt-help" { folder.clone() } else { format!("/w/{id}").into() };
                json!({"worktreeId": id, "repoId": "r-help", "path": path, "agents": agents.collect::<Vec<_>>()})
            });
            write(
                &self.d,
                "worktree.ps.json",
                &json!({"worktrees": trees, "truncated": false, "totalCount": 3}),
            );
        }

        /// The calls of the fake `orca` that begin with `verb`.
        fn calls(&self, verb: &str) -> Vec<String> {
            let log = std::fs::read_to_string(self.bin().join("fake-orca.log")).unwrap_or_default();
            log.lines()
                .filter(|l| l.starts_with(verb))
                .map(|l| l.split('\t').next().unwrap_or_default().to_owned())
                .collect()
        }

        /// The writes of Help. Reads may use the CLI too, while the socket is down.
        fn writes(&self) -> Vec<String> {
            let verbs = [
                "repo add",
                "repo hide",
                "repo unhide",
                "terminal create",
                "terminal send",
            ];
            verbs.iter().flat_map(|v| self.calls(v)).collect()
        }

        fn closed(&self) -> usize {
            let calls = self.d.fake.calls();
            calls
                .iter()
                .filter(|(m, _)| &**m == "terminal.close")
                .count()
        }

        /// One newer read of Orca that the lane looks at.
        async fn tick(&self) {
            self.d.clock.advance(2_100);
            self.d.running.as_ref().expect("running").help_kick();
            tokio::time::sleep(Duration::from_millis(15)).await;
        }

        /// Until `f` holds.
        async fn until(&self, what: &str, f: impl AsyncFn(&World) -> bool) {
            let t0 = Instant::now();
            while !f(self).await {
                assert!(
                    t0.elapsed() < Duration::from_secs(10),
                    "timed out: {what}\n{}\n{}",
                    self.help().await,
                    self.listed_file()
                );
                self.tick().await;
            }
        }

        /// Polls `f`, which gets true by itself.
        async fn wait(what: &str, f: impl Fn() -> bool) {
            let t0 = Instant::now();
            while !f() {
                assert!(t0.elapsed() < Duration::from_secs(10), "timed out: {what}");
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }

        /// Orca is read `ms` later, then the lane has a whole turn and no job is left.
        async fn look(&self, ms: u64) {
            self.d.clock.advance(ms);
            let r = self.d.running.as_ref().expect("running");
            let now = pernix_engine::Clock::mono_ms(&*self.d.clock);
            World::wait("Orca read", || {
                r.help_kick();
                r.orca_read_since(now)
            })
            .await;
            if self.d.help_text.is_none() {
                return;
            }
            let v = r.help_progress().0;
            r.help_kick();
            // A turn that runs already may have missed the read: the one after it counts.
            let end = v + 2 + v % 2;
            World::wait("lane turn", || {
                let (turn, jobs) = r.help_progress();
                turn >= end && jobs == 0
            })
            .await;
        }

        /// Several newer reads, for what must not happen.
        async fn settle(&self) {
            for _ in 0..12 {
                self.look(2_100).await;
            }
        }

        async fn orca_up(&self) {
            self.until("Orca read", async |w| {
                w.d.running.as_ref().expect("running").orca_up()
            })
            .await;
        }

        /// The service starts anew with the help folder at `folder`, which Orca lists as `listed`.
        fn move_folder(&mut self, folder: PathBuf, listed: PathBuf) {
            self.d.stop();
            let p = self.d.fixtures.join("repo.list.json");
            let mut v: Value =
                serde_json::from_slice(&std::fs::read(&p).expect("repos")).expect("json");
            v["repos"][1]["path"] = json!(listed);
            std::fs::write(&p, v.to_string()).expect("repos");
            (self.d.help_folder, self.listed) = (Some(folder), listed);
            self.list();
            self.d.start();
        }

        /// A setup that ends without a terminal: its reason.
        async fn refused_setup(&mut self) -> String {
            self.orca_up().await;
            let h = self.human();
            let r = self.setup(&h, json!({})).await;
            assert_eq!(r.status, 202, "{}", text(&r));
            self.state("not-set-up").await;
            assert!(self.calls("terminal create").is_empty());
            let v = self.help().await;
            v["reason"].as_str().expect("reason").to_owned()
        }

        async fn stop(&mut self, id: &str, n: u64) {
            let r = self.post(id, "stop", json!({"question": n})).await;
            assert_eq!(r.status, 200, "{}", text(&r));
            assert_eq!(r.json()["state"], "stopped");
        }

        /// Until the `n`-th terminal is recorded. The clock stands from its create on: two newer
        /// reads without its row would mean that it was closed.
        async fn created(&self, n: usize) {
            self.until(&format!("create {n}"), async |w| {
                w.calls("terminal create").len() == n
            })
            .await;
            let (t0, h) = (Instant::now(), handle(&format!("c{n}")));
            while !self.listed_file().contains(&h) {
                assert!(t0.elapsed() < Duration::from_secs(10), "not recorded: {n}");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }

        async fn sent(&self, n: usize) {
            self.until(&format!("send {n}"), async |w| {
                w.calls("terminal send").len() == n
            })
            .await;
        }

        fn listed_file(&self) -> String {
            std::fs::read_to_string(self.d.data.join("help/terminals.json")).unwrap_or_default()
        }

        fn human(&self) -> Client {
            human(&self.d, &self.session)
        }

        async fn help(&self) -> Value {
            ok(&self.human().get("/api/help").await)
        }

        async fn state(&self, want: &str) -> Value {
            self.until(want, async |w| w.help().await["state"] == want)
                .await;
            self.help().await
        }

        fn key(&mut self) -> String {
            self.n += 1;
            format!("lane-{}", self.n)
        }

        async fn setup(&mut self, c: &Client, body: Value) -> Reply {
            let key = self.key();
            idem(c, &key).post_json("/api/help/setup", &body).await
        }

        /// A ready Help: terminal `c1` came and went.
        async fn ready(tag: &str) -> World {
            let mut w = World::new(tag);
            w.finish_setup().await;
            w
        }

        async fn finish_setup(&mut self) {
            self.until("Orca read", async |w| {
                w.d.running.as_ref().expect("running").orca_up()
            })
            .await;
            let h = self.human();
            let r = self.setup(&h, json!({})).await;
            assert_eq!(r.status, 202, "{}", text(&r));
            self.created(1).await;
            self.row("c1", A::Idle(""), true);
            self.state("ready").await;
            self.until("setup closed", async |w| w.closed() == 1).await;
            self.gone("c1");
        }

        async fn ask(&mut self, body: Value) -> String {
            let (h, key) = (self.human(), self.key());
            chat_of(&ok_created(&new_chat(&h, &key, body).await))
        }

        async fn post(&mut self, id: &str, what: &str, body: Value) -> Reply {
            let (h, key) = (self.human(), self.key());
            idem(&h, &key)
                .post_json(&format!("/api/chats/{id}/{what}"), &body)
                .await
        }

        async fn chat(&self, id: &str) -> Value {
            ok(&self.human().get(&format!("/api/chats/{id}")).await)
        }

        async fn turn(&self, id: &str, n: u64) -> Value {
            let v = self.chat(id).await;
            let mut e = v["entries"].as_array().expect("entries").iter();
            e.find(|e| e["n"] == n).expect("entry").clone()
        }

        async fn turn_is(&self, id: &str, n: u64, want: &str) -> Value {
            self.until(&format!("turn {n} {want}"), async |w| {
                w.turn(id, n).await["state"] == want
            })
            .await;
            self.turn(id, n).await
        }

        /// The help agent of terminal `n`, with its claim.
        fn agent_of(&self, n: &str) -> Client {
            // Own processes: Help is also known by the processes seen in its terminal.
            let mut hops = agent_hops(n);
            let start = n.bytes().fold(7, |a, b| a * 31 + u64::from(b));
            hops.iter_mut().for_each(|h| h.start = start);
            self.c.set(hops);
            agent(&self.d, n)
        }

        async fn reply(&mut self, n: &str, id: &str, question: u32, note: bool, t: &str) -> Reply {
            let (c, key) = (self.agent_of(n), self.key());
            let body =
                json!({"question": question, "note": note, "text": t, "sources": [], "items": []});
            idem(&c, &key)
                .post_json(&format!("/api/chats/{id}/reply"), &body)
                .await
        }

        /// A question typed into terminal `c<t>`, the `s`-th text that is typed.
        async fn working(&mut self, t: usize, s: usize, question: &str) -> String {
            let id = self.ask(json!({"text": question})).await;
            self.created(t).await;
            self.row(&format!("c{t}"), A::Idle(""), true);
            self.sent(s).await;
            id
        }
    }

    const SENT: &str = "seq-prefix terminal send\tok.json\t0\n";

    fn write(d: &Daemon, name: &str, v: &Value) {
        std::fs::write(d.fixtures.join(name), v.to_string()).expect("fixture");
    }

    fn code(r: &Reply) -> String {
        let e = r.json();
        let c = &e["detail"]["rule"]["chat"]["code"];
        c.as_str().unwrap_or_default().to_owned()
    }

    /// Setup without a question of the agent, a second request meanwhile, and a repeated setup.
    #[tokio::test(flavor = "current_thread")]
    async fn setup_to_ready_and_again() {
        let mut w = World::new("lane-setup");
        w.until("Orca read", async |w| {
            w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
        let h = w.human();
        let first = idem(&h, "k-first")
            .post_json("/api/help/setup", &json!({}))
            .await;
        assert_eq!(first.status, 202, "{}", text(&first));
        assert_eq!(first.json()["state"], "starting");
        assert_eq!(first.json()["agent"], "claude");
        w.created(1).await;
        w.row("c1", A::Works, true);

        // While it runs: nothing checked, stored or started, whatever agent is sent.
        let setting = ok(&h.get("/api/settings/help-chats").await);
        let second = w.setup(&h, json!({"agent": {"agent": "codex"}})).await;
        assert_eq!(second.status, 202, "{}", text(&second));
        assert_eq!(second.json()["state"], "starting");
        assert_eq!(ok(&h.get("/api/settings/help-chats").await), setting);
        w.settle().await;
        assert_eq!(w.calls("terminal create").len(), 1);

        w.agent("c1", A::Idle(""));
        let v = w.state("ready").await;
        assert_eq!(v["terminal"], Value::Null);
        w.until("closed", async |w| w.closed() == 1).await;
        w.gone("c1");
        let folder = w.d.help_folder.clone().expect("folder");
        for f in ["AGENTS.md", "CLAUDE.md"] {
            let t = std::fs::read_to_string(folder.join(f)).expect(f);
            assert_eq!(t, "TEST INSTRUCTIONS");
        }
        for f in ["pernix.md", "commands.md", "foreman.md", "coordinator.md"] {
            assert!(folder.join("manual").join(f).is_file(), "{f}");
        }
        assert!(!folder.join(".git").exists());
        // Orca knew the folder: shown, not added. It is no project of the board.
        assert!(w.calls("repo add").is_empty());
        let system = ok(&h.get("/api/system").await);
        let repos = system["repos"].as_array().expect("repos");
        assert!(repos.iter().all(|r| r["repo"] != "r-help"), "{repos:?}");
        // The same request once more gets its first answer and starts nothing.
        let repeat = idem(&h, "k-first")
            .post_json("/api/help/setup", &json!({}))
            .await;
        assert_eq!(repeat.json(), first.json());
        // A new one runs again.
        let r = w.setup(&h, json!({})).await;
        assert_eq!(r.json()["state"], "starting");
        w.created(2).await;
    }

    /// The agent asks about the folder; the person closes it. The foreman needs the quote.
    #[tokio::test(flavor = "current_thread")]
    async fn setup_asks_and_is_declined() {
        let mut w = World::new("lane-asks");
        // Orca doesn't know the folder yet.
        let p = w.d.fixtures.join("repo.list.json");
        let mut repos: Value =
            serde_json::from_slice(&std::fs::read(&p).expect("repos")).expect("json");
        repos["repos"].as_array_mut().expect("rows").pop();
        std::fs::write(&p, repos.to_string()).expect("repos");
        w.d.stop();
        w.d.start();
        w.until("Orca read", async |w| {
            w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
        let a = w.agent_of(A);
        assert_actor_not_allowed(&w.setup(&a, json!({})).await, "AG");
        let fm = w.agent_of("00");
        let r = w.setup(&fm, json!({})).await;
        assert_eq!(
            err(&r, 409)["detail"]["rule"],
            "human-word-required",
            "{}",
            text(&r)
        );
        assert!(w.calls("terminal").is_empty());
        let r = w.setup(&fm, json!({"quote": "Set up Help"})).await;
        assert_eq!(r.status, 202, "{}", text(&r));
        w.created(1).await;
        assert_eq!(w.calls("repo add").len(), 1);

        w.row("c1", A::Asks, true);
        let v = w.state("waiting").await;
        assert_eq!(v["terminal"], json!(handle("c1")));
        assert!(
            v["text"].as_str().expect("text").contains("Choose Yes"),
            "{v}"
        );
        // The state and the terminal survive a restart of the service.
        w.d.stop();
        w.d.start();
        w.until("terminal again", async |w| {
            w.help().await["terminal"] == json!(handle("c1"))
        })
        .await;
        assert_eq!(w.help().await["state"], "waiting");
        w.gone("c1");
        let v = w.state("not-set-up").await;
        assert!(
            v["reason"].as_str().expect("reason").contains("closed"),
            "{v}"
        );
        assert_eq!(w.calls("terminal create").len(), 1);
    }

    /// Setup with an agent stores it; a refused one leaves setting, state and Orca as they were.
    #[tokio::test(flavor = "current_thread")]
    async fn setup_with_an_agent_and_refusals() {
        let mut w = World::ready("lane-agent").await;
        let h = w.human();
        let setting = ok(&h.get("/api/settings/help-chats").await);
        let (state, log) = (w.help().await, w.writes());
        for agent in [
            json!({"agent": "codex"}),
            json!({"agent": "opencode"}),
            json!({"agent": "claude", "model": "no-such-model"}),
        ] {
            let r = w.setup(&h, json!({ "agent": agent })).await;
            assert_eq!(err(&r, 409)["kind"], "rule");
            assert_eq!(code(&r), "agent-unusable", "{agent} {}", text(&r));
        }
        w.d.fake.stop();
        w.until("Orca down", async |w| {
            !w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
        let r = w.setup(&h, json!({"agent": {"agent": "claude"}})).await;
        assert_eq!(code(&r), "orca-unreachable", "{}", text(&r));
        assert_eq!(ok(&h.get("/api/settings/help-chats").await), setting);
        assert_eq!((w.help().await, w.writes()), (state, log));
        w.d.fake.resume();
        w.until("Orca up", async |w| {
            w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
        let sent = json!({"agent": "claude", "model": "sonnet-5.5", "effort": "low"});
        let r = w.setup(&h, json!({ "agent": sent })).await;
        assert_eq!(r.status, 202, "{}", text(&r));
        assert_eq!(ok(&h.get("/api/settings/help-chats").await)["entry"], sent);
        w.created(2).await;
        assert!(w.calls("terminal create")[1].contains("--model sonnet-5.5 --effort low"));
    }

    /// Without instructions nothing starts and nothing is stored.
    #[tokio::test(flavor = "current_thread")]
    async fn no_instructions_open_no_terminal() {
        let mut w = World::new("lane-no-text");
        w.d.stop();
        w.d.help_text = None;
        w.d.start();
        w.until("Orca read", async |w| {
            w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
        let h = w.human();
        let r = w.setup(&h, json!({})).await;
        assert_eq!(code(&r), "help-not-ready", "{}", text(&r));
        let help = &r.json()["detail"]["rule"]["chat"]["help"];
        assert_eq!(help["reason"], "Help has no instructions yet.");
        let r = new_chat(&h, "k-q", json!({"text": "Where?"})).await;
        assert_eq!(code(&r), "help-not-ready", "{}", text(&r));
        w.settle().await;
        assert!(w.writes().is_empty());
        assert!(!w.d.data.join("help/setup.json").exists());
        assert!(listed(&h, "").await.is_empty());
    }

    /// From question to answer: one argument, a recorded terminal before the text, the rights of
    /// the agent in it, also after a restart of the service, and what the foreman's reading changes.
    #[tokio::test(flavor = "current_thread")]
    async fn question_to_answer() {
        const TRICKY: &str = "say \"hi\" $(rm -rf /) `id`\nit's line two";
        let mut w = World::ready("lane-answer").await;
        let item = create(&w.human(), "seed", "task", "Rights").await;
        let other = w.ask(json!({})).await;
        let id = w.ask(json!({"text": TRICKY})).await;
        w.created(2).await;
        assert!(
            !w.calls("terminal create")[1].contains("say"),
            "no text in a command"
        );
        // The send is held: its terminal is on disk already, and the question counts as sent.
        std::fs::write(w.bin().join("fake-orca.hold"), "").expect("hold");
        w.row("c2", A::Idle(""), true);
        w.until("held send", async |w| {
            w.bin().join("fake-orca.held").exists()
        })
        .await;
        let file: Value = serde_json::from_str(&w.listed_file()).expect("json");
        assert_eq!(file["terminals"][0]["for"], json!(id));
        assert_eq!(file["terminals"][0]["handle"], json!(handle("c2")));
        assert_eq!(w.turn(&id, 1).await["state"], "working");
        std::fs::remove_file(w.bin().join("fake-orca.held")).expect("release");
        w.agent("c2", A::Works);
        let typed = TRICKY.replace('\n', "\\n");
        let want = format!(
            "terminal send --terminal {} --text Chat {id}, question 1.\\n\\n{typed} --enter --wait-submit 30 --json",
            handle("c2")
        );
        assert_eq!(w.calls("terminal send"), [want]);

        for round in ["running", "after a restart"] {
            let c = w.agent_of("c2");
            let post = json!({"kind": "open-thread", "body": "b", "needsReply": false, "images": [], "cites": []});
            let key = w.key();
            let r = cmd(&c, &item, &key, &post).await;
            assert_eq!(code(&r), "read-only", "{round}: {}", text(&r));
            assert_eq!(
                r.json()["message"],
                "Help can't do this. Only the person can."
            );
            let r = w.reply("c2", &other, 1, true, "n").await;
            assert_eq!(code(&r), "read-only", "{round}: {}", text(&r));
            let r = w.reply("c2", &id, 1, true, "I am looking.").await;
            assert_eq!(r.status, 201, "{round}: {}", text(&r));
            if round == "running" {
                w.d.stop();
                w.d.start();
                w.settle().await;
            }
        }
        // The question is not typed again after the restart.
        assert_eq!(w.calls("terminal send").len(), 1);
        let r = w.reply("c2", &id, 1, false, "In **Settings**.").await;
        assert_eq!(r.status, 201, "{}", text(&r));
        w.agent("c2", A::Idle("bye"));
        w.settle().await;
        let t = w.turn(&id, 1).await;
        assert_eq!(
            (&t["state"], &t["answer"]["taken"]),
            (&json!("answered"), &Value::Null)
        );
        assert_eq!(t["notes"].as_array().expect("notes").len(), 2);

        // The foreman reads: the answer stays new.
        let fm = w.agent_of("00");
        let head = ok(&fm.get(&format!("/api/chats/{id}")).await)["chat"].clone();
        assert_eq!(head["newAnswer"], true);
        assert_eq!(w.chat(&id).await["chat"], head);
        assert_eq!(w.post(&id, "seen", json!({"entry": 1})).await.status, 204);
        assert_eq!(w.chat(&id).await["chat"]["newAnswer"], false);

        // The next question goes into the same terminal, without what it knows.
        assert_eq!(
            w.post(&id, "messages", json!({"text": "And now?"}))
                .await
                .status,
            201
        );
        w.sent(2).await;
        assert_eq!(w.calls("terminal create").len(), 2);
        assert!(!w.calls("terminal send")[1].contains("line two"));
    }

    /// Live events reach the page, not a CLI stream.
    #[tokio::test(flavor = "current_thread")]
    async fn events_of_help_on_the_ui_stream_only() {
        let mut w = World::new("lane-events");
        w.until("Orca read", async |w| {
            w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
        let mut s = Sse::open(&w.d, &w.session, None).await;
        let _ = w.agent_of("00");
        let token = std::fs::read_to_string(w.d.data.join("cli.token")).expect("token");
        let path = w.d.running.as_ref().expect("running").cli.clone();
        let mut cli = tokio::net::UnixStream::connect(path).await.expect("cli");
        let req = format!(
            "GET /api/events?board=set HTTP/1.1\r\nhost: localhost\r\nx-pernix-token: {}\r\n\
             x-pernix-terminal: {} tab-00:leaf-00 wt-00\r\nx-pernix-agent: claude opus-5\r\n\r\n",
            token.trim(),
            handle("00")
        );
        cli.write_all(req.as_bytes()).await.expect("request");
        let h = w.human();
        assert_eq!(w.setup(&h, json!({})).await.status, 202);
        let mut seen = String::new();
        let t0 = Instant::now();
        while !seen.contains("event: help") {
            assert!(t0.elapsed() < Duration::from_secs(10), "{seen}");
            seen.push_str(&s.next(WAIT).await.unwrap_or_default());
        }
        // The thread came later: what the foreman's stream has before it is all it got.
        w.d.clock.advance(1_000);
        let item = create(&h, "seed", "task", "Later").await;
        let post = json!({"kind": "open-thread", "body": "b", "needsReply": true, "images": [], "cites": []});
        ok(&cmd(&h, &item, "k-thread", &post).await);
        let mut got = String::new();
        let mut buf = [0u8; 4096];
        while !got.contains(&item) {
            let read = tokio::time::timeout(Duration::from_secs(5), cli.read(&mut buf)).await;
            let n = read
                .unwrap_or_else(|_| panic!("no thread: {got}"))
                .expect("read");
            assert!(n > 0, "closed: {got}");
            got.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        assert!(
            !got.contains("event: help") && !got.contains("event: chat"),
            "{got}"
        );
    }

    /// No reply: the last message counts, marked; without text there is no answer.
    #[tokio::test(flavor = "current_thread")]
    async fn fallback_to_the_last_message() {
        let long: &'static str = Box::leak("x".repeat(8_000).into_boxed_str());
        let mut w = World::ready("lane-fallback").await;
        let id = w.working(2, 1, "One?").await;
        w.agent("c2", A::Idle("It is there."));
        let t = w.turn_is(&id, 1, "answered").await;
        assert_eq!(t["answer"]["taken"], "last-message");
        assert_eq!(t["answer"]["text"], "It is there.");
        for (n, last, state, taken, reason) in [
            (2, long, "answered", json!("last-message-cut"), Value::Null),
            (3, "", "no-answer", Value::Null, json!("no-text")),
        ] {
            assert_eq!(
                w.post(&id, "messages", json!({"text": "Next?"}))
                    .await
                    .status,
                201
            );
            w.sent(usize::try_from(n).expect("n")).await;
            w.agent("c2", A::Idle(last));
            let t = w.turn_is(&id, n, state).await;
            assert_eq!((&t["answer"]["taken"], &t["reason"]), (&taken, &reason));
        }
    }

    /// The wait for the submit ran out: the text may be typed, so it is never typed again. An
    /// unknown terminal typed nothing: once more.
    #[tokio::test(flavor = "current_thread")]
    async fn only_a_sure_failure_is_typed_again() {
        for (code, sends) in [("timeout", 1), ("terminal_not_found", 2)] {
            let mut w = World::ready(&format!("lane-send-{code}")).await;
            w.sends_fail(code);
            let id = w.working(2, sends, "Once?").await;
            let t = w.turn_is(&id, 1, "no-answer").await;
            assert_eq!(t["reason"], "could-not-start", "{code}");
            w.settle().await;
            assert_eq!(w.calls("terminal send").len(), sends, "{code}");
        }
    }

    /// The agent waits for the person: what for is in the turn and in the head.
    #[tokio::test(flavor = "current_thread")]
    async fn a_wait_shows_in_turn_and_head() {
        let mut w = World::ready("lane-wait").await;
        let id = w.working(2, 1, "Wait?").await;
        w.agent("c2", A::Asks);
        let t = w.turn_is(&id, 1, "waiting-at-computer").await;
        let head = w.chat(&id).await["chat"].clone();
        for v in [&t, &head] {
            assert_eq!(v["wait"], "trust", "{v}");
            assert_eq!(v["terminal"], json!(handle("c2")), "{v}");
        }
        w.agent("c2", A::Works);
        let t = w.turn_is(&id, 1, "working").await;
        assert_eq!((&t["wait"], &t["terminal"]), (&Value::Null, &Value::Null));
        // A deleted chat leaves no terminal.
        assert_eq!(w.post(&id, "archive", json!({})).await.status, 200);
        let h = w.human();
        let r = idem(&h, "k-del")
            .send("DELETE", &format!("/api/chats/{id}"), Bytes::new())
            .await;
        assert_eq!(r.status, 204, "{}", text(&r));
        w.until("terminal closed", async |w| w.closed() == 2).await;
    }

    /// Orca restarts and gives a new handle: the answer still arrives.
    #[tokio::test(flavor = "current_thread")]
    async fn answer_after_a_new_handle() {
        let mut w = World::ready("lane-handle").await;
        let id = w.working(2, 1, "Still there?").await;
        w.agent("c2", A::Works);
        w.settle().await;
        let row = w.rows.iter_mut().find(|r| r.n == "c2").expect("row");
        row.handle = handle("f2");
        w.list();
        w.until("new handle", async |w| {
            w.listed_file().contains(&handle("f2"))
        })
        .await;
        let r = w.reply("c2", &id, 1, false, "Yes.").await;
        assert_eq!(r.status, 201, "{}", text(&r));
        assert_eq!(w.turn(&id, 1).await["state"], "answered");
    }

    /// The Mac restarted: a question that was sent has no answer, one that was not is sent once.
    #[tokio::test(flavor = "current_thread")]
    async fn another_boot() {
        let mut w = World::ready("lane-boot").await;
        let sent = w.working(2, 1, "Sent?").await;
        let open = w.ask(json!({"text": "Not sent?"})).await;
        w.created(3).await;
        w.d.stop();
        for p in [
            w.d.data.join("help/terminals.json"),
            w.d.data.join(format!("chats/{sent}/000001.json")),
        ] {
            let mut v: Value =
                serde_json::from_slice(&std::fs::read(&p).expect("file")).expect("json");
            if v["sent"].is_object() {
                v["sent"]["boot"] = json!("before");
            } else {
                v["boot"] = json!("before");
                for t in v["terminals"].as_array_mut().expect("terminals") {
                    t["boot"] = json!("before");
                }
            }
            std::fs::write(&p, v.to_string()).expect("file");
        }
        w.gone("c2");
        w.d.start();
        let t = w.turn_is(&sent, 1, "no-answer").await;
        assert_eq!(t["reason"], "computer-restarted");
        w.created(4).await;
        w.row("c4", A::Idle(""), true);
        w.sent(2).await;
        assert_eq!(w.turn(&open, 1).await["state"], "working");
    }

    /// Signed out: nothing starts and the reason is named. Another agent answers the same question.
    #[tokio::test(flavor = "current_thread")]
    async fn another_agent_after_signed_out() {
        let fake = |spec: &'static Spec, auth: &str| Agent {
            spec,
            exe: support::fake_claude_exe(),
            env: vec![("FAKE_CLAUDE_AUTH".into(), auth.into())],
        };
        let mut w = World::ready("lane-signed-out").await;
        support::serve_catalog(
            &w.d.fixtures,
            &["claude", "antigravity"],
            &[("opus-5.5", &["low"])],
        );
        w.d.stop();
        w.d.start();
        let (done, _) = std::sync::mpsc::channel();
        w.d.running
            .as_ref()
            .expect("running")
            .assist_hook(pernix_api::assist::Hook {
                agents: vec![fake(&CLAUDE, "false")],
                limit: None,
                done,
            });
        w.until("both agents", async |w| {
            let v = ok(&w.human().get("/api/help/agents").await);
            let rows = v.as_array().expect("rows");
            let is = |n: &str, usable: bool| {
                rows.iter()
                    .any(|a| a["agent"] == n && a["usable"] == usable)
            };
            is("claude", false) && is("antigravity", true)
        })
        .await;
        let id = w.ask(json!({"text": "Who?"})).await;
        let t = w.turn_is(&id, 1, "no-answer").await;
        assert_eq!(t["reason"], "not-signed-in");
        assert_eq!(w.calls("terminal create").len(), 1, "only the one of setup");
        ok_head(&put_agent(&w.human(), &id, "antigravity", "k-agy").await);
        let r = w.post(&id, "again", json!({"question": 1})).await;
        assert_eq!(r.status, 201, "{}", text(&r));
        let n = r.json()["n"].as_u64().expect("n");
        w.created(2).await;
        assert!(w.calls("terminal create")[1].contains("--command agy "));
        w.row("c2", A::Idle(""), true);
        w.sent(1).await;
        let r = w
            .reply("c2", &id, u32::try_from(n).expect("n"), false, "Me.")
            .await;
        assert_eq!(r.status, 201, "{}", text(&r));
        let t = w.turn(&id, n).await;
        assert_eq!(t["answer"]["agent"]["agent"], "antigravity");
    }

    /// Help chats are no items: neither the item limit nor "Pause agents" holds them back.
    #[tokio::test(flavor = "current_thread")]
    async fn limit_and_pause_do_not_hold_help() {
        let mut w = World::ready("lane-limit").await;
        let h = w.human();
        let item = create(&h, "seed", "task", "Full").await;
        let body = Bytes::from(json!({"inProgressLimit": 1}).to_string());
        ok(&h.send("PUT", "/api/limit", body).await);
        for (k, body) in [
            (
                "k1",
                json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
            ),
            ("k2", mv("planned")),
            (
                "k3",
                json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
                    "dispatch": "ctx_00000000000a", "task": "task_00000000000a",
                    "worktree": "/wt/a1", "actor": actor(A)}}}),
            ),
        ] {
            ok(&cmd(&h, &item, k, &body).await);
        }
        let before = ok(&h.get("/api/limit").await);
        assert_eq!(before, json!({"count": 1, "limit": 1}));
        w.working(2, 1, "Over the limit?").await;
        w.working(3, 2, "One more?").await;
        assert_eq!(ok(&h.get("/api/limit").await), before);
        let r = h
            .post_json(
                "/api/pauses",
                &json!({"projects": ["proj"], "reason": "test"}),
            )
            .await;
        assert_eq!(r.status, 200, "{}", text(&r));
        w.working(4, 3, "While paused?").await;
    }

    /// The list is damaged: until Orca was read every agent in the help folder counts as Help,
    /// from the first request on, also over another restart. Then it is recorded and stays open.
    #[tokio::test(flavor = "current_thread")]
    async fn damaged_list() {
        let mut w = World::ready("lane-damaged").await;
        let item = create(&w.human(), "seed", "task", "Rights").await;
        w.working(2, 1, "Lost?").await;
        w.d.stop();
        std::fs::write(w.d.data.join("help/terminals.json"), "{").expect("damage");
        // Orca doesn't answer: nobody knows which terminals are in the help folder.
        w.d.fake.stop();
        let post = json!({"kind": "open-thread", "body": "b", "needsReply": false, "images": [], "cites": []});
        for round in 1..=2 {
            w.d.start();
            let c = w.agent_of("c2");
            let key = w.key();
            let r = cmd(&c, &item, &key, &post).await;
            assert_eq!(r.status, 403, "start {round}: {}", text(&r));
            w.d.stop();
        }
        w.d.fake.resume();
        w.d.start();
        w.until("recorded", async |w| {
            let f = w.listed_file();
            f.contains("unknown") && f.contains(&handle("c2"))
        })
        .await;
        for round in 1..=2 {
            let c = w.agent_of("c2");
            let key = w.key();
            let r = cmd(&c, &item, &key, &post).await;
            assert_eq!(code(&r), "read-only", "recorded {round}: {}", text(&r));
            w.d.stop();
            w.d.start();
            w.settle().await;
        }
        assert_eq!(w.closed(), 1, "only the one of setup");
        // An agent elsewhere has its rights.
        let a = w.agent_of(A);
        let key = w.key();
        ok(&cmd(&a, &item, &key, &post).await);
    }

    /// The agent of a damaged list shows only in the second read: it is recorded then.
    #[tokio::test(flavor = "current_thread")]
    async fn damaged_list_takes_a_second_read() {
        let mut w = World::ready("lane-damaged-late").await;
        w.row("c2", A::Shell, true);
        w.row("c3", A::Shell, true);
        w.d.stop();
        std::fs::write(w.d.data.join("help/terminals.json"), "{").expect("damage");
        w.d.start();
        // The clock stands: however often Orca is read, it is one time.
        w.look(0).await;
        assert!(!w.listed_file().contains("unknown"), "{}", w.listed_file());
        w.agent("c2", A::Idle(""));
        w.look(2_100).await;
        let file = w.listed_file();
        assert!(
            file.contains("unknown") && file.contains(&handle("c2")),
            "{file}"
        );
        assert!(
            !file.contains(&handle("c3")),
            "a shell is the person's: {file}"
        );
        assert!(!file.contains("damaged"), "{file}");
    }

    /// A link at the help folder or in it is refused, and nothing is written through it.
    #[tokio::test(flavor = "current_thread")]
    async fn links_are_refused() {
        use std::os::unix::fs::symlink;
        for (i, at) in ["AGENTS.md", "manual", "manual/foreman.md", ""]
            .into_iter()
            .enumerate()
        {
            let mut w = World::new(&format!("lane-link-{i}"));
            let folder = w.d.help_folder.clone().expect("folder");
            let out = folder.with_file_name("outside");
            std::fs::create_dir_all(&out).expect("outside");
            std::fs::write(out.join("mine.md"), "MINE").expect("mine");
            let link = if at.is_empty() {
                folder
            } else {
                folder.join(at)
            };
            std::fs::create_dir_all(link.parent().expect("parent")).expect("dir");
            let to = if at.ends_with(".md") {
                out.join("mine.md")
            } else {
                out.clone()
            };
            symlink(to, &link).expect("link");
            assert_eq!(
                w.refused_setup().await,
                "The folder of Help can't be made.",
                "{at}"
            );
            let names: Vec<_> = std::fs::read_dir(&out)
                .expect("dir")
                .map(|e| e.expect("entry").file_name())
                .collect();
            assert_eq!(names, ["mine.md"], "{at}");
            assert_eq!(
                std::fs::read_to_string(out.join("mine.md")).expect("mine"),
                "MINE",
                "{at}"
            );
        }
    }

    /// A start looks at the folder again: a link or a git repository there ends it for sure.
    #[tokio::test(flavor = "current_thread")]
    async fn a_start_refuses_links_and_git() {
        for git in [false, true] {
            let mut w = World::ready(&format!("lane-start-{git}")).await;
            let folder = w.d.help_folder.clone().expect("folder");
            let mine = folder.with_file_name("mine.md");
            if git {
                std::fs::create_dir(folder.join(".git")).expect("git");
            } else {
                std::fs::write(&mine, "MINE").expect("mine");
                std::fs::remove_file(folder.join("CLAUDE.md")).expect("file");
                std::os::unix::fs::symlink(&mine, folder.join("CLAUDE.md")).expect("link");
            }
            let id = w.ask(json!({"text": "Start?"})).await;
            let t = w.turn_is(&id, 1, "no-answer").await;
            assert_eq!(t["reason"], "could-not-start", "git={git}");
            assert_eq!(w.calls("terminal create").len(), 1, "only the one of setup");
            if !git {
                assert_eq!(std::fs::read_to_string(&mine).expect("mine"), "MINE");
            }
        }
    }

    /// The folder's parent is a link, as `/tmp` on a Mac. Into a repository: refused. Else allowed,
    /// and known under the path Orca lists, also after a damaged list.
    #[tokio::test(flavor = "current_thread")]
    async fn a_folder_behind_a_link() {
        for git in [true, false] {
            let mut w = World::new(&format!("lane-behind-{git}"));
            let root = w.d.scratch.root.canonicalize().expect("root");
            let (real, link) = (root.join("real/sub"), root.join("link"));
            std::fs::create_dir_all(&real).expect("real");
            if git {
                std::fs::create_dir(root.join("real/.git")).expect("git");
            }
            std::os::unix::fs::symlink(&real, &link).expect("link");
            w.move_folder(link.join("help"), real.join("help"));
            if git {
                assert_eq!(
                    w.refused_setup().await,
                    "The folder of Help lies in a git repository."
                );
                assert!(!real.join("help").exists());
                continue;
            }
            w.finish_setup().await;
            assert!(w.calls("repo add").is_empty(), "Orca has it");
            let system = ok(&w.human().get("/api/system").await);
            let repos = system["repos"].as_array().expect("repos");
            assert!(repos.iter().all(|r| r["repo"] != "r-help"), "{repos:?}");
            let item = create(&w.human(), "seed", "task", "Rights").await;
            w.row("c2", A::Idle(""), true);
            w.d.stop();
            std::fs::write(w.d.data.join("help/terminals.json"), "{").expect("damage");
            w.d.start();
            let post = json!({"kind": "open-thread", "body": "b", "needsReply": false, "images": [], "cites": []});
            for round in ["first read", "recorded"] {
                w.look(if round == "recorded" { 2_100 } else { 0 }).await;
                let (c, key) = (w.agent_of("c2"), w.key());
                let r = cmd(&c, &item, &key, &post).await;
                assert_eq!(code(&r), "read-only", "{round}: {}", text(&r));
            }
            assert!(w.listed_file().contains("unknown"));
        }
    }

    /// A key keeps its first answer, also one sent while a setup ran, and also without Orca.
    #[tokio::test(flavor = "current_thread")]
    async fn a_repeated_setup_key() {
        let mut w = World::new("lane-keys");
        w.orca_up().await;
        let h = w.human();
        let post =
            async |key: &str, body: Value| idem(&h, key).post_json("/api/help/setup", &body).await;
        assert_eq!(post("k-1", json!({})).await.status, 202);
        w.created(1).await;
        w.row("c1", A::Works, true);
        let second = post("k-2", json!({})).await;
        assert_eq!(second.status, 202, "{}", text(&second));
        w.agent("c1", A::Idle(""));
        w.state("ready").await;
        w.until("closed", async |w| w.closed() == 1).await;
        w.gone("c1");
        for down in [false, true] {
            if down {
                w.d.fake.stop();
                w.until("Orca down", async |w| {
                    !w.d.running.as_ref().expect("running").orca_up()
                })
                .await;
            }
            for key in ["k-1", "k-2"] {
                let r = post(key, json!({})).await;
                assert_eq!(r.status, 202, "{key} down={down}: {}", text(&r));
                assert_eq!(r.json(), second.json(), "{key} down={down}");
                let r = post(key, json!({"agent": {"agent": "claude"}})).await;
                assert_eq!(
                    err(&r, 409)["detail"]["rule"],
                    "idempotency-conflict",
                    "{}",
                    text(&r)
                );
            }
            if !down {
                w.settle().await;
            }
        }
        assert_eq!(w.help().await["state"], "ready");
        assert_eq!(w.calls("terminal create").len(), 1);
    }

    /// The state can't be written: 503, nothing starts, and the key is free again.
    #[tokio::test(flavor = "current_thread")]
    async fn a_setup_that_can_not_be_stored() {
        let w = World::new("lane-503");
        w.orca_up().await;
        let block = w.d.data.join("help/setup.json");
        std::fs::create_dir_all(block.join("x")).expect("block");
        let h = w.human();
        let r = idem(&h, "k-1")
            .post_json("/api/help/setup", &json!({}))
            .await;
        assert_eq!(r.status, 503, "{}", text(&r));
        w.settle().await;
        assert!(w.writes().is_empty());
        assert_eq!(w.help().await["state"], "not-set-up");
        std::fs::remove_dir_all(&block).expect("unblock");
        let r = idem(&h, "k-1")
            .post_json("/api/help/setup", &json!({}))
            .await;
        assert_eq!(r.status, 202, "{}", text(&r));
    }

    /// Two setups at the same moment: one runs, and its agent is the one stored.
    #[tokio::test(flavor = "current_thread")]
    async fn two_setups_at_once() {
        let mut w = World::new("lane-two");
        w.orca_up().await;
        let h = w.human();
        let body = |model: &str| json!({"agent": {"agent": "claude", "model": model}});
        let (one, two) = (body("sonnet-5.5"), body("opus-5.5"));
        let (a, b) = (idem(&h, "k-1"), idem(&h, "k-2"));
        let (a, b) = tokio::join!(
            a.post_json("/api/help/setup", &one),
            b.post_json("/api/help/setup", &two)
        );
        for r in [a, b] {
            assert_eq!(r.status, 202, "{}", text(&r));
            assert_eq!(r.json()["state"], "starting");
        }
        // The later one stored nothing.
        let setting = ok(&h.get("/api/settings/help-chats").await);
        let history = setting["history"].as_array().expect("history");
        assert_eq!(history.len(), 1, "{setting}");
        w.created(1).await;
        w.row("c1", A::Works, true);
        w.settle().await;
        assert_eq!(w.calls("terminal create").len(), 1);
    }

    /// Stop while the agent works: Escape. It ends: the terminal stays. It goes on: closed.
    #[tokio::test(flavor = "current_thread")]
    async fn stop_while_the_agent_works() {
        let mut w = World::ready("lane-stop").await;
        let id = w.working(2, 1, "Long?").await;
        w.agent("c2", A::Works);
        w.settle().await;
        w.stop(&id, 1).await;
        w.sent(2).await;
        assert!(w.calls("terminal send")[1].contains('\u{1b}'));
        w.agent("c2", A::Idle(""));
        w.settle().await;
        assert_eq!(w.closed(), 1, "only the one of setup");
        let r = w.post(&id, "messages", json!({"text": "Longer?"})).await;
        assert_eq!(r.status, 201, "{}", text(&r));
        w.sent(3).await;
        w.agent("c2", A::Works);
        w.settle().await;
        w.stop(&id, 2).await;
        w.until("closed", async |w| w.closed() == 2).await;
        assert_eq!(w.turn(&id, 2).await["state"], "stopped");
    }

    /// Stop while the question is typed: closed at once, and it is not typed again.
    #[tokio::test(flavor = "current_thread")]
    async fn stop_while_the_question_is_typed() {
        let mut w = World::ready("lane-stop-typing").await;
        let id = w.ask(json!({"text": "Held?"})).await;
        w.created(2).await;
        std::fs::write(w.bin().join("fake-orca.hold"), "").expect("hold");
        w.row("c2", A::Idle(""), true);
        let held = w.bin().join("fake-orca.held");
        w.until("held send", async |_| held.exists()).await;
        w.stop(&id, 1).await;
        w.until("closed", async |w| w.closed() == 2).await;
        assert!(held.exists(), "closed during the send");
        std::fs::remove_file(&held).expect("release");
        w.gone("c2");
        w.settle().await;
        assert_eq!(w.turn(&id, 1).await["state"], "stopped");
        assert_eq!(w.calls("terminal send").len(), 1);
    }

    /// A deleted chat takes its open terminal with it. Archived only, it keeps it.
    #[tokio::test(flavor = "current_thread")]
    async fn delete_with_an_open_terminal() {
        let mut w = World::ready("lane-delete").await;
        let id = w.working(2, 1, "Delete me").await;
        w.agent("c2", A::Idle("Done."));
        w.turn_is(&id, 1, "answered").await;
        assert_eq!(w.post(&id, "archive", json!({})).await.status, 200);
        w.settle().await;
        assert_eq!(w.closed(), 1, "only the one of setup");
        let (h, key) = (w.human(), w.key());
        let r = idem(&h, &key)
            .send("DELETE", &format!("/api/chats/{id}"), Bytes::new())
            .await;
        assert_eq!(r.status, 204, "{}", text(&r));
        w.until("closed", async |w| w.closed() == 2).await;
        w.gone("c2");
        w.settle().await;
        assert!(!w.listed_file().contains(&handle("c2")));
        assert_eq!(h.get(&format!("/api/chats/{id}")).await.status, 404);
    }

    /// A terminal opened after the last read of Orca is not dropped by a request that folds that
    /// read: Help stays Help.
    #[tokio::test(flavor = "current_thread")]
    async fn a_new_terminal_outlives_an_older_view() {
        let mut w = World::ready("lane-young").await;
        w.ask(json!({"text": "New?"})).await;
        w.created(2).await;
        let c = w.agent_of("c2");
        for _ in 0..3 {
            let me = ok(&c.get("/api/help/me").await);
            assert_eq!(me, json!({"help": true, "worker": false}));
        }
        assert!(w.listed_file().contains(&handle("c2")));
    }
}
