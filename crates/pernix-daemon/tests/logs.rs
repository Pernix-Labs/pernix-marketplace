//! R9 over real `pernixd` processes: `--log-file` gets timestamped stderr lines, a panic lands
//! in the file, the file rotates past `LOG_MAX`, and no token, cookie or session id is logged.
#![cfg(unix)]

mod support;

use std::ffi::OsStr;
use std::path::Path;

use serde_json::json;
use support::{Client, Proc, Scratch, Target, log_lines, peer, timestamped, wait_line};

fn log_flag(log: &Path) -> [&OsStr; 2] {
    [OsStr::new("--log-file"), log.as_os_str()]
}

/// A second `pernixd` on a held data dir writes one line to `log` and exits 0.
fn held_line(s: &Scratch, log: &Path) {
    let data = s.root.join("data");
    let mut holder = Proc::spawn(s, &data, &[]);
    holder.wait_up();
    let mut second = Proc::spawn(s, &data, &log_flag(log));
    assert_eq!(second.wait_exit().code(), Some(0));
}

#[test]
fn log_file_lines_are_timestamped() {
    let s = Scratch::new("logs-ts");
    let log = s.root.join("pernixd.log");
    held_line(&s, &log);
    let lines = log_lines(&log);
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|l| timestamped(l)), "{lines:?}");
    use std::os::unix::fs::PermissionsExt as _;
    let mode = std::fs::metadata(&log).expect("log").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(debug_assertions)]
#[test]
fn panic_lands_in_log_file() {
    let s = Scratch::new("logs-panic");
    let log = s.root.join("pernixd.log");
    let mut p = Proc::spawn_env(
        &s,
        &s.root.join("data"),
        &log_flag(&log),
        &[("PERNIXD_TEST_PANIC", "1")],
        None,
    );
    assert!(!p.wait_exit().success());
    let lines = log_lines(&log);
    // The hook's line, then the panic message on the next line (written straight to the file).
    let at = lines
        .iter()
        .position(|l| timestamped(l) && l.contains(" panic: panicked at "))
        .unwrap_or_else(|| panic!("{lines:?}"));
    assert_eq!(
        lines.get(at + 1).map(String::as_str),
        Some("PERNIXD_TEST_PANIC set")
    );
}

#[test]
fn oversized_log_rotates_at_start() {
    let s = Scratch::new("logs-rotate");
    let log = s.root.join("pernixd.log");
    let old = usize::try_from(pernix_svc::LOG_MAX).expect("fits") + 1;
    std::fs::write(&log, vec![b'x'; old]).expect("old log");
    // The lock holder rotates; a held second start only appends (instance.rs, R8.2).
    let mut holder = Proc::spawn(&s, &s.root.join("data"), &log_flag(&log));
    holder.wait_up();
    let mut rotated = log.as_os_str().to_owned();
    rotated.push(".1");
    let rotated_len = std::fs::metadata(&rotated).expect("pernixd.log.1").len();
    assert_eq!(rotated_len, pernix_svc::LOG_MAX + 1);
    assert!(
        !std::fs::read(&log).unwrap_or_default().contains(&b'x'),
        "old bytes left in pernixd.log"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn no_secret_in_log_after_session_mint() {
    let s = Scratch::new("logs-secret");
    let data = s.root.join("data");
    let log = s.root.join("pernixd.log");
    let mut p = Proc::spawn(&s, &data, &log_flag(&log));
    p.wait_up();

    let (status, body) = peer(&data, "POST", "/api/session/token");
    assert_eq!(status, 200, "{body}");
    let url = body
        .split('"')
        .find(|f| f.starts_with("http://127.0.0.1:"))
        .expect("url")
        .to_owned();
    let (addr, open) = url
        .strip_prefix("http://")
        .and_then(|u| u.split_once("/open#t="))
        .expect("open url");
    let addr = addr.parse().expect("ui addr");
    let ui = Client {
        target: Target::Tcp(addr),
        headers: vec![("host".into(), addr.to_string())],
    };
    let r = ui.post_json("/api/session", &json!({"token": open})).await;
    assert_eq!(r.status, 204);
    let cookie = r.headers["set-cookie"].to_str().expect("cookie").to_owned();
    let session = cookie
        .split(';')
        .next()
        .and_then(|c| c.strip_prefix(&format!("pernix_session_{}=", addr.port())))
        .expect("session id");

    assert_eq!(peer(&data, "POST", "/api/daemon/stop").0, 204);
    assert!(p.wait_exit().success());
    wait_line(&log, "pernixd: stop requested by human (cli-human)");
    let text = std::fs::read_to_string(&log).expect("log");
    let cli_token = std::fs::read_to_string(data.join("cli.token")).expect("cli.token");
    for secret in [cli_token.trim(), open, session] {
        assert!(!secret.is_empty());
        assert!(!text.contains(secret), "secret in log: {text}");
    }
}

/// R2.6 (review F9): a default change logs one line naming old, new, actor and channel.
#[test]
fn default_change_logged() {
    let s = Scratch::new("logs-amd");
    let data = s.root.join("data");
    let log = s.root.join("pernixd.log");
    let mut p = Proc::spawn(&s, &data, &log_flag(&log));
    p.wait_up();
    let (status, body) =
        support::peer_body(&data, "PUT", "/api/settings/auto-merge", r#"{"on":true}"#);
    assert_eq!(status, 200, "{body}");
    let line = wait_line(
        &log,
        "pernixd: settings auto-merge-default off -> on by human (cli-human)",
    );
    assert!(timestamped(&line), "{line}");
}

/// auto-approve-default R2.6: a default change logs one line naming old, new, actor and channel.
#[test]
fn approve_default_change_logged() {
    let s = Scratch::new("logs-aad");
    let data = s.root.join("data");
    let log = s.root.join("pernixd.log");
    let mut p = Proc::spawn(&s, &data, &log_flag(&log));
    p.wait_up();
    let (status, body) = support::peer_body(
        &data,
        "PUT",
        "/api/settings/auto-approve",
        r#"{"on":false}"#,
    );
    assert_eq!(status, 200, "{body}");
    let line = wait_line(
        &log,
        "pernixd: settings auto-approve-default on -> off by human (cli-human)",
    );
    assert!(timestamped(&line), "{line}");
}

/// auto-approve-default R2.5: an unreadable stored `autoApproveDefault` logs one line, reads
/// off, and the file bytes stay.
#[test]
fn approve_default_unreadable_logged() {
    let s = Scratch::new("logs-aad-bad");
    let data = s.root.join("data");
    let log = s.root.join("pernixd.log");
    std::fs::create_dir_all(&data).expect("data dir");
    let raw = r#"{"autoApproveDefault":{"on":"yes"}}"#;
    std::fs::write(data.join("settings.json"), raw).expect("settings.json");
    let mut p = Proc::spawn(&s, &data, &log_flag(&log));
    p.wait_up();
    let line = wait_line(
        &log,
        "pernixd: settings.json autoApproveDefault unreadable, using off",
    );
    assert!(timestamped(&line), "{line}");
    let (status, body) = peer(&data, "GET", "/api/settings/auto-approve");
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(v["on"], false, "{body}");
    assert_eq!(
        std::fs::read_to_string(data.join("settings.json")).expect("settings.json"),
        raw
    );
}
