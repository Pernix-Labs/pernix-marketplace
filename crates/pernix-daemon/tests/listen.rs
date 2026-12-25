//! Added listen addresses (listen-addresses C4-C10): the four routes, per-listener Host/Origin,
//! remote sessions, pairing, vanish and retry, restart. Every bind goes through `FakeNet`, so
//! each "address" is a loopback ephemeral port (D6); passes run through `listen_kick`.

mod support;

use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use pernix_api::listen::Limits;
use pernix_api::netif::{FakeNet, Iface};
use pernix_engine::Clock as _;
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Reply, Target};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const A: &str = "a1";
const TS: &str = "100.101.102.103";
const LAN: &str = "192.168.1.20";
const TS6: &str = "fd7a:115c:a1e0::1";
const UNENCRYPTED: &str = "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session.";

fn ip(s: &str) -> IpAddr {
    s.parse().expect("ip")
}

fn iface(name: &str, a: &str) -> Iface {
    Iface {
        name: name.into(),
        ip: ip(a),
    }
}

fn all_ifaces() -> Vec<Iface> {
    vec![
        iface("lo0", "127.0.0.1"),
        iface("en0", LAN),
        iface("en0", "fe80::1"),
        iface("utun4", TS),
        iface("utun4", TS6),
    ]
}

/// Daemon with repo `r1`, agent terminal `a1`, a loopback session and a `FakeNet`.
fn world(tag: &str) -> (Daemon, Arc<FakeNet>, String) {
    world_with(tag, None)
}

/// `world` with added-listener limits.
fn world_with(tag: &str, limits: Option<Limits>) -> (Daemon, Arc<FakeNet>, String) {
    let mut d = Daemon::new(tag);
    d.listen_limits = limits;
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    let net = Arc::new(FakeNet::default());
    net.set_ifaces(all_ifaces());
    d.net = Some(Arc::clone(&net) as Arc<dyn pernix_api::netif::Net>);
    d.start();
    (d, net, session)
}

fn running(d: &Daemon) -> &pernix_api::Running {
    d.running.as_ref().expect("running")
}

fn port(d: &Daemon) -> u16 {
    running(d).ui_addr.port()
}

/// Client on the added listener of `a`: the fake's loopback port, `Host: <a>:<ui port>`.
fn at(d: &Daemon, net: &FakeNet, a: &str) -> Client {
    let to = net.bound(ip(a)).expect("bound");
    Client {
        target: Target::Tcp(to),
        headers: vec![("host".into(), SocketAddr::new(ip(a), port(d)).to_string())],
    }
}

async fn add(c: &Client, addr: &str, allow: bool) -> Reply {
    c.post_json(
        "/api/settings/listen",
        &json!({"addr": addr, "allowUnencrypted": allow}),
    )
    .await
}

async fn remove(c: &Client, addr: &str) -> Reply {
    c.send(
        "DELETE",
        &format!("/api/settings/listen?addr={addr}"),
        Bytes::new(),
    )
    .await
}

async fn pair(c: &Client, addr: &str) -> Reply {
    c.post_json("/api/settings/listen/pair", &json!({"addr": addr}))
        .await
}

/// `(status, refusal code, message)` of a `rule` `listen` refusal.
fn refusal(r: &Reply) -> (u16, String, String) {
    let v = r.json();
    assert_eq!(v["kind"], "rule", "{v}");
    let code = v["detail"]["rule"]["listen"]["code"]
        .as_str()
        .unwrap_or_else(|| panic!("{v}"));
    (
        r.status,
        code.into(),
        v["message"].as_str().expect("msg").into(),
    )
}

fn entry<'a>(v: &'a Value, a: &str) -> &'a Value {
    v["addrs"]
        .as_array()
        .expect("addrs")
        .iter()
        .find(|e| e["addr"] == a)
        .unwrap_or_else(|| panic!("{a} not in {v}"))
}

/// State of `a` as of the last pass.
fn state(d: &Daemon, a: &str) -> Value {
    let v = running(d).listen_view();
    let e = v
        .iter()
        .find(|e| &*e.addr == a)
        .unwrap_or_else(|| panic!("{a} not in {v:?}"));
    serde_json::to_value(e.state).expect("state")
}

/// `c` with its `Host` replaced.
fn host(c: &Client, h: &str) -> Client {
    let mut c = c.clone();
    c.headers.retain(|(k, _)| k != "host");
    c.header("host", h)
}

async fn exchange(c: &Client, token: &str) -> Reply {
    c.post_json("/api/session", &json!({"token": token})).await
}

/// Redeems `token` on `c`; the session cookie value (asserts 204).
async fn redeem(c: &Client, d: &Daemon, token: &str) -> String {
    let r = exchange(c, token).await;
    assert_eq!(r.status, 204, "{}", text(&r));
    let cookie = r.headers["set-cookie"].to_str().expect("cookie").to_owned();
    assert_eq!(
        cookie.split_once(';').map(|(_, rest)| rest),
        Some(" HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000"),
        "{cookie} (no Secure, R4.5)"
    );
    let name = format!("pernix_session_{}=", port(d));
    cookie
        .split(';')
        .next()
        .and_then(|c| c.strip_prefix(&name))
        .expect("session")
        .to_owned()
}

fn token_of(url: &str) -> &str {
    url.split_once("/open#t=").expect("open url").1
}

/// A remote session on the added listener of `a`, paired from the loopback session.
async fn remote(d: &Daemon, net: &FakeNet, h: &Client, a: &str) -> (Client, String) {
    let link = ok(&pair(h, a).await);
    let url = link["url"].as_str().expect("url");
    let c = at(d, net, a);
    let s = redeem(&c, d, token_of(url)).await;
    let cookie = format!("pernix_session_{}={s}", port(d));
    (c.header("cookie", &cookie), s)
}

/// R1.1, R3.2, R4.1: a Tailscale address serves the SPA and `/healthz` on its own Host only.
#[tokio::test(flavor = "current_thread")]
async fn tailscale_address_serves_on_its_own_host() {
    let (d, net, session) = world("listen-ts");
    let h = human(&d, &session);
    let v = ok(&h.get("/api/settings/listen").await);
    assert_eq!(v["port"], port(&d));
    assert_eq!(v["loopback"], format!("127.0.0.1:{}", port(&d)));
    assert_eq!(v["addrs"], json!([]));
    assert_eq!(v["desk"], true);
    // Loopback, link-local and nothing configured yet; by name then address.
    assert_eq!(
        v["candidates"],
        json!([
            {"addr": LAN, "iface": "en0", "tailscale": false},
            {"addr": TS, "iface": "utun4 Tailscale", "tailscale": true},
            {"addr": TS6, "iface": "utun4 Tailscale", "tailscale": true},
        ])
    );

    let v = ok(&add(&h, TS, false).await);
    let e = entry(&v, TS);
    assert_eq!(e["state"], "serving", "{v}");
    assert_eq!(e["iface"], "utun4 Tailscale");
    assert_eq!(e["tailscale"], true);
    assert_eq!(e["allowUnencrypted"], false);
    assert_eq!(e["url"], format!("http://{TS}:{}", port(&d)));
    assert!(
        v["candidates"]
            .as_array()
            .expect("c")
            .iter()
            .all(|c| c["addr"] != TS),
        "{v}"
    );

    let c = at(&d, &net, TS);
    let r = c.get("/healthz").await;
    assert_eq!(r.status, 200, "{}", text(&r));
    let r = c.get("/").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.headers["x-frame-options"], "DENY", "security headers");
    assert_eq!(c.get("/api/board").await.status, 401, "session needed");
    for h in [
        format!("127.0.0.1:{}", port(&d)),
        format!("localhost:{}", port(&d)),
        format!("{LAN}:{}", port(&d)),
        format!("{TS}:1"),
        "pernix.tailnet.ts.net".into(),
    ] {
        let r = host(&c, &h).get("/healthz").await;
        assert_eq!(r.status, 421, "{h}");
    }
    let r = c
        .clone()
        .header("origin", &format!("http://127.0.0.1:{}", port(&d)))
        .post_json("/api/session", &json!({"token": "x"}))
        .await;
    assert_eq!(err(&r, 403)["detail"]["auth"], "bad-origin");
    // Loopback keeps today's rules (R3.1).
    assert_eq!(d.ui().get("/healthz").await.status, 200);
    let r = host(&d.ui(), &format!("{TS}:{}", port(&d)))
        .get("/healthz")
        .await;
    assert_eq!(r.status, 421);

    // R7.1: `/api/system` lists it.
    let sys = ok(&h.get("/api/system").await);
    assert_eq!(sys["daemon"]["listen"][0]["addr"], TS, "{sys}");
    assert_eq!(sys["daemon"]["listen"][0]["state"], "serving");
}

/// R1.3-R1.7, R1.9, R1.12: refusals with the daemon's codes; LAN needs the permission, which
/// is stored with it; an address no interface holds is stored `absent`.
#[tokio::test(flavor = "current_thread")]
async fn refusals_permission_and_absent() {
    let (d, net, session) = world("listen-rules");
    let h = human(&d, &session);
    let r = add(&h, LAN, false).await;
    assert_eq!(
        refusal(&r),
        (409, "unencrypted-not-allowed".into(), UNENCRYPTED.into())
    );
    assert!(net.bound(ip(LAN)).is_none());
    let settings = || std::fs::read_to_string(d.data.join("settings.json")).unwrap_or_default();
    assert!(!settings().contains("listenAddrs"), "{}", settings());

    let v = ok(&add(&h, LAN, true).await);
    assert_eq!(entry(&v, LAN)["state"], "serving");
    assert_eq!(entry(&v, LAN)["allowUnencrypted"], true);
    let file: Value = serde_json::from_str(&settings()).expect("settings.json");
    assert_eq!(
        file["listenAddrs"],
        json!([{"addr": LAN, "allowUnencrypted": true}])
    );

    // R1.7: valid but on no interface.
    let v = ok(&add(&h, "100.100.1.1", true).await);
    assert_eq!(entry(&v, "100.100.1.1")["state"], "absent");
    assert!(net.bound(ip("100.100.1.1")).is_none());

    for (a, allow, want) in [
        ("localhost", false, (409, "already-on")),
        ("127.0.0.1", false, (409, "already-on")),
        ("::1", false, (409, "already-on")),
        ("pernix.local", true, (422, "invalid-address")),
        (" 10.0.0.1", true, (422, "invalid-address")),
        ("0.0.0.0", true, (422, "address-not-allowed")),
        ("fe80::1", true, (422, "address-not-allowed")),
        (LAN, true, (409, "duplicate")),
    ] {
        let (status, code, _) = refusal(&add(&h, a, allow).await);
        assert_eq!((status, code.as_str()), want, "{a}");
    }
    for (a, want) in [
        ("127.0.0.1", (409, "loopback-fixed")),
        ("10.9.9.9", (404, "not-configured")),
        ("nope", (422, "invalid-address")),
    ] {
        let (status, code, _) = refusal(&remove(&h, a).await);
        assert_eq!((status, code.as_str()), want, "{a}");
    }
    assert_eq!(remove(&h, "").await.status, 422);
    assert_eq!(
        h.send("DELETE", "/api/settings/listen", Bytes::new())
            .await
            .status,
        400
    );
    let (status, code, _) = refusal(&pair(&h, "100.100.1.1").await);
    assert_eq!((status, code.as_str()), (409, "not-serving"));
    let (status, code, _) = refusal(&pair(&h, "10.9.9.9").await);
    assert_eq!((status, code.as_str()), (409, "not-serving"));
    let (status, code, _) = refusal(&pair(&h, "x").await);
    assert_eq!((status, code.as_str()), (422, "invalid-address"));

    // R1.9: 16 at most.
    for i in 0..14 {
        ok(&add(&h, &format!("100.100.2.{i}"), true).await);
    }
    let (status, code, _) = refusal(&add(&h, "100.100.3.1", true).await);
    assert_eq!((status, code.as_str()), (409, "too-many"));
}

/// R1.8: an agent reads the list but every change and pairing is `human-only`.
#[tokio::test(flavor = "current_thread")]
async fn agent_is_refused_human_only() {
    let (d, _net, session) = world("listen-agent");
    ok(&add(&human(&d, &session), TS, false).await);
    let ag = agent(&d, A);
    assert_eq!(
        ok(&ag.get("/api/settings/listen").await)["addrs"][0]["addr"],
        TS
    );
    for (r, action) in [
        (add(&ag, LAN, true).await, "set-listen-addrs"),
        (remove(&ag, TS).await, "set-listen-addrs"),
        (pair(&ag, TS).await, "mint-session"),
    ] {
        let e = err(&r, 403);
        assert_eq!(e["detail"]["rule"]["human-only"]["action"], action, "{e}");
    }
    assert_eq!(running(&d).listen_view().len(), 1);
}

/// RL12, RL13, R4.2-R4.9, DD6, DD9: pairing from the CLI and a loopback session; the token
/// works once and only on its own listener; the remote session has parity except exposure.
#[tokio::test(flavor = "current_thread")]
async fn pairing_and_remote_session_parity() {
    let (d, net, session) = world("listen-pair");
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    let cli = d.cli();

    let link = ok(&pair(&cli, TS).await);
    let url = link["url"].as_str().expect("url").to_owned();
    let prefix = format!("http://{TS}:{}/open#t=", port(&d));
    assert!(url.starts_with(&prefix), "{url}");
    assert_eq!(token_of(&url).len(), 64);
    let qr = link["qr"].as_array().expect("qr");
    assert!(
        qr.len() >= 21
            && qr
                .iter()
                .all(|r| r.as_str().expect("row").len() == qr.len())
    );
    assert_eq!(
        link["expiresAt"].as_i64(),
        Some(d.clock.now().0 + 60_000),
        "{link}"
    );

    // DD6: a pairing token does not redeem on loopback (and is burnt), nor a loopback token here.
    let r = exchange(&d.ui(), token_of(&url)).await;
    assert_eq!(err(&r, 401)["detail"]["auth"], "link-invalid");
    let c = at(&d, &net, TS);
    let r = exchange(&c, token_of(&url)).await;
    assert_eq!(err(&r, 401)["detail"]["auth"], "link-invalid");
    let desk = running(&d).issue_open_token();
    let r = exchange(&c, &desk).await;
    assert_eq!(err(&r, 401)["detail"]["auth"], "link-invalid");

    let (phone, sid) = remote(&d, &net, &h, TS).await;
    let v = ok(&phone.get("/api/settings/listen").await);
    assert_eq!(v["desk"], false, "{v}");
    assert_eq!(ok(&h.get("/api/settings/listen").await)["desk"], true);
    assert_eq!(ok(&cli.get("/api/settings/listen").await)["desk"], true);
    // A loopback session sent to the added listener is still refused there (R1.13).
    let desk_there =
        at(&d, &net, TS).header("cookie", &format!("pernix_session_{}={session}", port(&d)));

    // Parity: the remote session runs the human flow up to a doc approval.
    let id = create(&phone, "rp", "spec", "From the phone").await;
    let file = md(&phone, &id, "requirements.md", "r\n").await;
    let up = json!({"kind": "upload-doc", "doc": "requirements", "file": file});
    ok(&cmd(&phone, &id, "rp-u", &up).await);
    ok(&cmd(
        &phone,
        &id,
        "rp-s",
        &json!({"kind": "submit-doc", "doc": "requirements"}),
    )
    .await);
    let approve = json!({"kind": "approve-doc", "doc": "requirements", "hash": file["hash"],
        "via": "ui", "quote": null});
    ok(&cmd(&phone, &id, "rp-a", &approve).await);
    ok(&phone
        .put_json("/api/settings/auto-merge", &json!({"on": true}))
        .await);

    // RL13: no exposure change from the phone or on the added listener.
    for c in [&phone, &desk_there] {
        for r in [
            add(c, LAN, true).await,
            remove(c, TS).await,
            pair(c, TS).await,
            c.send("DELETE", "/api/session", Bytes::new()).await,
        ] {
            let (status, code, msg) = refusal(&r);
            assert_eq!((status, code.as_str()), (403, "loopback-only"));
            assert_eq!(
                msg,
                "Change network access from the computer running Pernix."
            );
        }
    }
    // Loopback UI keeps today's 404 for revoke-all.
    let r = h.send("DELETE", "/api/session", Bytes::new()).await;
    assert_eq!(err(&r, 404)["detail"]["not-found"]["id"], "route");

    // R4.9: no token or session id in `/api/system` or `Debug`.
    let pairing = ok(&pair(&h, TS).await)["url"]
        .as_str()
        .expect("url")
        .to_owned();
    let sys = text(&h.get("/api/system").await);
    let dbg = format!("{:?}", running(&d));
    for secret in [
        token_of(&url),
        token_of(&pairing),
        sid.as_str(),
        session.as_str(),
    ] {
        assert!(
            !sys.contains(secret) && !dbg.contains(secret),
            "secret leaked"
        );
    }

    // R4.8: revoke-all from the CLI ends the remote session too.
    assert_eq!(
        ok(&cli.send("DELETE", "/api/session", Bytes::new()).await)["revoked"],
        2
    );
    assert_eq!(phone.get("/api/board").await.status, 401);
}

/// One raw `GET /api/events` on `to`; returns the stream after its 200 head.
async fn sse(to: SocketAddr, host: &str, cookie: &str) -> tokio::net::TcpStream {
    let mut s = tokio::net::TcpStream::connect(to).await.expect("connect");
    let req = format!("GET /api/events HTTP/1.1\r\nhost: {host}\r\ncookie: {cookie}\r\n\r\n");
    s.write_all(req.as_bytes()).await.expect("write");
    let mut buf = [0u8; 1024];
    let n = s.read(&mut buf).await.expect("read head");
    let head = String::from_utf8_lossy(&buf[..n]);
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    s
}

/// Reads until the peer closes; `true` when it does within `wait`.
async fn closes(s: &mut tokio::net::TcpStream, wait: Duration) -> bool {
    let end = Instant::now() + wait;
    let mut buf = [0u8; 4096];
    while Instant::now() < end {
        match tokio::time::timeout(end - Instant::now(), s.read(&mut buf)).await {
            Ok(Ok(0) | Err(_)) => return true,
            Ok(Ok(_)) => {}
            Err(_) => return false,
        }
    }
    false
}

/// R1.2: remove stops accepting and closes an open SSE stream on that address.
#[tokio::test(flavor = "current_thread")]
async fn remove_closes_open_streams() {
    let (d, net, session) = world("listen-remove");
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    let (_phone, sid) = remote(&d, &net, &h, TS).await;
    let to = net.bound(ip(TS)).expect("bound");
    let host = format!("{TS}:{}", port(&d));
    let cookie = format!("pernix_session_{}={sid}", port(&d));
    let mut s = sse(to, &host, &cookie).await;
    let mut loopback = Sse::open(&d, &session, None).await;

    let v = ok(&remove(&h, TS).await);
    assert_eq!(v["addrs"], json!([]));
    assert!(
        closes(&mut s, Duration::from_secs(2)).await,
        "stream left open"
    );
    let settings = std::fs::read_to_string(d.data.join("settings.json")).expect("settings");
    let file: Value = serde_json::from_str(&settings).expect("json");
    assert_eq!(file["listenAddrs"], json!([]), "{settings}");
    let end = Instant::now() + Duration::from_secs(2);
    while tokio::net::TcpStream::connect(to).await.is_ok() {
        assert!(Instant::now() < end, "still accepting");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // Loopback streams are untouched.
    ok(&h
        .put_json("/api/settings/auto-merge", &json!({"on": true}))
        .await);
    assert!(
        loopback.next(SHORT).await.is_some(),
        "loopback stream closed"
    );
    assert!(running(&d).listen_view().is_empty());
}

/// R2.3, R2.4, G3: a vanished address goes `absent` on the next pass and closes, others keep
/// serving; it serves again when it returns.
#[tokio::test(flavor = "current_thread")]
async fn vanish_and_return() {
    let (d, net, session) = world("listen-vanish");
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    ok(&add(&h, LAN, true).await);
    let (_phone, sid) = remote(&d, &net, &h, TS).await;
    let cookie = format!("pernix_session_{}={sid}", port(&d));
    let mut s = sse(
        net.bound(ip(TS)).expect("bound"),
        &format!("{TS}:{}", port(&d)),
        &cookie,
    )
    .await;

    net.set_ifaces(vec![iface("en0", LAN)]);
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "absent");
    assert_eq!(state(&d, LAN), "serving");
    assert!(
        closes(&mut s, Duration::from_secs(2)).await,
        "stream left open"
    );
    assert_eq!(at(&d, &net, LAN).get("/healthz").await.status, 200);
    assert_eq!(d.ui().get("/healthz").await.status, 200);
    let v = ok(&h.get("/api/settings/listen").await);
    assert_eq!(entry(&v, TS)["state"], "absent", "entry kept");
    let (status, code, _) = refusal(&pair(&h, TS).await);
    assert_eq!((status, code.as_str()), (409, "not-serving"));

    net.set_ifaces(all_ifaces());
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "serving");
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
    // The remote session survives the outage.
    let phone = at(&d, &net, TS).header("cookie", &cookie);
    assert_eq!(phone.get("/api/board").await.status, 200);
}

/// R2.2, R2.3: bind errors become states, retried each pass.
#[tokio::test(flavor = "current_thread")]
async fn bind_errors_retry() {
    let (d, net, session) = world("listen-bind");
    let h = human(&d, &session);
    net.fail_bind(ip(TS), Some(ErrorKind::AddrInUse));
    let v = ok(&add(&h, TS, false).await);
    assert_eq!(entry(&v, TS)["state"], "addr-in-use");
    for (k, want) in [
        (ErrorKind::PermissionDenied, "permission-denied"),
        (ErrorKind::AddrNotAvailable, "bind-failed"),
    ] {
        net.fail_bind(ip(TS), Some(k));
        running(&d).listen_kick();
        assert_eq!(state(&d, TS), want);
    }
    assert_eq!(d.ui().get("/healthz").await.status, 200);
    net.fail_bind(ip(TS), None);
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "serving");
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
}

/// R2.1, R2.7: a restart binds the stored list before `start` returns, on the new port.
#[tokio::test(flavor = "current_thread")]
async fn restart_binds_stored_list_on_new_port() {
    let (mut d, net, session) = world("listen-restart");
    ok(&add(&human(&d, &session), TS, false).await);
    let before = port(&d);
    d.stop();
    d.start();
    assert_ne!(port(&d), before, "fresh ephemeral port");
    let v = running(&d).listen_view();
    assert_eq!(v.len(), 1);
    assert_eq!(serde_json::to_value(v[0].state).expect("s"), "serving");
    assert_eq!(&*v[0].url, format!("http://{TS}:{}", port(&d)));
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
    let r = host(&at(&d, &net, TS), &format!("{TS}:{before}"))
        .get("/healthz")
        .await;
    assert_eq!(r.status, 421, "old port refused");
}

/// R1.10: a failed `settings.json` write binds nothing and stores nothing.
#[tokio::test(flavor = "current_thread")]
async fn failed_write_changes_nothing() {
    let (d, net, session) = world("listen-write");
    let h = human(&d, &session);
    // A directory where the temp file goes fails the write.
    std::fs::create_dir(d.data.join("settings.json.tmp")).expect("block tmp");
    let r = add(&h, TS, false).await;
    assert_eq!(r.json()["kind"], "store", "{}", text(&r));
    assert!(net.bound(ip(TS)).is_none());
    assert!(running(&d).listen_view().is_empty());
    assert_eq!(ok(&h.get("/api/settings/listen").await)["addrs"], json!([]));
}

/// IPv6: canonical text, bracketed URL and Host, pairing link bracketed.
#[tokio::test(flavor = "current_thread")]
async fn ipv6_tailscale_address() {
    let (d, net, session) = world("listen-v6");
    let h = human(&d, &session);
    let v = ok(&add(&h, "fd7a:115c:a1e0:0:0:0:0:1", false).await);
    let e = entry(&v, TS6);
    assert_eq!(e["state"], "serving", "{v}");
    assert_eq!(e["url"], format!("http://[{TS6}]:{}", port(&d)));
    let (status, code, _) = refusal(&add(&h, TS6, false).await);
    assert_eq!((status, code.as_str()), (409, "duplicate"));
    let c = at(&d, &net, TS6);
    assert_eq!(c.get("/healthz").await.status, 200);
    let bare = host(&c, &format!("{TS6}:{}", port(&d)));
    assert_eq!(bare.get("/healthz").await.status, 421);
    let link = ok(&pair(&h, TS6).await);
    let url = link["url"].as_str().expect("url");
    assert!(
        url.starts_with(&format!("http://[{TS6}]:{}/open#t=", port(&d))),
        "{url}"
    );
    redeem(&c, &d, token_of(url)).await;
    ok(&remove(&h, "FD7A:115C:A1E0::1").await);
}

/// RL13: a phone's remote session taken to the loopback listener still may not change
/// exposure, and `desk` is false there.
#[tokio::test(flavor = "current_thread")]
async fn remote_session_on_loopback_is_loopback_only() {
    let (d, net, session) = world("listen-remote-lo");
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    let (_phone, sid) = remote(&d, &net, &h, TS).await;
    let lo = d
        .ui()
        .header("cookie", &format!("pernix_session_{}={sid}", port(&d)));
    let v = ok(&lo.get("/api/settings/listen").await);
    assert_eq!(v["desk"], false, "{v}");
    for r in [
        add(&lo, LAN, true).await,
        remove(&lo, TS).await,
        pair(&lo, TS).await,
    ] {
        let (status, code, _) = refusal(&r);
        assert_eq!((status, code.as_str()), (403, "loopback-only"));
    }
    assert_eq!(running(&d).listen_view().len(), 1);
}

/// RL14 ruling (review F3): a Tailscale-range address is Tailscale only while a Tailscale-named
/// interface holds it. CGNAT on `en0`, or an address no interface holds, needs the permission
/// and is never labeled Tailscale.
#[tokio::test(flavor = "current_thread")]
async fn cgnat_on_other_interface_is_not_tailscale() {
    const CG: &str = "100.70.0.5";
    let (d, net, session) = world("listen-cgnat");
    net.set_ifaces(vec![iface("en0", CG), iface("tailscale0", TS)]);
    let h = human(&d, &session);
    let v = ok(&h.get("/api/settings/listen").await);
    assert_eq!(
        v["candidates"],
        json!([
            {"addr": CG, "iface": "en0", "tailscale": false},
            {"addr": TS, "iface": "tailscale0 Tailscale", "tailscale": true},
        ])
    );
    for a in [CG, "100.100.1.1"] {
        let r = add(&h, a, false).await;
        assert_eq!(
            refusal(&r),
            (409, "unencrypted-not-allowed".into(), UNENCRYPTED.into()),
            "{a}"
        );
    }
    let v = ok(&add(&h, CG, true).await);
    let e = entry(&v, CG);
    assert_eq!(e["state"], "serving", "{v}");
    assert_eq!(e["iface"], "en0");
    assert_eq!(e["tailscale"], false);
    assert_eq!(e["allowUnencrypted"], true);
    let v = ok(&add(&h, TS, false).await);
    let e = entry(&v, TS);
    assert_eq!(e["iface"], "tailscale0 Tailscale");
    assert_eq!(e["tailscale"], true);
    assert_eq!(e["allowUnencrypted"], false);
}

/// RL4, R2.8: a restart with `utun4` gone keeps the Tailscale entry, stored and shown `absent`
/// without the permission, and it serves when `utun4` returns.
#[tokio::test(flavor = "current_thread")]
async fn restart_without_utun4_keeps_entry_absent() {
    let (mut d, net, session) = world("listen-restart-absent");
    ok(&add(&human(&d, &session), TS, false).await);
    d.stop();
    net.set_ifaces(vec![iface("lo0", "127.0.0.1"), iface("en0", LAN)]);
    d.start();
    let file: Value = serde_json::from_slice(
        &std::fs::read(d.data.join("settings.json")).expect("settings.json"),
    )
    .expect("json");
    assert_eq!(file["listenAddrs"], json!([{"addr": TS}]), "{file}");
    let v = ok(&human(&d, &session).get("/api/settings/listen").await);
    let e = entry(&v, TS);
    assert_eq!(e["state"], "absent", "{v}");
    assert_eq!(e["allowUnencrypted"], false);

    net.set_ifaces(all_ifaces());
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "serving");
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
}

/// A raw connection to `to` that sent one keep-alive `GET /healthz` and read its 200.
async fn kept(to: SocketAddr, host: &str) -> tokio::net::TcpStream {
    let mut s = tokio::net::TcpStream::connect(to).await.expect("connect");
    let req = format!("GET /healthz HTTP/1.1\r\nhost: {host}\r\n\r\n");
    s.write_all(req.as_bytes()).await.expect("write");
    let mut buf = [0u8; 1024];
    let n = tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf))
        .await
        .expect("answer in time")
        .expect("read");
    let head = String::from_utf8_lossy(&buf[..n]);
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    s
}

/// One `GET /healthz` on a fresh raw connection: `true` when it answers 200.
async fn served(to: SocketAddr, host: &str) -> bool {
    let Ok(mut s) = tokio::net::TcpStream::connect(to).await else {
        return false;
    };
    let req = format!("GET /healthz HTTP/1.1\r\nhost: {host}\r\n\r\n");
    if s.write_all(req.as_bytes()).await.is_err() {
        return false;
    }
    let mut buf = [0u8; 64];
    let read = tokio::time::timeout(Duration::from_secs(2), s.read(&mut buf)).await;
    matches!(read, Ok(Ok(n)) if buf[..n].starts_with(b"HTTP/1.1 200"))
}

/// Review F1: one cap across every added listener; a socket past it is closed unanswered while
/// loopback and the CLI socket keep answering; a freed slot serves again.
#[tokio::test(flavor = "current_thread")]
async fn added_listeners_share_one_connection_cap() {
    let limits = Limits {
        conns: 4,
        non_tailscale: 4,
        header_read: Duration::from_secs(60),
    };
    let (d, net, session) = world_with("listen-cap", Some(limits));
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    ok(&add(&h, LAN, true).await);
    let (_phone, sid) = remote(&d, &net, &h, TS).await;
    let (ts, lan) = (
        net.bound(ip(TS)).expect("ts"),
        net.bound(ip(LAN)).expect("lan"),
    );
    let (ts_host, lan_host) = (format!("{TS}:{}", port(&d)), format!("{LAN}:{}", port(&d)));
    // The pairing client's connections are gone before the cap fills.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let cookie = format!("pernix_session_{}={sid}", port(&d));
    let _sse = sse(ts, &ts_host, &cookie).await;
    let mut held = vec![
        kept(lan, &lan_host).await,
        kept(lan, &lan_host).await,
        kept(ts, &ts_host).await,
    ];
    for (to, host) in [(lan, &lan_host), (ts, &ts_host)] {
        let mut s = tokio::net::TcpStream::connect(to).await.expect("connect");
        let req = format!("GET /healthz HTTP/1.1\r\nhost: {host}\r\n\r\n");
        let _ = s.write_all(req.as_bytes()).await;
        assert!(
            closes(&mut s, Duration::from_secs(2)).await,
            "{host}: served past the cap"
        );
    }
    assert_eq!(d.ui().get("/healthz").await.status, 200);
    assert_eq!(d.cli().get("/healthz").await.status, 200);

    drop(held.pop());
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if served(ts, &ts_host).await {
            break;
        }
        assert!(Instant::now() < end, "slot not freed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Review F1: on an added listener a socket that sends nothing, a partial request head, or
/// idles after a keep-alive response is closed after `header_read`; an SSE stream and an idle
/// loopback socket stay open.
#[tokio::test(flavor = "current_thread")]
async fn added_listener_closes_idle_and_slow_sockets() {
    let limits = Limits {
        conns: 64,
        non_tailscale: 64,
        header_read: Duration::from_millis(300),
    };
    let (d, net, session) = world_with("listen-idle", Some(limits));
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    let (_phone, sid) = remote(&d, &net, &h, TS).await;
    let to = net.bound(ip(TS)).expect("bound");
    let host = format!("{TS}:{}", port(&d));
    let cookie = format!("pernix_session_{}={sid}", port(&d));
    let mut stream = sse(to, &host, &cookie).await;
    let mut loopback = tokio::net::TcpStream::connect(running(&d).ui_addr)
        .await
        .expect("loopback");

    let mut silent = tokio::net::TcpStream::connect(to).await.expect("connect");
    let mut partial = tokio::net::TcpStream::connect(to).await.expect("connect");
    partial
        .write_all(format!("GET /healthz HTTP/1.1\r\nhost: {host}\r\n").as_bytes())
        .await
        .expect("write");
    let mut idle = kept(to, &host).await;
    for (name, s) in [
        ("silent", &mut silent),
        ("partial", &mut partial),
        ("keep-alive", &mut idle),
    ] {
        assert!(closes(s, Duration::from_secs(5)).await, "{name} left open");
    }
    assert!(
        !closes(&mut stream, Duration::from_millis(1500)).await,
        "SSE stream closed"
    );
    assert!(
        !closes(&mut loopback, Duration::from_millis(100)).await,
        "loopback idle socket closed"
    );
}

/// TS's Tailscale range held by `en0`, not `utun4`.
fn ts_on_en0() -> Vec<Iface> {
    vec![
        iface("lo0", "127.0.0.1"),
        iface("en0", LAN),
        iface("en0", TS),
    ]
}

/// Re-review F1 (RL15 at bind time): an entry without the permission whose address moves to a
/// non-Tailscale interface stops serving, closes its connections and shows `not-tailscale`;
/// the entry is kept and serves again back on `utun4`.
#[tokio::test(flavor = "current_thread")]
async fn tailscale_entry_moved_off_tailscale_stops_serving() {
    let (d, net, session) = world("listen-not-ts");
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    assert_eq!(state(&d, TS), "serving");
    let (_phone, sid) = remote(&d, &net, &h, TS).await;
    let cookie = format!("pernix_session_{}={sid}", port(&d));
    let to = net.bound(ip(TS)).expect("bound");
    let ts_host = format!("{TS}:{}", port(&d));
    let mut s = sse(to, &ts_host, &cookie).await;

    net.set_ifaces(ts_on_en0());
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "not-tailscale");
    assert!(
        closes(&mut s, Duration::from_secs(2)).await,
        "stream left open"
    );
    assert!(
        !served(to, &ts_host).await,
        "served on en0 without permission"
    );
    let v = ok(&h.get("/api/settings/listen").await);
    let e = entry(&v, TS);
    assert_eq!(e["state"], "not-tailscale", "{v}");
    assert_eq!(e["iface"], "en0");
    assert_eq!(e["tailscale"], false);
    assert_eq!(e["allowUnencrypted"], false);
    let (status, code, _) = refusal(&pair(&h, TS).await);
    assert_eq!((status, code.as_str()), (409, "not-serving"));
    // A second pass on en0 still does not bind.
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "not-tailscale");
    assert_eq!(net.bound(ip(TS)), Some(to), "rebound on en0");

    net.set_ifaces(all_ifaces());
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "serving");
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
}

/// Re-review F1: a restart with the stored Tailscale entry's address on `en0` never binds it.
#[tokio::test(flavor = "current_thread")]
async fn restart_with_tailscale_entry_on_en0_never_binds() {
    let (mut d, net, session) = world("listen-not-ts-restart");
    ok(&add(&human(&d, &session), TS, false).await);
    let before = net.bound(ip(TS)).expect("bound");
    d.stop();
    net.set_ifaces(ts_on_en0());
    d.start();
    assert_eq!(state(&d, TS), "not-tailscale");
    assert_eq!(net.bound(ip(TS)), Some(before), "bound on en0 at start");
    let file: Value = serde_json::from_slice(
        &std::fs::read(d.data.join("settings.json")).expect("settings.json"),
    )
    .expect("json");
    assert_eq!(file["listenAddrs"], json!([{"addr": TS}]), "{file}");
}

/// Daemon started with `settings.json` holding `listen` (a hand edit) and `ifaces` present.
fn hand_edited(tag: &str, listen: &Value, ifaces: Vec<Iface>) -> (Daemon, Arc<FakeNet>, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    std::fs::write(
        d.data.join("settings.json"),
        json!({ "listenAddrs": [listen] }).to_string(),
    )
    .expect("settings.json");
    let net = Arc::new(FakeNet::default());
    net.set_ifaces(ifaces);
    d.net = Some(Arc::clone(&net) as Arc<dyn pernix_api::netif::Net>);
    d.start();
    (d, net, session)
}

/// Re-review F1: a hand-edited entry without the permission, its address on `en0` at start,
/// is kept and shown `not-tailscale`, never bound; with the permission it serves (design (c)).
#[tokio::test(flavor = "current_thread")]
async fn hand_edited_tailscale_entry_on_en0_never_binds() {
    let (d, net, session) = hand_edited("listen-not-ts-hand", &json!({"addr": TS}), ts_on_en0());
    assert_eq!(state(&d, TS), "not-tailscale");
    assert!(net.bound(ip(TS)).is_none(), "bound on en0");
    let v = ok(&human(&d, &session).get("/api/settings/listen").await);
    assert_eq!(entry(&v, TS)["state"], "not-tailscale", "{v}");

    let (d, net, session) = hand_edited(
        "listen-not-ts-hand-allow",
        &json!({"addr": TS, "allowUnencrypted": true}),
        ts_on_en0(),
    );
    assert_eq!(state(&d, TS), "serving");
    let v = ok(&human(&d, &session).get("/api/settings/listen").await);
    let e = entry(&v, TS);
    assert_eq!(e["state"], "serving", "{v}");
    assert_eq!(e["iface"], "en0");
    assert_eq!(e["tailscale"], false);
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
}

/// Re-review 3 F1: an address held by `utun4` and `en0` at once is not Tailscale, whichever
/// interface is listed first: the add without the permission is refused and a stored entry
/// without it never binds.
#[tokio::test(flavor = "current_thread")]
async fn tailscale_address_also_on_en0_is_not_tailscale() {
    let both = |ts_first: bool| {
        let (ts, en) = (iface("utun4", TS), iface("en0", TS));
        let pair = if ts_first { [ts, en] } else { [en, ts] };
        let mut v = vec![iface("lo0", "127.0.0.1"), iface("en0", LAN)];
        v.extend(pair);
        v
    };
    for ts_first in [true, false] {
        let (d, net, session) = world(&format!("listen-both-add-{ts_first}"));
        net.set_ifaces(both(ts_first));
        let h = human(&d, &session);
        let (status, code, _) = refusal(&add(&h, TS, false).await);
        assert_eq!(
            (status, code.as_str()),
            (409, "unencrypted-not-allowed"),
            "{ts_first}"
        );
        assert!(net.bound(ip(TS)).is_none(), "bound at add, {ts_first}");

        let (d, net, session) = hand_edited(
            &format!("listen-both-bind-{ts_first}"),
            &json!({"addr": TS}),
            both(ts_first),
        );
        assert_eq!(state(&d, TS), "not-tailscale", "{ts_first}");
        assert!(net.bound(ip(TS)).is_none(), "bound at start, {ts_first}");
        let v = ok(&human(&d, &session).get("/api/settings/listen").await);
        let e = entry(&v, TS);
        assert_eq!(e["tailscale"], false, "{v}");
        assert_eq!(e["state"], "not-tailscale", "{v}");
    }
}

/// Security review 3 F1: every non-Tailscale address shares one cap under the total, so LAN
/// addresses together cannot take the slots left for Tailscale; loopback and the CLI keep
/// answering.
#[tokio::test(flavor = "current_thread")]
async fn lan_addresses_share_one_cap_below_tailscale() {
    const LAN2: &str = "10.0.0.5";
    let limits = Limits {
        conns: 4,
        non_tailscale: 2,
        header_read: Duration::from_secs(60),
    };
    let (d, net, session) = world_with("listen-lancap", Some(limits));
    let mut ifaces = all_ifaces();
    ifaces.push(iface("en1", LAN2));
    net.set_ifaces(ifaces);
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    ok(&add(&h, LAN, true).await);
    ok(&add(&h, LAN2, true).await);
    let (ts, lan, lan2) = (
        net.bound(ip(TS)).expect("ts"),
        net.bound(ip(LAN)).expect("lan"),
        net.bound(ip(LAN2)).expect("lan2"),
    );
    let ts_host = format!("{TS}:{}", port(&d));
    let (lan_host, lan2_host) = (
        format!("{LAN}:{}", port(&d)),
        format!("{LAN2}:{}", port(&d)),
    );
    let _held = [kept(lan, &lan_host).await, kept(lan2, &lan2_host).await];
    for (to, host) in [(lan, &lan_host), (lan2, &lan2_host)] {
        let mut s = tokio::net::TcpStream::connect(to).await.expect("connect");
        let req = format!("GET /healthz HTTP/1.1\r\nhost: {host}\r\n\r\n");
        let _ = s.write_all(req.as_bytes()).await;
        assert!(
            closes(&mut s, Duration::from_secs(2)).await,
            "{host}: served past the non-Tailscale cap"
        );
    }
    assert!(served(ts, &ts_host).await, "Tailscale locked out");
    assert_eq!(d.ui().get("/healthz").await.status, 200);
    assert_eq!(d.cli().get("/healthz").await.status, 200);
}

/// Security review 3 F2: a Tailscale address binds to its interface, a LAN address to none; an
/// address that moves between them is rebound with the new interface.
#[tokio::test(flavor = "current_thread")]
async fn tailscale_bind_names_its_interface() {
    let (d, net, session) = world("listen-boundif");
    let h = human(&d, &session);
    ok(&add(&h, TS, false).await);
    ok(&add(&h, LAN, true).await);
    assert_eq!(net.bound_iface(ip(TS)).as_deref(), Some("utun4"));
    assert_eq!(net.bound_iface(ip(LAN)), None);

    // TS's range on en0, with the permission: served there, bound to no interface.
    ok(&remove(&h, TS).await);
    net.set_ifaces(ts_on_en0());
    running(&d).listen_kick();
    ok(&add(&h, TS, true).await);
    assert_eq!(state(&d, TS), "serving");
    assert_eq!(net.bound_iface(ip(TS)), None);

    net.set_ifaces(all_ifaces());
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "serving");
    assert_eq!(
        net.bound_iface(ip(TS)).as_deref(),
        Some("utun4"),
        "moved to utun4, still unbound"
    );
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
}

/// Foreman #139 F1: a Tailscale restart recreates utunN under a new index with the same name and
/// address; the interface-bound listener is rebound, a pass with no change keeps it.
#[tokio::test(flavor = "current_thread")]
async fn tailscale_rebinds_when_interface_index_changes() {
    let (d, net, session) = world("listen-ifindex");
    let h = human(&d, &session);
    net.set_index("utun4", 7);
    ok(&add(&h, TS, false).await);
    let first = net.bound(ip(TS)).expect("bound");
    running(&d).listen_kick();
    assert_eq!(net.bound(ip(TS)), Some(first), "same index, rebound");

    net.set_index("utun4", 9);
    running(&d).listen_kick();
    assert_eq!(state(&d, TS), "serving");
    assert_ne!(net.bound(ip(TS)), Some(first), "new index, not rebound");
    assert_eq!(net.bound_iface(ip(TS)).as_deref(), Some("utun4"));
    assert_eq!(at(&d, &net, TS).get("/healthz").await.status, 200);
}
