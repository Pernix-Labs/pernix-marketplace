//! The doorbell send against the fake `orca` (watch-doorbell R2.7, R2.8, R2.9, R3, R8.4).

mod support;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pernix_orca::bell::{self, Code, Mailbox, Outcome, Ring};
use pernix_orca::{CliEnv, Config, Timeouts};

const H: &str = "term_00000000-0000-0000-0000-000000000000";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/bell")
        .join(name)
}

fn ring() -> Ring {
    Ring {
        to: Mailbox::term(H).unwrap(),
        events: 2,
    }
}

fn key(r: &Ring) -> String {
    let mut buf = String::new();
    bell::argv(r, &mut buf).join(" ")
}

/// Fake CLI answering the doorbell argv with `body` (a fixture path) and `code`, plus `extra` rules.
fn fake(s: &support::Scratch, body: &Path, code: u8, extra: &[&str]) -> PathBuf {
    let rule = format!("{}\t{}\t{code}", key(&ring()), body.display());
    let mut cfg: Vec<&str> = extra.to_vec();
    cfg.push(&rule);
    support::fake_cli(s.path(), &cfg)
}

fn config(exe: &Path, cli_timeout: Duration) -> Config {
    let tmp = exe.parent().unwrap().as_os_str().to_owned();
    Config {
        orca_cli: Some(exe.to_owned()),
        cli_env: CliEnv(
            [
                (OsString::from("PATH"), OsString::from("/usr/bin:/bin")),
                (OsString::from("HOME"), tmp.clone()),
                (OsString::from("TMPDIR"), tmp),
            ]
            .into(),
        ),
        timeouts: Timeouts {
            cli: cli_timeout,
            ..Timeouts::default()
        },
        ..Config::default()
    }
}

fn send(exe: &Path) -> Outcome {
    bell::ring(
        &mut bell::cli(&config(exe, Duration::from_secs(15))),
        &ring(),
        &[],
    )
}

/// `(argv, env names, rest)` per log line.
fn log(exe: &Path) -> Vec<(String, String, String)> {
    fs::read_to_string(exe.with_file_name("fake-orca.log"))
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let mut p = l.splitn(3, '\t');
            let mut f = || p.next().unwrap_or_default().to_owned();
            (f(), f(), f())
        })
        .collect()
}

#[test]
fn cwd_is_root() {
    let s = support::Scratch::new("bell-cwd");
    let exe = fake(&s, &fixture("ok.json"), 0, &[]);
    assert_eq!(send(&exe), Outcome::Accepted);
    let lines = log(&exe);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].0, key(&ring()));
    // The child env has no `SystemRoot`, so Windows falls back to the drive root (DB4).
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    assert_eq!(lines[0].2, format!("cwd={root}"));
}

#[test]
fn env_has_no_orca_vars() {
    let s = support::Scratch::new("bell-env");
    let exe = fake(&s, &fixture("ok.json"), 0, &[]);
    let mut cfg = config(&exe, Duration::from_secs(15));
    // A user data dir the reader would pass on as `ORCA_USER_DATA_PATH`: the doorbell does not.
    cfg.user_data_dir = Some(s.path().join("orca-data"));
    assert_eq!(
        bell::ring(&mut bell::cli(&cfg), &ring(), &[]),
        Outcome::Accepted
    );
    let lines = log(&exe);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].1, "HOME PATH TMPDIR");
    assert!(!lines[0].1.contains("ORCA_"), "{:?}", lines[0]);
    assert!(lines[0].2.starts_with("cwd="), "{:?}", lines[0]);
}

#[test]
fn hung_send_killed_at_15s() {
    let s = support::Scratch::new("bell-hang");
    let exe = fake(&s, &fixture("ok.json"), 0, &["sleep-ms 10000"]);
    let mut cli = bell::cli(&config(&exe, Duration::from_millis(300)));
    let start = Instant::now();
    assert_eq!(
        bell::ring(&mut cli, &ring(), &[]),
        Outcome::Failed(Code::Timeout)
    );
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(cli.spawns, 1, "no retry");
    // Production deadline is the reader's 15 s CLI timeout.
    assert_eq!(Timeouts::default().cli, Duration::from_secs(15));
}

#[test]
fn outcome_ok() {
    let s = support::Scratch::new("bell-ok");
    assert_eq!(
        send(&fake(&s, &fixture("ok.json"), 0, &[])),
        Outcome::Accepted
    );
}

#[test]
fn outcome_held() {
    let s = support::Scratch::new("bell-held");
    assert_eq!(
        send(&fake(&s, &fixture("held.json"), 0, &[])),
        Outcome::Held
    );
}

#[test]
fn outcome_not_found() {
    let s = support::Scratch::new("bell-nf");
    let exe = fake(&s, &fixture("not-found.json"), 1, &[]);
    assert_eq!(send(&exe), Outcome::NotFound);
}

#[test]
fn outcome_refused() {
    let s = support::Scratch::new("bell-refused");
    let exe = fake(&s, &fixture("refused.json"), 1, &[]);
    let out = send(&exe);
    assert_eq!(out, Outcome::Failed(Code::Orca("invalid_argument".into())));
    let Outcome::Failed(c) = out else { panic!() };
    assert_eq!(c.as_str(), "invalid_argument");
}

#[test]
fn outcome_garbage() {
    let s = support::Scratch::new("bell-garbage");
    let exe = fake(&s, &fixture("garbage.txt"), 0, &[]);
    assert_eq!(send(&exe), Outcome::Failed(Code::Output));
}

#[test]
fn outcome_exit_nonzero() {
    let s = support::Scratch::new("bell-exit");
    let exe = fake(&s, &fixture("garbage.txt"), 3, &[]);
    assert_eq!(send(&exe), Outcome::Failed(Code::Exit));
    // An unknown argv (fake exits 2, no output) is the same.
    let s = support::Scratch::new("bell-exit-argv");
    let exe = support::fake_cli(s.path(), &[]);
    assert_eq!(send(&exe), Outcome::Failed(Code::Exit));
}

#[test]
fn outcome_orca_missing() {
    let s = support::Scratch::new("bell-missing");
    let exe = s.path().join("bin").join("orca");
    let out = send(&exe);
    assert_eq!(out, Outcome::Failed(Code::NotFoundExe));
    let Outcome::Failed(c) = out else { panic!() };
    assert_eq!(c.as_str(), "not-found-exe");
}

#[test]
fn held_found_anywhere_in_receipt() {
    for (i, body) in [
        r#"{"ok":true,"result":{"messageId":"msg_000000000001","delivery":{"warnings":[{"code":"recipient_delivery_held"}]}}}"#,
        r#"{"ok":true,"result":{"messageId":"msg_000000000001"},"_meta":{"notes":["recipient_delivery_held"]}}"#,
        r#"{"warnings":[{"code":"recipient_delivery_held","extra":1}],"ok":true,"result":{"x":[1,2]},"later":null}"#,
    ]
    .into_iter()
    .enumerate()
    {
        // A fresh bin dir each time: re-copying over an exe that already ran can get the exec killed on macOS.
        let s = support::Scratch::new(&format!("bell-held-any-{i}"));
        let p = s.path().join(format!("r{i}.json"));
        fs::write(&p, body).unwrap();
        let exe = fake(&s, &p, 0, &[]);
        assert_eq!(send(&exe), Outcome::Held, "{body}");
    }
}

#[test]
fn outcome_ok_envelope_nonzero_exit_is_unknown() {
    // R3.4: a non-zero exit is rung-unknown even when the envelope says ok or held.
    for (name, f) in [("bell-ok-exit", "ok.json"), ("bell-held-exit", "held.json")] {
        let s = support::Scratch::new(name);
        let exe = fake(&s, &fixture(f), 3, &[]);
        assert_eq!(send(&exe), Outcome::Failed(Code::Exit), "{f}");
    }
}
