//! Fake `claude` and `codex` for assist tests (expert-settings tasks 1 and 3, assist-agent task 2):
//! std and serde_json only, never the real agents. One bin plays both: `exec` is codex's run,
//! `login` its sign-in, anything else is claude's run.
//!
//! `auth status --json` prints `{"loggedIn": b}`. `login status` exits 0 when signed in, exit 1
//! with "Not logged in" when not, exit 3 with "boom" when `FAKE_CLAUDE_AUTH` is `error`.
//! Signed out is `FAKE_CLAUDE_AUTH` `false` (the run's env seam, `Agent::env`), or the steer
//! folder holds `signed-out`.
//!
//! Prompt protocol (no `FAKE_ASSIST_DIR`): the run clears the env, so the test's settings come in
//! the prompt on stdin. Line 1 a loopback port or `-`, line 2 a release file or `-`, then
//! optionally line 3 an exit code and the rest the stdout to print. With a port, the child
//! connects and sends one JSON line `{"role":"child","pid","cwd","args","env"}`, starts a
//! grandchild of itself that connects and sends `{"role":"grandchild","pid"}`. With a release
//! file, both block until it exists. The child then prints the given stdout (default: a good
//! reply in the agent's own shape) and exits with the given code (default 0).
//!
//! Steered (`FAKE_ASSIST_DIR` set, QA): the folder's files replace the prompt protocol. `hold`:
//! the run blocks while it exists. `reply` and `code`: stdout and exit code (defaults: a good
//! reply, 0). Each run appends one JSON line to `log`: `args`, `stdin`, `cwd`, `listing` of cwd,
//! `schema` (claude's `--json-schema` value or codex's `--output-schema` file), `pid` of the run
//! and `child`, the pid of a long-lived child that blocks while `hold` exists.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;
use std::{env, fs, io, thread};

const GRANDCHILD: &str = "--fake-grandchild";
const HOLD: &str = "--fake-hold";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some(GRANDCHILD) => return grandchild(&args[1..]),
        Some(HOLD) => {
            if let Some(file) = args.get(1) {
                block_while(Path::new(file));
            }
            return ExitCode::SUCCESS;
        }
        Some("auth") => {
            println!("{}", serde_json::json!({ "loggedIn": !signed_out() }));
            return ExitCode::SUCCESS;
        }
        Some("login") => return login(),
        _ => {}
    }
    let is_exec = args.first().map(String::as_str) == Some("exec");
    let mut prompt = String::new();
    if io::stdin().read_to_string(&mut prompt).is_err() {
        return ExitCode::from(2);
    }
    if let Some(dir) = env::var_os("FAKE_ASSIST_DIR") {
        return steered(&args, Path::new(&dir), &prompt, is_exec);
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
        println!("{}", default_reply(is_exec));
    } else {
        println!("{}", rest.join("\n"));
    }
    ExitCode::from(code)
}

/// Signed out: `FAKE_CLAUDE_AUTH` is `false`, or the steer folder holds `signed-out`.
fn signed_out() -> bool {
    env::var("FAKE_CLAUDE_AUTH").is_ok_and(|v| v == "false")
        || env::var_os("FAKE_ASSIST_DIR").is_some_and(|d| Path::new(&d).join("signed-out").exists())
}

/// `codex login status`.
fn login() -> ExitCode {
    if env::var("FAKE_CLAUDE_AUTH").is_ok_and(|v| v == "error") {
        eprintln!("boom");
        return ExitCode::from(3);
    }
    if signed_out() {
        println!("Not logged in");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// The run's stdout when no reply is given: claude's result or codex's last agent message.
fn default_reply(is_exec: bool) -> String {
    if is_exec {
        let draft = serde_json::json!({"name": "fake"}).to_string();
        serde_json::json!({"type": "item.completed", "item": {"type": "agent_message", "text": draft}})
            .to_string()
    } else {
        serde_json::json!({"type": "result", "is_error": false, "structured_output": {"name": "fake"}})
            .to_string()
    }
}

/// The schema a run was given: claude's `--json-schema` value, codex's `--output-schema` file.
fn schema_of(args: &[String]) -> Option<String> {
    if let Some(i) = args.iter().position(|a| a == "--json-schema") {
        return args.get(i + 1).cloned();
    }
    let i = args.iter().position(|a| a == "--output-schema")?;
    fs::read_to_string(args.get(i + 1)?).ok()
}

/// A steered run (see the module doc): logs itself, blocks on `hold`, replies from the folder.
fn steered(args: &[String], dir: &Path, prompt: &str, is_exec: bool) -> ExitCode {
    let Ok(exe) = env::current_exe() else {
        return ExitCode::from(3);
    };
    let Ok(child) = Command::new(exe)
        .arg(HOLD)
        .arg(dir.join("hold"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return ExitCode::from(3);
    };
    let mut listing: Vec<String> = fs::read_dir(".")
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    listing.sort();
    let line = serde_json::json!({
        "args": args,
        "stdin": prompt,
        "cwd": env::current_dir().unwrap_or_default(),
        "listing": listing,
        "schema": schema_of(args),
        "pid": std::process::id(),
        "child": child.id(),
    });
    let logged = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("log"))
        .and_then(|mut f| writeln!(f, "{line}"));
    if logged.is_err() {
        return ExitCode::from(3);
    }
    block_while(&dir.join("hold"));
    let out = fs::read_to_string(dir.join("reply"))
        .unwrap_or_else(|_| format!("{}\n", default_reply(is_exec)));
    print!("{out}");
    let code = fs::read_to_string(dir.join("code"))
        .ok()
        .and_then(|c| c.trim().parse().ok())
        .unwrap_or(0);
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

fn block_while(file: &Path) {
    while file.exists() {
        thread::sleep(Duration::from_millis(10));
    }
}
