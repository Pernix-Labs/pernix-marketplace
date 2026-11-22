//! `pernix open` and `pernix session revoke` through the binary (R13). Only `fake-tool` copies
//! under the opener names are on `PATH`; the real opener is unreachable (DC7, DC8).

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::support::world::{one_repo, seed_session};
use common::support::{Daemon, outside_peer};
use common::{calls, pernix};

const OPENERS: [&str; 3] = ["open", "xdg-open", "rundll32"];

fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "rundll32"
    } else {
        "xdg-open"
    }
}

/// Daemon with `sessions` seeded UI sessions.
fn daemon(tag: &str, sessions: usize) -> Daemon {
    let mut d = Daemon::new(tag);
    d.procs = Some(outside_peer());
    one_repo(&d, "alice", &["a1"]);
    for _ in 0..sessions {
        seed_session(&d);
    }
    d.start();
    d
}

fn dir(d: &Daemon, name: &str, personas: &[&str]) -> PathBuf {
    let p = d.scratch.root.join(name);
    common::fakes(&p, personas);
    p
}

/// `pernix open <extra>`: exit 0, one URL line on stdout, nothing on stderr.
fn open(d: &Daemon, fakes: &Path, extra: &[&str]) -> String {
    let args: Vec<&str> = ["open"].iter().chain(extra).copied().collect();
    let o = pernix(d, fakes, &args, &[]);
    let (out, err) = (
        String::from_utf8(o.stdout).unwrap(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    );
    assert_eq!(o.status.code(), Some(0), "{out}{err}");
    assert!(err.is_empty(), "URL never on stderr: {err}");
    let url = out.strip_suffix('\n').expect("one line").to_owned();
    assert!(
        url.starts_with("http://127.0.0.1:") && !url.contains('\n'),
        "{out}"
    );
    url
}

/// The opener runs detached: wait for its line.
fn wait_calls(fakes: &Path, n: usize) -> Vec<serde_json::Value> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let c = calls(fakes);
        if c.len() >= n || Instant::now() > deadline {
            return c;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn open_hands_the_printed_url_to_the_fake_opener() {
    let d = daemon("cli-open", 0);
    let fakes = dir(&d, "fakes", &OPENERS);
    let url = open(&d, &fakes, &[]);
    let c = wait_calls(&fakes, 1);
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0]["prog"], opener());
    let want: Vec<&str> = if cfg!(windows) {
        vec!["url.dll,FileProtocolHandler", &url]
    } else {
        vec![&url]
    };
    assert_eq!(c[0]["args"], serde_json::json!(want));
}

#[test]
fn no_browser_and_missing_opener_still_print_the_url() {
    let d = daemon("cli-open-quiet", 0);
    let fakes = dir(&d, "fakes", &OPENERS);
    open(&d, &fakes, &["--no-browser"]);
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !fakes.join("calls.jsonl").exists(),
        "--no-browser ran the opener"
    );

    // No opener on PATH (only gh and git): exit 0, URL printed (R13.1).
    let none = dir(&d, "no-opener", &["gh", "git"]);
    open(&d, &none, &[]);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!none.join("calls.jsonl").exists());
}

#[test]
fn session_revoke_prints_the_count() {
    let d = daemon("cli-revoke", 2);
    let fakes = dir(&d, "fakes", &OPENERS);
    let run = |want: &str| {
        let o = pernix(&d, &fakes, &["session", "revoke"], &[]);
        assert_eq!(o.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&o.stdout), want);
    };
    run("revoked 2\n");
    run("revoked 0\n");
    assert!(!fakes.join("calls.jsonl").exists());
}
