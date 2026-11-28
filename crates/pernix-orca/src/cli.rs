//! `orca` CLI fallback: the crate's only process spawner (R5, P1 D4).

use std::ffi::OsStr;
use std::io::Read;
use std::ops::Range;
use std::path::{Path as FsPath, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{env, thread};

use crate::CliEnv;
use crate::client;
use crate::error::{ErrorKind, ReadError};
use crate::json::unescape;
use crate::method::Method;
use crate::snapshot::Path;

/// Stdout cap per CLI child.
pub const MAX_STDOUT: usize = 16 << 20;
const POLL: Duration = Duration::from_millis(10);
const EXE: &str = if cfg!(windows) { "orca.exe" } else { "orca" };
/// Longest read argv: table args + `--json`, `--full`, `--cursor=<v>`.
const MAX_ARGV: usize = 12;

/// A successful CLI read: the envelope `result` bytes inside the reused stdout buffer.
#[derive(Debug)]
pub struct CliReply<'a> {
    pub result: &'a [u8],
    /// The CLI rejected `--full` and the call was rerun without it (R5.5).
    pub rejected_full: bool,
    pub wall_ms: u32,
}

pub struct Cli {
    configured: Option<PathBuf>,
    resolved: Option<PathBuf>,
    env: CliEnv,
    timeout: Duration,
    out: Vec<u8>,
    /// Child processes actually started (P14 footer counts the delta per call).
    pub spawns: u64,
}

impl Cli {
    pub fn new(configured: Option<PathBuf>, env: CliEnv, timeout: Duration) -> Cli {
        Cli {
            configured,
            resolved: None,
            env,
            timeout,
            out: Vec::new(),
            spawns: 0,
        }
    }

    /// Runs the table argv + `--json` (+ `--full` when `full`, + `--cursor=<v>`).
    /// `cursor` is the escaped JSON string span of the previous page's cursor. `token` (escaped,
    /// may be empty) is scrubbed from remote error messages.
    pub fn run(
        &mut self,
        method: Method,
        full: bool,
        cursor: Option<&[u8]>,
        token: &[u8],
    ) -> Result<CliReply<'_>, ReadError> {
        let start = Instant::now();
        let err = |kind| ReadError {
            method,
            path: Path::Cli,
            kind,
        };
        let cursor = match cursor.map(unescape).transpose() {
            Ok(c) => c,
            Err(_) => return Err(err(ErrorKind::CliBadOutput)),
        };
        let mut rejected_full = false;
        let mut res = self.run_once(method, full, cursor.as_deref(), token);
        if full
            && let Err(ErrorKind::Remote { code, message }) = &res
            && rejects_full(code, message)
        {
            rejected_full = true;
            res = self.run_once(method, false, cursor.as_deref(), token);
        }
        let range = res.map_err(err)?;
        Ok(CliReply {
            result: self.out.get(range).unwrap_or_default(),
            rejected_full,
            wall_ms: u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX),
        })
    }

    /// Recorder only: raw stdout of the table argv.
    #[cfg(feature = "record")]
    pub fn run_raw(&mut self, method: Method, full: bool) -> Result<Vec<u8>, ReadError> {
        self.spawn_read(method, full, None)
            .map_err(|kind| ReadError {
                method,
                path: Path::Cli,
                kind,
            })?;
        Ok(self.out.clone())
    }

    fn run_once(
        &mut self,
        method: Method,
        full: bool,
        cursor: Option<&str>,
        token: &[u8],
    ) -> Result<Range<usize>, ErrorKind> {
        self.spawn_read(method, full, cursor)?;
        parse_envelope(&self.out, token)
    }

    /// Cached path, else a fresh resolve (R5.2).
    fn resolve(&mut self) -> Result<PathBuf, ErrorKind> {
        if let Some(p) = &self.resolved {
            return Ok(p.clone());
        }
        let found = match &self.configured {
            Some(p) => p.is_file().then(|| p.clone()),
            None => resolve(self.var("PATH"), self.var("HOME")),
        };
        let p = found.ok_or(ErrorKind::CliNotFound)?;
        self.resolved = Some(p.clone());
        Ok(p)
    }

    /// The child's own env, never the parent's: tests must not reach a real `orca` on PATH.
    pub(crate) fn var(&self, name: &str) -> Option<&OsStr> {
        self.env
            .0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_os_str())
    }

    fn command(&self, exe: &FsPath, argv: &[&str], cwd: Option<&FsPath>) -> Command {
        let mut cmd = Command::new(exe);
        cmd.args(argv);
        if let Some(d) = cwd {
            cmd.current_dir(d);
        }
        cmd.env_clear()
            .envs(self.env.0.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    /// Read argv: the table argv + `--json` (+ `--full`, + `--cursor=<v>`), inherited cwd.
    fn spawn_read(
        &mut self,
        method: Method,
        full: bool,
        cursor: Option<&str>,
    ) -> Result<(), ErrorKind> {
        let cursor = cursor.map(|c| format!("--cursor={c}"));
        let mut buf = [""; MAX_ARGV];
        let argv = read_argv(method, full, cursor.as_deref(), &mut buf)?;
        self.run_argv(argv, None, MAX_STDOUT).map(|_| ())
    }

    /// Stdout of the last `run_argv`.
    pub(crate) fn out(&self) -> &[u8] {
        &self.out
    }

    /// Spawns `argv` in `cwd` (`None` = inherited) with the fixed env, reads stdout into
    /// `self.out` under `cap` and the deadline. `Ok(true)` when the child exited 0.
    pub(crate) fn run_argv(
        &mut self,
        argv: &[&str],
        cwd: Option<&FsPath>,
        cap: usize,
    ) -> Result<bool, ErrorKind> {
        let exe = self.resolve()?;
        let deadline = Instant::now() + self.timeout;
        let mut tries = 0;
        let mut child = loop {
            match self.command(&exe, argv, cwd).spawn() {
                Ok(c) => {
                    self.spawns += 1;
                    break c;
                }
                // ETXTBSY: another fork still holds a write fd on the binary (copy or upgrade in flight).
                Err(e)
                    if e.kind() == std::io::ErrorKind::ExecutableFileBusy
                        && tries < 5
                        && Instant::now() + POLL < deadline =>
                {
                    tries += 1;
                    thread::sleep(POLL);
                }
                Err(e) => {
                    self.resolved = None; // re-resolve next call
                    return Err(ErrorKind::CliSpawn(e.kind()));
                }
            }
        };
        let Some(stdout) = child.stdout.take() else {
            kill(&mut child);
            return Err(ErrorKind::CliSpawn(std::io::ErrorKind::Other));
        };
        let over = AtomicBool::new(false);
        let out = &mut self.out;
        out.clear();
        let ok = thread::scope(|s| {
            s.spawn(|| {
                let mut capped = stdout.take(cap as u64 + 1);
                let _ = capped.read_to_end(out);
                if out.len() > cap {
                    over.store(true, Ordering::Relaxed);
                }
            });
            // shortcut: a grandchild holding stdout open would block the scope join; the real CLI forks none.
            loop {
                if over.load(Ordering::Relaxed) {
                    kill(&mut child);
                    return Err(ErrorKind::CliTooLarge);
                }
                match child.try_wait() {
                    Ok(Some(st)) => return Ok(st.success()),
                    Ok(None) => {}
                    Err(e) => {
                        kill(&mut child);
                        return Err(ErrorKind::CliSpawn(e.kind()));
                    }
                }
                if Instant::now() >= deadline {
                    kill(&mut child);
                    return Err(ErrorKind::CliTimeout);
                }
                thread::sleep(POLL);
            }
        })?;
        if over.load(Ordering::Relaxed) {
            return Err(ErrorKind::CliTooLarge);
        }
        Ok(ok)
    }
}

/// Table argv + `--json` (+ `--full`, + the formatted `--cursor=<v>`) in `buf`.
fn read_argv<'a>(
    method: Method,
    full: bool,
    cursor: Option<&'a str>,
    buf: &'a mut [&'a str; MAX_ARGV],
) -> Result<&'a [&'a str], ErrorKind> {
    let args = method.cli_args().ok_or(ErrorKind::NotAllowed)?;
    let tail = [Some("--json"), full.then_some("--full"), cursor];
    let mut n = 0;
    for a in args.iter().copied().chain(tail.into_iter().flatten()) {
        *buf.get_mut(n).ok_or(ErrorKind::NotAllowed)? = a;
        n += 1;
    }
    Ok(&buf[..n])
}

fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// `PATH` scan, else the macOS app paths (R5.2). Pure: no spawn.
pub fn resolve(path: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    scan_path(path).or_else(|| app_paths(home).into_iter().find(|p| p.is_file()))
}

fn scan_path(path: Option<&OsStr>) -> Option<PathBuf> {
    path.into_iter()
        .flat_map(env::split_paths)
        .filter(|d| !d.as_os_str().is_empty())
        .map(|d| d.join(EXE))
        .find(|p| p.is_file())
}

fn app_paths(home: Option<&OsStr>) -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    const APP: &str = "Applications/Orca.app/Contents/Resources/bin/orca";
    let mut paths = vec![FsPath::new("/").join(APP)];
    paths.extend(home.map(|h| FsPath::new(h).join(APP)));
    paths
}

/// The CLI refused `--full` (Orca 1.4.224: `Unknown flag --full`).
fn rejects_full(code: &str, message: &str) -> bool {
    message.contains("--full")
        && (code == "invalid_argument" || message.to_ascii_lowercase().contains("unknown"))
}

/// `{"ok":true,"result":…}` -> the result range; `ok:false` -> token-scrubbed `Remote` (R8.5).
/// Exit status is ignored.
pub(crate) fn parse_envelope(out: &[u8], token: &[u8]) -> Result<Range<usize>, ErrorKind> {
    let env = client::parse_envelope(out).map_err(|k| match k {
        ErrorKind::Protocol(_) => ErrorKind::CliBadOutput,
        k => k,
    })?;
    match (env.ok, env.result) {
        (Some(true), Some(r)) => Ok(r.start as usize..r.end as usize),
        (Some(false), _) => Err(env.remote(out, token).unwrap_or(ErrorKind::CliBadOutput)),
        _ => Err(ErrorKind::CliBadOutput),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::JsonType;
    use std::ffi::OsString;
    use std::fs;

    fn args(cmd: &Command) -> Vec<&str> {
        cmd.get_args().map(|a| a.to_str().unwrap()).collect()
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("pernix-orca-cli-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn argv_per_method() {
        let env = CliEnv(vec![(OsString::from("PATH"), OsString::from("/x"))].into());
        let cli = Cli::new(None, env, Duration::from_secs(1));
        let exe = FsPath::new("orca");
        let cases: [(Method, &[&str]); 9] = [
            (Method::StatusGet, &["status", "--json"]),
            (Method::TerminalList, &["terminal", "list", "--json"]),
            (
                Method::Inbox,
                &[
                    "orchestration",
                    "inbox",
                    "--limit",
                    "10",
                    "--json",
                    "--full",
                ],
            ),
            (Method::WorktreePs, &["worktree", "ps", "--json"]),
            (
                Method::WorkerList,
                &[
                    "orchestration",
                    "worker-list",
                    "--terminal-state",
                    "active",
                    "--json",
                    "--full",
                ],
            ),
            (
                Method::RunList,
                &[
                    "orchestration",
                    "run-list",
                    "--limit",
                    "100",
                    "--json",
                    "--full",
                ],
            ),
            (Method::RepoList, &["repo", "list", "--json"]),
            (Method::ProjectList, &["project", "list", "--json"]),
            (Method::CliStatus, &["status", "--json"]),
        ];
        for (m, want) in cases {
            let mut buf = [""; MAX_ARGV];
            let argv = read_argv(m, m.cli_full(), None, &mut buf).unwrap();
            let cmd = cli.command(exe, argv, None);
            assert_eq!(args(&cmd), want, "{m}");
            assert_eq!(
                cmd.get_current_dir(),
                None,
                "{m}: reads keep the inherited cwd"
            );
        }
        let mut buf = [""; MAX_ARGV];
        let argv = read_argv(Method::RunList, false, Some("--cursor=c/2"), &mut buf).unwrap();
        let cmd = cli.command(exe, argv, None);
        assert_eq!(
            args(&cmd),
            [
                "orchestration",
                "run-list",
                "--limit",
                "100",
                "--json",
                "--cursor=c/2"
            ]
        );
        let envs: Vec<_> = cmd.get_envs().collect();
        assert_eq!(envs, [(OsStr::new("PATH"), Some(OsStr::new("/x")))]);
    }

    #[test]
    fn terminal_show_has_no_cli() {
        let mut cli = Cli::new(None, CliEnv::default(), Duration::from_secs(1));
        let e = cli.run(Method::TerminalShow, false, None, b"").unwrap_err();
        assert_eq!((e.kind, e.path), (ErrorKind::NotAllowed, Path::Cli));
    }

    #[test]
    fn path_scan() {
        let d = scratch("scan");
        let (a, b) = (d.join("a"), d.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(b.join("orca.cmd"), "").unwrap();
        fs::write(b.join(if cfg!(windows) { "orca" } else { "orca.exe" }), "").unwrap();
        let path = env::join_paths([&a, &b]).unwrap();
        // Wrong-platform names and `.cmd` never match.
        assert_eq!(scan_path(Some(&path)), None);
        fs::write(b.join(EXE), "").unwrap();
        assert_eq!(scan_path(Some(&path)), Some(b.join(EXE)));
        fs::write(a.join(EXE), "").unwrap();
        assert_eq!(scan_path(Some(&path)), Some(a.join(EXE)));
        fs::create_dir_all(d.join("dir").join(EXE)).unwrap();
        let path = env::join_paths([d.join("dir"), b.clone()]).unwrap();
        assert_eq!(scan_path(Some(&path)), Some(b.join(EXE)));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn app_path_order() {
        let paths = app_paths(Some(OsStr::new("/home/u")));
        if cfg!(target_os = "macos") {
            assert_eq!(
                paths,
                [
                    PathBuf::from("/Applications/Orca.app/Contents/Resources/bin/orca"),
                    PathBuf::from("/home/u/Applications/Orca.app/Contents/Resources/bin/orca"),
                ]
            );
            assert_eq!(app_paths(None).len(), 1);
        } else {
            assert!(paths.is_empty());
        }
    }

    #[test]
    fn configured_path_missing_is_not_found() {
        let mut cli = Cli::new(
            Some(PathBuf::from("/nonexistent/orca")),
            CliEnv::default(),
            Duration::from_secs(1),
        );
        let e = cli.run(Method::TerminalList, false, None, b"").unwrap_err();
        assert_eq!(e.kind, ErrorKind::CliNotFound);
    }

    #[test]
    fn rejects_full_cases() {
        assert!(rejects_full("invalid_argument", "Unknown flag --full"));
        assert!(rejects_full("usage", "unknown option '--full'"));
        assert!(rejects_full("invalid_argument", "--full is not supported"));
        assert!(!rejects_full("invalid_argument", "Unknown flag --limit"));
        assert!(!rejects_full("runtime_unavailable", "Orca is not running"));
        assert!(!rejects_full("internal", "--full output failed"));
    }

    #[test]
    fn envelope() {
        let out = br#"{"ok":true,"result":{"a":[1]},"_meta":{}}"#;
        let r = parse_envelope(out, b"").unwrap();
        assert_eq!(&out[r], br#"{"a":[1]}"#);
        assert_eq!(
            parse_envelope(
                b"{\"ok\":false,\"error\":{\"code\":\"x\",\"message\":\"m\\u0041\"}}\n",
                b""
            ),
            Err(ErrorKind::Remote {
                code: "x".into(),
                message: "mA".into()
            })
        );
        for bad in [
            &b""[..],
            b"not json",
            b"[]",
            b"{\"ok\":true}",
            b"{\"ok\":false}",
            b"{\"ok\":1,\"result\":1}",
            b"{\"ok\":true,\"result\":1} trailing",
            b"{\"ok\":false,\"error\":[{\"code\":\"x\"}]}",
        ] {
            assert_eq!(
                parse_envelope(bad, b""),
                Err(ErrorKind::CliBadOutput),
                "{bad:?}"
            );
        }
        let deep = format!("{{\"ok\":true,\"result\":{}}}", "[".repeat(70));
        assert!(matches!(
            parse_envelope(deep.as_bytes(), b""),
            Err(ErrorKind::Shape {
                got: JsonType::TooDeep,
                ..
            })
        ));
        let long = format!(
            "{{\"ok\":false,\"error\":{{\"code\":\"c\",\"message\":\"{}\"}}}}",
            "é".repeat(1024)
        );
        let Err(ErrorKind::Remote { message, .. }) = parse_envelope(long.as_bytes(), b"") else {
            panic!()
        };
        assert_eq!(message.len(), 1024);
    }

    #[test]
    fn remote_message_is_token_scrubbed() {
        let out = br#"{"ok":false,"error":{"code":"internal","message":"bad token s3cret-Tok"}}"#;
        let e = ReadError {
            method: Method::WorktreePs,
            path: Path::Cli,
            kind: parse_envelope(out, b"s3cret-Tok").unwrap_err(),
        };
        let (shown, debug) = (e.to_string(), format!("{e:?}"));
        assert!(debug.contains("bad token <redacted>"), "{debug}");
        assert!(
            !shown.contains("s3cret") && !debug.contains("s3cret"),
            "{debug}"
        );
    }
}
