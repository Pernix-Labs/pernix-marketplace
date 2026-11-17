//! `Cli` against the fake `orca`: envelope, `--full` retry, deadline kill, output cap, child env.

mod support;

use std::ffi::OsString;
use std::fs;
use std::path::{Path as FsPath, PathBuf};
use std::time::{Duration, Instant};

use pernix_orca::cli::{Cli, MAX_STDOUT};
use pernix_orca::{CliEnv, ErrorKind, Method, Path};

fn env(pairs: &[(&str, &FsPath)]) -> CliEnv {
    CliEnv(
        pairs
            .iter()
            .map(|(k, v)| (OsString::from(k), v.as_os_str().to_owned()))
            .collect(),
    )
}

/// Fake CLI with `fixtures` (name, bytes) beside it; returns its path.
fn fake(s: &support::Scratch, cfg: &[&str], fixtures: &[(&str, &[u8])]) -> PathBuf {
    let exe = support::fake_cli(s.path(), cfg);
    for (name, bytes) in fixtures {
        fs::write(exe.with_file_name(name), bytes).unwrap();
    }
    exe
}

fn cli(exe: &FsPath, timeout: Duration) -> Cli {
    Cli::new(Some(exe.to_owned()), CliEnv::default(), timeout)
}

fn log(exe: &FsPath) -> Vec<String> {
    fs::read_to_string(exe.with_file_name("fake-orca.log"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

const SEC: Duration = Duration::from_secs(5);

#[test]
fn success_envelope() {
    let s = support::Scratch::new("cli-ok");
    let exe = fake(
        &s,
        &["terminal list --json\tt.json\t3"],
        &[("t.json", b"{\"ok\":true,\"result\":{\"terminals\":[]}}\n")],
    );
    let mut c = cli(&exe, SEC);
    let r = c.run(Method::TerminalList, false, None, b"").unwrap();
    // Exit status is ignored once an envelope parses.
    assert_eq!(r.result, b"{\"terminals\":[]}");
    assert!(!r.rejected_full);
    assert_eq!(log(&exe), ["terminal list --json\t"]);
}

#[test]
fn cursor_arg() {
    let s = support::Scratch::new("cli-cursor");
    let exe = fake(
        &s,
        &["orchestration run-list --limit 100 --json --cursor=a/b\tr.json\t0"],
        &[("r.json", b"{\"ok\":true,\"result\":[]}")],
    );
    let r = cli(&exe, SEC)
        .run(Method::RunList, false, Some(b"a\\/b"), b"")
        .map(|r| r.result.to_vec());
    assert_eq!(r.unwrap(), b"[]");
}

#[test]
fn remote_error_and_bad_output() {
    let s = support::Scratch::new("cli-err");
    let exe = fake(
        &s,
        &["status --json\te.json\t1", "repo list --json\tbad.txt\t0"],
        &[
            (
                "e.json",
                b"{\"ok\":false,\"error\":{\"code\":\"runtime_unavailable\",\"message\":\"down\"}}",
            ),
            ("bad.txt", b"Orca is not running\n"),
        ],
    );
    let mut c = cli(&exe, SEC);
    let e = c.run(Method::CliStatus, false, None, b"").unwrap_err();
    assert_eq!(e.path, Path::Cli);
    assert_eq!(
        e.kind,
        ErrorKind::Remote {
            code: "runtime_unavailable".into(),
            message: "down".into()
        }
    );
    let e = c.run(Method::RepoList, false, None, b"").unwrap_err();
    assert_eq!(e.kind, ErrorKind::CliBadOutput);
    // Unknown argv: the fake prints nothing and exits 2.
    let e = c.run(Method::ProjectList, false, None, b"").unwrap_err();
    assert_eq!(e.kind, ErrorKind::CliBadOutput);
}

#[test]
fn full_rejected_reruns_without() {
    let s = support::Scratch::new("cli-full");
    let argv = "orchestration worker-list --terminal-state active --json";
    let exe = fake(
        &s,
        &["reject-full", &format!("{argv}\tw.json\t0")],
        &[("w.json", b"{\"ok\":true,\"result\":{\"workers\":[]}}")],
    );
    let mut c = cli(&exe, SEC);
    let r = c.run(Method::WorkerList, true, None, b"").unwrap();
    assert!(r.rejected_full);
    assert_eq!(r.result, b"{\"workers\":[]}");
    assert_eq!(log(&exe), [format!("{argv} --full\t"), format!("{argv}\t")]);
    assert_eq!(c.spawns, 2);
}

#[test]
fn spawns_count_children_only() {
    let s = support::Scratch::new("cli-spawns");
    // `reject-full` and no plain argv: the rerun prints nothing and exits 2.
    let exe = fake(&s, &["reject-full"], &[]);
    let mut c = cli(&exe, SEC);
    let e = c.run(Method::WorkerList, true, None, b"").unwrap_err();
    assert_eq!(e.kind, ErrorKind::CliBadOutput);
    assert_eq!(c.spawns, 2, "rejected --full plus the failed rerun");
    // A bad cursor escape fails before any spawn.
    let e = c
        .run(Method::RunList, false, Some(b"\\q"), b"")
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::CliBadOutput);
    assert_eq!(c.spawns, 2);
    assert_eq!(log(&exe).len(), 2);
}

#[test]
fn timeout_kills_within_deadline() {
    let s = support::Scratch::new("cli-timeout");
    let exe = fake(
        &s,
        &["sleep-ms 10000", "status --json\ts.json\t0"],
        &[("s.json", b"{\"ok\":true,\"result\":{}}")],
    );
    let deadline = Duration::from_millis(300);
    let start = Instant::now();
    let e = cli(&exe, deadline)
        .run(Method::CliStatus, false, None, b"")
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::CliTimeout);
    assert!(start.elapsed() < deadline + Duration::from_secs(1));
}

#[test]
fn output_cap() {
    let s = support::Scratch::new("cli-cap");
    let mut big = b"{\"ok\":true,\"result\":\"".to_vec();
    big.resize(MAX_STDOUT, b'a');
    big.extend_from_slice(b"\"}");
    let exe = fake(&s, &["status --json\tbig.json\t0"], &[("big.json", &big)]);
    let e = cli(&exe, Duration::from_secs(15))
        .run(Method::CliStatus, false, None, b"")
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::CliTooLarge);
}

#[test]
fn child_env_is_cli_env_only() {
    let s = support::Scratch::new("cli-env");
    let exe = fake(
        &s,
        &["status --json\ts.json\t0"],
        &[("s.json", b"{\"ok\":true,\"result\":{}}")],
    );
    let bin = exe.parent().unwrap();
    let env = env(&[
        ("PATH", bin),
        ("HOME", s.path()),
        ("TMPDIR", s.path()),
        ("ORCA_USER_DATA_PATH", s.path()),
    ]);
    let mut names: Vec<String> = env
        .0
        .iter()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    names.sort();
    // Resolved by the in-process PATH scan of the child's own PATH.
    let mut c = Cli::new(None, env, SEC);
    c.run(Method::CliStatus, false, None, b"").unwrap();
    let log = log(&exe);
    let logged = log[0].split('\t').nth(1).unwrap();
    assert_eq!(logged.split(' ').collect::<Vec<_>>(), names);
    for name in logged.split(' ') {
        assert!(
            !name.starts_with("CLAUDE")
                && (!name.starts_with("ORCA_") || name == "ORCA_USER_DATA_PATH"),
            "caller-identity var {name} leaked"
        );
    }
}

#[test]
fn not_found_without_path() {
    let s = support::Scratch::new("cli-none");
    let mut c = Cli::new(
        Some(s.path().join("missing-orca")),
        env(&[("PATH", s.path())]),
        SEC,
    );
    let e = c.run(Method::CliStatus, false, None, b"").unwrap_err();
    assert_eq!((e.kind, e.path), (ErrorKind::CliNotFound, Path::Cli));
}
