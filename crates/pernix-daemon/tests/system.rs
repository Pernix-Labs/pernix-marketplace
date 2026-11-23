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
