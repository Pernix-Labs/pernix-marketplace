//! R8 single instance over real `pernixd` processes: second start exits 0 with one log line and
//! no second socket; SIGKILL frees the lock; two data dirs run side by side; identity and stop
//! answer while a repo opens.
#![cfg(unix)]

mod support;

use std::ffi::OsStr;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::Path;

use support::{
    Client, PROC_WAIT, Proc, Scratch, Svc, Target, log_lines, peer, peer_json, timestamped,
};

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

/// A daemon at the start of its first repo open, whose `git` waits until `<root>/release` exists
/// (or the scratch is gone, so a failed test leaves no child). Also returns the pid of that `git`:
/// the store kills it at its own limit, so while it lives the open still runs.
fn opening(s: &Scratch) -> (Proc, u32) {
    let (data, shim) = (s.root.join("data"), s.root.join("shim"));
    for d in [&data, &shim] {
        std::fs::create_dir_all(d).expect("dir");
    }
    let repo = s.clone(&s.bare("remote.git"), "main");
    std::fs::write(data.join("repos"), format!("r1\t{}\n", repo.display())).expect("repos");
    let (root, path) = (
        s.root.display(),
        support::child_path().to_string_lossy().into_owned(),
    );
    let git = shim.join("git");
    let script = format!(
        "#!/bin/sh\n[ -e '{root}/started' ] || echo $$ > '{root}/started'\n\
         while [ -d '{root}' ] && [ ! -e '{root}/release' ]; do sleep 0.02; done\n\
         PATH='{path}'; export PATH\nexec git \"$@\"\n"
    );
    std::fs::write(&git, script).expect("git shim");
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let path = format!("{}:{path}", shim.display());
    let p = Proc::spawn_env(s, &data, &[], &[("PATH", &path)], None);
    let end = std::time::Instant::now() + PROC_WAIT;
    loop {
        let pid = std::fs::read_to_string(s.root.join("started")).unwrap_or_default();
        if let Some(pid) = pid.strip_suffix('\n') {
            return (p, pid.parse().expect("git pid"));
        }
        assert!(std::time::Instant::now() < end, "no repo open started");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// it_da5f77d088: what `pernix daemon install` waits for (`/healthz` and `run/pernixd.pid`) is
/// there while a repo open still runs; the board waits for the open.
#[test]
fn identity_answers_while_a_repo_opens() {
    let s = Scratch::new("open-identity");
    let (mut p, git) = opening(&s);
    p.wait_up();
    let h = peer_json(&p.data, "/healthz");
    assert_eq!(h["pid"], p.pid(), "{h}");
    assert!(Svc::alive(git), "identity answered only after the open");
    std::fs::write(s.root.join("release"), "").expect("release");
    let sys = peer_json(&p.data, "/api/system");
    assert_eq!(sys["repos"][0]["repo"], "r1", "{sys}");
}

/// A stop does not wait for the repo open.
#[test]
fn stop_ends_a_daemon_that_opens_a_repo() {
    let s = Scratch::new("open-stop");
    let (mut p, git) = opening(&s);
    p.wait_up();
    let (status, body) = peer(&p.data, "POST", "/api/daemon/stop");
    assert_eq!(status, 204, "{body}");
    assert!(p.wait_exit().success());
    assert!(Svc::alive(git), "stop waited for the open");
}

/// Help chats 1, design section 2: `pernix` asks this before commands such as `daemon uninstall`,
/// so the answer does not wait for the repo open, and it is right from the first request on.
#[tokio::test(flavor = "current_thread")]
async fn help_me_answers_while_a_repo_opens() {
    let s = Scratch::new("open-help");
    let help = s.root.join("data").join("help");
    std::fs::create_dir_all(&help).expect("help dir");
    let term = |n: u8| format!("term_00000000-0000-4000-8000-00000000000{n}");
    let list = serde_json::json!({"v": 1, "starting": [], "runs": [], "terminals": [{
        "for": "setup", "handle": term(1), "later": [], "incarnation": "inc-1",
        "pane": "tab-1:leaf-1", "procs": [], "folders": [], "boot": "B", "at": 1}]});
    std::fs::write(help.join("terminals.json"), list.to_string()).expect("list");
    let (mut p, git) = opening(&s);
    p.wait_up();
    let token = std::fs::read_to_string(p.data.join("cli.token")).expect("cli.token");
    let cli = Client {
        target: Target::Unix(pernix_svc::paths::cli_socket(&p.data)),
        headers: vec![
            ("host".into(), "localhost".into()),
            ("x-pernix-token".into(), token.trim().into()),
        ],
    };
    for (n, is_help) in [(1, true), (2, false)] {
        let claim = format!("{} tab-{n}:leaf-{n} wt-{n}", term(n));
        let c = cli.clone().header("x-pernix-terminal", &claim);
        let r = c.get("/api/help/me").await;
        let want = serde_json::json!({"help": is_help, "worker": false});
        assert_eq!((r.status, r.json()), (200, want), "terminal {n}");
    }
    assert!(Svc::alive(git), "answered only after the open");
}
