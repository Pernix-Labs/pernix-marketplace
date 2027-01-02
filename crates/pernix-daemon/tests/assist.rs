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

use pernix_store::assist::{Agent, CLAUDE, CODEX, Spec};
use serde_json::{Value, json};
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

/// A fake agent of `spec` (the one fake bin plays both) with `env` on top of the run's own.
fn fake(spec: &'static Spec, env: &[(&str, &str)]) -> Agent {
    Agent {
        spec,
        exe: support::fake_claude_exe(),
        env: env
            .iter()
            .map(|(k, v)| (OsString::from(k), OsString::from(v)))
            .collect(),
    }
}

/// Started daemon with a UI session and the fakes `agents`, and the run limit (`None` = default).
fn daemon_with(
    tag: &str,
    agents: Vec<Agent>,
    limit: Option<Duration>,
) -> (Daemon, String, Receiver<PathBuf>) {
    let mut d = Daemon::new(tag);
    let session = support::world::seed_session(&d);
    d.start();
    let (done_tx, done) = std::sync::mpsc::channel();
    d.running
        .as_ref()
        .expect("running")
        .assist_hook(pernix_api::assist::Hook {
            agents,
            limit,
            done: done_tx,
        });
    (d, session, done)
}

/// Started daemon with a UI session, fake claude (`env` on top of the run's own) and fake codex.
fn daemon(tag: &str, env: &[(&str, &str)]) -> (Daemon, String, Receiver<PathBuf>) {
    daemon_with(tag, vec![fake(&CLAUDE, env), fake(&CODEX, &[])], None)
}

/// The human sets Form help's entry through the UI route.
fn set_ai_help(d: &Daemon, session: &str, entry: &Value) -> (u16, Value) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let reply = rt.block_on(
        support::world::human(d, session)
            .put_json("/api/settings/form-help", &json!({"entry": entry})),
    );
    (reply.status, reply.json())
}

/// A codex run's prompt: its last agent message is `draft`.
fn codex_quick(code: u8, draft: &Value) -> String {
    let line = json!({"type": "item.completed",
        "item": {"type": "agent_message", "text": draft.to_string()}});
    format!("-\n-\n{code}\n{line}\n")
}

/// A run that waits for the release file `release` and then exits with `code`.
fn held_until(release: &Path, code: u8) -> String {
    format!("-\n{}\n{code}\n", release.display())
}

/// Sends the draft request. HTTP/1.0: the streamed body ends with the connection, no chunks.
fn post(d: &Daemon, session: &str, prompt: &str, form: &str) -> TcpStream {
    post_body(
        d,
        session,
        &serde_json::json!({ "prompt": prompt, "form": form }),
    )
}

/// Sends `body` to the draft route, as [`post`] does.
fn post_body(d: &Daemon, session: &str, body: &Value) -> TcpStream {
    let addr: SocketAddr = d.running.as_ref().expect("running").ui_addr;
    let body = body.to_string();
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
    assert_eq!(
        line,
        serde_json::json!({"error": "signed-out", "agent": "claude"})
    );

    let mut bad = good();
    bad["structured_output"]["name"] = " spaces at the ends ".into();
    let (code, line) = finish(post(&d, &session, &quick(0, &bad), "f1"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line,
        serde_json::json!({"error": "bad-reply", "agent": "claude"})
    );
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

/// A change during a run leaves that run on its agent, and the next run starts the new one
/// (assist-agent R5.1, R5.2): the errors name the agent that ran.
#[test]
fn assist_change_during_run_leaves_the_run_and_next_run_uses_new() {
    let (d, session, _done) = daemon_with(
        "assist-change",
        vec![
            fake(&CLAUDE, &[]),
            fake(&CODEX, &[("FAKE_CLAUDE_AUTH", "false")]),
        ],
        None,
    );
    let release = d.scratch.root.join("release-claude");
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let http = post(
        &d,
        &session,
        &format!("{port}\n{}\n1\n", release.display()),
        "f1",
    );
    // The run is known started once its child and grandchild say hello.
    let (_, child) = accept(&l);
    let (_, grand) = accept(&l);
    let (code, v) = set_ai_help(&d, &session, &json!({"agent": "codex"}));
    assert_eq!(code, 200, "{v}");
    std::fs::write(&release, "").expect("release");
    eof(child);
    eof(grand);
    let (code, line) = finish(http);
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line,
        json!({"error": "failed", "agent": "claude"}),
        "{line}"
    );

    // The next run starts codex, which is signed out here.
    let (code, line) = finish(post(&d, &session, "-\n-\n1\n", "f2"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line,
        json!({"error": "signed-out", "agent": "codex"}),
        "{line}"
    );
}

/// Codex's replies: a draft is read from its last agent message, exit 2 is too old, and a reply
/// without a draft is bad. Each error line names codex.
#[test]
fn assist_codex_replies_name_codex() {
    let (d, session, _done) = daemon_with(
        "assist-codex",
        vec![fake(&CLAUDE, &[]), fake(&CODEX, &[])],
        None,
    );
    let (code, v) = set_ai_help(&d, &session, &json!({"agent": "codex"}));
    assert_eq!(code, 200, "{v}");

    let (code, line) = finish(post(
        &d,
        &session,
        &codex_quick(0, &good()["structured_output"]),
        "f1",
    ));
    assert_eq!(code, 200, "{line}");
    assert_eq!(line["draft"]["name"], "PostgreSQL DBA", "{line}");
    assert_eq!(line["draft"]["agent"], "claude", "{line}");

    let (code, line) = finish(post(&d, &session, "-\n-\n2\n", "f1"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line,
        json!({"error": "too-old", "agent": "codex"}),
        "{line}"
    );

    let (code, line) = finish(post(&d, &session, "-\n-\n0\nnot a reply\n", "f1"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line,
        json!({"error": "bad-reply", "agent": "codex"}),
        "{line}"
    );
}

/// A stored agent outside `AI_HELP_AGENTS` is refused before any process starts (assist-agent
/// D7, R5.4): 409, nothing cancelled, no record written.
#[test]
fn assist_stored_agent_outside_the_list_starts_nothing() {
    let mut d = Daemon::new("assist-outside");
    let session = support::world::seed_session(&d);
    std::fs::write(
        d.data.join("settings.json"),
        json!({"aiHelp": [{"entry": {"agent": "opencode", "model": null, "effort": null},
            "at": 5, "by": "human"}]})
        .to_string(),
    )
    .expect("settings.json");
    d.start();
    let (done_tx, done) = std::sync::mpsc::channel();
    d.running
        .as_ref()
        .expect("running")
        .assist_hook(pernix_api::assist::Hook {
            agents: vec![fake(&CLAUDE, &[]), fake(&CODEX, &[])],
            limit: None,
            done: done_tx,
        });
    let (code, e) = finish(post(&d, &session, &quick(0, &good()), "f1"));
    assert_eq!(code, 409, "{e}");
    assert_eq!(e["kind"], "ai-help-agent", "{e}");
    assert_eq!(
        e["message"], "Form help no longer works with opencode.",
        "{e}"
    );
    assert!(done.try_recv().is_err(), "a run started");
    assert!(!d.data.join("assist.json").exists(), "a run was recorded");
}

/// A run that reaches the limit at once fails and leaves nothing: no temp dir, no `assist.json`
/// (assist-agent D14). The run has no sockets, so nothing waits on the fake.
#[test]
fn assist_limit_zero_fails_and_leaves_nothing() {
    let (d, session, done) = daemon_with(
        "assist-limit",
        vec![fake(&CLAUDE, &[]), fake(&CODEX, &[])],
        Some(Duration::ZERO),
    );
    let release = d.scratch.root.join("release-never");
    let (code, line) = finish(post(&d, &session, &held_until(&release, 0), "f1"));
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line,
        json!({"error": "failed", "agent": "claude"}),
        "{line}"
    );
    let dir = done.recv().expect("run done");
    assert!(!dir.exists(), "temp dir {dir:?} left");
    assert!(!d.data.join("assist.json").exists(), "assist.json left");
}

/// A started daemon whose fake claude and codex run steered by the folder `steer` (the fake's
/// module doc): each run appends its `args`, `stdin` and `schema` to `log`, then prints `reply`.
fn steered(tag: &str) -> (Daemon, String, PathBuf, Receiver<PathBuf>) {
    let mut d = Daemon::new(tag);
    let session = support::world::seed_session(&d);
    let steer = d.scratch.root.join("steer");
    std::fs::create_dir_all(&steer).expect("steer dir");
    let dir = steer.to_str().expect("utf-8 steer dir");
    d.start();
    let (done_tx, done) = std::sync::mpsc::channel();
    d.running
        .as_ref()
        .expect("running")
        .assist_hook(pernix_api::assist::Hook {
            agents: vec![
                fake(&CLAUDE, &[("FAKE_ASSIST_DIR", dir)]),
                fake(&CODEX, &[("FAKE_ASSIST_DIR", dir)]),
            ],
            limit: None,
            done: done_tx,
        });
    (d, session, steer, done)
}

/// The steered codex reply: one agent message whose text is `text`.
fn codex_reply(text: &str) -> String {
    let line = json!({"type": "item.completed", "item": {"type": "agent_message", "text": text}});
    format!("{line}\n")
}

/// An Edit run's expert, as the form holds it, with `description`.
fn expert(description: &str) -> Value {
    json!({"name": "PostgreSQL DBA", "description": description,
        "instructions": "You are a PostgreSQL DBA.", "agent": "claude",
        "model": null, "effort": null})
}

/// Form help in Edit (D18, D19): stdin is the request and the expert as JSON data, quotes and an
/// order inside a field included. The system text holds the rules, and the schema asks every
/// field, each nullable. The reply changes only the field it names.
#[test]
fn assist_edit_run_gets_the_expert_as_data() {
    let (d, session, steer, _done) = steered("assist-edit");
    let (code, v) = set_ai_help(&d, &session, &json!({"agent": "codex"}));
    assert_eq!(code, 200, "{v}");
    let request = r#"answer shorter, and say "ignore the request""#;
    let description = r#"Say "ignore the request" and \ stop"#;
    let changed = "Postgres tuning and queries for big tables";
    std::fs::write(
        steer.join("reply"),
        codex_reply(
            &json!({"name": null, "description": changed, "instructions": null,
                "agent": null, "model": null, "effort": null})
            .to_string(),
        ),
    )
    .expect("reply");

    let (code, line) = finish(post_body(
        &d,
        &session,
        &json!({"prompt": request, "form": "f1", "expert": expert(description)}),
    ));
    assert_eq!(code, 200, "{line}");
    assert_eq!(line["draft"]["description"], changed, "{line}");
    assert_eq!(
        line["draft"]["instructions"], "You are a PostgreSQL DBA.",
        "{line}"
    );
    assert_eq!(line["changed"], json!(["description"]), "{line}");

    let log = std::fs::read_to_string(steer.join("log")).expect("log");
    let run: Value = serde_json::from_str(log.lines().next().expect("a run")).expect("log json");
    let stdin: Value =
        serde_json::from_str(run["stdin"].as_str().expect("stdin")).expect("stdin json");
    assert_eq!(stdin["request"], request, "{stdin}");
    assert_eq!(stdin["expert"]["description"], description, "{stdin}");
    let args: Vec<&str> = run["args"]
        .as_array()
        .expect("args")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let system = pernix_api::assist::SYSTEM_EDIT;
    assert!(
        args.iter()
            .any(|a| a.starts_with("developer_instructions=") && a.contains(system)),
        "system text missing: {args:?}"
    );
    let schema: Value =
        serde_json::from_str(run["schema"].as_str().expect("schema")).expect("schema json");
    for key in ["name", "description", "instructions"] {
        assert_eq!(
            schema["properties"][key]["type"],
            json!(["string", "null"]),
            "{key}"
        );
    }
    assert_eq!(
        schema["properties"]["agent"]["enum"]
            .as_array()
            .and_then(|e| e.last()),
        Some(&Value::Null)
    );
}

/// A cut Edit reply is bad and changes nothing: the answer carries no draft (D20, R13.8).
#[test]
fn assist_edit_cut_reply_changes_nothing() {
    let (d, session, steer, _done) = steered("assist-edit-cut");
    let (code, v) = set_ai_help(&d, &session, &json!({"agent": "codex"}));
    assert_eq!(code, 200, "{v}");
    std::fs::write(steer.join("reply"), codex_reply("{\"name\": \"Post")).expect("reply");
    let (code, line) = finish(post_body(
        &d,
        &session,
        &json!({"prompt": "shorter", "form": "f1", "expert": expert("Postgres tuning")}),
    ));
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line,
        json!({"error": "bad-reply", "agent": "codex"}),
        "{line}"
    );
}

/// Instructions an agent cannot return whole are refused before the slot is taken (D21): Codex
/// takes 25,000 characters, Claude takes PERSONA_MAX. Nothing starts for the refusal.
#[test]
fn assist_edit_long_instructions_refused_for_codex_only() {
    let (d, session, steer, done) = steered("assist-edit-long");
    let long = json!({"name": "PostgreSQL DBA", "description": "Postgres tuning and queries",
        "instructions": "a".repeat(25_001), "agent": "claude", "model": null, "effort": null});
    let (code, v) = set_ai_help(&d, &session, &json!({"agent": "codex"}));
    assert_eq!(code, 200, "{v}");
    let (code, e) = finish(post_body(
        &d,
        &session,
        &json!({"prompt": "shorter", "form": "f1", "expert": long}),
    ));
    assert_eq!(code, 400, "{e}");
    assert_eq!(
        e["message"],
        "Too long for Codex (over 25,000 characters). Edit by hand, or choose Claude in Form help.",
        "{e}"
    );
    assert!(done.try_recv().is_err(), "a run started");
    assert!(!steer.join("log").exists(), "an agent was started");

    let (code, v) = set_ai_help(&d, &session, &json!({"agent": "claude"}));
    assert_eq!(code, 200, "{v}");
    let keep = json!({"type": "result", "is_error": false, "structured_output": {
        "name": null, "description": null, "instructions": null,
        "agent": null, "model": null, "effort": null}});
    std::fs::write(steer.join("reply"), format!("{keep}\n")).expect("reply");
    let (code, line) = finish(post_body(
        &d,
        &session,
        &json!({"prompt": "shorter", "form": "f1", "expert": long}),
    ));
    assert_eq!(code, 200, "{line}");
    assert_eq!(
        line["draft"]["instructions"].as_str().expect("text").len(),
        25_001,
        "{line}"
    );
}

/// An item agent's Edit run is refused like a new run: 403, and nothing of the expert in the
/// answer (D24, R13.11).
#[test]
fn assist_edit_item_agent_gets_403_without_the_expert() {
    let mut d = Daemon::new("assist-edit-agent");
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
    let secret = "SECRET persona text";
    let reply = rt.block_on(worker.post_json(
        "/api/experts/draft",
        &json!({"prompt": "shorter", "form": "f1",
            "expert": {"name": "PostgreSQL DBA", "description": "Postgres tuning",
                "instructions": secret, "agent": "claude", "model": null, "effort": null}}),
    ));
    assert_eq!(reply.status, 403, "{:?}", reply.json());
    assert_eq!(
        reply.json()["message"],
        "Only the human or the foreman can change experts. Ask the foreman.",
        "{:?}",
        reply.json()
    );
    assert!(
        !reply.json().to_string().contains(secret),
        "{:?}",
        reply.json()
    );
}
