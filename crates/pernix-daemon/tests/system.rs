//! R12 over real `pernixd` processes: `startsAtLogin` comes from `<data>/service.json` read at
//! start, the record wins over `--service` (mismatch logged once), no record → `null`.
#![cfg(unix)]

mod support;

use std::ffi::OsStr;
use std::path::Path;

use pernix_svc::{Kind, Record};
use serde_json::{Value, json};
use support::{Proc, Scratch, log_lines, peer, peer_json, wait_line};

fn record(data: &Path, manager: Kind) {
    std::fs::create_dir_all(data).expect("data dir");
    let rec = Record {
        schema: pernix_svc::record::SCHEMA,
        manager,
        name: "scratch".into(),
        definition: "scratch".into(),
        bin_dir: data.join("bin"),
        version: env!("CARGO_PKG_VERSION").into(),
        protocol: pernix_api::PROTOCOL,
        data_dir: Some(data.to_path_buf()),
        enabled: true,
        installed_at: 0,
        run_value: None,
        rest: serde_json::Map::new(),
    };
    pernix_svc::record::write(data, &rec).expect("service.json");
}

fn starts_at_login(data: &Path) -> Value {
    peer_json(data, "/api/system")["daemon"]["startsAtLogin"].clone()
}

#[test]
fn starts_at_login_from_record() {
    let s = Scratch::new("sys-record");
    let data = s.root.join("data");
    record(&data, Kind::Launchd);
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    assert_eq!(
        starts_at_login(&data),
        json!({"manager": "launchd", "crashRestart": true})
    );
}

#[test]
fn run_key_record_has_no_crash_restart() {
    let s = Scratch::new("sys-runkey");
    let data = s.root.join("data");
    record(&data, Kind::RunKey);
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    assert_eq!(
        starts_at_login(&data),
        json!({"manager": "run-key", "crashRestart": false})
    );
}

#[test]
fn service_mismatch_logged_once_record_wins() {
    let s = Scratch::new("sys-mismatch");
    let data = s.root.join("data");
    record(&data, Kind::Systemd);
    let mut p = Proc::spawn(&s, &data, &[OsStr::new("--service"), OsStr::new("launchd")]);
    p.wait_up();
    assert_eq!(
        starts_at_login(&data),
        json!({"manager": "systemd", "crashRestart": true})
    );
    assert_eq!(peer(&data, "POST", "/api/daemon/stop").0, 204);
    assert!(p.wait_exit().success());
    let log = pernix_svc::paths::log_file(&data);
    wait_line(&log, "pernixd: stop requested by human (cli-human)");
    let hits = log_lines(&log)
        .into_iter()
        .filter(|l| l.contains("--service launchd does not match install record manager systemd"))
        .count();
    assert_eq!(hits, 1, "{:?}", log_lines(&log));
}

#[test]
fn absent_record_is_null() {
    let s = Scratch::new("sys-none");
    let data = s.root.join("data");
    let mut p = Proc::spawn(&s, &data, &[OsStr::new("--service"), OsStr::new("launchd")]);
    p.wait_up();
    assert_eq!(starts_at_login(&data), Value::Null);
}

/// R1.1-3, R5.7 over the in-process daemon: projects in Orca order from the fake snapshot, no
/// row for a key Orca does not list, a renamed project after the next read, the clone's machine.
#[tokio::test(flavor = "current_thread")]
async fn projects_and_machine() {
    use support::Daemon;
    use support::world::{REPO, fixture, human, ok, one_repo, seed_session};

    let mut d = Daemon::new("sys-projects");
    let main = one_repo(&d, "alice", &["a1"]);
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    let file = d.fixtures.join("project.list.json");
    let write = |p: &Value| std::fs::write(&file, p.to_string()).expect("projects");
    write(&p);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    // Polls `/api/system` until `f` holds, asking for an Orca read each time.
    let until = async |f: &dyn Fn(&Value) -> bool| {
        for _ in 0..100 {
            let s = ok(&h.get("/api/system").await);
            if f(&s) {
                return s;
            }
            assert_eq!(
                h.post_json("/api/orca/read-now", &json!({})).await.status,
                202
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("system status never matched");
    };

    let s = until(&|s| s["projects"].as_array().is_some_and(|r| !r.is_empty())).await;
    let want: Vec<Value> = p["projects"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| json!({"key": r["id"], "name": r["displayName"]}))
        .collect();
    assert_eq!(s["projects"], json!(want), "{s}");
    // Items name project key `proj`, which Orca does not list: no row, no invented name (R1.2).
    assert!(want.iter().all(|r| r["key"] != "proj"));

    // R5.7: the default name the daemon wrote to the clone's git config.
    let machine = s["repos"][0]["machine"]
        .as_str()
        .expect("machine")
        .to_owned();
    let (os, hex) = machine.split_once('-').expect("<os>-<hex>");
    assert!(["mac", "linux", "win"].contains(&os), "{machine}");
    assert!(
        hex.len() == 4
            && hex
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "{machine}"
    );
    let cfg = d
        .scratch
        .ok(&main, &["config", "--local", "pernix.machine"]);
    assert_eq!(cfg.trim(), machine);

    // R1.3: a renamed project shows after the next Orca read.
    p["projects"][0]["displayName"] = json!("renamed-1");
    write(&p);
    until(&|s| s["projects"][0]["name"] == "renamed-1").await;
}

/// R8.1: the real `pernixd` reads the host name once at start.
#[test]
fn system_has_host() {
    let s = Scratch::new("sys-host");
    let data = s.root.join("data");
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    let v = peer_json(&data, "/api/system");
    let host = v["daemon"]["host"].as_str().expect("host");
    assert!(!host.is_empty() && !host.contains('\0'), "{v}");
}

/// R8.2: the socket path of the fake runtime's discovery file once Orca is read.
#[tokio::test(flavor = "current_thread")]
async fn system_has_orca_socket() {
    use support::Daemon;
    use support::world::{human, ok, one_repo, seed_session};

    let mut d = Daemon::new("sys-socket");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let want = d.fake.user_data_dir().join("o.sock");
    let want = want.to_str().expect("utf-8 path");
    for _ in 0..100 {
        let s = ok(&h.get("/api/system").await);
        if s["orca"]["socket"] == want {
            return;
        }
        assert_eq!(
            h.post_json("/api/orca/read-now", &json!({})).await.status,
            202
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("orca.socket never reached {want}");
}
