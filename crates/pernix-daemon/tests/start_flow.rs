//! Start route `POST /api/items/{id}/start` (assignee-start C8): record moves the item, the
//! lease is freed by the record and does not survive a daemon restart, liveness on the view.

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon};

const FM: &str = "00";
const WORKER: &str = "01";

/// Foreman `00` (root run coordinator), worker terminal `01` in Orca worktree `r1::/wt/one`.
fn start_world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    one_repo(&d, "alice", &[FM, WORKER]);
    let path = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for row in t["terminals"].as_array_mut().unwrap() {
        if row["handle"] == handle(WORKER).as_str() {
            row["worktreeId"] = json!("r1::/wt/one");
        }
    }
    std::fs::write(&path, t.to_string()).unwrap();
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle(FM));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .unwrap();
    let session = seed_session(&d);
    d.start();
    (d, session)
}

/// Planned one-off with a matrix agent and model.
async fn planned(h: &Client, title: &str) -> String {
    let id = create(h, &format!("c-{title}"), "one-off", title).await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(h, &id, &format!("am-{title}"), &am).await);
    ok(&cmd(h, &id, &format!("pl-{title}"), &mv("planned")).await);
    id
}

async fn start(c: &Client, id: &str, body: &Value) -> support::Reply {
    c.post_json(&format!("/api/items/{id}/start"), body).await
}

fn check() -> Value {
    json!({"key": "start-check", "capacityOverride": null, "phase": "check"})
}

fn record(lease: Option<&str>) -> Value {
    json!({"key": "start-ctx_000000000001", "capacityOverride": null, "phase": "record",
        "lease": lease, "receipt": {"dispatch": "ctx_000000000001", "task": "task_000000000001",
        "terminal": handle(WORKER), "state": "ready"}})
}

/// Check phase: the plan, whose lease token the record carries.
async fn plan(c: &Client, id: &str) -> String {
    let r = start(c, id, &check()).await;
    let v = ok(&r);
    v["lease"].as_str().expect("lease").to_owned()
}

/// R4.7: the record phase moves the item and adds one assignment record.
#[tokio::test(flavor = "current_thread")]
async fn start_moves_item_and_records_assignment() {
    let (d, session) = start_world("start-flow-record");
    let h = human(&d, &session);
    let fm = agent(&d, FM);
    let id = planned(&h, "Rec").await;
    let lease = plan(&fm, &id).await;
    let v = ok(&start(&fm, &id, &record(Some(&lease))).await);
    assert_eq!(v["replayed"], false);
    let it = item(&h, &id).await;
    assert_eq!(it["status"], "in-progress");
    let a = it["assignments"].as_array().unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0]["dispatch"], "ctx_000000000001");
    assert_eq!(a[0]["worktree"], "/wt/one");
    assert_eq!(a[0]["actor"]["agent"]["handle"], handle(WORKER));
    assert_eq!(a[0]["actor"]["agent"]["model"], "opus-5.5");
    // Auto-watched: a human edit on the item reaches the assignee's watch stream, one on an
    // item the worker never touched does not. Not a post: a post watches the assignee itself.
    #[cfg(unix)]
    {
        let other = planned(&h, "Other").await;
        let mut s = worker_stream(&d).await;
        let title = json!({"kind": "edit-title", "title": "Renamed"});
        ok(&cmd(&h, &other, "title-0", &title).await);
        ok(&cmd(&h, &id, "title-1", &title).await);
        let seen = read_until(&mut s, &id).await;
        assert!(!seen.contains(&other), "{seen}");
    }
}

/// `GET /api/events` on the CLI socket as the worker terminal, read past its `hello`.
#[cfg(unix)]
async fn worker_stream(d: &Daemon) -> tokio::net::UnixStream {
    use tokio::io::AsyncWriteExt as _;
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("cli.token");
    let mut s = tokio::net::UnixStream::connect(&d.running.as_ref().expect("up").cli)
        .await
        .expect("connect cli");
    let n = WORKER;
    let req = format!(
        "GET /api/events HTTP/1.1\r\nhost: localhost\r\nx-pernix-token: {}\r\n\
         x-pernix-terminal: {} tab-{n}:leaf-{n} r1::/wt/one\r\nx-pernix-agent: claude opus-5\r\n\r\n",
        token.trim(),
        handle(n)
    );
    s.write_all(req.as_bytes()).await.expect("request");
    read_until(&mut s, "\"watch\":\"").await;
    s
}

/// Reads `s` until the text read contains `needle`; panics after 5 s or on close.
#[cfg(unix)]
async fn read_until(s: &mut tokio::net::UnixStream, needle: &str) -> String {
    use tokio::io::AsyncReadExt as _;
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf))
            .await
            .unwrap_or_else(|_| panic!("{needle} in time: {}", String::from_utf8_lossy(&got)))
            .expect("read");
        assert!(n > 0, "stream closed: {}", String::from_utf8_lossy(&got));
        got.extend_from_slice(&buf[..n]);
        let t = String::from_utf8_lossy(&got);
        if t.contains(needle) {
            return t.into_owned();
        }
    }
}

/// R5.6: a record refused after a state change frees the lease; the next check passes.
#[tokio::test(flavor = "current_thread")]
async fn record_releases_lease() {
    let (d, session) = start_world("start-flow-release");
    let h = human(&d, &session);
    let fm = agent(&d, FM);
    let id = planned(&h, "Rel").await;
    let lease = plan(&fm, &id).await;
    // Held: a second check is refused.
    let r = start(&fm, &id, &check()).await;
    assert_eq!(err(&r, 409)["detail"]["rule"], "assignment-open");
    // The item changes before the record: refused, lease released.
    let none = json!({"kind": "edit-agent-model", "agent": "claude", "model": null});
    ok(&cmd(&h, &id, "m-none", &none).await);
    let r = start(&fm, &id, &record(Some(&lease))).await;
    assert!(r.status >= 400, "{}", text(&r));
    let back = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(&h, &id, "m-back", &back).await);
    let lease = plan(&fm, &id).await;
    // Committed record frees it too: a record-only Start by another caller is not gated.
    ok(&start(&fm, &id, &record(Some(&lease))).await);
    assert_eq!(item(&h, &id).await["status"], "in-progress");
}

/// R5.10: leases live in memory only: after a restart a check passes and a pre-restart
/// holder's record is accepted.
#[tokio::test(flavor = "current_thread")]
async fn daemon_restart_drops_leases() {
    let (mut d, session) = start_world("start-flow-restart");
    let h = human(&d, &session);
    let id = planned(&h, "Rst").await;
    let old = plan(&agent(&d, FM), &id).await;
    let r = start(&agent(&d, FM), &id, &check()).await;
    assert_eq!(r.status, 409, "{}", text(&r));
    d.stop();
    d.start();
    let fm = agent(&d, FM);
    let h = human(&d, &session);
    let _new = plan(&fm, &id).await;
    // The pre-restart token is unknown now; its holder still records.
    ok(&start(&fm, &id, &record(Some(&old))).await);
    assert_eq!(item(&h, &id).await["status"], "in-progress");
}

/// R6.7: the open assignment's view carries liveness from the worker terminal's output.
#[tokio::test(flavor = "current_thread")]
async fn liveness_in_item_view() {
    let (d, session) = start_world("start-flow-liveness");
    let h = human(&d, &session);
    let fm = agent(&d, FM);
    let id = planned(&h, "Live").await;
    let lease = plan(&fm, &id).await;
    ok(&start(&fm, &id, &record(Some(&lease))).await);
    // An Orca change runs the join.
    let path = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for row in t["terminals"].as_array_mut().unwrap() {
        if row["handle"] == handle(WORKER).as_str() {
            row["lastOutputAt"] = json!(support::T0);
        }
    }
    std::fs::write(&path, t.to_string()).unwrap();
    let mut live = Value::Null;
    // Event wait: a 5 s cap failed once on a slow Windows runner.
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < end {
        let r = fm.post_json("/api/orca/read-now", &json!({})).await;
        assert!(r.status < 300, "{}", text(&r));
        tokio::time::sleep(Duration::from_millis(50)).await;
        live = item(&h, &id).await["assignments"][0]["liveness"].clone();
        // Before the join runs, the open record already shows `unknown` with no heartbeat.
        if live["state"] == "working" {
            break;
        }
    }
    assert!(live.is_object(), "no liveness on the open assignment");
    assert_eq!(live["state"], "working", "{live}");
    assert_eq!(live["heartbeat"], support::T0, "{live}");
}
