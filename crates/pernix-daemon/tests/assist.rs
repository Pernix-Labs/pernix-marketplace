//! `POST /api/experts/draft` proof (expert-settings task 1, D3): the client closes the
//! connection mid-run, and the run's child, its grandchild and its temp dir are gone. No sleeps:
//! the test blocks on accept, socket EOF and the run's done report.

mod support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use support::Daemon;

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
fn assist_closed_connection_ends_run() {
    let mut d = Daemon::new("assist-closed");
    let session = support::world::seed_session(&d);
    d.start();
    let (done_tx, done) = std::sync::mpsc::channel();
    let running = d.running.as_ref().expect("running");
    running.assist_hook(pernix_api::assist::Hook {
        exe: support::fake_claude_exe(),
        done: done_tx,
    });
    let addr = running.ui_addr;

    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    // Never created: both fake processes block until killed.
    let release = d.scratch.root.join("release-never");
    let body = serde_json::json!({
        "prompt": format!("{port}\n{}\n", release.display()),
        "form": "f1",
    })
    .to_string();
    let mut http = TcpStream::connect(addr).expect("connect ui");
    http.set_read_timeout(Some(Duration::from_secs(60)))
        .expect("timeout");
    write!(
        http,
        "POST /api/experts/draft HTTP/1.1\r\nhost: {addr}\r\norigin: http://{addr}\r\n\
         cookie: pernix_session_{}={session}\r\ncontent-type: application/json\r\n\
         content-length: {}\r\n\r\n{body}",
        addr.port(),
        body.len()
    )
    .expect("send request");

    let (child, child_sock) = accept(&l);
    let (grand, grand_sock) = accept(&l);
    assert_eq!(child["role"], "child", "{child}");
    assert_eq!(grand["role"], "grandchild", "{grand}");
    let mut status = String::new();
    BufReader::new(&http)
        .read_line(&mut status)
        .expect("status line");
    assert!(status.starts_with("HTTP/1.1 200"), "{status}");
    let cwd = PathBuf::from(child["cwd"].as_str().expect("cwd"));

    drop(http);
    let child_end = eof(child_sock);
    let grand_end = eof(grand_sock);
    let dir = done.recv().expect("run done");
    assert_eq!(name(cwd.parent().expect("run dir")), name(&dir));
    let gone = !dir.exists();
    println!(
        "proof closed connection: child pid {} socket {child_end}, grandchild pid {} socket {grand_end}, temp dir gone {gone}",
        child["pid"], grand["pid"]
    );
    assert!(gone, "temp dir {dir:?} left");
}
