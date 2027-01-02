//! Rights of Help in commands that act without the service (Help chats 1, design section 2):
//! cases H25 and H26, and the restart on a protocol mismatch. Scripted process table, fake
//! `orca` and fake service manager.
#![cfg(unix)]

mod common;

use std::io::{Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;

use common::support::world::{handle, one_repo};
use common::support::{self, Chain, Daemon, Hop, chain};
use common::{claim_env, run_pernix};
use pernix_api::peer::ExecEnv;
use serde_json::json;

const REFUSED: &str = "Help can't do this. Only the person can.\n";
const IT: &str = "it_0123456789";
const CTX: &str = "ctx_000000000001";
const CS: &str = "cs_0123456789";

/// Every command of `acts_here` that works in Orca or through the service.
const ACTS: [&[&str]; 13] = [
    &["worker", "dispose", CTX, "--wait-settle", "0"],
    &["worker", "sweep"],
    &["worker", "rm-worktree", CTX],
    &["item", "start", IT],
    &["role", "start", IT, "architect", "--spec-file", "none.md"],
    &["spec", "materialize", IT],
    &[
        "spec",
        "event",
        IT,
        "impl-done",
        "--coord",
        "1",
        "--sha",
        SHA,
    ],
    &[
        "spec", "event", IT, "override", "--coord", "1", "--reason", "r",
    ],
    &["expert", "ask", "Ann", "--item", IT, "Why?"],
    &["expert", "wait", CS, "--turn", "1"],
    &["expert", "stop", CS],
    &["migrate"],
    &["migrate", "--dry-run"],
];
const SHA: &str = "0123456789012345678901234567890123456789";
const DAEMON: [&[&str]; 5] = [
    &["daemon", "install", "--from", "none"],
    &["daemon", "uninstall"],
    &["daemon", "start"],
    &["daemon", "stop"],
    &["daemon", "restart"],
];

/// Who runs the command: Help in terminal `01` (`02`: its handle after an Orca restart), an
/// agent in `a1`, or the person outside Orca.
const HELP: [Option<&str>; 2] = [Some("01"), Some("02")];
const OTHERS: [Option<&str>; 2] = [Some("a1"), None];

/// The process chain of a caller in terminal `n`, or outside Orca. The scripted pids are the same
/// in every chain, so the start time tells the processes apart.
fn hops(n: Option<&str>) -> Vec<Hop> {
    let hop = |image, env| Hop {
        image,
        env: Some(env),
        path: None,
        start: n.map_or(1, |n| u64::from_str_radix(n, 16).unwrap() + 2),
    };
    let env = || ExecEnv {
        handle: n.map(handle).map(Into::into),
        pane: None,
        launch: false,
    };
    match n {
        Some(_) => vec![hop("pernix", env()), hop("claude", env())],
        None => vec![hop("pernix", env()), hop("zsh", env())],
    }
}

struct World {
    d: Daemon,
    c: Arc<Chain>,
    fakes: PathBuf,
    orca: PathBuf,
    svc: PathBuf,
}

impl World {
    /// Service up, with help terminal `01` in the list.
    fn new(tag: &str) -> World {
        let mut d = Daemon::new(tag);
        let c = chain(hops(None));
        d.procs = Some(Arc::clone(&c) as _);
        // No help lane: it would rightly close or drop the entries these tests write by hand.
        d.help_text = None;
        one_repo(&d, "alice", &["00", "a1", "01"]);
        std::fs::create_dir_all(d.data.join("help")).unwrap();
        let list = json!({"v": 1, "terminals": [{"for": "setup", "handle": handle("01"),
            "later": [handle("02")], "incarnation": "inc-01", "pane": "tab-01:leaf-01",
            "procs": [], "folders": [], "boot": "B", "at": 1}], "starting": [], "runs": []});
        std::fs::write(d.data.join("help/terminals.json"), list.to_string()).unwrap();
        d.start();
        let root = d.scratch.root.clone();
        let (fakes, svc) = (root.join("fakes"), root.join("svc"));
        std::fs::create_dir_all(&fakes).unwrap();
        std::fs::create_dir_all(&svc).unwrap();
        let orca = support::fake_orca(&root.join("worker"));
        World {
            d,
            c,
            fakes,
            orca,
            svc,
        }
    }

    /// Runs `args` as the caller in `n`, with an installed service and empty logs.
    fn run(&self, n: Option<&str>, args: &[&str]) -> Output {
        self.c.set(hops(n));
        let _ = std::fs::remove_file(self.orca_log());
        let _ = std::fs::remove_file(self.svc.join("calls.jsonl"));
        let kind = pernix_svc::Os::HOST.default_kind();
        let record = json!({"schema": 1, "manager": kind, "name": "pernixd", "definition": "x",
            "binDir": self.d.scratch.root, "version": env!("CARGO_PKG_VERSION"), "protocol": 1,
            "dataDir": self.d.data, "enabled": true, "installedAt": 1, "runValue": null});
        let record: pernix_svc::Record = serde_json::from_value(record).unwrap();
        pernix_svc::record::write(&self.d.data, &record).unwrap();
        let mut env = n.map(claim_env).unwrap_or_default();
        for (k, p) in [
            ("PERNIX_TEST_ORCA", &self.orca),
            ("PERNIX_SVC_FAKE", &self.svc),
        ] {
            env.push((k, p.to_str().unwrap().to_owned()));
        }
        env.push(("PERNIX_TEST_SVC_FAST", "1".to_owned()));
        let home = self.d.scratch.root.join("home");
        let env = common::env_ref(&env);
        run_pernix(&self.d.data, &home, &self.fakes, args, &env, b"")
    }

    fn orca_log(&self) -> PathBuf {
        self.orca.with_file_name("fake-orca.log")
    }

    fn orca_called(&self) -> bool {
        self.orca_log().exists()
    }

    fn manager_called(&self) -> bool {
        self.svc.join("calls.jsonl").exists()
    }

    fn refused(&self, n: Option<&str>, args: &[&str]) {
        let o = self.run(n, args);
        let want = if args.starts_with(&["daemon", "install"]) {
            75
        } else {
            10
        };
        assert_eq!(o.status.code(), Some(want), "{n:?} {args:?}: {o:?}");
        assert_eq!(String::from_utf8_lossy(&o.stderr), REFUSED, "{args:?}");
        assert!(o.stdout.is_empty(), "{args:?}: {o:?}");
        assert!(!self.orca_called() && !self.manager_called(), "{args:?}");
    }

    fn acts(&self, n: Option<&str>, args: &[&str]) {
        let o = self.run(n, args);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(!err.contains(REFUSED.trim_end()), "{n:?} {args:?}: {err}");
        if args[0] == "worker" {
            assert!(self.orca_called(), "{n:?} {args:?}: {err}");
        }
        if args[0] == "daemon" && args[1] != "install" {
            assert!(self.manager_called(), "{n:?} {args:?}: {err}");
        }
    }
}

/// A service on the CLI socket of `data` that answers `/healthz` with `protocol`, any other
/// read with `me`, and ends on the stop request.
fn stub(data: &Path, protocol: u32, me: &'static str) {
    let sock = data.join("run").join("pernixd.sock");
    std::fs::create_dir_all(data.join("run")).unwrap(); // `daemon uninstall` removes it
    let _ = std::fs::remove_file(&sock);
    let l = UnixListener::bind(&sock).unwrap();
    std::thread::spawn(move || {
        for c in l.incoming() {
            if serve(c.unwrap(), protocol, me) {
                let _ = std::fs::remove_file(&sock);
                return;
            }
        }
    });
}

/// Answers the requests of one connection; `true` after the stop request.
fn serve(mut c: UnixStream, protocol: u32, me: &str) -> bool {
    let health = json!({"app": "pernix", "version": "0.0.0", "protocol": protocol, "pid": 1,
        "boot": "0000000000000007", "ui": "ok"});
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while c.read(&mut byte).is_ok_and(|n| n == 1) {
        buf.push(byte[0]);
        if !buf.ends_with(b"\r\n\r\n") {
            continue;
        }
        let head = String::from_utf8(std::mem::take(&mut buf)).unwrap();
        if head.starts_with("POST /api/daemon/stop ") {
            let _ = c.write_all(b"HTTP/1.1 204 No Content\r\n\r\n");
            return true;
        }
        let (status, body) = match () {
            () if head.starts_with("GET /healthz ") => ("200 OK", health.to_string()),
            () if me.is_empty() => ("404 Not Found", String::new()),
            () => ("200 OK", me.to_owned()),
        };
        let n = body.len();
        let text = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {n}\r\n\r\n{body}"
        );
        let _ = c.write_all(text.as_bytes());
    }
    false
}

#[test]
fn help_local_acts() {
    let mut w = World::new("help-acts");
    for args in ACTS.into_iter().chain(DAEMON) {
        w.refused(HELP[0], args);
    }
    for n in OTHERS {
        for args in ACTS {
            w.acts(n, args);
        }
    }
    w.d.stop();
    for n in HELP {
        for args in ACTS.into_iter().chain(DAEMON) {
            w.refused(n, args);
        }
    }
    for n in OTHERS {
        for args in ACTS.into_iter().chain(DAEMON) {
            w.acts(n, args);
        }
    }
    // The service runs in this process, so a stub takes the stop requests.
    for n in OTHERS {
        for args in DAEMON {
            stub(
                &w.d.data,
                pernix_api::PROTOCOL,
                r#"{"help":false,"worker":false}"#,
            );
            w.acts(n, args);
        }
    }
    stub(
        &w.d.data,
        pernix_api::PROTOCOL,
        r#"{"help":false,"worker":true}"#,
    );
    w.refused(OTHERS[0], &["daemon", "stop"]);
    let unclear = r#"{"kind":"not-verified","message":"unclear","detail":null}"#;
    stub(&w.d.data, pernix_api::PROTOCOL, unclear);
    let o = w.run(OTHERS[0], &["daemon", "stop"]);
    assert_eq!(o.status.code(), Some(10), "{o:?}");
    assert_eq!(o.stderr, b"unclear\n");
    assert!(!w.manager_called());
}

/// A plain read restarts a service of another protocol, but not for Help (R6.4).
#[test]
fn help_never_restarts_on_a_mismatch() {
    let mut w = World::new("help-mismatch");
    w.d.stop();
    for n in HELP {
        stub(&w.d.data, 999, "");
        let o = w.run(n, &["system"]);
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(4), "{err}");
        assert!(err.contains("speaks protocol 999"), "{err}");
        assert!(!w.manager_called(), "{err}");
    }
    for n in OTHERS {
        stub(&w.d.data, 999, "");
        let o = w.run(n, &["system"]);
        assert!(w.manager_called(), "{n:?}: {o:?}");
    }
}
