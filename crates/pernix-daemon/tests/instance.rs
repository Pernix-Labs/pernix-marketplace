//! R8 single instance over real `pernixd` processes: second start exits 0 with one log line and
//! no second socket; SIGKILL frees the lock; two data dirs run side by side.
#![cfg(unix)]

mod support;

use std::ffi::OsStr;
use std::os::unix::fs::MetadataExt as _;

use support::{Proc, Scratch, log_lines, peer_json, timestamped};

#[test]
fn second_start_exits_zero_with_holder_pid() {
    let s = Scratch::new("inst-second");
    let data = s.root.join("data");
    let mut first = Proc::spawn(&s, &data, &[]);
    first.wait_up();
    let sock = pernix_svc::paths::cli_socket(&data);
    let ino = std::fs::metadata(&sock).expect("socket").ino();

    let log = s.root.join("second.log");
    let mut second = Proc::spawn(&s, &data, &[OsStr::new("--log-file"), log.as_os_str()]);
    let st = second.wait_exit();
    assert_eq!(st.code(), Some(0), "{st}");

    let lines = log_lines(&log);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let want = format!(
        "pernixd: already running for {} (pid {})",
        data.display(),
        first.pid()
    );
    assert!(lines[0].ends_with(&want), "{lines:?}");
    assert!(timestamped(&lines[0]), "{lines:?}");

    assert_eq!(
        std::fs::metadata(&sock).expect("socket").ino(),
        ino,
        "socket replaced"
    );
    assert_eq!(peer_json(&data, "/healthz")["pid"], first.pid());
}

#[test]
fn sigkill_holder_then_next_start_binds() {
    let s = Scratch::new("inst-kill");
    let data = s.root.join("data");
    let mut first = Proc::spawn(&s, &data, &[]);
    first.wait_up();
    first.child.kill().expect("SIGKILL");
    first.wait_exit();
    assert!(
        pernix_svc::paths::cli_socket(&data).exists(),
        "stale socket left"
    );

    let mut next = Proc::spawn(&s, &data, &[]);
    next.wait_up();
    assert_eq!(peer_json(&data, "/healthz")["pid"], next.pid());
}

#[test]
fn two_data_dirs_side_by_side() {
    let s = Scratch::new("inst-two");
    let (a, b) = (s.root.join("a"), s.root.join("b"));
    let mut pa = Proc::spawn(&s, &a, &[]);
    let mut pb = Proc::spawn(&s, &b, &[]);
    pa.wait_up();
    pb.wait_up();
    assert_eq!(peer_json(&a, "/healthz")["pid"], pa.pid());
    assert_eq!(peer_json(&b, "/healthz")["pid"], pb.pid());
}
