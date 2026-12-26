//! Assist run proofs (expert-settings task 1, D5): cancel ends the child and the grandchild it
//! started (process group on Unix, job object on Windows), and the temp dir is gone. No sleeps:
//! the test blocks on accept, socket EOF and the run's own return.

use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pernix_store::assist::Run;

/// The built bin, found by an ancestor scan of the test exe; never copied.
fn fake_claude() -> PathBuf {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-claude{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-claude not built: cargo build -p pernix-store --features fake --bins")
}

/// One fake process's hello line and its open socket.
fn accept(l: &TcpListener) -> (serde_json::Value, TcpStream) {
    let (s, _) = l.accept().expect("accept");
    // Failure bound only: an escaped process would hold the socket open forever.
    s.set_read_timeout(Some(Duration::from_secs(60)))
        .expect("timeout");
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line).expect("hello");
    (serde_json::from_str(&line).expect("hello json"), s)
}

/// Blocks until the peer process is gone. A killed Windows process may reset instead of FIN.
fn eof(mut s: TcpStream) -> &'static str {
    let mut b = [0u8; 64];
    loop {
        match s.read(&mut b) {
            Ok(0) => return "eof",
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => return "reset",
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionAborted => return "aborted",
            Err(e) => panic!("socket still open: {e}"),
        }
    }
}

fn name(p: &Path) -> String {
    p.file_name()
        .expect("file name")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn assist_cancel_ends_child_and_grandchild() {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    // Never created: both fake processes block until killed.
    let release = std::env::temp_dir().join(format!("pnx-assist-never-{}", std::process::id()));
    let prompt = format!("{port}\n{}\n", release.display());
    let run = Run::start(&fake_claude(), "system", &prompt, "{}").expect("start");
    let dir = run.dir().to_path_buf();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let waiter = std::thread::spawn(move || run.wait(&flag));

    let (child, child_sock) = accept(&l);
    let (grand, grand_sock) = accept(&l);
    assert_eq!(child["role"], "child", "{child}");
    assert_eq!(grand["role"], "grandchild", "{grand}");
    assert_ne!(child["pid"], grand["pid"]);
    let cwd = PathBuf::from(child["cwd"].as_str().expect("cwd"));
    assert_eq!(name(&cwd), "work");
    assert_eq!(name(cwd.parent().expect("run dir")), name(&dir));
    assert!(
        std::fs::read_dir(&cwd).expect("cwd").next().is_none(),
        "working dir not empty"
    );
    let args: Vec<&str> = child["args"]
        .as_array()
        .expect("args")
        .iter()
        .filter_map(|a| a.as_str())
        .collect();
    assert_eq!(args[..3], ["-p", "--safe-mode", "--model"], "{args:?}");
    assert!(args.windows(2).any(|w| w == ["--tools", ""]), "{args:?}");
    let keep = [
        "HOME",
        "PATH",
        "USER",
        "LANG",
        "TMPDIR",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "SystemRoot",
    ];
    for v in child["env"].as_array().expect("env") {
        let v = v.as_str().expect("name");
        // Windows adds a few of its own to every process (`=C:` drive cwd, system defaults).
        assert!(
            keep.contains(&v) || cfg!(windows),
            "env {v} reached the run"
        );
    }

    cancel.store(true, Ordering::Relaxed);
    let out = waiter.join().expect("waiter").expect("wait");
    assert!(out.is_none(), "cancelled run returned output");
    let child_end = eof(child_sock);
    let grand_end = eof(grand_sock);
    let gone = !dir.exists();
    let how = if cfg!(windows) {
        "job object"
    } else {
        "process group"
    };
    println!(
        "proof {how}: child pid {} socket {child_end}, grandchild pid {} socket {grand_end}, temp dir gone {gone}",
        child["pid"], grand["pid"]
    );
    assert!(gone, "temp dir {dir:?} left");
}
