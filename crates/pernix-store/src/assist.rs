//! Assist run (expert-settings D1, D2, D5): headless `claude -p` in an empty temp dir, prompt on
//! stdin, cleared env. Cancel or drop ends the whole process tree, reaps it and deletes the dir.
//! While a run is open, `<data>/assist.json` names it, so the next pernixd start ends a run a
//! hard kill left behind ([`clear_leftover`]). The prompt goes to no file.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::child::{self, NO_LIMIT, Out, Spawned};

/// Env the run keeps; every other variable is cleared (D1).
#[cfg(not(windows))]
const KEEP: &[&str] = &["HOME", "PATH", "USER", "LANG", "TMPDIR"];
#[cfg(windows)]
const KEEP: &[&str] = &[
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
/// Kill limit of the sign-in read: a query, not a run (D9).
pub const AUTH_LIMIT: Duration = Duration::from_secs(30);
/// Names the open run while it is open.
const LEFTOVER: &str = "assist.json";

/// The claude a run starts.
#[derive(Clone, Debug)]
pub struct Claude {
    pub exe: PathBuf,
    /// Test seam: env a fake gets on top of [`KEEP`]. Empty in production.
    #[doc(hidden)]
    pub env: Vec<(OsString, OsString)>,
}

/// D2: absolute dirs of pernixd's `PATH`, then `$HOME/.local/bin`. No login shell.
pub fn find_claude() -> Option<Claude> {
    let name = format!("claude{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("bin"));
    std::env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .chain(home)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .map(|exe| Claude {
            exe,
            env: Vec::new(),
        })
}

/// `claude` with the D1 env: cleared to [`KEEP`], claude's own dir first on `PATH`.
fn command(claude: &Claude) -> Command {
    let mut cmd = Command::new(&claude.exe);
    cmd.env_clear();
    for k in KEEP {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    if let Some(dir) = claude.exe.parent() {
        let rest = std::env::var_os("PATH").unwrap_or_default();
        let dirs = std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&rest));
        if let Ok(p) = std::env::join_paths(dirs) {
            cmd.env("PATH", p);
        }
    }
    cmd.envs(claude.env.iter().map(|(k, v)| (k, v)));
    cmd
}

/// `claude auth status --json`: `Some(loggedIn)`, `None` when unreadable or cancelled.
pub fn signed_in(claude: &Claude, cancel: &AtomicBool) -> Option<bool> {
    let mut cmd = command(claude);
    cmd.args(["auth", "status", "--json"]);
    let out = child::run(cmd, None, AUTH_LIMIT, Some(cancel)).ok()??;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    v.get("loggedIn")?.as_bool()
}

/// What a finished run printed (`--output-format json`).
#[derive(Debug, PartialEq)]
pub enum Reply {
    /// Exit 0, `is_error` false, `structured_output` an object: unchecked fields.
    Draft(serde_json::Value),
    /// Exit not 0 or `is_error`: the sign-in decides the cause.
    Failed,
    /// Exit 0 without a usable `structured_output`.
    Bad,
}

pub fn reply(out: &Out) -> Reply {
    let v: Option<serde_json::Value> = serde_json::from_slice(&out.stdout).ok();
    let is_error = v
        .as_ref()
        .and_then(|v| v.get("is_error"))
        .and_then(serde_json::Value::as_bool);
    if out.code != Some(0) || is_error == Some(true) {
        return Reply::Failed;
    }
    match v.and_then(|mut v| v.get_mut("structured_output").map(serde_json::Value::take)) {
        Some(d) if d.is_object() => Reply::Draft(d),
        _ => Reply::Bad,
    }
}

/// `<data>/assist.json`: the open run's leader and its temp dir.
#[derive(Serialize, Deserialize)]
struct Leftover {
    pid: u32,
    /// `None`: unreadable, never killed on its word.
    start: Option<u64>,
    dir: PathBuf,
}

/// Ends a run a hard kill of pernixd left behind: kills its group only if the pid's start
/// time still matches (Windows: the job died with pernixd), then deletes its dir and the file.
pub fn clear_leftover(data: &Path, start_of: &dyn Fn(u32) -> io::Result<u64>) {
    let file = data.join(LEFTOVER);
    let Ok(bytes) = std::fs::read(&file) else {
        return;
    };
    if let Ok(l) = serde_json::from_slice::<Leftover>(&bytes) {
        let same = l.start.is_some() && start_of(l.pid).ok() == l.start;
        #[cfg(unix)]
        if same && let Ok(pid) = libc::pid_t::try_from(l.pid) {
            child::kill_group(pid);
        }
        #[cfg(not(unix))]
        let _ = same;
        // Only our own temp dirs: the file is ours, but a damaged one must not delete elsewhere.
        if is_run_dir(&l.dir) {
            let _ = std::fs::remove_dir_all(&l.dir);
        }
    }
    let _ = std::fs::remove_file(&file);
}

fn is_run_dir(dir: &Path) -> bool {
    dir.parent() == Some(std::env::temp_dir().as_path())
        && dir
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|n| n.starts_with("pernix-assist-"))
}

/// An open run. [`Run::wait`] or drop: the tree is ended, reaped, the dir deleted.
pub struct Run {
    spawned: Option<Spawned>,
    dir: PathBuf,
    record: Option<PathBuf>,
}

impl Run {
    /// Starts `exe` (claude, a fake in tests) with the D1 arguments; `system` goes to a file
    /// beside the empty working dir, `prompt` to stdin.
    pub fn start(claude: &Claude, system: &str, prompt: &str, schema: &str) -> io::Result<Run> {
        let dir = temp_dir()?;
        let mut run = Run {
            spawned: None,
            dir,
            record: None,
        };
        let system_file = run.dir.join("system.txt");
        let work = run.dir.join("work");
        std::fs::write(&system_file, system)?;
        std::fs::create_dir(&work)?;
        let mut cmd = command(claude);
        cmd.args(["-p", "--safe-mode", "--model", "haiku", "--effort", "low"])
            .args(["--tools", "", "--permission-mode", "dontAsk"])
            .args(["--permission-prompts", "none", "--output-format", "json"])
            .arg("--json-schema")
            .arg(schema)
            .arg("--system-prompt-file")
            .arg(&system_file)
            .current_dir(&work);
        run.spawned = Some(child::spawn(cmd, Some(prompt.as_bytes()), true)?);
        Ok(run)
    }

    /// Writes `<data>/assist.json` for [`clear_leftover`]; deleted after the reap.
    pub fn record(
        &mut self,
        data: &Path,
        start_of: &dyn Fn(u32) -> io::Result<u64>,
    ) -> io::Result<()> {
        let Some(pid) = self.pid() else {
            return Ok(());
        };
        let l = Leftover {
            pid,
            start: start_of(pid).ok(),
            dir: self.dir.clone(),
        };
        let file = data.join(LEFTOVER);
        std::fs::write(&file, serde_json::to_vec(&l).map_err(io::Error::other)?)?;
        self.record = Some(file);
        Ok(())
    }

    /// The run's temp dir, gone once the run is reaped.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn pid(&self) -> Option<u32> {
        self.spawned.as_ref().map(Spawned::id)
    }

    /// Blocks until exit or `cancel`; `Ok(None)` = cancelled. Either way the tree is gone and
    /// the dir deleted when this returns.
    pub fn wait(mut self, cancel: &AtomicBool) -> io::Result<Option<Out>> {
        match self.spawned.take() {
            Some(s) => s.wait(NO_LIMIT, Some(cancel)),
            None => Ok(None),
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Some(s) = self.spawned.take() {
            let _ = s.wait(Duration::ZERO, None);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
        if let Some(f) = &self.record {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// A new owner-only `pernix-assist-*` dir under the OS temp dir.
fn temp_dir() -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "pernix-assist-{}-{nanos:08x}-{n}",
            std::process::id()
        ));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        match b.create(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            r => return r.map(|()| dir),
        }
    }
}
