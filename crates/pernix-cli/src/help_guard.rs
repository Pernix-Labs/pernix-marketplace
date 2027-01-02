//! Rights of Help for commands that act on the computer or in Orca by themselves (Help chats 1,
//! design section 2): the gate of the service sees only requests, so they are refused here first.

use std::io::Write;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use pernix_model::chat::ChatRefusal;
use pernix_model::wire::ErrorKind;
use serde::Deserialize;

use crate::cli::{Cmd, Daemon, Expert, Global, Item, RoleCmd, Spec, Worker};
use crate::exit::{self, Local};
use crate::http::{self, Body, Headers, Method};
use crate::{Env, build, conn, start};

/// For the whole question to the service, connect included.
const LIMIT: Duration = Duration::from_secs(2);

/// Commands that act without the service. No wildcard: a new command needs a decision here.
fn acts_here(cmd: &Cmd) -> bool {
    match cmd {
        Cmd::Daemon(d) => match d {
            Daemon::Install { .. }
            | Daemon::Uninstall { .. }
            | Daemon::Start
            | Daemon::Stop
            | Daemon::Restart => true,
            Daemon::Status => false,
        },
        Cmd::Worker(w) => match w {
            Worker::Dispose { .. } | Worker::Sweep { .. } | Worker::RmWorktree { .. } => true,
        },
        Cmd::Role(r) => match r {
            RoleCmd::Start(_) => true,
        },
        Cmd::Spec(s) => match s {
            Spec::Materialize { .. } | Spec::Event(_) => true,
            Spec::Validate { .. } | Spec::Render(_) | Spec::Status { .. } => false,
        },
        Cmd::Expert(e) => match &e.verb {
            Expert::Ask(_) | Expert::Wait(_) | Expert::Stop(_) => true,
            Expert::Add(_)
            | Expert::Edit(_)
            | Expert::Draft(_)
            | Expert::Rm(_)
            | Expert::Copy(_)
            | Expert::Show(_)
            | Expert::List(_)
            | Expert::Log(_)
            | Expert::Verify(_)
            | Expert::Assign(_)
            | Expert::Change(_)
            | Expert::Unassign(_) => false,
        },
        Cmd::Item(i) => match i {
            Item::Start(s) => start::spawns(s),
            Item::Create(_)
            | Item::List(_)
            | Item::Show(_)
            | Item::Wait(_)
            | Item::Seal(_)
            | Item::Restore(_)
            | Item::Path(_)
            | Item::Move(_)
            | Item::RequestStart(_)
            | Item::CancelStart(_)
            | Item::Override(_)
            | Item::Edit(_)
            | Item::Dep(_)
            | Item::Skips(_)
            | Item::Qa(_)
            | Item::AutoApprove(_)
            | Item::AutoMerge(_)
            | Item::Attach(_)
            | Item::Upload(_)
            | Item::Download(_)
            | Item::Render(_)
            | Item::Notes(_)
            | Item::Note(_)
            | Item::RequestChanges(_)
            | Item::Branch(_)
            | Item::Pushed(_)
            | Item::Dispatched(_)
            | Item::Cleanup(_)
            | Item::End(_)
            | Item::Pause(_)
            | Item::Resume(_)
            | Item::Ruling(_)
            | Item::RoleAgent(_) => false,
        },
        Cmd::Migrate(_) => true,
        // The service refuses Help's chat writes itself; its reads and its reply are allowed.
        Cmd::Chat(_) => false,
        Cmd::Thread(_)
        | Cmd::Doc(_)
        | Cmd::Review(_)
        | Cmd::Qa(_)
        | Cmd::Spike(_)
        | Cmd::Pr(_)
        | Cmd::Repo(_)
        | Cmd::Logins(_)
        | Cmd::Session(_)
        | Cmd::Orca(_)
        | Cmd::System
        | Cmd::Agents
        | Cmd::Limit(_)
        | Cmd::Settings(_)
        | Cmd::Message(_)
        | Cmd::Open(_)
        | Cmd::Render(_)
        | Cmd::Watch(_)
        | Cmd::Project(_) => false,
    }
}

/// The exit code when Help or a worker of Help runs a command that acts here; its line is printed.
pub fn refuse(cmd: &Cmd, global: &Global, env: &Env, err: &mut dyn Write) -> Option<u8> {
    if !acts_here(cmd) {
        return None;
    }
    let data = conn::data_dir(global.data_dir.as_deref(), env)?;
    let line = refusal(&data, env, LIMIT)?;
    let _ = writeln!(err, "{line}");
    Some(match cmd {
        // The session bootstrap takes 75 as "skip, no message".
        Cmd::Daemon(Daemon::Install { .. }) => Local::Locked.code(),
        _ => exit::code(ErrorKind::Rule),
    })
}

/// Whether the caller is Help or a worker of Help, or may be.
pub fn is_help(data: &Path, env: &Env) -> bool {
    refusal(data, env, LIMIT).is_some()
}

/// Why the caller is refused. Without an answer of the service within `limit` the list file says it.
fn refusal(data: &Path, env: &Env, limit: Duration) -> Option<String> {
    let help = match ask(data, env, limit) {
        Some(Answer::Me { help, worker }) => help || worker,
        Some(Answer::Unclear(message)) => return Some(message),
        None => listed(data, env).unwrap_or(false),
    };
    help.then(|| ChatRefusal::ReadOnly.to_string())
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Me { help: bool, worker: bool },
    Error { kind: Box<str>, message: String },
}

enum Answer {
    Me {
        help: bool,
        worker: bool,
    },
    /// The handle is one of a help terminal, but the service can't tell who calls.
    Unclear(String),
}

/// `GET /api/help/me`. `None`: no answer in time, or none that says who the caller is.
fn ask(data: &Path, env: &Env, limit: Duration) -> Option<Answer> {
    let (terminal, agent) = (build::claim(env), build::agent(env));
    let data = data.to_path_buf();
    let (tx, rx) = mpsc::channel();
    // A thread, because a pipe on Windows has no read timeout.
    std::thread::spawn(move || {
        let reply = || {
            let token = conn::token(&data).ok()?;
            let mut c = conn::connect(&conn::listener(&data).ok()?, limit).ok()?;
            let h = Headers {
                token: &token,
                terminal: terminal.as_deref(),
                agent: agent.as_deref(),
                key: None,
            };
            let path = "/api/help/me";
            let head = http::request(&mut c, Method::Get, path, &h, Body::Empty).ok()?;
            let body = http::read_body(&mut c, &head).ok()?;
            serde_json::from_slice::<Reply>(&body).ok()
        };
        let _ = tx.send(reply());
    });
    match rx.recv_timeout(limit).ok()?? {
        Reply::Me { help, worker } => Some(Answer::Me { help, worker }),
        Reply::Error { kind, message } => {
            (&*kind == "not-verified").then_some(Answer::Unclear(message))
        }
    }
}

/// `help/terminals.json`, as `pernix_engine::help` writes it.
#[derive(Deserialize)]
struct List {
    v: u32,
    terminals: Vec<Terminal>,
}

#[derive(Deserialize)]
struct Terminal {
    handle: Box<str>,
    later: Vec<Box<str>>,
}

/// Whether the caller's own handle is in the list. `None`: no handle, or no readable list. Then
/// the command goes on: the person must be able to start the service.
fn listed(data: &Path, env: &Env) -> Option<bool> {
    let own = env.orca_terminal_handle.as_deref()?.to_str()?;
    let bytes = std::fs::read(data.join("help").join("terminals.json")).ok()?;
    let list: List = serde_json::from_slice(&bytes).ok()?;
    let named = |t: &Terminal| *t.handle == *own || t.later.iter().any(|h| **h == *own);
    Some(list.v == 1 && list.terminals.iter().any(named))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A service that accepts and never answers: after the limit the list decides.
    #[test]
    fn a_silent_service_leaves_it_to_the_list() {
        let d = crate::testutil::Scratch::new("hg");
        std::fs::create_dir_all(d.join("run")).unwrap();
        std::fs::create_dir_all(d.join("help")).unwrap();
        std::fs::write(d.join("cli.token"), "0".repeat(64)).unwrap();
        let _silent =
            std::os::unix::net::UnixListener::bind(d.join("run").join("pernixd.sock")).unwrap();
        let env = |h: &str| Env {
            orca_terminal_handle: Some(h.into()),
            ..Env::default()
        };
        let says = |h: &str| refusal(&d, &env(h), Duration::ZERO).is_some();
        let file = d.join("help").join("terminals.json");
        assert!(!says("term_a"), "no list");
        let list = r#"{"v":1,"terminals":[{"handle":"term_a","later":["term_b"]}]}"#;
        std::fs::write(&file, list).unwrap();
        assert!(says("term_a") && says("term_b") && !says("term_c"));
        std::fs::write(&file, "{").unwrap();
        assert!(!says("term_a"), "damaged list");
    }
}
