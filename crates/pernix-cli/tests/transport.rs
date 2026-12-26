//! Transport contract (R1.3, R1.5, R14.1, R14.4, DC3, DC4, DC6) over the real `conn`/`http`
//! code against stub listeners. Each case runs in a child process (this test exe re-executed on
//! `child`), so the watchdog's `exit(3)`, its stderr line, an empty stdout and an uncreated `-o`
//! file are observed on a real process. The binary-level `--json` / `item download -o` variants
//! are in `commands.rs`.

mod common;

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::support::Scratch;
use pernix_cli::conn::{self, Watchdog};
use pernix_cli::http::{self, Body, Headers, Method};
use pernix_model::wire::{Health, UiState};

/// Separates libtest's own stdout lines from what the client writes.
const MARKER: &str = "--- client stdout ---\n";
const BODY_LEN: usize = 4096;

// ---- child: a minimal client over the real transport ----

#[test]
fn child() {
    let Some(data) = std::env::var_os("CASE_DATA") else {
        return; // normal test run: only the parent tests do work
    };
    // `Stdout`, not a held `StdoutLock`: the watchdog's `exit(3)` flushes stdout and would block
    // on a lock this thread holds while it waits on the stub.
    let mut stdout = std::io::stdout();
    stdout.write_all(MARKER.as_bytes()).unwrap();
    stdout.flush().unwrap();
    let code = client(
        Path::new(&data),
        std::env::var("CASE_KEY").ok().as_deref(),
        std::env::var_os("CASE_OUT").map(PathBuf::from).as_deref(),
        &mut stdout,
    );
    stdout.flush().unwrap();
    std::process::exit(i32::from(code));
}

/// data dir -> token -> arm -> connect -> `/healthz` -> one read -> disarm -> output.
fn client(
    data: &Path,
    key: Option<&str>,
    out: Option<&Path>,
    stdout: &mut dyn std::io::Write,
) -> u8 {
    let mut err = std::io::stderr().lock();
    let listener = conn::listener(data).unwrap_or_else(|_| data.join("run").join("pipe"));
    let token = match conn::token(data) {
        Ok(t) => t,
        Err(e) => {
            conn::unreachable(&mut err, data, &listener, &e);
            return 3;
        }
    };
    let timeout = Duration::from_secs(1);
    let line = match key {
        Some(k) => format!(
            "no answer within {}s; rerun with --key {k}",
            timeout.as_secs()
        ),
        None => format!("no answer within {}s", timeout.as_secs()),
    };
    let wd = Watchdog::arm(timeout, line);
    let mut c = match conn::connect(&listener, timeout) {
        Ok(c) => c,
        Err(e) => {
            conn::unreachable(&mut err, data, &listener, &e);
            return 3;
        }
    };
    let h = Headers {
        token: &token,
        key,
        ..Headers::default()
    };
    let step = |c: &mut conn::Conn| -> Result<Vec<u8>, pernix_cli::exit::Local> {
        if http::healthz(c, &h, &mut std::io::stderr())?.is_some() {
            return Err(pernix_cli::exit::Local::Internal);
        }
        let head = http::request(c, Method::Get, "/api/board", &h, Body::Empty)?;
        http::read_body(c, &head)
    };
    let body = match step(&mut c) {
        Ok(b) => b,
        Err(l) => return l.code(),
    };
    wd.disarm();
    match out {
        Some(p) => std::fs::write(p, &body).unwrap(),
        None => {
            stdout.write_all(&body).unwrap();
            stdout.write_all(b"\n").unwrap();
        }
    }
    0
}

// ---- parent: stub listeners and assertions ----

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Health ok, then a full `BODY_LEN` body.
    Full,
    /// Health with `protocol: 999`.
    Mismatch,
    /// Health with `protocol: 4`, the daemon before the Auto Approve tri-state.
    Protocol4,
    /// Accepts and never answers.
    Silent,
    /// Health ok, then the head of a `BODY_LEN` body and half of it, then nothing.
    Stall,
    /// Answers `/healthz` with a head over 4 KiB and no blank line, then nothing.
    BigHead,
    /// Token written, listener never bound.
    TokenOnly,
    /// `/healthz` answered 503 `unavailable` (daemon drain) with a body over 256 B.
    Draining,
    /// Health ok, `POST /api/items` answers a created id, then closes on the next request.
    CreateThenClose,
}

struct Case {
    _s: Scratch,
    data: PathBuf,
    token: String,
    /// Request lines the stub saw.
    seen: Arc<Mutex<Vec<String>>>,
}

fn case(mode: Option<Mode>) -> Case {
    let s = Scratch::new("transport");
    let data = s.root.join("data");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let token = format!("{:032x}{:032x}", std::process::id(), nanos);
    std::fs::create_dir_all(data.join("run")).unwrap();
    if let Some(mode) = mode {
        std::fs::write(data.join("cli.token"), &token).unwrap();
        if mode != Mode::TokenOnly {
            stub(&data, mode, Arc::clone(&seen));
        }
    }
    Case {
        _s: s,
        data,
        token,
        seen,
    }
}

/// Binds the CLI listener of `data` (unix socket or named pipe) and serves one connection.
fn stub(data: &Path, mode: Mode, seen: Arc<Mutex<Vec<String>>>) {
    #[cfg(unix)]
    let at = data.join("run").join("pernixd.sock");
    #[cfg(windows)]
    let at = {
        let n = format!(
            r"\\.\pipe\pnx-transport-{}-{}",
            std::process::id(),
            data.parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy()
        );
        std::fs::write(data.join("run").join("pipe"), &n).unwrap();
        PathBuf::from(n)
    };
    let (ready, bound) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            #[cfg(unix)]
            {
                let l = tokio::net::UnixListener::bind(&at).unwrap();
                ready.send(()).unwrap();
                let (s, _) = l.accept().await.unwrap();
                serve(s, mode, seen).await;
            }
            #[cfg(windows)]
            {
                let p = tokio::net::windows::named_pipe::ServerOptions::new()
                    .first_pipe_instance(true)
                    .create(&at)
                    .unwrap();
                ready.send(()).unwrap();
                p.connect().await.unwrap();
                serve(p, mode, seen).await;
            }
        });
    });
    bound.recv().unwrap();
}

async fn serve<S>(mut s: S, mode: Mode, seen: Arc<Mutex<Vec<String>>>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut buf = Vec::new();
    loop {
        // One request head, then its `content-length` body (skipped).
        let end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            let mut chunk = [0u8; 1024];
            match s.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        };
        let req: Vec<u8> = buf.drain(..end).collect();
        let head = String::from_utf8_lossy(&req).into_owned();
        let line = head.lines().next().unwrap_or("").to_owned();
        seen.lock().unwrap().push(line.clone());
        let len: usize = head
            .lines()
            .find_map(|l| {
                l.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .map(|v| v.trim().parse().unwrap())
            })
            .unwrap_or(0);
        while buf.len() < len {
            let mut chunk = [0u8; 1024];
            match s.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
        buf.drain(..len);
        if mode == Mode::Silent {
            std::future::pending::<()>().await;
        }
        if mode == Mode::BigHead {
            let head = format!("HTTP/1.1 200 OK\r\nx-pad: {}\r\n", "p".repeat(5000));
            s.write_all(head.as_bytes()).await.unwrap();
            s.flush().await.unwrap();
            std::future::pending::<()>().await;
        }
        let reply = if mode == Mode::Draining {
            let body = serde_json::to_vec(&serde_json::json!({
                "kind": "unavailable",
                "detail": {"unavailable": {"reason": "stopping"}},
                "message": format!("pernixd is stopping{}", " ".repeat(300)),
            }))
            .unwrap();
            let head = format!(
                "HTTP/1.1 503 Service Unavailable\r\ncontent-type: application/json\r\n\
                 content-length: {}\r\n\r\n",
                body.len()
            );
            [head.into_bytes(), body].concat()
        } else if line.starts_with("GET /healthz ") {
            let body = serde_json::to_vec(&Health {
                app: "pernix",
                version: "0.0.0",
                protocol: match mode {
                    Mode::Mismatch => 999,
                    Mode::Protocol4 => 4,
                    _ => pernix_api::PROTOCOL,
                },
                pid: 1,
                boot: 7,
                ui: UiState::Ok,
            })
            .unwrap();
            [response_head(body.len()), body].concat()
        } else if mode == Mode::CreateThenClose {
            if !line.starts_with("POST /api/items ") {
                return;
            }
            let body = br#"{"item":"it_0123456789"}"#.to_vec();
            [response_head(body.len()), body].concat()
        } else if mode == Mode::Stall {
            [response_head(BODY_LEN), vec![b'x'; BODY_LEN / 2]].concat()
        } else {
            [response_head(BODY_LEN), vec![b'x'; BODY_LEN]].concat()
        };
        s.write_all(&reply).await.unwrap();
        s.flush().await.unwrap();
        if mode == Mode::Stall && !line.starts_with("GET /healthz ") {
            std::future::pending::<()>().await;
        }
    }
}

fn response_head(len: usize) -> Vec<u8> {
    format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {len}\r\n\r\n")
        .into_bytes()
}

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn run(c: &Case, key: Option<&str>, out: Option<&Path>) -> Run {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env_clear()
        .env("CASE_DATA", &c.data);
    if cfg!(windows) {
        for k in ["SYSTEMROOT", "SystemRoot"] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
    }
    if let Some(k) = key {
        cmd.env("CASE_KEY", k);
    }
    if let Some(p) = out {
        cmd.env("CASE_OUT", OsString::from(p));
    }
    // Parent-side deadline: a child that outlives its 1 s watchdog by far is a hang, not a pass.
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let o = child.wait_with_output().unwrap();
            panic!(
                "child case hung: {}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let o = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&o.stderr).into_owned();
    for (name, text) in [("stdout", &stdout), ("stderr", &stderr)] {
        assert!(!text.contains(&c.token), "CLI token leaked on {name}");
    }
    let (_, client_out) = stdout
        .split_once(MARKER)
        .unwrap_or_else(|| panic!("child did not run: {stdout}{stderr}"));
    Run {
        code: o.status.code(),
        stdout: client_out.to_owned(),
        stderr,
    }
}

#[test]
fn no_daemon_exits_3_naming_the_listener_and_next_command() {
    let c = case(None);
    let r = run(&c, None, None);
    assert_eq!(r.code, Some(3), "{}", r.stderr);
    assert!(r.stdout.is_empty());
    assert_eq!(r.stderr.lines().count(), 1, "{}", r.stderr);
    let listener = conn::listener(&c.data).unwrap_or_else(|_| c.data.join("run").join("pipe"));
    assert_eq!(
        r.stderr,
        format!(
            "pernixd not reachable at {}; next: pernix daemon install\n",
            listener.display()
        )
    );
}

#[test]
fn socket_missing_with_token_exits_3_naming_the_listener() {
    let c = case(Some(Mode::TokenOnly));
    let r = run(&c, None, None);
    assert_eq!(r.code, Some(3), "{}", r.stderr);
    assert!(r.stdout.is_empty());
    assert_eq!(r.stderr.lines().count(), 1, "{}", r.stderr);
    let listener = conn::listener(&c.data).unwrap_or_else(|_| c.data.join("run").join("pipe"));
    assert!(
        r.stderr
            .starts_with(&format!("pernixd not reachable at {}", listener.display())),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.ends_with("; next: pernix daemon install\n"),
        "{}",
        r.stderr
    );
}

#[test]
fn head_over_4k_exits_1() {
    let c = case(Some(Mode::BigHead));
    let r = run(&c, None, None);
    assert_eq!(r.code, Some(1), "{}", r.stderr);
    assert!(r.stdout.is_empty());
    assert_eq!(*c.seen.lock().unwrap(), ["GET /healthz HTTP/1.1"]);
}

#[test]
fn protocol_mismatch_exits_4_and_sends_nothing_after_healthz() {
    let c = case(Some(Mode::Mismatch));
    let r = run(&c, Some("k-1"), None);
    assert_eq!(r.code, Some(4), "{}", r.stderr);
    assert!(r.stdout.is_empty());
    assert_eq!(
        r.stderr,
        format!(
            "protocol mismatch: pernix {}, pernixd 999\n",
            pernix_api::PROTOCOL
        )
    );
    assert_eq!(*c.seen.lock().unwrap(), ["GET /healthz HTTP/1.1"]);
}

/// auto-approve-default R11.1: a CLI of the current protocol refuses a protocol 4 daemon with
/// the clear line.
#[test]
fn protocol_4_daemon_refused() {
    let c = case(Some(Mode::Protocol4));
    let r = run(&c, Some("k-1"), None);
    assert_eq!(r.code, Some(4), "{}", r.stderr);
    assert_eq!(
        r.stderr,
        format!(
            "protocol mismatch: pernix {}, pernixd 4\n",
            pernix_api::PROTOCOL
        )
    );
    assert_eq!(*c.seen.lock().unwrap(), ["GET /healthz HTTP/1.1"]);
}

#[test]
fn silent_daemon_hits_the_watchdog_with_the_key() {
    let c = case(Some(Mode::Silent));
    let r = run(&c, Some("k-1"), None);
    assert_eq!(r.code, Some(3), "{}", r.stderr);
    assert!(r.stdout.is_empty());
    assert_eq!(r.stderr, "no answer within 1s; rerun with --key k-1\n");
}

#[test]
fn stalled_body_leaves_stdout_empty() {
    let c = case(Some(Mode::Stall));
    let r = run(&c, None, None);
    assert_eq!(r.code, Some(3), "{}", r.stderr);
    assert!(r.stdout.is_empty(), "{}", r.stdout);
    assert_eq!(r.stderr, "no answer within 1s\n");
    assert_eq!(c.seen.lock().unwrap().len(), 2);
}

#[test]
fn stalled_body_never_creates_the_output_file() {
    let c = case(Some(Mode::Stall));
    let p = c.data.join("download.bin");
    let r = run(&c, None, Some(&p));
    assert_eq!(r.code, Some(3), "{}", r.stderr);
    assert!(r.stdout.is_empty());
    assert!(!p.exists());
}

/// Control for the stall cases: the same client prints / writes the full body.
#[test]
fn full_body_reaches_stdout_and_the_output_file() {
    let want = "x".repeat(BODY_LEN);
    let c = case(Some(Mode::Full));
    let r = run(&c, None, None);
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert_eq!(r.stdout, format!("{want}\n"));
    assert!(r.stderr.is_empty(), "{}", r.stderr);

    let c = case(Some(Mode::Full));
    let p = c.data.join("download.bin");
    let r = run(&c, None, Some(&p));
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
}

/// `pernix` itself against a stub listener (cleared env, scratch HOME, no programs on PATH).
fn pernix_at(c: &Case, args: &[&str]) -> std::process::Output {
    let home = c.data.parent().unwrap().join("home");
    let o = common::run_pernix(&c.data, &home, &c.data.join("nofakes"), args, &[], b"");
    for (name, b) in [("stdout", &o.stdout), ("stderr", &o.stderr)] {
        assert!(
            !String::from_utf8_lossy(b).contains(&c.token),
            "CLI token leaked on {name}"
        );
    }
    o
}

/// A draining daemon answers `/healthz` 503 `unavailable`: exit 18 with the daemon's error,
/// and under `--json` the `wire::Error` body on stdout (R14.1, R15).
#[test]
fn healthz_503_unavailable_exits_18() {
    let c = case(Some(Mode::Draining));
    let o = pernix_at(&c, &["item", "list"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(18), "{err}");
    assert!(o.stdout.is_empty());
    assert!(err.starts_with("unavailable: pernixd is stopping"), "{err}");

    let c = case(Some(Mode::Draining));
    let o = pernix_at(&c, &["--json", "item", "list"]);
    assert_eq!(o.status.code(), Some(18));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["kind"], "unavailable", "{v}");
}

/// An unreadable `run/pipe` is never opened as the pipe: exit 3, the file stays as it was and
/// no request head (token included) is written into it (R1.2, R1.3).
#[cfg(windows)]
#[test]
fn unreadable_pipe_file_is_not_connected_to() {
    let c = case(Some(Mode::TokenOnly));
    let pipe = c.data.join("run").join("pipe");
    let junk = "p".repeat(300);
    std::fs::write(&pipe, &junk).unwrap();
    let o = pernix_at(&c, &["item", "list"]);
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(std::fs::read_to_string(&pipe).unwrap(), junk);
}

/// Transport lost after the create: one stderr line naming the created id and the key to
/// rerun with, nothing on stdout (R5.2, R14.4).
#[test]
fn lost_after_create_names_the_created_id_on_one_line() {
    let c = case(Some(Mode::CreateThenClose));
    let a = c.data.join("a.md");
    std::fs::write(&a, "a\n").unwrap();
    let o = pernix_at(
        &c,
        &[
            "--key",
            "lost",
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "Lost",
            "--project",
            "proj",
            "--repo",
            "r1",
            "--attach",
            a.to_str().unwrap(),
        ],
    );
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(3), "{err}");
    assert!(o.stdout.is_empty());
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(err.contains("created it_0123456789"), "{err}");
    assert!(err.contains("rerun with --key lost"), "{err}");
}

/// Local pre-flight errors win over an unresolvable listener (no daemon, no `run/pipe` on
/// Windows): the same exit class on every OS (R8.2, R15.1).
#[test]
fn local_checks_run_before_the_listener_is_resolved() {
    let c = case(None);
    let big = c.data.join("big.zip");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(pernix_model::FILE_MAX + 1)
        .unwrap();
    let missing = c.data.join("missing.md");
    for (args, code) in [
        (
            vec!["item", "attach", "it_0123456789", big.to_str().unwrap()],
            17,
        ),
        (
            vec![
                "item",
                "edit",
                "it_0123456789",
                "--description-file",
                missing.to_str().unwrap(),
            ],
            5,
        ),
    ] {
        let o = pernix_at(&c, &args);
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(code), "{args:?}: {err}");
        assert!(o.stdout.is_empty());
        assert_eq!(err.lines().count(), 1, "{err}");
    }
}
