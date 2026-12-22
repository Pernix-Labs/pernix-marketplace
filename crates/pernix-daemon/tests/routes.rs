//! Routes over real listeners: `/healthz` (R7), listener split and security headers (R5),
//! notes drafts author-only with excerpts (R10.2), attachment serving headers (R9.6).

mod support;

use std::path::Path;
use std::time::Duration;

use bytes::Bytes;
use serde_json::{Value, json};
use support::{Client, Daemon};

const A: &str = "term_00000000-0000-4000-8000-0000000000a1";
const B: &str = "term_00000000-0000-4000-8000-0000000000b2";
const REPO: &str = "r1";

fn fixture(name: &str) -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/orca/1.4.259")
        .join(name);
    serde_json::from_slice(&std::fs::read(p).expect("fixture")).expect("fixture json")
}

/// Recorded fixtures with two terminals (`A`, `B`) and one repo at `main`.
fn orca_world(d: &Daemon, main: &Path) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orca/1.4.259");
    for e in std::fs::read_dir(&src).expect("fixtures") {
        let p = e.expect("entry").path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, d.fixtures.join(p.file_name().expect("name"))).expect("copy");
        }
    }
    let mut terms = fixture("terminal.list.json");
    let template = terms["terminals"][0].clone();
    let term = |h: &str, n: &str| {
        let mut t = template.clone();
        t["handle"] = json!(h);
        t["tabId"] = json!(format!("tab-{n}"));
        t["leafId"] = json!(format!("leaf-{n}"));
        t["worktreeId"] = json!(format!("wt-{n}"));
        t["ptyId"] = json!(format!("wt-{n}@@0"));
        t
    };
    terms["terminals"] = json!([term(A, "a"), term(B, "b")]);
    std::fs::write(d.fixtures.join("terminal.list.json"), terms.to_string()).expect("terms");
    let mut repos = fixture("repo.list.json");
    let mut r = repos["repos"][0].clone();
    r["id"] = json!(REPO);
    r["path"] = json!(main.to_str().expect("utf-8 path"));
    r["kind"] = json!("git");
    repos["repos"] = json!([r]);
    std::fs::write(d.fixtures.join("repo.list.json"), repos.to_string()).expect("repos");
}

fn agent(d: &Daemon, h: &str, n: &str) -> Client {
    d.cli()
        .header("x-pernix-terminal", &format!("{h} tab-{n}:leaf-{n} wt-{n}"))
        .header("x-pernix-agent", "claude opus-5")
}

fn idem(c: &Client, k: &str) -> Client {
    c.clone().header("idempotency-key", k)
}

#[tokio::test(flavor = "current_thread")]
async fn healthz_on_both_listeners_without_auth() {
    let mut d = Daemon::new("health");
    d.start();
    let boot = format!("{:016x}", d.running.as_ref().expect("running").boot);
    let ui = d.ui().get("/healthz").await;
    let cli = support::Client {
        headers: vec![("host".into(), "localhost".into())],
        ..d.cli()
    }
    .get("/healthz")
    .await;
    for r in [&ui, &cli] {
        assert_eq!(r.status, 200);
        let v = r.json();
        assert_eq!(v["app"], "pernix");
        assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(v["protocol"], pernix_api::PROTOCOL);
        assert_eq!(v["pid"], std::process::id());
        assert_eq!(v["boot"], boot);
        assert_eq!(v["ui"], "ok");
        assert_eq!(v.as_object().expect("object").len(), 6, "{v}");
    }
    // Pre-encoded: identical bytes on both listeners, no path or secret inside.
    assert_eq!(ui.body, cli.body);
    let text = String::from_utf8_lossy(&ui.body);
    assert!(!text.contains(d.data.to_str().expect("utf-8")), "{text}");
    // Security headers on every UI response (R5.10).
    assert_eq!(
        ui.headers["content-security-policy"],
        "default-src 'self'; img-src 'self' blob:"
    );
    assert_eq!(ui.headers["x-content-type-options"], "nosniff");
    assert_eq!(ui.headers["x-frame-options"], "DENY");
    assert_eq!(ui.headers["referrer-policy"], "no-referrer");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn ui_host_auth_and_listener_split() {
    let mut d = Daemon::new("split");
    d.start();
    let mut evil = d.ui();
    evil.headers[0].1 = "evil.example:80".into();
    let r = evil.get("/healthz").await;
    assert_eq!((r.status, r.body.len()), (421, 0));
    // UI API without a session: typed 401.
    let r = d.ui().get("/api/board").await;
    assert_eq!(r.status, 401);
    assert_eq!(r.json()["detail"], json!({"auth": "session-ended"}));
    // CLI without token: 401.
    let mut anon = d.cli();
    anon.headers.retain(|(k, _)| k != "x-pernix-token");
    assert_eq!(anon.get("/api/board").await.status, 401);
    // Token exchange does not exist on the CLI listener; mint does not exist on the UI one.
    let r = d
        .cli()
        .post_json("/api/session", &json!({"token": "x"}))
        .await;
    assert_eq!(r.status, 404);
    let r = d
        .ui()
        .header(
            "origin",
            &format!("http://{}", d.running.as_ref().expect("up").ui_addr),
        )
        .send("POST", "/api/session/token", Bytes::new())
        .await;
    assert_eq!(r.status, 404);
    // A wrong open token is `link-invalid`.
    let r = d
        .ui()
        .post_json("/api/session", &json!({"token": "00"}))
        .await;
    assert_eq!(r.status, 401);
    assert_eq!(r.json()["detail"], json!({"auth": "link-invalid"}));
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn notes_drafts_author_only_and_attachment_headers() {
    let mut d = Daemon::new("notes");
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(&d, &main);
    d.start();
    let (a, b) = (agent(&d, A, "a"), agent(&d, B, "b"));

    let create = json!({
        "type": "task", "status": "draft", "title": "T", "description": "d",
        "project": "proj", "repo": REPO, "agent": null, "model": null, "effort": null,
        "autoApprove": null, "autoMerge": null, "relatesTo": [], "quote": null
    });
    let r = idem(&a, "c1").post_json("/api/items", &create).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let id = r.json()["item"].as_str().expect("item id").to_owned();

    let attach = |name: &str, staged: Value| {
        let mut f = staged;
        f["name"] = json!(name);
        f["kind"] = json!("add-attachment");
        f
    };
    let upload = |ct: &'static str, body: &'static [u8]| {
        let c = a.clone().header("content-type", ct);
        let path = format!("/api/items/{id}/uploads");
        async move { c.send("POST", &path, Bytes::from_static(body)).await }
    };
    let md = upload("text/markdown", b"l1\nl2\nl3\nl4\n").await;
    assert_eq!(md.status, 200, "{}", String::from_utf8_lossy(&md.body));
    let pdf = upload("application/pdf", b"%PDF-1.7\n").await;
    assert_eq!(pdf.status, 200);
    let cmd = format!("/api/items/{id}/commands");
    let r = idem(&a, "a1")
        .post_json(&cmd, &attach("notes.md", md.json()))
        .await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let r = idem(&a, "a2")
        .post_json(&cmd, &attach("spec.pdf", pdf.json()))
        .await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let list = r.json()["itemView"]["attachments"].clone();
    let at = |name: &str| {
        list.as_array()
            .expect("attachments")
            .iter()
            .find(|x| x["name"] == name)
            .and_then(|x| x["id"].as_str())
            .expect("attachment id")
            .to_owned()
    };
    let (md_at, pdf_at) = (at("notes.md"), at("spec.pdf"));

    let note = json!({"kind": "add-note", "target": md_at, "lines": {"start": 2, "end": 3}, "body": "fix"});
    let r = idem(&a, "n1").post_json(&cmd, &note).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));

    // Drafts only to their author, excerpt = those source lines (R10.2).
    let notes = format!("/api/items/{id}/attachments/{md_at}/notes");
    let mine = a.get(&notes).await;
    assert_eq!(mine.status, 200, "{}", String::from_utf8_lossy(&mine.body));
    let v = mine.json();
    assert_eq!(v["file"], "notes.md");
    let n = &v["notes"][0];
    assert_eq!(v["notes"].as_array().expect("notes").len(), 1);
    assert_eq!(n["excerpt"], "l2\nl3");
    assert_eq!(n["body"], "fix");
    assert_eq!(n["state"], "draft");
    let theirs = b.get(&notes).await.json();
    assert_eq!(theirs["notes"], json!([]));

    // Serving headers (R9.6): markdown raw as text, other files as download.
    let r = a.get(&format!("/api/items/{id}/attachments/{md_at}")).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, &b"l1\nl2\nl3\nl4\n"[..]);
    assert_eq!(r.headers["content-type"], "text/plain; charset=utf-8");
    assert_eq!(r.headers["x-content-type-options"], "nosniff");
    let r = a
        .get(&format!("/api/items/{id}/attachments/{pdf_at}"))
        .await;
    assert_eq!(r.headers["content-type"], "application/pdf");
    assert_eq!(r.headers["content-disposition"], "attachment");
    let r = a
        .get(&format!("/api/items/{id}/attachments/{md_at}/rendered"))
        .await;
    assert_eq!(r.status, 200);
    let v = r.json();
    assert_eq!(v["lines"], 4);
    assert!(
        v["html"].as_str().expect("html").contains("data-l=\"1-4\""),
        "{v}"
    );
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn upload_over_cap_is_413() {
    let mut d = Daemon::new("cap");
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(&d, &main);
    d.start();
    let a = agent(&d, A, "a");
    let create = json!({
        "type": "task", "status": "draft", "title": "T", "description": "d",
        "project": "proj", "repo": REPO, "agent": null, "model": null, "effort": null,
        "autoApprove": null, "autoMerge": null, "relatesTo": [], "quote": null
    });
    let id = idem(&a, "c1").post_json("/api/items", &create).await.json()["item"]
        .as_str()
        .expect("item")
        .to_owned();
    let big = Bytes::from(vec![
        b'x';
        usize::try_from(pernix_engine::model::FILE_MAX)
            .expect("cap")
            + 1
    ]);
    let r = a
        .clone()
        .header("content-type", "text/plain")
        .send("POST", &format!("/api/items/{id}/uploads"), big)
        .await;
    assert_eq!(r.status, 413);
    assert_eq!(r.json()["kind"], "too-large");
    d.stop();
}

/// Status of the next response on a keep-alive connection; reads its `content-length` body.
async fn status_on(s: &mut tokio::net::TcpStream, req: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    s.write_all(req.as_bytes()).await.expect("write");
    let mut buf = Vec::new();
    let mut b = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        assert_eq!(s.read(&mut b).await.expect("read"), 1, "eof in head");
        buf.push(b[0]);
    }
    let head = String::from_utf8_lossy(&buf).to_ascii_lowercase();
    let len: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .map_or(0, |v| v.trim().parse().expect("length"));
    let mut body = vec![0u8; len];
    s.read_exact(&mut body).await.expect("body");
    head[9..12].parse().expect("status")
}

/// R5.11: a JSON body over its route cap is refused once the cap is passed, not buffered up to
/// axum's 2 MiB default first.
#[tokio::test(flavor = "current_thread")]
async fn render_over_cap_refused_at_the_cap() {
    let mut d = Daemon::new("render-cap");
    let session = support::world::seed_session(&d);
    d.start();
    let addr = d.running.as_ref().expect("running").ui_addr;
    let port = addr.port();
    let mut s = tokio::net::TcpStream::connect(addr).await.expect("connect");
    let cap = usize::try_from(pernix_api::routes::RENDER_MAX).expect("cap");
    // Declares 1 MiB, sends one byte past the cap, then waits.
    let req = format!(
        "POST /api/render HTTP/1.1\r\nHost: {addr}\r\nCookie: pernix_session_{port}={session}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        1 << 20,
        "x".repeat(cap + 1)
    );
    let got = tokio::time::timeout(Duration::from_secs(5), status_on(&mut s, &req)).await;
    assert_eq!(got.expect("buffered past the cap"), 413);
    d.stop();
}

/// R12.7: once shutdown starts, a kept-alive connection gets 503 while the drain waits.
#[tokio::test(flavor = "current_thread")]
async fn shutdown_drain_answers_503_on_kept_alive_connections() {
    use tokio::io::AsyncWriteExt;
    let mut d = Daemon::new("stopping");
    d.start();
    let addr = d.running.as_ref().expect("running").ui_addr;
    let get = format!("GET /healthz HTTP/1.1\r\nHost: {addr}\r\n\r\n");
    let mut kept = tokio::net::TcpStream::connect(addr).await.expect("connect");
    assert_eq!(status_on(&mut kept, &get).await, 200);
    // In flight: headers sent, body short, so the drain waits on it.
    let mut held = tokio::net::TcpStream::connect(addr).await.expect("connect");
    held.write_all(
        format!(
            "POST /api/session HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\n\
             Content-Type: application/json\r\nContent-Length: 64\r\n\r\n{{"
        )
        .as_bytes(),
    )
    .await
    .expect("write");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let running = d.running.take().expect("running");
    let stop = std::thread::spawn(move || running.shutdown());
    let mut got = 0;
    for _ in 0..100 {
        got = status_on(&mut kept, &get).await;
        if got != 200 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(got, 503);
    drop(held);
    stop.join().expect("join").expect("shutdown");
}

/// `pernix_api::ROUTES` matches what each listener serves (AM2): a row answers on the listeners
/// its `on` allows and is exactly `not-found` with id `route` on the others.
#[tokio::test(flavor = "current_thread")]
async fn routes_table_matches_listeners() {
    use pernix_api::{On, ROUTES};
    let mut d = Daemon::new("routes-table");
    d.procs = Some(support::outside_peer());
    let session = support::world::seed_session(&d);
    d.start();
    let origin = format!("http://{}", d.running.as_ref().expect("up").ui_addr);
    let ui = support::world::human(&d, &session).header("origin", &origin);
    let cli = d.cli();
    for row in ROUTES {
        let path = row
            .path
            .replace("{id}", "it_0000000000000000")
            .replace("{at}", "at_0000000000000000");
        for (name, client, allowed) in [
            ("ui", &ui, row.on != On::Cli),
            ("cli", &cli, row.on != On::Ui),
        ] {
            let client = client.clone().header("content-type", "application/json");
            let send = client.send(row.method, &path, Bytes::new());
            // An open SSE stream never ends its body: a stream is an answer, not `not-found`.
            let r = match tokio::time::timeout(Duration::from_secs(2), send).await {
                Ok(r) => r,
                Err(_) if allowed && row.path == "/api/events" => continue,
                Err(_) => panic!("{} {} on {name}: no answer", row.method, row.path),
            };
            let route_404 = r.status == 404
                && serde_json::from_slice::<Value>(&r.body)
                    .is_ok_and(|v| v["detail"]["not-found"]["id"] == "route");
            assert_eq!(
                route_404,
                !allowed,
                "{} {} on {name}: {} {}",
                row.method,
                row.path,
                r.status,
                String::from_utf8_lossy(&r.body)
            );
        }
    }
    d.stop();
}

/// R4 routes on an open item: path answers, show changes and restore refuse 409 with their
/// reason and text; bad and unknown ids are 400 and 404 on all three (R4.3, R4.7, R4.10).
#[tokio::test(flavor = "current_thread")]
async fn seal_and_path_routes_on_an_open_item() {
    use support::world::{create, err, human, ok, one_repo, seed_session};
    let mut d = Daemon::new("seal-routes");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "task", "Open").await;
    let p = ok(&h.get(&format!("/api/items/{id}/path")).await);
    let dir = Path::new(p["path"].as_str().expect("path"));
    assert!(dir.is_absolute() && dir.join("item.md").is_file(), "{p}");
    let e = err(&h.get(&format!("/api/items/{id}/seal")).await, 409);
    assert_eq!(e["detail"]["store"]["code"], "not-tampered", "{e}");
    let restore = format!("/api/items/{id}/seal/restore");
    let e = err(&h.send("POST", &restore, Bytes::new()).await, 409);
    assert_eq!(e["detail"]["store"]["code"], "not-tampered", "{e}");
    assert_eq!(
        e["message"],
        "this item is not tampered (never sealed, or it matches its seal); nothing to restore"
    );
    for (m, tail) in [("GET", "seal"), ("POST", "seal/restore"), ("GET", "path")] {
        let r = h
            .send(m, &format!("/api/items/bad/{tail}"), Bytes::new())
            .await;
        assert_eq!(r.status, 400, "{m} {tail}");
        let r = h
            .send(m, &format!("/api/items/it_0000000000/{tail}"), Bytes::new())
            .await;
        assert_eq!(err(&r, 404)["kind"], "not-found", "{m} {tail}");
    }
    d.stop();
}

fn spec_body(auto_merge: Value) -> Value {
    let mut b = json!({
        "type": "spec", "status": "draft", "title": "S", "description": "d",
        "project": "proj", "repo": REPO, "agent": null, "model": null, "effort": null,
        "autoApprove": null, "relatesTo": [], "quote": null
    });
    if !auto_merge.is_null() {
        b["autoMerge"] = auto_merge;
    }
    b
}

/// `POST /api/items` through `c`; returns the id and the applied `itemView`.
async fn create_on(c: &Client, key: &str, body: &Value) -> (String, Value) {
    let r = idem(c, key).post_json("/api/items", body).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let v = r.json();
    (
        v["item"].as_str().expect("id").to_owned(),
        v["itemView"].clone(),
    )
}

async fn item_on(c: &Client, id: &str) -> Value {
    let r = c.get(&format!("/api/items/{id}")).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    r.json()
}

/// R3.3, DV2: CLI listener item JSON carries only the resolved `autoMerge` (human and agent).
#[tokio::test(flavor = "current_thread")]
async fn cli_listener_has_no_setting_key() {
    let mut d = Daemon::new("am-cli");
    // Claim-less CLI calls are `Human` on `cli-human`.
    d.procs = Some(support::outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(&d, &main);
    d.start();
    let h = d.cli();
    for (n, (given, want)) in [
        (json!(null), false),
        (json!(true), true),
        (json!(false), false),
    ]
    .into_iter()
    .enumerate()
    {
        let (id, applied) = create_on(&h, &format!("c{n}"), &spec_body(given)).await;
        assert!(applied.get("autoMergeSetting").is_none(), "{applied}");
        for c in [&h, &agent(&d, A, "a")] {
            let v = item_on(c, &id).await;
            assert_eq!(v["autoMerge"], json!(want));
            assert!(v.get("autoMergeSetting").is_none(), "{v}");
        }
    }
    d.stop();
}

/// R3.3, D9, R9.7: the UI listener adds the own value and the default on Spec and Task items.
#[tokio::test(flavor = "current_thread")]
async fn ui_listener_has_setting() {
    let mut d = Daemon::new("am-ui");
    // Claim-less CLI calls are `Human` on `cli-human`.
    d.procs = Some(support::outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(&d, &main);
    let session = support::world::seed_session(&d);
    d.start();
    let h = support::world::human(&d, &session);
    let (id, applied) = create_on(&h, "c1", &spec_body(json!(null))).await;
    assert_eq!(
        applied["autoMergeSetting"],
        json!({"own": null, "default": false})
    );
    for (n, on, want) in [
        (1, json!(true), true),
        (2, json!(false), false),
        (3, json!(null), false),
    ] {
        let body = json!({"kind": "set-auto-merge", "on": on});
        let r = idem(&h, &format!("s{n}"))
            .post_json(&format!("/api/items/{id}/commands"), &body)
            .await;
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        let setting = json!({"own": on, "default": false});
        assert_eq!(r.json()["itemView"]["autoMergeSetting"], setting);
        let v = item_on(&h, &id).await;
        assert_eq!(v["autoMerge"], json!(want));
        assert_eq!(v["autoMergeSetting"], setting);
        let cli = item_on(&d.cli(), &id).await;
        assert!(cli.get("autoMergeSetting").is_none(), "{cli}");
    }
    let mut one = spec_body(json!(null));
    one["type"] = json!("task");
    let (id, _) = create_on(&h, "c2", &one).await;
    let v = item_on(&h, &id).await;
    assert_eq!(v["autoMerge"], json!(false));
    assert_eq!(
        v["autoMergeSetting"],
        json!({"own": null, "default": false})
    );
    d.stop();
}

/// auto-approve-default R3.3: CLI listener item JSON carries only the resolved `autoApprove`.
#[tokio::test(flavor = "current_thread")]
async fn cli_listener_has_no_approve_setting_key() {
    let mut d = Daemon::new("aa-cli");
    // Claim-less CLI calls are `Human` on `cli-human`.
    d.procs = Some(support::outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(&d, &main);
    d.start();
    let h = d.cli();
    let all = json!(["requirements", "design", "test-cases", "tasks"]);
    for (n, (given, want)) in [
        (json!(null), all.clone()),
        (json!([]), json!([])),
        (json!(["design"]), json!(["design"])),
        (all.clone(), all.clone()),
    ]
    .into_iter()
    .enumerate()
    {
        let mut body = spec_body(json!(null));
        body["autoApprove"] = given;
        let (id, applied) = create_on(&h, &format!("c{n}"), &body).await;
        assert!(applied.get("autoApproveSetting").is_none(), "{applied}");
        for c in [&h, &agent(&d, A, "a")] {
            let v = item_on(c, &id).await;
            assert_eq!(v["autoApprove"], want);
            assert!(v.get("autoApproveSetting").is_none(), "{v}");
        }
    }
    d.stop();
}

/// auto-approve-default R3.3, D9: the UI listener adds the own set and the default on Spec only.
#[tokio::test(flavor = "current_thread")]
async fn ui_listener_has_approve_setting() {
    let mut d = Daemon::new("aa-ui");
    d.procs = Some(support::outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(&d, &main);
    let session = support::world::seed_session(&d);
    d.start();
    let h = support::world::human(&d, &session);
    let all = json!(["requirements", "design", "test-cases", "tasks"]);
    let (id, applied) = create_on(&h, "c1", &spec_body(json!(null))).await;
    assert_eq!(
        applied["autoApproveSetting"],
        json!({"own": null, "default": true})
    );
    assert_eq!(applied["autoApprove"], all);
    for (n, set, want) in [
        (1, json!(["design"]), json!(["design"])),
        (2, json!([]), json!([])),
        (3, json!(null), all.clone()),
    ] {
        let body = json!({"kind": "set-auto-approve", "set": set});
        let r = idem(&h, &format!("s{n}"))
            .post_json(&format!("/api/items/{id}/commands"), &body)
            .await;
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        let setting = json!({"own": set, "default": true});
        assert_eq!(r.json()["itemView"]["autoApproveSetting"], setting);
        let v = item_on(&h, &id).await;
        assert_eq!(v["autoApprove"], want);
        assert_eq!(v["autoApproveSetting"], setting);
        let cli = item_on(&d.cli(), &id).await;
        assert!(cli.get("autoApproveSetting").is_none(), "{cli}");
    }
    let mut one = spec_body(json!(null));
    one["type"] = json!("task");
    let (id, _) = create_on(&h, "c2", &one).await;
    let v = item_on(&h, &id).await;
    assert_eq!(v["autoApprove"], json!(["test-cases"]));
    assert_eq!(
        v["autoApproveSetting"],
        json!({"own": null, "default": true})
    );
    d.stop();
}

/// auto-approve-default R1.3, R13.1: an agent's Spec create with an explicit `autoApprove` or
/// `autoMerge` is refused `HumanOnly` over the route and mints nothing; without them it succeeds.
/// System has no create route (refused by the rules, `create_explicit_values_human_only`).
#[tokio::test(flavor = "current_thread")]
async fn create_explicit_auto_values_refused_for_agent() {
    let mut d = Daemon::new("aa-create");
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(&d, &main);
    d.start();
    let a = agent(&d, A, "a");
    for (n, (key, value, action)) in [
        ("autoApprove", json!(["design"]), "set-auto-approve"),
        ("autoApprove", json!([]), "set-auto-approve"),
        ("autoMerge", json!(true), "set-auto-merge"),
        ("autoMerge", json!(false), "set-auto-merge"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut body = spec_body(json!(null));
        body[key] = value;
        let r = idem(&a, &format!("r{n}"))
            .post_json("/api/items", &body)
            .await;
        let e = support::world::err(&r, 403);
        assert_eq!(e["kind"], "rule", "{e}");
        assert_eq!(e["detail"]["rule"]["human-only"]["action"], action, "{e}");
    }
    let board = a.get("/api/board").await;
    assert_eq!(
        board.status,
        200,
        "{}",
        String::from_utf8_lossy(&board.body)
    );
    assert!(
        !String::from_utf8_lossy(&board.body).contains("\"it_"),
        "nothing minted"
    );
    let (id, _) = create_on(&a, "ok", &spec_body(json!(null))).await;
    let v = item_on(&a, &id).await;
    assert_eq!(
        v["autoApprove"],
        json!(["requirements", "design", "test-cases", "tasks"])
    );
    assert_eq!(v["autoMerge"], json!(false));
    d.stop();
}

/// p110 C3: `terminal.focus` calls the fake received, as `(params)` text.
fn focus_calls(d: &Daemon) -> Vec<String> {
    d.fake
        .calls()
        .into_iter()
        .filter(|(m, _)| &**m == "terminal.focus")
        .map(|(_, p)| String::from_utf8_lossy(&p).into_owned())
        .collect()
}

/// p110 R1.3, R1.6, R1.7: UI session focus is 204 with one exact call; CLI, no cookie and a
/// bad handle send nothing; Orca down is 503 `unavailable` `orca`.
#[tokio::test(flavor = "current_thread")]
async fn terminal_focus_ui_only() {
    let mut d = Daemon::new("focus");
    d.procs = Some(support::outside_peer());
    std::fs::write(
        d.fixtures.join("terminal.list.json"),
        json!({"terminals": [{"handle": A}]}).to_string(),
    )
    .expect("terms");
    let session = support::world::seed_session(&d);
    d.start();
    let origin = format!("http://{}", d.running.as_ref().expect("up").ui_addr);
    let h = support::world::human(&d, &session).header("origin", &origin);
    let path = "/api/terminal/focus";

    let r = h.post_json(path, &json!({"handle": A})).await;
    assert_eq!(r.status, 204, "{}", String::from_utf8_lossy(&r.body));
    assert!(r.body.is_empty());
    assert_eq!(
        focus_calls(&d),
        [format!(r#"{{"navigation":"host","terminal":"{A}"}}"#)]
    );

    let r = d.cli().post_json(path, &json!({"handle": A})).await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["detail"]["not-found"]["id"], "route");
    let r = d
        .ui()
        .header("origin", &origin)
        .post_json(path, &json!({"handle": A}))
        .await;
    assert_eq!(r.status, 401);
    for bad in [
        json!({"handle": "tty_1"}),
        json!({"handle": A, "x": 1}),
        json!({}),
    ] {
        let r = h.post_json(path, &bad).await;
        assert_eq!(r.status, 400, "{bad}");
    }
    assert_eq!(focus_calls(&d).len(), 1, "refusals send nothing");

    // Passes `parse_handle`, not `term_` + UUID: nothing sent, 503.
    let r = h.post_json(path, &json!({"handle": "term_a1"})).await;
    assert_eq!(r.status, 503);
    assert_eq!(focus_calls(&d).len(), 1);
    // Unknown handle: Orca refuses, 503.
    let r = h.post_json(path, &json!({"handle": B})).await;
    assert_eq!(r.status, 503);
    d.fake.stop();
    let r = h.post_json(path, &json!({"handle": A})).await;
    assert_eq!(r.status, 503);
    assert_eq!(r.json()["kind"], "unavailable");
    assert_eq!(
        r.json()["detail"],
        json!({"unavailable": {"reason": "orca"}})
    );
    d.fake.resume();
    d.stop();
}

/// p110 C3: a click while a focus is in flight is 503 at once, with no second Orca call.
#[tokio::test(flavor = "current_thread")]
async fn terminal_focus_in_flight_is_503() {
    let mut d = Daemon::new("focus-busy");
    d.procs = Some(support::outside_peer());
    std::fs::write(
        d.fixtures.join("terminal.list.json"),
        json!({"terminals": [{"handle": A}]}).to_string(),
    )
    .expect("terms");
    let session = support::world::seed_session(&d);
    d.start();
    let origin = format!("http://{}", d.running.as_ref().expect("up").ui_addr);
    let h = support::world::human(&d, &session).header("origin", &origin);
    let path = "/api/terminal/focus";
    d.fake.focus_delay(1500);
    let body = json!({"handle": A});

    let (first, second) = tokio::join!(h.post_json(path, &body), async {
        while focus_calls(&d).is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let t = std::time::Instant::now();
        let r = h.post_json(path, &body).await;
        (r, t.elapsed())
    });
    let (second, took) = second;
    assert_eq!(
        second.status,
        503,
        "{}",
        String::from_utf8_lossy(&second.body)
    );
    assert_eq!(
        second.json()["detail"],
        json!({"unavailable": {"reason": "orca"}})
    );
    assert!(
        took < Duration::from_millis(1000),
        "answered at once: {took:?}"
    );
    assert_eq!(
        first.status,
        204,
        "{}",
        String::from_utf8_lossy(&first.body)
    );
    assert_eq!(focus_calls(&d).len(), 1, "the busy click sends nothing");

    let r = h.post_json(path, &body).await;
    assert_eq!(r.status, 204, "free again after the first returns");
    assert_eq!(focus_calls(&d).len(), 2);
    d.stop();
}
