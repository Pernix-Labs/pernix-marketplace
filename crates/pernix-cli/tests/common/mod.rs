//! CLI test harness (design "Testing Strategy", DC8): the P5 daemon `support` reused in place,
//! `fake-tool` copies as the only programs on `PATH`, and `pernix` run with a cleared env.
#![allow(dead_code)] // each test binary uses a subset

#[path = "../../../pernix-daemon/tests/support/mod.rs"]
pub mod support;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use support::Daemon;

/// Copies the built `fake-tool` (ancestor scan of the test exe, like `fake_orca`) into `dir` once
/// per persona (`gh`, `git`, `open`, `xdg-open`, `rundll32`; `.exe` on Windows).
pub fn fakes(dir: &Path, personas: &[&str]) {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-tool{}", std::env::consts::EXE_SUFFIX);
    let built = exe
        .ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-tool not built: run `cargo test --workspace`");
    std::fs::create_dir_all(dir).expect("fakes dir");
    for p in personas {
        let to = dir.join(format!("{p}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(&built, to).expect("copy fake-tool");
    }
}

/// Runs `pernix --data-dir <d.data> <args>` with `env_clear()`, scratch `HOME`/`USERPROFILE`,
/// `PATH` = `fakes` only, plus `extra_env`. Asserts the CLI token is in neither stdout nor stderr.
pub fn pernix(d: &Daemon, fakes: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    pernix_stdin(d, fakes, args, extra_env, b"")
}

/// [`pernix`] with `stdin` piped in.
pub fn pernix_stdin(
    d: &Daemon,
    fakes: &Path,
    args: &[&str],
    extra_env: &[(&str, &str)],
    stdin: &[u8],
) -> Output {
    let home: PathBuf = d.scratch.root.join("home");
    let out = run_pernix(&d.data, &home, fakes, args, extra_env, stdin);
    let token = std::fs::read_to_string(d.data.join("cli.token"));
    // Daemon-backed runs always check for a leak; only a never-started daemon has no token.
    assert!(
        d.running.is_none() || token.is_ok(),
        "no cli.token for daemon-backed pernix {args:?}"
    );
    if let Ok(token) = token {
        let token = token.trim();
        assert!(!token.is_empty(), "empty cli.token");
        for (name, bytes) in [("stdout", &out.stdout), ("stderr", &out.stderr)] {
            assert!(
                !String::from_utf8_lossy(bytes).contains(token),
                "CLI token leaked on {name} of pernix {args:?}"
            );
        }
    }
    out
}

/// `pernix --data-dir <data> <args>` for any data dir (stub listeners included), cleared env.
/// A parent-side deadline kills a hung child.
pub fn run_pernix(
    data: &Path,
    home: &Path,
    fakes: &Path,
    args: &[&str],
    extra_env: &[(&str, &str)],
    stdin: &[u8],
) -> Output {
    std::fs::create_dir_all(home).expect("scratch HOME");
    let mut child = Command::new(env!("CARGO_BIN_EXE_pernix"))
        .arg("--data-dir")
        .arg(data)
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PATH", fakes)
        .envs(extra_env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pernix");
    let mut input = child.stdin.take().expect("stdin");
    let _ = input.write_all(stdin); // the child may exit without reading
    drop(input);
    let so = drain(child.stdout.take());
    let se = drain(child.stderr.take());
    let deadline = Instant::now() + DEADLINE;
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait pernix") {
            break s;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("pernix {args:?} hung past {DEADLINE:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Output {
        status,
        stdout: so.join().expect("stdout"),
        stderr: se.join().expect("stderr"),
    }
}

fn drain<R: Read + Send + 'static>(p: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(mut p) = p {
            let _ = p.read_to_end(&mut b);
        }
        b
    })
}

/// Parent-side kill deadline of every `pernix` child (its own `--timeout` default is 30 s).
pub const DEADLINE: Duration = Duration::from_secs(90);

/// Lines of `<fakes>/calls.jsonl`, empty when nothing ran.
pub fn calls(fakes: &Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(fakes.join("calls.jsonl")).unwrap_or_default();
    support::complete_lines(&text)
        .lines()
        .map(|l| serde_json::from_str(l).expect("calls.jsonl line"))
        .collect()
}

/// The fake may still be writing its line while a test polls `calls.jsonl`.
#[test]
fn calls_skips_incomplete_trailing_line() {
    let s = support::Scratch::new("calls-partial");
    std::fs::write(s.root.join("calls.jsonl"), "{\"a\":1}\n{\"args\"").unwrap();
    assert_eq!(calls(&s.root), vec![serde_json::json!({"a": 1})]);
    std::fs::write(s.root.join("calls.jsonl"), "{\"a\":1}\n{\"args\"\n").unwrap();
    let bad = std::panic::catch_unwind(|| calls(&s.root));
    assert!(bad.is_err(), "a malformed complete line still fails");
}

// ---- CLI world (P6 task 7 tests) ----

/// Claim env of fake terminal `n` of `support::world::orca_world`, plus agent and model (D7).
pub fn claim_env(n: &str) -> Vec<(&'static str, String)> {
    vec![
        ("ORCA_TERMINAL_HANDLE", support::world::handle(n)),
        ("ORCA_PANE_KEY", format!("tab-{n}:leaf-{n}")),
        ("ORCA_WORKTREE_ID", format!("wt-{n}")),
        ("PERNIX_AGENT", "claude".into()),
        ("PERNIX_MODEL", "opus-5".into()),
    ]
}

pub fn env_ref<'a>(v: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    v.iter().map(|(k, x)| (*k, x.as_str())).collect()
}

/// Started daemon over one repo `r1` bound to `alice` with fake terminals `terms`; claim-less
/// CLI callers are `Human` (`outside_peer`). Returns the daemon and an empty fakes dir.
pub fn world(tag: &str, terms: &[&str]) -> (Daemon, PathBuf) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    support::world::one_repo(&d, "alice", terms);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    (d, fakes)
}

/// Runs `pernix`, asserts exit `code`, returns stdout as text.
pub fn expect(d: &Daemon, fakes: &Path, env: &[(&str, &str)], args: &[&str], code: i32) -> String {
    let o = pernix(d, fakes, args, env);
    assert_eq!(
        o.status.code(),
        Some(code),
        "pernix {args:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).expect("utf-8 stdout")
}

/// `--json` output decoded into `T` and re-encoded: equal bytes (R14.2).
#[macro_export]
macro_rules! roundtrip {
    ($ty:ty, $out:expr) => {{
        let text: &str = &$out;
        let body = text.strip_suffix('\n').expect("--json ends with LF");
        let v: serde_json::Value = serde_json::from_str(body).expect("json body");
        let typed = <$ty as serde::Deserialize>::deserialize(&v).expect(stringify!($ty));
        assert_eq!(
            serde_json::to_string(&typed).expect("encode"),
            body,
            "{} round trip",
            stringify!($ty)
        );
        v
    }};
}

// ---- watch (P7 task 5) ----

/// A running `pernix watch` child: stdout lines arrive on a channel, stderr is kept.
pub struct Watcher {
    pub child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
    err: Option<std::thread::JoinHandle<Vec<u8>>>,
    /// stderr once joined: every [`Watcher::stderr`] call returns it.
    err_text: String,
}

impl Watcher {
    /// `pernix --data-dir <d.data> watch <args>`, cleared env as [`run_pernix`].
    pub fn spawn(d: &Daemon, fakes: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Watcher {
        Watcher::spawn_at(
            &d.data,
            &d.scratch.root.join("home"),
            fakes,
            args,
            extra_env,
        )
    }

    pub fn spawn_at(
        data: &Path,
        home: &Path,
        fakes: &Path,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> Watcher {
        std::fs::create_dir_all(home).expect("scratch HOME");
        let mut child = Command::new(env!("CARGO_BIN_EXE_pernix"))
            .arg("--data-dir")
            .arg(data)
            .arg("watch")
            .args(args)
            .env_clear()
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("PATH", fakes)
            .envs(extra_env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn pernix watch");
        let (tx, lines) = std::sync::mpsc::channel();
        let out = child.stdout.take().expect("stdout");
        std::thread::spawn(move || {
            use std::io::BufRead;
            for l in std::io::BufReader::new(out).lines() {
                let Ok(l) = l else { return };
                if tx.send(l).is_err() {
                    return;
                }
            }
        });
        let err = Some(drain(child.stderr.take()));
        Watcher {
            child,
            lines,
            err,
            err_text: String::new(),
        }
    }

    /// Next stdout line within `wait`.
    pub fn line(&self, wait: Duration) -> Option<String> {
        self.lines.recv_timeout(wait).ok()
    }

    /// Next line or a panic naming `what`.
    pub fn expect(&self, what: &str) -> String {
        self.line(Duration::from_secs(20))
            .unwrap_or_else(|| panic!("no watch line: {what}"))
    }

    /// Lines until `quiet` passes without one.
    pub fn quiet(&self, quiet: Duration) -> Vec<String> {
        let mut v = Vec::new();
        while let Some(l) = self.line(quiet) {
            v.push(l);
        }
        v
    }

    /// Sends `sig` (unix) and waits for the exit; Windows: kill.
    pub fn signal(&mut self, sig: i32) -> std::process::ExitStatus {
        #[cfg(unix)]
        {
            let pid = i32::try_from(self.child.id()).expect("pid");
            // SAFETY: plain kill(2) on our own child's pid.
            #[allow(unsafe_code)]
            unsafe {
                libc::kill(pid, sig);
            }
        }
        #[cfg(not(unix))]
        {
            let _ = sig;
            let _ = self.child.kill();
        }
        self.wait()
    }

    /// Waits for the exit (parent-side deadline).
    pub fn wait(&mut self) -> std::process::ExitStatus {
        let deadline = Instant::now() + DEADLINE;
        loop {
            if let Some(s) = self.child.try_wait().expect("wait watch") {
                return s;
            }
            assert!(Instant::now() < deadline, "pernix watch hung");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// stderr after the exit; the same text on every call.
    pub fn stderr(&mut self) -> String {
        if let Some(t) = self.err.take() {
            self.err_text = String::from_utf8_lossy(&t.join().expect("stderr")).into_owned();
        }
        self.err_text.clone()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
