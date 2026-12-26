//! Fake `claude` for assist tests (expert-settings task 1): std and serde_json only, never the
//! real claude.
//!
//! The run clears the env, so the test's settings come in the prompt on stdin: line 1 a
//! loopback port, line 2 a release file. The child connects to the port and sends one JSON line
//! `{"role":"child","pid","cwd","args","env"}`, starts a grandchild of itself that connects and
//! sends `{"role":"grandchild","pid"}`, then both block until the release file exists. The child
//! then prints a `result` JSON with `structured_output` and exits 0.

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
    let mut prompt = String::new();
    if io::stdin().read_to_string(&mut prompt).is_err() {
        return ExitCode::from(2);
    }
    let mut lines = prompt.lines();
    let (Some(port), Some(release)) = (lines.next(), lines.next()) else {
        return ExitCode::from(2);
    };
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
    let Some(_sock) = connect(port, &hello) else {
        return ExitCode::from(3);
    };
    let started = env::current_exe().and_then(|exe| {
        Command::new(exe)
            .args([GRANDCHILD, port, release])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    });
    if started.is_err() {
        return ExitCode::from(4);
    }
    block_until(Path::new(release));
    println!(
        "{}",
        serde_json::json!({"type": "result", "is_error": false, "structured_output": {"name": "fake"}})
    );
    ExitCode::SUCCESS
}

fn grandchild(args: &[String]) -> ExitCode {
    let [port, release] = args else {
        return ExitCode::from(2);
    };
    let hello = serde_json::json!({"role": "grandchild", "pid": std::process::id()});
    let Some(_sock) = connect(port, &hello) else {
        return ExitCode::from(3);
    };
    block_until(Path::new(release));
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
