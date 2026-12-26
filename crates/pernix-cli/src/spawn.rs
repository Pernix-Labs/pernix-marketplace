//! The only `std::process` user (AM3, DC7): `gh`, `git config --local --get`, URL opener, `agy`,
//! and the role checks of `claude`, `opencode` and `agy`.

use std::ffi::OsStr;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub use std::process::{ExitStatus, Output};

use crate::Env;
use crate::login::Spawn;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prog {
    Gh,
    Git,
    /// `open` (macOS), `xdg-open` (Linux), `rundll32` (Windows).
    Opener,
    /// Antigravity CLI, `pernix watch --agy` (R8.2) and its role check.
    Agy,
    /// Role check only.
    Claude,
    /// Role check only.
    OpenCode,
}

impl Prog {
    pub const ALL: [Prog; 6] = [
        Prog::Gh,
        Prog::Git,
        Prog::Opener,
        Prog::Agy,
        Prog::Claude,
        Prog::OpenCode,
    ];

    fn name(self) -> &'static str {
        match self {
            Prog::Gh => "gh",
            Prog::Git => "git",
            Prog::Opener if cfg!(target_os = "macos") => "open",
            Prog::Opener if cfg!(windows) => "rundll32",
            Prog::Opener => "xdg-open",
            Prog::Agy => "agy",
            Prog::Claude => "claude",
            Prog::OpenCode => "opencode",
        }
    }

    /// Per-call kill deadline (design "Login resolution").
    pub const fn timeout(self) -> Duration {
        match self {
            Prog::Gh => Duration::from_secs(15),
            Prog::Git | Prog::Opener => Duration::from_secs(5),
            Prog::Agy => Duration::from_secs(10),
            // Both start a whole agent runtime; opencode also a private server.
            Prog::Claude | Prog::OpenCode => Duration::from_secs(30),
        }
    }
}

const GH_ENV: [(&str, &str); 3] = [
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("NO_COLOR", "1"),
];
/// Copied from the caller's env when set: gh config/keyring (APPDATA, GH_CONFIG_DIR,
/// XDG_*, DBUS), Go networking on Windows (SystemRoot). Never GH_TOKEN or GITHUB_TOKEN.
const PASS_THROUGH: [&str; 7] = [
    "APPDATA",
    "LOCALAPPDATA",
    "SystemRoot",
    "GH_CONFIG_DIR",
    "XDG_CONFIG_HOME",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
];
const POLL: Duration = Duration::from_millis(10);
/// [`run_inherit`] stdout cap, as `pernix_orca::cli::MAX_STDOUT`.
pub const MAX_STDOUT: u64 = 16 << 20;
/// stderr kept by every run; the rest is drained unread.
const MAX_STDERR: u64 = 1 << 20;

/// This process's id (expert asks note it beside a terminal, review R2-3).
pub fn own_pid() -> u32 {
    std::process::id()
}

/// Absolute path of `prog` from `PATH` entries only (Windows: `<name>.exe`).
pub fn which(prog: Prog, env: &Env) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{}.exe", prog.name())
    } else {
        prog.name().to_owned()
    };
    std::env::split_paths(env.path.as_deref()?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|p| p.is_file())
}

fn not_found(prog: Prog) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("{} not on PATH", prog.name()),
    )
}

/// The one `Command` constructor in `pernix` (AM3 source test).
fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::null());
    cmd
}

/// Runs `prog` with null stdin, `env_add` on top of a cleared env; killed after `timeout`.
/// The cleared env keeps `HOME`, `USERPROFILE` and `PATH` from `env` plus [`PASS_THROUGH`]
/// from the process env, so `gh` finds its config and keyring. A token reaches only via `env_add`.
pub fn run(
    prog: Prog,
    args: &[&OsStr],
    env_add: &[(&str, &OsStr)],
    timeout: Duration,
    env: &Env,
) -> io::Result<Output> {
    let exe = which(prog, env).ok_or_else(|| not_found(prog))?;
    let mut cmd = command(&exe);
    cmd.args(args)
        .env_clear()
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in [
        ("HOME", &env.home),
        ("USERPROFILE", &env.userprofile),
        ("PATH", &env.path),
    ] {
        if let Some(v) = v {
            cmd.env(k, v);
        }
    }
    for k in PASS_THROUGH {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    if prog == Prog::Gh {
        cmd.envs(GH_ENV);
    }
    cmd.envs(env_add.iter().copied());
    collect(cmd, timeout, u64::MAX)
}

/// Runs `exe` with null stdin and the caller's env inherited (no `env_clear`: Orca's
/// `worker-start` needs the caller's session, R4.5); stdout kept up to
/// [`MAX_STDOUT`] bytes; killed after `timeout`.
pub fn run_inherit(exe: &Path, args: &[&OsStr], timeout: Duration) -> io::Result<Output> {
    let mut cmd = command(exe);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    collect(cmd, timeout, MAX_STDOUT)
}

/// Runs `prog` from `dir` with the caller's env, which holds the agents' own config variables;
/// killed after [`Prog::timeout`]. For read-only agent queries.
pub fn run_in(prog: Prog, args: &[&OsStr], dir: &Path, env: &Env) -> io::Result<Output> {
    let exe = which(prog, env).ok_or_else(|| not_found(prog))?;
    let mut cmd = command(&exe);
    cmd.args(args)
        .current_dir(dir)
        // The role launch replaces it: a role named only there would not be found.
        .env_remove("OPENCODE_CONFIG_CONTENT")
        // As `scripts/install.sh`: a query must not update the agent.
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    collect(cmd, prog.timeout(), MAX_STDOUT)
}

/// Spawns `cmd`, drains both pipes (stdout kept up to `cap` bytes, stderr up to
/// [`MAX_STDERR`]), kills at `timeout`.
fn collect(mut cmd: Command, timeout: Duration, cap: u64) -> io::Result<Output> {
    let mut child = cmd.spawn()?;
    // Pipes drain on threads so a chatty child cannot block on a full pipe before the deadline.
    let out = drain(child.stdout.take(), cap);
    let err = drain(child.stderr.take(), MAX_STDERR);
    let status = wait(&mut child, timeout);
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    Ok(Output {
        status: status?,
        stdout,
        stderr,
    })
}

/// Reads up to `cap` bytes, then discards the rest so the child never blocks on a full pipe.
fn drain<R: Read + Send + 'static>(pipe: Option<R>, cap: u64) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = pipe {
            let _ = (&mut p).take(cap).read_to_end(&mut buf);
            let _ = io::copy(&mut p, &mut io::sink());
        }
        buf
    })
}

fn wait(child: &mut Child, timeout: Duration) -> io::Result<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "timed out"));
        }
        thread::sleep(POLL);
    }
}

/// Spawns the opener on `url`, no wait. No opener on `PATH` is a no-op (R13.1).
/// The opener inherits the env: it needs the desktop session variables.
pub fn open_url(url: &str, env: &Env) -> io::Result<()> {
    let Some(exe) = which(Prog::Opener, env) else {
        return Ok(());
    };
    let mut cmd = command(&exe);
    if cfg!(windows) {
        cmd.arg("url.dll,FileProtocolHandler");
    }
    cmd.arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// Production [`Spawn`]: [`run`] with [`Prog::timeout`].
pub struct Os<'a>(pub &'a Env);

impl Spawn for Os<'_> {
    fn run(
        &mut self,
        prog: Prog,
        args: &[&OsStr],
        env_add: &[(&str, &OsStr)],
    ) -> io::Result<Output> {
        run(prog, args, env_add, prog.timeout(), self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                // `src/bin/fake-tool.rs` is a test fake, not part of `pernix`.
                if p.file_name() != Some(OsStr::new("bin")) {
                    sources(&p, out);
                }
            } else if p.extension() == Some(OsStr::new("rs")) {
                out.push((p.clone(), fs::read_to_string(&p).unwrap()));
            }
        }
    }

    /// Review round 1 F4: stderr is kept up to 1 MiB, the rest drained.
    #[cfg(unix)]
    #[test]
    fn stderr_drain_is_capped() {
        let args = [
            OsStr::new("-c"),
            OsStr::new("head -c 2000000 /dev/zero >&2"),
        ];
        let out = run_inherit(Path::new("/bin/sh"), &args, Duration::from_secs(30)).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stderr.len(), 1 << 20);
    }

    /// AM3: `std::process` (beyond the exit code and `exit`) and the constructor only here.
    #[test]
    fn spawn_sites() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        let new = concat!("Command", "::new");
        let process = concat!("std", "::process");
        let mut news = 0;
        for (path, text) in &files {
            let here = path.ends_with("spawn.rs");
            news += text.matches(new).count();
            assert!(here || !text.contains(new), "{new} in {}", path.display());
            for (i, _) in text.match_indices(process) {
                let rest = &text[i + process.len()..];
                let ok = rest.starts_with("::ExitCode") || rest.starts_with("::exit(");
                assert!(here || ok, "{process} in {}", path.display());
            }
        }
        assert_eq!(news, 1, "exactly one {new}");
        assert_eq!(Prog::ALL.len(), 6);
    }

    #[test]
    fn agy_is_path_only_with_a_10s_deadline() {
        assert_eq!(Prog::Agy.name(), "agy");
        assert_eq!(Prog::Agy.timeout(), Duration::from_secs(10));
    }

    #[test]
    fn pass_through_is_fixed_and_tokenless() {
        assert_eq!(
            PASS_THROUGH,
            [
                "APPDATA",
                "LOCALAPPDATA",
                "SystemRoot",
                "GH_CONFIG_DIR",
                "XDG_CONFIG_HOME",
                "XDG_RUNTIME_DIR",
                "DBUS_SESSION_BUS_ADDRESS",
            ]
        );
        assert!(!PASS_THROUGH.contains(&"GH_TOKEN"));
        assert!(!PASS_THROUGH.contains(&"GITHUB_TOKEN"));
    }

    #[test]
    fn which_without_path_finds_nothing() {
        for p in Prog::ALL {
            assert_eq!(which(p, &Env::default()), None);
        }
        assert!(open_url("http://127.0.0.1:1/", &Env::default()).is_ok());
        let err = run(Prog::Git, &[], &[], POLL, &Env::default()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn which_skips_relative_and_missing_entries() {
        let dir = crate::testutil::Scratch::new("which");
        let file = if cfg!(windows) { "git.exe" } else { "git" };
        fs::write(dir.join(file), b"").unwrap();
        let path = std::env::join_paths([Path::new("rel"), &dir.join("none"), &dir]).unwrap();
        let env = Env {
            path: Some(path),
            ..Env::default()
        };
        assert_eq!(which(Prog::Git, &env), Some(dir.join(file)));
        assert_eq!(which(Prog::Gh, &env), None);
    }
}
