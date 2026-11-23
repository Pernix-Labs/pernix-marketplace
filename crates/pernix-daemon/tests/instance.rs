//! R8 single instance over real `pernixd` processes: second start exits 0 with one log line and
//! no second socket; SIGKILL frees the lock; two data dirs run side by side.
#![cfg(unix)]

mod support;

use std::ffi::OsStr;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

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

/// R8.2: a second start touches the holder's oversized live log only by appending its one line.
#[test]
fn second_start_never_rotates_holder_log() {
    use std::io::Write as _;
    let s = Scratch::new("inst-norot");
    let data = s.root.join("data");
    let log = s.root.join("pernixd.log");
    let flag = [OsStr::new("--log-file"), log.as_os_str()];
    let mut first = Proc::spawn(&s, &data, &flag);
    first.wait_up();
    let pad = usize::try_from(pernix_svc::LOG_MAX).expect("fits") + 1;
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .expect("holder log");
    f.write_all(&[b'x'; 1].repeat(pad)).expect("pad");
    f.write_all(b"\n").expect("pad");
    drop(f);
    let before = std::fs::metadata(&log).expect("log");

    let mut second = Proc::spawn(&s, &data, &flag);
    assert_eq!(second.wait_exit().code(), Some(0));

    let mut rotated = log.as_os_str().to_owned();
    rotated.push(".1");
    assert!(
        !Path::new(&rotated).exists(),
        "second start rotated the log"
    );
    let after = std::fs::metadata(&log).expect("log");
    assert_eq!(after.ino(), before.ino(), "log replaced");
    let lines = log_lines(&log);
    let last = lines.last().expect("line");
    let want = format!(
        "pernixd: already running for {} (pid {})",
        data.display(),
        first.pid()
    );
    assert!(last.ends_with(&want), "{last}");
    assert_eq!(after.len(), before.len() + last.len() as u64 + 1);
}

/// `gone` (lock free) must mean exited: a manager `start` on a still-running old daemon is a
/// no-op, so a lock freed before exit breaks install S9 and restart.
#[test]
fn lock_held_until_process_exit() {
    let s = Scratch::new("inst-exit");
    let data = s.root.join("data");
    let log = s.root.join("d.log");
    let mut p = Proc::spawn(&s, &data, &[OsStr::new("--log-file"), log.as_os_str()]);
    p.wait_up();
    let st = std::process::Command::new("kill")
        .args(["-TERM", &p.pid().to_string()])
        .status()
        .expect("kill");
    assert!(st.success());
    let end = std::time::Instant::now() + support::PROC_WAIT;
    while pernix_svc::lock::instance_held(&data).unwrap() {
        assert!(std::time::Instant::now() < end, "lock still held");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // The kernel frees the lock during exit; allow the reap a moment, far below the 200 ms log drain.
    let freed = std::time::Instant::now();
    while p.child.try_wait().expect("try_wait").is_none() {
        assert!(
            freed.elapsed() < std::time::Duration::from_millis(50),
            "lock free while pernixd still runs"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
