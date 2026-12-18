//! C1: `POST /api/daemon/stop` needs the CLI listener and token, then drains and commits.
//! `stop_logs_actor_line` runs a real `pernixd` process with `--log-file`.

mod support;

use std::time::Duration;

use bytes::Bytes;
use support::world::*;
use support::{Client, Daemon};
#[cfg(unix)]
use support::{Proc, Scratch, peer, peer_json, wait_line};

const STOP: &str = "/api/daemon/stop";

fn without_token(d: &Daemon) -> Client {
    let mut c = d.cli();
    c.headers.retain(|(k, _)| k != "x-pernix-token");
    c
}

async fn still_up(d: &Daemon) {
    assert_eq!(d.cli().get("/healthz").await.status, 200);
    assert_eq!(d.ui().get("/healthz").await.status, 200);
}

#[tokio::test(flavor = "current_thread")]
async fn stop_without_token_refused() {
    let mut d = Daemon::new("stop-none");
    d.start();
    let r = without_token(&d).send("POST", STOP, Bytes::new()).await;
    let e = err(&r, 401);
    assert_eq!(e["kind"], "auth", "{e}");
    assert_eq!(e["detail"]["auth"], "missing-token", "{e}");
    still_up(&d).await;
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn stop_wrong_token_refused() {
    let mut d = Daemon::new("stop-wrong");
    d.start();
    let r = without_token(&d)
        .header("x-pernix-token", &"0".repeat(64))
        .send("POST", STOP, Bytes::new())
        .await;
    let e = err(&r, 401);
    assert_eq!(e["kind"], "auth", "{e}");
    assert_eq!(e["detail"]["auth"], "bad-token", "{e}");
    still_up(&d).await;
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn stop_on_ui_listener_not_found() {
    let mut d = Daemon::new("stop-ui");
    let session = seed_session(&d);
    d.start();
    let port = d.running.as_ref().expect("up").ui_addr.port();
    let r = human(&d, &session)
        .header("origin", &format!("http://127.0.0.1:{port}"))
        .send("POST", STOP, Bytes::new())
        .await;
    assert_eq!(err(&r, 404)["kind"], "not-found");
    still_up(&d).await;
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn stop_with_token_drains_and_commits() {
    let mut d = Daemon::new("stop-ok");
    let main = one_repo(&d, "alice", &["a1"]);
    d.procs = Some(support::outside_peer());
    d.start();
    let c = d.cli();
    create(&c, "k1", "task", "Before stop").await;
    let pernix = |d: &Daemon| {
        let out = d
            .scratch
            .git(&main, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let before = pernix(&d);
    let s = ok(&c.get("/api/system").await);
    assert_eq!(s["sync"]["commitsWaiting"], 1, "{s}");

    let r = c.send("POST", STOP, Bytes::new()).await;
    assert_eq!(r.status, 204, "{}", text(&r));

    let running = d.running.take().expect("up");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(running.wait());
    });
    rx.recv_timeout(Duration::from_secs(20))
        .expect("daemon thread ended")
        .expect("clean exit");
    assert_ne!(pernix(&d), before, "final commit on shutdown");
}

/// it_da5f77d088: a repo open holds the core; a stop by an agent does not wait for it.
#[tokio::test(flavor = "current_thread")]
#[allow(clippy::await_holding_lock, reason = "the held core is the case")]
async fn agent_stop_never_waits_for_the_core() {
    let mut d = Daemon::new("stop-agent");
    one_repo(&d, "alice", &["a1"]);
    d.start();
    let core = d.running.as_ref().expect("up").core().expect("core");
    let held = core.lock().expect("core lock");
    let c = agent(&d, "a1");
    let r = tokio::time::timeout(Duration::from_secs(20), c.send("POST", STOP, Bytes::new()))
        .await
        .expect("stop waited for the core");
    assert_eq!(r.status, 204, "{}", text(&r));
    drop(held);
}

/// `DaemonInfo` keys before P8 plus `startsAtLogin`'s new type only (DS4: no stop field).
#[cfg(unix)]
const DAEMON_KEYS: [&str; 10] = [
    "build",
    "cliSocket",
    "host",
    "orcaInstallDir",
    "startsAtLogin",
    "ui",
    "uiAddr",
    "uptimeMs",
    "version",
    "web",
];

/// DS4 ruling: one exact log line per stop, nothing new in System status.
#[cfg(unix)]
#[test]
fn stop_logs_actor_line() {
    let s = Scratch::new("stop-line");
    let data = s.root.join("data");
    let log = s.root.join("pernixd.log");
    let mut p = Proc::spawn(
        &s,
        &data,
        &[std::ffi::OsStr::new("--log-file"), log.as_os_str()],
    );
    p.wait_up();
    let before = peer_json(&data, "/api/system");
    let mut keys: Vec<&str> = before["daemon"]
        .as_object()
        .expect("daemon")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, DAEMON_KEYS, "{before}");

    let (status, body) = peer(&data, "POST", STOP);
    assert_eq!(status, 204, "{body}");
    assert!(p.wait_exit().success());
    let line = wait_line(&log, "pernixd: stop requested by human (cli-human)");
    assert!(support::timestamped(&line), "{line}");
}
