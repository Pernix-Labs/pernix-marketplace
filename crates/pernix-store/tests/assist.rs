//! Assist run proofs (expert-settings task 1, D5; assist-agent task 2): cancel ends the child and
//! the grandchild it started (process group on Unix, job object on Windows), and the temp dir is
//! gone. Arguments per agent, codex reply and sign-in, and the steered fake. No sleeps: the test
//! blocks on accept, socket EOF and the run's own return.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pernix_store::assist::{self, Agent, CLAUDE, CODEX, RUN_LIMIT, Reply, Run, Spec};
use pernix_store::child::Out;

/// The built bin, found by an ancestor scan of the test exe; never copied.
fn fake(spec: &'static Spec) -> Agent {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-claude{}", std::env::consts::EXE_SUFFIX);
    let exe = exe
        .ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-claude not built: cargo build -p pernix-store --features fake --bins");
    Agent {
        spec,
        exe,
        env: Vec::new(),
    }
}

/// Never created: the fake processes block until killed.
fn never(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("pnx-assist-never-{tag}-{}", std::process::id()))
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

fn words(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| (*s).to_owned()).collect()
}

/// The argument list a fake run of `spec` was started with, and its run dir. The child's hello
/// waits in the listener's backlog: the run ends before it is read.
fn started(
    spec: &'static Spec,
    model: Option<&str>,
    effort: Option<&str>,
) -> (Vec<String>, PathBuf) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let run = Run::start(
        &fake(spec),
        model,
        effort,
        "system",
        &format!("{port}\n-\n"),
        "{}",
    )
    .expect("start");
    let out = run
        .wait(&AtomicBool::new(false), RUN_LIMIT)
        .expect("wait")
        .expect("exited");
    assert_eq!(out.code, Some(0));
    let (child, _) = accept(&l);
    let args = child["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|a| a.as_str().expect("arg").to_owned())
        .collect();
    // The child reports its cwd resolved (`/private/var` on macOS): the run dir is named as built.
    let cwd = PathBuf::from(child["cwd"].as_str().expect("cwd"));
    let run = cwd.parent().expect("run dir");
    (args, std::env::temp_dir().join(name(run)))
}

#[test]
fn assist_cancel_ends_child_and_grandchild() {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let release = never("cancel");
    let prompt = format!("{port}\n{}\n", release.display());
    let run = Run::start(
        &fake(&CLAUDE),
        Some("haiku"),
        Some("low"),
        "system",
        &prompt,
        "{}",
    )
    .expect("start");
    let dir = run.dir().to_path_buf();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let waiter = std::thread::spawn(move || run.wait(&flag, RUN_LIMIT));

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

#[test]
fn assist_reply_parsed() {
    let draft = serde_json::json!({"name": "PostgreSQL DBA", "agent": "claude"});
    let out = serde_json::json!({"type": "result", "is_error": false, "structured_output": draft});
    let run = Run::start(
        &fake(&CLAUDE),
        None,
        None,
        "system",
        &format!("-\n-\n0\n{out}\n"),
        "{}",
    )
    .expect("start");
    let out = run
        .wait(&AtomicBool::new(false), RUN_LIMIT)
        .expect("wait")
        .expect("exited");
    assert_eq!((CLAUDE.reply)(&out), Reply::Draft(draft));

    let err = serde_json::json!({"type": "result", "is_error": true});
    let run = Run::start(
        &fake(&CLAUDE),
        None,
        None,
        "system",
        &format!("-\n-\n1\n{err}\n"),
        "{}",
    )
    .expect("start");
    let out = run
        .wait(&AtomicBool::new(false), RUN_LIMIT)
        .expect("wait")
        .expect("exited");
    assert_eq!((CLAUDE.reply)(&out), Reply::Failed);
}

#[test]
fn assist_leftover_other_start_not_killed() {
    let data = std::env::temp_dir().join(format!("pnx-assist-data-{}", std::process::id()));
    std::fs::create_dir_all(&data).expect("data dir");
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let prompt = format!("{port}\n{}\n", never("leftover").display());
    let mut run = Run::start(&fake(&CLAUDE), None, None, "system", &prompt, "{}").expect("start");
    run.record(&data, &|_| Ok(1)).expect("record");
    let file = data.join("assist.json");
    assert!(file.is_file(), "no assist.json while the run is open");
    let (_, child_sock) = accept(&l);
    let (_, grand_sock) = accept(&l);

    // The pid now has another start time: another process, never killed.
    assist::clear_leftover(&data, &|_| Ok(2));
    assert!(!file.exists(), "assist.json left");
    for s in [&child_sock, &grand_sock] {
        s.set_nonblocking(true).expect("nonblocking");
        let e = (&*s).read(&mut [0u8; 8]).expect_err("process ended");
        assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock, "{e}");
        s.set_nonblocking(false).expect("blocking");
    }

    let cancel = AtomicBool::new(true);
    assert!(run.wait(&cancel, RUN_LIMIT).expect("wait").is_none());
    eof(child_sock);
    eof(grand_sock);
    std::fs::remove_dir_all(&data).expect("remove data");
}

#[test]
fn assist_claude_arguments() {
    let (args, dir) = started(&CLAUDE, Some("haiku"), Some("low"));
    let mut want = words(&["-p", "--safe-mode", "--model", "haiku", "--effort", "low"]);
    want.extend(want_claude_rest(&dir));
    assert_eq!(args, want);

    let (args, dir) = started(&CLAUDE, None, None);
    let mut want = words(&["-p", "--safe-mode"]);
    want.extend(want_claude_rest(&dir));
    assert_eq!(args, want);
}

/// claude's arguments after the model and effort pair: today's list plus the last flag.
fn want_claude_rest(dir: &Path) -> Vec<String> {
    let mut want = words(&[
        "--tools",
        "",
        "--permission-mode",
        "dontAsk",
        "--permission-prompts",
        "none",
        "--output-format",
        "json",
        "--json-schema",
        "{}",
        "--system-prompt-file",
    ]);
    want.push(dir.join("system.txt").to_string_lossy().into_owned());
    want.push("--no-session-persistence".into());
    want
}

#[test]
fn assist_codex_arguments() {
    let (args, dir) = started(&CODEX, Some("gpt-test"), Some("high"));
    assert_eq!(
        args,
        codex_want(&dir, &["-m", "gpt-test", "--effort", "high"])
    );

    let (args, dir) = started(&CODEX, None, None);
    assert_eq!(args, codex_want(&dir, &[]));
}

/// D3's command, copied: `extra` is the model and effort pair, when set.
fn codex_want(dir: &Path, extra: &[&str]) -> Vec<String> {
    let mut want = words(&[
        "exec",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--no-subagents",
        "--skip-git-repo-check",
        "-s",
        "read-only",
        "--web-search",
        "disabled",
    ]);
    for f in [
        "shell_tool",
        "code_mode_host",
        "apps",
        "plugins",
        "hooks",
        "multi_agent",
        "browser_use",
        "computer_use",
        "in_app_browser",
        "image_generation",
        "view_image",
    ] {
        want.extend(words(&["--disable", f]));
    }
    want.extend(words(extra));
    want.extend(words(&["--output-schema"]));
    want.push(dir.join("schema.json").to_string_lossy().into_owned());
    want.extend(words(&["--json", "-c"]));
    want.push("developer_instructions=\"system\"".into());
    want.push("-".into());
    want
}

#[test]
fn assist_toml_string_escapes() {
    assert_eq!(
        assist::toml_string("\"\\\n\t\u{1}\u{7f}é"),
        "\"\\\"\\\\\\n\\t\\u0001\\u007fé\""
    );
}

/// A finished codex run with `stdout` lines.
fn codex_out(code: Option<i32>, stdout: &str) -> Out {
    Out {
        code,
        stdout: stdout.as_bytes().to_vec(),
        stderr: Vec::new(),
    }
}

/// One `item.completed` line with an `agent_message` of `text`.
fn message(text: &str) -> String {
    serde_json::json!({"type": "item.completed", "item": {"type": "agent_message", "text": text}})
        .to_string()
}

#[test]
fn assist_codex_reply_last_message_wins() {
    let stdout = format!(
        "{}\n{}\n{}\n",
        r#"{"type":"thread.started"}"#,
        message(r#"{"name":"First"}"#),
        message(r#"{"name":"Second"}"#)
    );
    assert_eq!(
        (CODEX.reply)(&codex_out(Some(0), &stdout)),
        Reply::Draft(serde_json::json!({"name": "Second"}))
    );
}

#[test]
fn assist_codex_reply_without_draft_is_bad() {
    let no_message = r#"{"type":"turn.completed"}"#;
    assert_eq!((CODEX.reply)(&codex_out(Some(0), no_message)), Reply::Bad);
    let not_json = message("not json");
    assert_eq!((CODEX.reply)(&codex_out(Some(0), &not_json)), Reply::Bad);
}

#[test]
fn assist_codex_reply_exit_codes() {
    let good = message(r#"{"name":"First"}"#);
    assert_eq!((CODEX.reply)(&codex_out(Some(1), &good)), Reply::Failed);
    assert_eq!((CODEX.reply)(&codex_out(Some(2), &good)), Reply::TooOld);
}

#[test]
fn assist_codex_signed_out_read() {
    let mut agent = fake(&CODEX);
    agent.env = vec![(OsString::from("FAKE_CLAUDE_AUTH"), OsString::from("false"))];
    assert_eq!(
        assist::signed_in(&agent, &AtomicBool::new(false)),
        Some(false)
    );
    agent.env.clear();
    assert_eq!(
        assist::signed_in(&agent, &AtomicBool::new(false)),
        Some(true)
    );
}

#[test]
fn assist_codex_sign_in_failure_is_unknown() {
    let mut agent = fake(&CODEX);
    agent.env = vec![(OsString::from("FAKE_CLAUDE_AUTH"), OsString::from("error"))];
    assert_eq!(assist::signed_in(&agent, &AtomicBool::new(false)), None);
}

#[test]
fn assist_steered_run_logs_and_replies() {
    let steer = std::env::temp_dir().join(format!("pnx-assist-steer-{}", std::process::id()));
    std::fs::create_dir_all(&steer).expect("steer dir");
    let draft = serde_json::json!({"name": "Steered"});
    std::fs::write(
        steer.join("reply"),
        format!("{}\n", message(&draft.to_string())),
    )
    .expect("reply");
    let mut agent = fake(&CODEX);
    agent.env = vec![(
        OsString::from("FAKE_ASSIST_DIR"),
        steer.clone().into_os_string(),
    )];
    let run = Run::start(
        &agent,
        Some("gpt-test"),
        None,
        "system",
        "the person's text",
        r#"{"type":"object"}"#,
    )
    .expect("start");
    let out = run
        .wait(&AtomicBool::new(false), RUN_LIMIT)
        .expect("wait")
        .expect("exited");
    assert_eq!((CODEX.reply)(&out), Reply::Draft(draft));

    let log = std::fs::read_to_string(steer.join("log")).expect("log");
    let entries: Vec<serde_json::Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).expect("log json"))
        .collect();
    assert_eq!(entries.len(), 1, "{log}");
    let e = &entries[0];
    assert_eq!(e["args"][0], "exec", "{e}");
    assert_eq!(e["stdin"], "the person's text", "{e}");
    assert_eq!(e["listing"], serde_json::json!([]), "{e}");
    assert_eq!(e["schema"], r#"{"type":"object"}"#, "{e}");
    assert!(e["pid"].is_u64() && e["child"].is_u64(), "{e}");
    std::fs::remove_dir_all(&steer).expect("remove steer dir");
}
