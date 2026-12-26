//! `POST /api/experts/draft` (expert-settings tasks 1 and 3, D3-D5, D7): a closed connection
//! ends the run's child, its grandchild and its temp dir, and frees the slot; one slot per
//! pernixd; pernixd stop leaves no process; the last line names the failure. No sleeps: the
//! tests block on accept, socket EOF, the run's done report and the response's end.

mod support;

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use pernix_store::assist::{Agent, CLAUDE};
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

/// Started daemon with a UI session and fake claude (`env` on top of the run's own).
fn daemon(tag: &str, env: &[(&str, &str)]) -> (Daemon, String, Receiver<PathBuf>) {
    let mut d = Daemon::new(tag);
    let session = support::world::seed_session(&d);
    d.start();
    let (done_tx, done) = std::sync::mpsc::channel();
    let env = env
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect();
    d.running
        .as_ref()
        .expect("running")
        .assist_hook(pernix_api::assist::Hook {
            agent: Agent {
                spec: &CLAUDE,
                exe: support::fake_claude_exe(),
                env,
            },
            done: done_tx,
        });
    (d, session, done)
}

/// Sends the draft request. HTTP/1.0: the streamed body ends with the connection, no chunks.
fn post(d: &Daemon, session: &str, prompt: &str, form: &str) -> TcpStream {
    let addr: SocketAddr = d.running.as_ref().expect("running").ui_addr;
    let body = serde_json::json!({ "prompt": prompt, "form": form }).to_string();
    let mut http = TcpStream::connect(addr).expect("connect ui");
    http.set_read_timeout(Some(Duration::from_secs(60)))
        .expect("timeout");
    write!(
        http,
        "POST /api/experts/draft HTTP/1.0\r\nhost: {addr}\r\norigin: http://{addr}\r\n\
         cookie: pernix_session_{}={session}\r\ncontent-type: application/json\r\n\
         content-length: {}\r\n\r\n{body}",
        addr.port(),
        body.len()
    )
    .expect("send request");
    http
}

/// Status line, first header line read so the run is known started.
fn status(http: &TcpStream) -> String {
    let mut status = String::new();
    BufReader::new(http)
        .read_line(&mut status)
        .expect("status line");
    status
}

/// Status code and the body's last non-blank line, at the end of the response.
fn finish(mut http: TcpStream) -> (u16, serde_json::Value) {
    let mut all = String::new();
    http.read_to_string(&mut all).expect("response");
    let code = all
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .expect("status code");
    let (_, body) = all.split_once("\r\n\r\n").expect("head end");
    let last = body
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .expect("a last line");
    (code, serde_json::from_str(last).expect("json line"))
}

/// A blocking run: the fake child and grandchild hold sockets on `l` until killed.
fn blocking(d: &Daemon, l: &TcpListener) -> String {
    let port = l.local_addr().expect("addr").port();
    format!(
        "{port}\n{}\n",
        d.scratch.root.join("release-never").display()
    )
}

/// A run that prints `stdout` and exits with `code` at once.
fn quick(code: u8, stdout: &serde_json::Value) -> String {
    format!("-\n-\n{code}\n{stdout}\n")
}

fn good() -> serde_json::Value {
    serde_json::json!({"type": "result", "is_error": false, "structured_output": {
        "name": "PostgreSQL DBA", "description": "Postgres tuning and queries",
        "instructions": "You are a PostgreSQL DBA.", "agent": "claude"}})
}

#[test]
fn assist_closed_connection_ends_run_and_frees_slot() {
    let (d, session, done) = daemon("assist-closed", &[]);
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let http = post(&d, &session, &blocking(&d, &l), "f1");

    let (child, child_sock) = accept(&l);
    let (grand, grand_sock) = accept(&l);
    assert_eq!(child["role"], "child", "{child}");
    assert_eq!(grand["role"], "grandchild", "{grand}");
    let status = status(&http);
    assert!(
        status.starts_with("HTTP/1.1 200") || status.starts_with("HTTP/1.0 200"),
        "{status}"
    );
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

    // The done report comes after the reap: the slot is free for another form.
    let (code, line) = finish(post(&d, &session, &quick(0, &good()), "f2"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(line["draft"]["name"], "PostgreSQL DBA", "{line}");
}

#[test]
fn assist_other_form_busy() {
    let (d, session, done) = daemon("assist-busy", &[]);
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let first = post(&d, &session, &blocking(&d, &l), "f1");
    let (_, child) = accept(&l);
    let (_, grand) = accept(&l);

    let (code, e) = finish(post(&d, &session, &quick(0, &good()), "f2"));
    assert_eq!(code, 409, "{e}");
    assert_eq!(e["kind"], "draft-busy", "{e}");

    drop(first);
    eof(child);
    eof(grand);
    done.recv().expect("run done");
}

#[test]
fn assist_same_form_replaces() {
    let (d, session, done) = daemon("assist-replace", &[]);
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let first = post(&d, &session, &blocking(&d, &l), "f1");
    let (_, child) = accept(&l);
    let (_, grand) = accept(&l);

    let second = post(&d, &session, &quick(0, &good()), "f1");
    // The first run is cancelled and reaped before the second starts.
    eof(child);
    eof(grand);
    let first_dir = done.recv().expect("first run done");
    assert!(!first_dir.exists(), "temp dir {first_dir:?} left");
    let (code, line) = finish(second);
    assert_eq!(code, 200, "{line}");
    assert_eq!(line["draft"]["agent"], "claude", "{line}");
    // The replaced request ends without a line.
    let mut rest = String::new();
    BufReader::new(first)
        .read_to_string(&mut rest)
        .expect("first ends");
    assert!(!rest.contains('{'), "replaced run sent a line: {rest}");
}

#[test]
fn assist_stop_leaves_no_process() {
    let (mut d, session, done) = daemon("assist-stop", &[]);
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let _http = post(&d, &session, &blocking(&d, &l), "f1");
    let (_, child) = accept(&l);
    let (_, grand) = accept(&l);
    let record = d.data.join("assist.json");
    assert!(record.is_file(), "no assist.json while the run is open");

    d.stop();
    // Stop returns after the reap: both processes are gone now.
    eof(child);
    eof(grand);
    let dir = done.recv().expect("run done");
    assert!(!dir.exists(), "temp dir {dir:?} left");
    assert!(!record.exists(), "assist.json left");
}

#[test]
fn assist_signed_out_and_bad_reply_lines() {
    let (d, session, _done) = daemon("assist-lines", &[("FAKE_CLAUDE_AUTH", "false")]);
    let failed = serde_json::json!({"type": "result", "is_error": true});
    let (code, line) = finish(post(&d, &session, &quick(1, &failed), "f1"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(line, serde_json::json!({"error": "signed-out"}));

    let mut bad = good();
    bad["structured_output"]["name"] = " spaces at the ends ".into();
    let (code, line) = finish(post(&d, &session, &quick(0, &bad), "f1"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(line, serde_json::json!({"error": "bad-reply"}));
}

/// An item agent's draft is refused with 403 before any run starts: experts are the human's and
/// the foreman's (expert-settings D6).
#[test]
fn assist_item_agent_gets_403() {
    let mut d = Daemon::new("assist-agent");
    support::world::one_repo(&d, "alice", &["01"]);
    d.start();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let worker = d
        .cli()
        .header(
            "x-pernix-terminal",
            &format!("{} tab-01:leaf-01 wt-01", support::world::handle("01")),
        )
        .header("x-pernix-agent", "claude opus-5");
    let reply = rt.block_on(worker.post_json(
        "/api/experts/draft",
        &serde_json::json!({ "prompt": "a DBA", "form": "f1" }),
    ));
    assert_eq!(reply.status, 403, "{:?}", reply.json());
    assert_eq!(
        reply.json()["message"],
        "Only the human or the foreman can change experts. Ask the foreman.",
        "{:?}",
        reply.json()
    );
}
