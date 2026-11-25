//! Thread titles over HTTP (api-gaps-2 R1): stored in the open line (F4), served on
//! `ThreadView.title`, refused with 422 when malformed or on a reply; refusals change nothing.

mod support;

use std::path::Path;

use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

fn open(title: Option<&str>) -> Value {
    let mut v =
        json!({"kind": "open-thread", "body": "q", "needsReply": false, "images": [], "cites": []});
    if let Some(t) = title {
        v["title"] = json!(t);
    }
    v
}

/// Every file under `dir` with its bytes, sorted by path.
fn bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("read dir") {
            let p = e.expect("entry").path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.display().to_string(), std::fs::read(&p).expect("read")));
            }
        }
    }
    out.sort();
    out
}

fn thread_file(main: &Path, id: &str, th: &str) -> String {
    let p = find_dir(main, id)
        .expect("item dir")
        .join(format!("threads/{th}.jsonl"));
    std::fs::read_to_string(p).expect("thread file")
}

fn start(name: &str) -> (Daemon, std::path::PathBuf, String) {
    let mut d = Daemon::new(name);
    let main = one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    (d, main, session)
}

/// R1.1: trimmed title in the open line and on `ThreadView.title`.
#[tokio::test(flavor = "current_thread")]
async fn open_thread_title_stored_and_served() {
    let (mut d, main, session) = start("th-title");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let v = ok(&cmd(&h, &id, "o1", &open(Some("  Retry budget for flaky CI "))).await);
    let t = &v["itemView"]["threads"][0];
    assert_eq!(t["title"], "Retry budget for flaky CI", "{v}");
    let th = t["id"].as_str().expect("thread id");
    assert_eq!(
        item(&h, &id).await["threads"][0]["title"],
        "Retry budget for flaky CI"
    );
    let first = thread_file(&main, &id, th);
    let first = first.lines().next().expect("open line");
    assert!(
        first.starts_with(r#"{"t":"open","by":"human","at":""#)
            && first.ends_with(r#"","title":"Retry budget for flaky CI"}"#),
        "{first}"
    );
    d.stop();
}

/// R1.2: empty, blank, over 120 chars, control char -> 422; item bytes and history unchanged.
#[tokio::test(flavor = "current_thread")]
async fn open_thread_bad_title_is_422_and_changes_nothing() {
    let (mut d, main, session) = start("th-bad");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let dir = find_dir(&main, &id).expect("item dir");
    let before = (bytes(&dir), item(&h, &id).await["history"].clone());
    let long = "x".repeat(121);
    for (i, bad) in ["", "   ", long.as_str(), "a\u{7}b"]
        .into_iter()
        .enumerate()
    {
        let e = err(&cmd(&h, &id, &format!("b{i}"), &open(Some(bad))).await, 422);
        assert_eq!(e["kind"], "rule", "{bad:?}: {e}");
        assert!(e.to_string().contains("title"), "{bad:?}: {e}");
        assert_eq!(
            (bytes(&dir), item(&h, &id).await["history"].clone()),
            before,
            "{bad:?}"
        );
    }
    d.stop();
}

/// R1.3: no title -> `null` on the view, no `title` key in the open line.
#[tokio::test(flavor = "current_thread")]
async fn open_thread_without_title_is_null() {
    let (mut d, main, session) = start("th-null");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let v = ok(&cmd(&h, &id, "o1", &open(None)).await);
    let t = &v["itemView"]["threads"][0];
    assert_eq!(t.get("title"), Some(&Value::Null), "{v}");
    let th = t["id"].as_str().expect("thread id");
    let file = thread_file(&main, &id, th);
    let first = file.lines().next().expect("open line");
    assert!(!first.contains("title"), "{first}");
    assert!(first.ends_with(r#"Z"}"#), "{first}");
    d.stop();
}

/// R1.5: a reply carrying a title is refused 422; nothing changes.
#[tokio::test(flavor = "current_thread")]
async fn reply_with_title_is_422() {
    let (mut d, main, session) = start("th-reply");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let v = ok(&cmd(&h, &id, "o1", &open(None)).await);
    let th = v["itemView"]["threads"][0]["id"]
        .as_str()
        .expect("thread id")
        .to_owned();
    let dir = find_dir(&main, &id).expect("item dir");
    let before = (bytes(&dir), item(&h, &id).await["history"].clone());
    let post = json!({"body": "a", "needsReply": false, "images": [], "cites": [], "title": "x"});
    let r = cmd(
        &h,
        &id,
        "r1",
        &json!({"kind": "reply", "thread": th, "post": post}),
    )
    .await;
    let e = err(&r, 422);
    assert_eq!(e["kind"], "rule", "{e}");
    assert!(e.to_string().contains("title"), "{e}");
    assert_eq!(
        (bytes(&dir), item(&h, &id).await["history"].clone()),
        before
    );
    d.stop();
}

// R2 read marks over HTTP (design DS4-DS7).

const A: &str = "a1";

/// Human on the UI listener and on the CLI listener (outside peer, no claim); agent `A`.
fn start_reads(name: &str) -> (Daemon, std::path::PathBuf, String) {
    let mut d = Daemon::new(name);
    d.procs = Some(support::outside_peer());
    let main = one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    (d, main, session)
}

/// Item with a thread opened by agent `A` and `replies` more agent posts: (item, thread, post ids).
async fn agent_thread(
    d: &Daemon,
    h: &support::Client,
    key: &str,
    replies: usize,
) -> (String, String, Vec<String>) {
    let id = create(h, key, "one-off", "T").await;
    // Past the read baseline (daemon start on a frozen clock).
    d.clock.advance(1_000);
    let a = agent(d, A);
    let v = ok(&cmd(&a, &id, "o1", &open(None)).await);
    let th = v["itemView"]["threads"][0]["id"]
        .as_str()
        .expect("thread")
        .to_owned();
    for i in 0..replies {
        let post = json!({"body": "a", "needsReply": false, "images": [], "cites": []});
        let body = json!({"kind": "reply", "thread": th, "post": post});
        ok(&cmd(&a, &id, &format!("r{i}"), &body).await);
    }
    let v = item(h, &id).await;
    let posts = v["threads"][0]["posts"]
        .as_array()
        .expect("posts")
        .iter()
        .map(|p| p["id"].as_str().expect("post id").to_owned())
        .collect();
    (id, th, posts)
}

async fn read(c: &support::Client, id: &str, th: &str, body: &Value) -> support::Reply {
    c.post_json(&format!("/api/items/{id}/threads/{th}/read"), body)
        .await
}

fn unread_of(v: &Value) -> (Value, Vec<Value>) {
    let t = &v["threads"][0];
    let posts = t["posts"].as_array().expect("posts");
    (
        t["unread"].clone(),
        posts.iter().map(|p| p["unread"].clone()).collect(),
    )
}

fn reads_file(d: &Daemon) -> Vec<u8> {
    std::fs::read(d.data.join("reads.json")).expect("reads.json")
}

/// R2.4: no `upTo` -> newest post, `unread` false; on the UI and the CLI listener.
#[tokio::test(flavor = "current_thread")]
async fn mark_read_without_up_to_moves_to_newest() {
    let (mut d, _main, session) = start_reads("rd-newest");
    for (n, c) in [("ui", human(&d, &session)), ("cli", d.cli())] {
        let (id, th, posts) = agent_thread(&d, &c, n, 2).await;
        assert_eq!(unread_of(&item(&c, &id).await).0, true, "{n}");
        let m = ok(&read(&c, &id, &th, &json!({})).await);
        assert_eq!(
            m,
            json!({"item": id, "thread": th, "upTo": posts[2]}),
            "{n}"
        );
        assert_eq!(
            unread_of(&item(&c, &id).await),
            (Value::Bool(false), vec![Value::Bool(false); 3]),
            "{n}"
        );
    }
    d.stop();
}

/// R2.5: marks are in the data dir and hold across a restart.
#[tokio::test(flavor = "current_thread")]
async fn marks_survive_restart() {
    let (mut d, _main, session) = start_reads("rd-restart");
    let h = human(&d, &session);
    let (id, th, posts) = agent_thread(&d, &h, "c1", 2).await;
    let up = ok(&read(&h, &id, &th, &json!({"upTo": posts[1]})).await);
    assert_eq!(up["upTo"], posts[1].as_str());
    let before = unread_of(&item(&h, &id).await);
    assert_eq!(before.1, [false, false, true]);
    d.stop();
    d.start();
    let c = d.cli();
    assert_eq!(unread_of(&item(&c, &id).await), before);
    d.stop();
}

/// Reads whatever the stream sends within `wait`.
#[cfg(unix)]
async fn read_for(s: &mut tokio::net::UnixStream, wait: std::time::Duration) -> String {
    use tokio::io::AsyncReadExt as _;
    let mut out = Vec::new();
    let mut b = [0u8; 4096];
    while let Ok(Ok(n)) = tokio::time::timeout(wait, s.read(&mut b)).await {
        if n == 0 {
            break;
        }
        out.extend_from_slice(&b[..n]);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// R2.7: no history event, no `/api/events` frame, no hit on an armed watch key; a human post
/// afterwards still reaches both (the streams are live).
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn mark_read_emits_no_event_or_watch_hit() {
    use tokio::io::AsyncWriteExt as _;
    let (mut d, _main, session) = start_reads("rd-noevent");
    let h = human(&d, &session);
    let (id, th, _) = agent_thread(&d, &h, "c1", 1).await;
    let history = item(&h, &id).await["history"]
        .as_array()
        .expect("history")
        .len();
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    let path = d.running.as_ref().expect("up").cli.clone();
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("cli.token");
    let mut w = tokio::net::UnixStream::connect(&path)
        .await
        .expect("connect cli");
    let req = format!(
        "GET /api/events?item={id} HTTP/1.1\r\nhost: localhost\r\nx-pernix-token: {}\r\nx-pernix-terminal: {} tab-{A}:leaf-{A} wt-{A}\r\nx-pernix-agent: claude opus-5\r\n\r\n",
        token.trim(),
        handle(A),
    );
    w.write_all(req.as_bytes()).await.expect("request");
    let hello = read_for(&mut w, SHORT).await;
    assert!(
        hello.starts_with("HTTP/1.1 200") && hello.contains("event: hello"),
        "{hello}"
    );

    ok(&read(&h, &id, &th, &json!({})).await);
    assert_eq!(
        item(&h, &id).await["history"]
            .as_array()
            .expect("history")
            .len(),
        history
    );
    assert_eq!(sse.drain(SHORT).await, []);
    let quiet = read_for(&mut w, SHORT).await;
    assert!(!quiet.contains("data:"), "{quiet}");

    let post = json!({"body": "a", "needsReply": false, "images": [], "cites": []});
    ok(&cmd(
        &h,
        &id,
        "h1",
        &json!({"kind": "reply", "thread": th, "post": post}),
    )
    .await);
    assert!(!sse.drain(SHORT).await.is_empty(), "SSE live");
    let hit = read_for(&mut w, SHORT).await;
    assert!(hit.contains("data:"), "watch live: {hit}");
    d.stop();
}

/// R2.8: mark-read changes no file under the repo, no `git status` line and no `pernix` ref.
#[tokio::test(flavor = "current_thread")]
async fn mark_read_touches_no_repo_file_or_commit() {
    let (mut d, main, session) = start_reads("rd-norepo");
    let h = human(&d, &session);
    let (id, th, posts) = agent_thread(&d, &h, "c1", 1).await;
    // Frozen clock: pending commits never come due, so any change here is the mark-read's.
    let data = find_dir(&main, &id).expect("item dir");
    let tree = data
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == ".pernix"))
        .unwrap_or(&main)
        .to_path_buf();
    let state = |d: &Daemon| {
        let status = d.scratch.ok(&main, &["status", "--porcelain"]);
        let r = d
            .scratch
            .git(&main, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
        (
            bytes(&tree),
            status,
            String::from_utf8_lossy(&r.stdout).into_owned(),
        )
    };
    let before = state(&d);
    assert!(before.1.is_empty(), "{}", before.1);
    ok(&read(&h, &id, &th, &json!({"upTo": posts[0]})).await);
    ok(&read(&h, &id, &th, &json!({})).await);
    assert_eq!(state(&d), before);
    d.stop();
}

/// R2.12: unknown item or thread -> 404 `not-found`; marks unchanged.
#[tokio::test(flavor = "current_thread")]
async fn mark_read_unknown_item_or_thread_404() {
    let (mut d, _main, session) = start_reads("rd-404");
    let h = human(&d, &session);
    let (id, th, _) = agent_thread(&d, &h, "c1", 0).await;
    let file = reads_file(&d);
    for (i, t) in [
        ("it_0000000000", th.as_str()),
        (id.as_str(), "th_0000000000"),
    ] {
        let e = err(&read(&h, i, t, &json!({})).await, 404);
        assert_eq!(e["kind"], "not-found", "{e}");
    }
    assert_eq!(reads_file(&d), file);
    assert_eq!(unread_of(&item(&h, &id).await).0, true);
    d.stop();
}

/// R2.16: `upTo` naming a post outside the thread -> 400 `bad-request` `upTo`; marks unchanged.
#[tokio::test(flavor = "current_thread")]
async fn mark_read_up_to_unknown_post_400() {
    let (mut d, _main, session) = start_reads("rd-400");
    let h = human(&d, &session);
    let (id, th, _) = agent_thread(&d, &h, "c1", 1).await;
    let file = reads_file(&d);
    let e = err(
        &read(&h, &id, &th, &json!({"upTo": "po_0000000000"})).await,
        400,
    );
    assert_eq!(
        e["detail"],
        json!({"bad-request": {"field": "upTo"}}),
        "{e}"
    );
    assert_eq!(reads_file(&d), file);
    assert_eq!(unread_of(&item(&h, &id).await).1, [true, true]);
    d.stop();
}
