//! Fake `claude` for assist tests (expert-settings tasks 1 and 3): std and serde_json only,
//! never the real claude.
//!
//! `auth status --json` prints `{"loggedIn": b}`, `b` false only when `FAKE_CLAUDE_AUTH` is
//! `false` (the run's env seam, `Claude::env`).
//!
//! `-p`: the run clears the env, so the test's settings come in the prompt on stdin. Line 1 a
//! loopback port or `-`, line 2 a release file or `-`, then optionally line 3 an exit code and
//! the rest the stdout to print. With a port, the child connects and sends one JSON line
//! `{"role":"child","pid","cwd","args","env"}`, starts a grandchild of itself that connects and
//! sends `{"role":"grandchild","pid"}`. With a release file, both block until it exists. The
//! child then prints the given stdout (default: a `result` JSON with `structured_output`) and
//! exits with the given code (default 0).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;
use std::{env, io, thread};

const GRANDCHILD: &str = "--fake-grandchild";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(GRANDCHILD) {
        return grandchild(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("auth") {
        let on = env::var("FAKE_CLAUDE_AUTH").map_or(true, |v| v != "false");
        println!("{}", serde_json::json!({ "loggedIn": on }));
        return ExitCode::SUCCESS;
    }
    let mut prompt = String::new();
    if io::stdin().read_to_string(&mut prompt).is_err() {
        return ExitCode::from(2);
    }
    let mut lines = prompt.lines();
    let (Some(port), Some(release)) = (lines.next(), lines.next()) else {
        return ExitCode::from(2);
    };
    let code: u8 = lines.next().and_then(|c| c.parse().ok()).unwrap_or(0);
    let rest: Vec<&str> = lines.collect();
    let _socks = if port == "-" {
        None
    } else {
        match hello(&args, port, release) {
            Some(s) => Some(s),
            None => return ExitCode::from(3),
        }
    };
    if release != "-" {
        block_until(Path::new(release));
    }
    if rest.is_empty() {
        println!(
            "{}",
            serde_json::json!({"type": "result", "is_error": false, "structured_output": {"name": "fake"}})
        );
    } else {
        println!("{}", rest.join("\n"));
    }
    ExitCode::from(code)
}

/// Child hello on `port`, then a grandchild of itself; `None` when either fails.
fn hello(args: &[String], port: &str, release: &str) -> Option<TcpStream> {
    let mut env: Vec<String> = env::vars_os()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    env.sort();
    let hello = serde_json::json!({
        "role": "child",
        "pid": std::process::id(),
        "cwd": env::current_dir().unwrap_or_default(),
        "args": args,
        "env": env,
    });
    let sock = connect(port, &hello)?;
    env::current_exe()
        .and_then(|exe| {
            Command::new(exe)
                .args([GRANDCHILD, port, release])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        })
        .ok()?;
    Some(sock)
}

fn grandchild(args: &[String]) -> ExitCode {
    let [port, release] = args else {
        return ExitCode::from(2);
    };
    let hello = serde_json::json!({"role": "grandchild", "pid": std::process::id()});
    let Some(_sock) = connect(port, &hello) else {
        return ExitCode::from(3);
    };
    if release != "-" {
        block_until(Path::new(release));
    }
    ExitCode::SUCCESS
}

/// The socket stays open as long as the process lives: the test reads EOF at its end.
fn connect(port: &str, hello: &serde_json::Value) -> Option<TcpStream> {
    let mut s = TcpStream::connect(("127.0.0.1", port.parse::<u16>().ok()?)).ok()?;
    s.write_all(format!("{hello}\n").as_bytes()).ok()?;
    Some(s)
}

fn block_until(file: &Path) {
    while !file.exists() {
        thread::sleep(Duration::from_millis(10));
    }
}
