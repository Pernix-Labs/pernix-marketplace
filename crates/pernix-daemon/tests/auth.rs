//! R5 over real listeners: CLI token, Host and Origin, open-token exchange (one use, 60 s,
//! one error for wrong/used/expired), session idle expiry and key replacement, restart keeps
//! sessions, Human-only mint and revoke, socket and dir modes, `/healthz` without the store.

mod support;

use bytes::Bytes;
use serde_json::json;
use support::world::*;
use support::{Client, Daemon, Reply};

const A: &str = "a1";

async fn exchange(d: &Daemon, token: &str) -> Reply {
    d.ui()
        .post_json("/api/session", &json!({"token": token}))
        .await
}

/// The session id from `Set-Cookie`, named for this daemon's UI port.
fn cookie_of(r: &Reply, port: u16) -> String {
    let set = r.headers["set-cookie"].to_str().expect("ascii cookie");
    let parts: Vec<&str> = set.split("; ").collect();
    assert_eq!(
        &parts[1..],
        ["HttpOnly", "SameSite=Strict", "Path=/", "Max-Age=2592000"],
        "{set}"
    );
    assert!(!set.contains("Domain") && !set.contains("Secure"), "{set}");
    parts[0]
        .strip_prefix(&format!("pernix_session_{port}="))
        .expect("cookie name")
        .to_owned()
}

fn port_of(d: &Daemon) -> u16 {
    d.running.as_ref().expect("up").ui_addr.port()
}

fn without(c: &Client, header: &str) -> Client {
    let mut c = c.clone();
    c.headers.retain(|(k, _)| k != header);
    c
}

#[tokio::test(flavor = "current_thread")]
async fn cli_token_host_origin_and_headers() {
    let mut d = Daemon::new("auth-matrix");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let port = d.running.as_ref().expect("up").ui_addr.port();

    // CLI token (R5.4): missing and wrong are 401, nothing else; the body names no secret.
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("token");
    let a = agent(&d, A);
    let r = without(&a, "x-pernix-token").get("/api/board").await;
    assert_eq!(err(&r, 401)["detail"]["auth"], "missing-token");
    let wrong = without(&a, "x-pernix-token").header("x-pernix-token", &"0".repeat(64));
    let r = wrong.get("/api/board").await;
    assert_eq!(err(&r, 401)["detail"]["auth"], "bad-token");
    assert!(!text(&r).contains(token.trim()));
    assert_eq!(a.get("/api/board").await.status, 200);

    // Host (R5.5): 127.0.0.1 or localhost with the port; else 421 and no body.
    let h = human(&d, &session);
    for (host, status) in [
        (format!("localhost:{port}"), 200),
        (format!("127.0.0.1:{port}"), 200),
        (format!("127.0.0.1:{}", port.wrapping_add(1)), 421),
        ("evil.example".to_owned(), 421),
        (format!("evil.example:{port}"), 421),
    ] {
        let mut c = h.clone();
        c.headers[0].1 = host.clone();
        let r = c.get("/api/board").await;
        assert_eq!(r.status, status, "{host}");
        if status == 421 {
            assert!(r.body.is_empty(), "{host}");
        }
    }
    let r = without(&h, "host").get("/api/board").await;
    assert_eq!(r.status, 421);

    // Origin on mutations: absent or same origin, else 403 `bad-origin`.
    let id = create(&h, "c1", "task", "Origin").await;
    let title = json!({"kind": "edit-title", "title": "T2"});
    for (origin, status) in [
        (Some(format!("http://127.0.0.1:{port}")), 200),
        (Some(format!("http://localhost:{port}")), 200),
        (Some("http://evil.example".to_owned()), 403),
        (Some(format!("https://127.0.0.1:{port}")), 403),
        (Some("null".to_owned()), 403),
    ] {
        let mut c = h.clone();
        if let Some(o) = &origin {
            c = c.header("origin", o);
        }
        let r = cmd(
            &c,
            &id,
            &format!("o{status}{}", origin.as_deref().map_or(0, str::len)),
            &title,
        )
        .await;
        assert_eq!(r.status, status, "{origin:?}: {}", text(&r));
        if status == 403 {
            assert_eq!(r.json()["detail"]["auth"], "bad-origin");
        }
    }
    // Reads ignore Origin.
    let r = h
        .clone()
        .header("origin", "http://evil.example")
        .get("/api/board")
        .await;
    assert_eq!(r.status, 200);

    // No session: typed 401 (R5.9); security headers on every UI response (R5.10).
    for c in [d.ui(), d.ui().header("cookie", "pernix_session=nope")] {
        let r = c.get("/api/board").await;
        assert_eq!(err(&r, 401)["detail"]["auth"], "session-ended");
        assert_eq!(
            r.headers["content-security-policy"],
            "default-src 'self'; img-src 'self' blob:"
        );
        assert_eq!(r.headers["x-content-type-options"], "nosniff");
        assert_eq!(r.headers["x-frame-options"], "DENY");
        assert_eq!(r.headers["referrer-policy"], "no-referrer");
        assert_eq!(r.headers["cache-control"], "no-store");
    }
    let r = h.get("/api/board").await;
    assert_eq!(r.headers["cache-control"], "no-store");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn open_token_exchange_one_use_and_expiry() {
    let mut d = Daemon::new("auth-open");
    one_repo(&d, "alice", &[A]);
    d.start();
    let token = d.running.as_ref().expect("up").issue_open_token();
    assert_eq!(token.len(), 64, "≥ 128 bits as hex");

    let r = exchange(&d, &token).await;
    assert_eq!(r.status, 204, "{}", text(&r));
    let session = cookie_of(&r, port_of(&d));
    assert!(!session.contains(&*token));
    // Each signed-in request sends the cookie again, so use restarts its 30 days.
    let again = human(&d, &session).get("/api/board").await;
    assert_eq!(again.status, 200);
    assert_eq!(cookie_of(&again, port_of(&d)), session);

    // Used, wrong, garbage and expired: one identical error (R5.7, design 13).
    let used = exchange(&d, &token).await;
    let wrong = exchange(&d, &"ab".repeat(32)).await;
    let garbage = exchange(&d, "x").await;
    let late = d.running.as_ref().expect("up").issue_open_token();
    d.clock.advance(60_000);
    let expired = exchange(&d, &late).await;
    let fresh = d.running.as_ref().expect("up").issue_open_token();
    d.clock.advance(59_999);
    assert_eq!(exchange(&d, &fresh).await.status, 204, "valid until 60 s");
    let no_body = d
        .ui()
        .header("content-type", "application/json")
        .send("POST", "/api/session", Bytes::from_static(b"{"))
        .await;
    for r in [&used, &wrong, &garbage, &expired, &no_body] {
        assert_eq!(r.status, 401);
        assert_eq!(r.json()["detail"]["auth"], "link-invalid");
        assert_eq!(r.body, used.body, "errors differ");
        assert!(r.headers.get("set-cookie").is_none());
    }
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn listener_split_and_human_only_routes() {
    let mut d = Daemon::new("auth-split");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let port = d.running.as_ref().expect("up").ui_addr.port();
    let origin = format!("http://127.0.0.1:{port}");
    let a = agent(&d, A);

    // Exchange only on UI; mint and revoke only on CLI (R5.7).
    let r = a.post_json("/api/session", &json!({"token": "x"})).await;
    assert_eq!(r.status, 404);
    for (m, p) in [("POST", "/api/session/token"), ("DELETE", "/api/session")] {
        let r = h
            .clone()
            .header("origin", &origin)
            .send(m, p, Bytes::new())
            .await;
        assert_eq!(r.status, 404, "{m} {p}");
    }
    // An agent claim cannot mint a UI session or revoke the human's.
    for (m, p, act) in [
        ("POST", "/api/session/token", "mint-session"),
        ("DELETE", "/api/session", "revoke-session"),
    ] {
        let r = a.send(m, p, Bytes::new()).await;
        let e = err(&r, 403);
        assert_eq!(e["kind"], "rule", "{m} {p}");
        assert_eq!(e["detail"]["rule"]["human-only"]["action"], act, "{m} {p}");
    }
    assert_eq!(h.get("/api/board").await.status, 200, "session survives");
    // P7 (watch DW6): `/api/events` on the CLI listener is the agent's watch stream; it stays
    // open (the full reply never arrives), where P5 answered 404 at once.
    let open = tokio::time::timeout(std::time::Duration::from_secs(2), a.get("/api/events")).await;
    assert!(
        open.is_err(),
        "CLI /api/events closed: {:?}",
        open.map(|r| r.status)
    );
    d.stop();
}

/// `DELETE /api/session` from the human's CLI ends every UI session (R5.8).
#[tokio::test(flavor = "current_thread")]
async fn human_cli_revokes_every_session() {
    let mut d = Daemon::new("auth-revoke");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    let s1 = seed_session(&d);
    let s2 = seed_session(&d);
    d.start();
    assert_eq!(human(&d, &s1).get("/api/board").await.status, 200);
    let mut sse = Sse::open(&d, &s1, None).await;
    sse.drain(SHORT).await;
    let r = d.cli().send("DELETE", "/api/session", Bytes::new()).await;
    assert_eq!(r.status, 200, "{}", text(&r));
    assert_eq!(r.json(), json!({"revoked": 2}));
    for s in [&s1, &s2] {
        let r = human(&d, s).get("/api/board").await;
        assert_eq!(err(&r, 401)["detail"]["auth"], "session-ended");
    }
    // An open stream of a revoked session gets no further event.
    create(&d.cli(), "c1", "task", "After revoke").await;
    assert_eq!(sse.event(SHORT).await, None, "revoked stream still open");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn sessions_restart_idle_and_key_replacement() {
    let mut d = Daemon::new("auth-sessions");
    one_repo(&d, "alice", &[A]);
    let s1 = seed_session(&d);
    let s2 = seed_session(&d);
    d.start();
    // Several sessions at once, all `Human` (R5.8).
    for s in [&s1, &s2] {
        assert_eq!(human(&d, s).get("/api/board").await.status, 200);
    }
    // Restart keeps sessions; the sessions file holds hashes, not ids (DE12, R5.12).
    d.stop();
    let file = std::fs::read_to_string(d.data.join("sessions")).expect("sessions");
    assert!(!file.contains(&s1) && !file.contains(&s2));
    d.start();
    assert_eq!(human(&d, &s1).get("/api/board").await.status, 200);

    // s1 used daily for 31 days stays; s2 idle 31 days ends (30 day idle expiry).
    for _ in 0..31 {
        d.clock.advance(86_400_000);
        assert_eq!(human(&d, &s1).get("/api/board").await.status, 200);
    }
    let r = human(&d, &s2).get("/api/board").await;
    assert_eq!(err(&r, 401)["detail"]["auth"], "session-ended");

    // A replaced session key ends every session.
    d.stop();
    std::fs::remove_file(d.data.join("session.key")).expect("key");
    d.start();
    let r = human(&d, &s1).get("/api/board").await;
    assert_eq!(err(&r, 401)["detail"]["auth"], "session-ended");
    d.stop();
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn socket_and_secret_modes() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut d = Daemon::new("auth-modes");
    d.start();
    let cli = d.running.as_ref().expect("up").cli.clone();
    let mode =
        |p: &std::path::Path| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
    assert_eq!(mode(&cli), 0o600, "socket");
    assert_eq!(mode(cli.parent().expect("run dir")), 0o700, "run dir");
    assert_eq!(mode(&d.data), 0o700, "data dir");
    for f in ["cli.token", "session.key", "sessions"] {
        assert_eq!(mode(&d.data.join(f)), 0o600, "{f}");
    }
    d.stop();
}

/// `/healthz` answers without auth while the store is unreadable (R7.1, R7.3).
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn healthz_without_store() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut d = Daemon::new("auth-health");
    let main = one_repo(&d, "alice", &[A]);
    d.start();
    let git = main.join(".git");
    let set = |m| std::fs::set_permissions(&git, std::fs::Permissions::from_mode(m));
    set(0o000).expect("chmod");
    let r = d.ui().get("/healthz").await;
    let cli = without(&d.cli(), "x-pernix-token").get("/healthz").await;
    set(0o755).expect("chmod back");
    for r in [&r, &cli] {
        assert_eq!(r.status, 200);
        assert_eq!(r.json()["app"], "pernix");
    }
    d.stop();
}

/// Doorbell R7.2: an old CLI's `mail=1` arm is `bad-request` naming `query`, for the human
/// and for an agent alike (no stream opens).
#[tokio::test(flavor = "current_thread")]
async fn watch_arm_with_mail_is_bad_request() {
    let mut d = Daemon::new("auth-arm-mail");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    d.start();
    for (c, q) in [
        (d.cli(), "/api/events?mail=1"),
        (agent(&d, A), "/api/events?mail=1&types=status"),
    ] {
        let r = tokio::time::timeout(std::time::Duration::from_secs(5), c.get(q))
            .await
            .expect("mail arm answers at once");
        let e = err(&r, 400);
        assert_eq!(e["detail"]["bad-request"]["field"], "query", "{e}");
    }
    d.stop();
}

/// `GET /api/events` on the CLI socket as agent `n`; returns the open stream and its `hello` id.
#[cfg(unix)]
async fn cli_stream(d: &Daemon, n: &str) -> (tokio::net::UnixStream, String) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("cli.token");
    let mut s = tokio::net::UnixStream::connect(&d.running.as_ref().expect("up").cli)
        .await
        .expect("connect cli");
    let req = format!(
        "GET /api/events HTTP/1.1\r\nhost: localhost\r\nx-pernix-token: {}\r\n\
         x-pernix-terminal: {} tab-{n}:leaf-{n} wt-{n}\r\nx-pernix-agent: claude opus-5\r\n\r\n",
        token.trim(),
        handle(n)
    );
    s.write_all(req.as_bytes()).await.expect("request");
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = tokio::time::timeout(std::time::Duration::from_secs(5), s.read(&mut buf))
            .await
            .expect("hello in time")
            .expect("read");
        assert!(n > 0, "stream closed: {}", String::from_utf8_lossy(&got));
        got.extend_from_slice(&buf[..n]);
        let t = String::from_utf8_lossy(&got);
        if let Some(i) = t.find("\"watch\":\"") {
            let rest = &t[i + 9..];
            if let Some(j) = rest.find('"') {
                return (s, rest[..j].to_owned());
            }
        }
    }
}

/// F3: an ack claim that names A's pane but fails a claim check (worktree, unknown pane) is
/// refused before the engine.
#[tokio::test(flavor = "current_thread")]
async fn ack_with_a_failing_claim_is_403() {
    let mut d = Daemon::new("auth-ack-claim");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    d.start();
    let body = json!({"watch": "0000000000000001", "events": []});
    for claim in [
        format!("{} tab-{A}:leaf-{A} wt-zz", handle("d4")),
        format!("{} tab-zz:leaf-zz wt-{A}", handle("d4")),
    ] {
        let r = d
            .cli()
            .header("x-pernix-terminal", &claim)
            .post_json("/api/watch/acks", &body)
            .await;
        let e = err(&r, 403);
        assert_eq!(e["kind"], "not-verified", "{claim}: {e}");
    }
    d.stop();
}

/// F3/F14: agent B, verified, cannot ack agent A's stream id: `not-found` like an unknown id.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn ack_of_another_agents_stream_is_404() {
    let mut d = Daemon::new("auth-ack-other");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A, "b2"]);
    d.start();
    let (_a, sid) = cli_stream(&d, A).await;
    let body = json!({"watch": sid, "events": []});
    let r = agent(&d, "b2").post_json("/api/watch/acks", &body).await;
    let e = err(&r, 404);
    assert_eq!(e["kind"], "not-found", "{e}");
    assert_eq!(
        agent(&d, A)
            .post_json("/api/watch/acks", &body)
            .await
            .status,
        204
    );
    d.stop();
}

/// F1: a watch journal moved aside as damaged at start shows in system status; a clean start
/// leaves the field out.
#[tokio::test(flavor = "current_thread")]
async fn damaged_watch_journal_shows_in_system_status() {
    let mut d = Daemon::new("auth-journal-damage");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    d.start();
    let v = d.cli().get("/api/system").await.json();
    assert!(v["daemon"].get("watchJournal").is_none(), "{v}");
    d.stop();
    std::fs::write(d.data.join("watch.jsonl"), "not json\n{}\n").expect("damage");
    d.start();
    let v = d.cli().get("/api/system").await.json();
    assert!(
        v["daemon"]["watchJournal"]["bytes"].as_u64() > Some(0),
        "{v}"
    );
    assert!(v["daemon"]["watchJournal"]["at"].as_u64().is_some(), "{v}");
    d.stop();
}

/// R2.10: read marks moved aside as damaged at start show in system status like the watch
/// journal; a clean start leaves the field out.
#[tokio::test(flavor = "current_thread")]
async fn damaged_read_marks_show_in_system_status() {
    let mut d = Daemon::new("auth-reads-damage");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    d.start();
    let v = d.cli().get("/api/system").await.json();
    assert!(v["daemon"].get("readMarks").is_none(), "{v}");
    d.stop();
    std::fs::write(d.data.join("reads.json"), "not json\n").expect("damage");
    d.start();
    let v = d.cli().get("/api/system").await.json();
    assert!(v["daemon"]["readMarks"]["bytes"].as_u64() > Some(0), "{v}");
    assert!(v["daemon"]["readMarks"]["at"].as_u64().is_some(), "{v}");
    d.stop();
}
