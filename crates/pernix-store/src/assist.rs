//! Assist run (expert-settings D1, D2, D5; assist-agent D1-D4, D14): headless `claude -p` or
//! `codex exec` in an empty temp dir, prompt on stdin, cleared env. Cancel, drop or the run limit
//! ends the whole process tree, reaps it and deletes the dir. While a run is open,
//! `<data>/assist.json` names it, so the next pernixd start ends a run a hard kill left behind
//! ([`clear_leftover`]). The prompt goes to no file.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pernix_model::toml::toml_string;
use serde::{Deserialize, Serialize};

use crate::child::{self, Out, Spawned};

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
/// Kill limit of a run: codex without network never ends (assist-agent D14).
pub const RUN_LIMIT: Duration = Duration::from_secs(5 * 60);
/// Names the open expert run while it is open.
pub const LEFTOVER: &str = "assist.json";
/// Names the open title run while it is open (section 8 of Help chats 1).
pub const TITLE_LEFTOVER: &str = "title.json";

/// A run's arguments: see [`Spec::args`].
pub type ArgsFn = fn(&Path, &str, &str, Option<&str>, Option<&str>) -> io::Result<Vec<OsString>>;

/// One agent a run can start: its Orca name, its program's name, its arguments, its reply reader
/// and its sign-in check (assist-agent D1).
#[derive(Debug)]
pub struct Spec {
    /// The agent's name in Orca and in `EXPERT_AGENTS`.
    pub name: &'static str,
    /// The program's name on the `PATH` (`find`).
    pub exe: &'static str,
    /// The run's arguments. Writes the files it needs into `dir` (the run dir) first.
    pub args: ArgsFn,
    pub reply: fn(&Out) -> Reply,
    pub signed_in: fn(&Agent, &AtomicBool) -> Option<bool>,
}

pub static CLAUDE: Spec = Spec {
    name: "claude",
    exe: "claude",
    args: claude_args,
    reply: claude_reply,
    signed_in: claude_signed_in,
};

pub static CODEX: Spec = Spec {
    name: "codex",
    exe: "codex",
    args: codex_args,
    reply: codex_reply,
    signed_in: codex_signed_in,
};

/// Antigravity: a sign-in check only. shortcut: `agy` runs no draft (Form help is claude or codex),
/// so its run functions are never called; upgrade when it joins `AI_HELP_AGENTS`.
pub static AGY: Spec = Spec {
    name: "antigravity",
    exe: "agy",
    args: no_run,
    reply: no_reply,
    signed_in: agy_signed_in,
};

fn no_run(
    _: &Path,
    _: &str,
    _: &str,
    _: Option<&str>,
    _: Option<&str>,
) -> io::Result<Vec<OsString>> {
    Err(io::Error::other("agy runs no draft"))
}

fn no_reply(_: &Out) -> Reply {
    Reply::Failed
}

/// Every agent with a spec: the programs `find` looks up, and the sign-in checks pernixd keeps
/// one lane each for.
pub static SPECS: [&Spec; 3] = [&CLAUDE, &CODEX, &AGY];

/// The agent a run starts.
#[derive(Clone, Debug)]
pub struct Agent {
    pub spec: &'static Spec,
    pub exe: PathBuf,
    /// Test seam: env a fake gets on top of [`KEEP`]. Empty in production.
    #[doc(hidden)]
    pub env: Vec<(OsString, OsString)>,
}

/// D2: absolute dirs of pernixd's `PATH`, then `$HOME/.local/bin`. No login shell. Looked up at
/// each call, never cached (assist-agent D4). Only the agents with a spec: others have no program
/// here.
pub fn find(name: &str) -> Option<Agent> {
    let spec = SPECS.into_iter().find(|s| s.name == name)?;
    let file = format!("{}{}", spec.exe, std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("bin"));
    std::env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .chain(home)
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
        .map(|exe| Agent {
            spec,
            exe,
            env: Vec::new(),
        })
}

/// `agent` with the D1 env: cleared to [`KEEP`], its own dir first on `PATH`.
fn command(agent: &Agent) -> Command {
    let mut cmd = Command::new(&agent.exe);
    cmd.env_clear();
    for k in KEEP {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    if let Some(dir) = agent.exe.parent() {
        let rest = std::env::var_os("PATH").unwrap_or_default();
        let dirs = std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&rest));
        if let Ok(p) = std::env::join_paths(dirs) {
            cmd.env("PATH", p);
        }
    }
    cmd.envs(agent.env.iter().map(|(k, v)| (k, v)));
    cmd
}

/// The agent's sign-in: `Some(signed in)`, `None` when unreadable or cancelled.
pub fn signed_in(agent: &Agent, cancel: &AtomicBool) -> Option<bool> {
    (agent.spec.signed_in)(agent, cancel)
}

/// `claude auth status --json`: `loggedIn`.
fn claude_signed_in(agent: &Agent, cancel: &AtomicBool) -> Option<bool> {
    let mut cmd = command(agent);
    cmd.args(["auth", "status", "--json"]);
    let out = child::run(cmd, None, AUTH_LIMIT, Some(cancel)).ok()??;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    v.get("loggedIn")?.as_bool()
}

/// `codex login status`: exit 0 signed in; another exit with "Not logged in" signed out.
fn codex_signed_in(agent: &Agent, cancel: &AtomicBool) -> Option<bool> {
    let mut cmd = command(agent);
    cmd.args(["login", "status"]);
    let out = child::run(cmd, None, AUTH_LIMIT, Some(cancel)).ok()??;
    if out.code == Some(0) {
        return Some(true);
    }
    let text = [out.stdout.as_slice(), out.stderr.as_slice()].concat();
    String::from_utf8_lossy(&text)
        .contains("Not logged in")
        .then_some(false)
}

/// `agy login --status`: exit 0 signed in, exit 1 signed out, any other exit unknown. Its output
/// names the account, so it is read, never kept (expert-agents D6).
fn agy_signed_in(agent: &Agent, cancel: &AtomicBool) -> Option<bool> {
    let mut cmd = command(agent);
    cmd.args(["login", "--status"]);
    let out = child::run(cmd, None, AUTH_LIMIT, Some(cancel)).ok()??;
    match out.code {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

/// What a finished run printed.
#[derive(Debug, PartialEq)]
pub enum Reply {
    /// A usable object: unchecked fields.
    Draft(serde_json::Value),
    /// Exit not 0 or `is_error`: the sign-in decides the cause. Codex: exit other than 0 or 2.
    Failed,
    /// Exit 0 without a usable object.
    Bad,
    /// Codex exit 2: its argument parser refused a flag, so the install is too old.
    TooOld,
}

/// `--output-format json`: `structured_output` is the draft.
fn claude_reply(out: &Out) -> Reply {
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

/// `--json` lines: the last `agent_message` item's text is the draft.
fn codex_reply(out: &Out) -> Reply {
    match out.code {
        Some(0) => {}
        Some(2) => return Reply::TooOld,
        _ => return Reply::Failed,
    }
    let last = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["type"] == "item.completed" && v["item"]["type"] == "agent_message")
        .filter_map(|v| v["item"]["text"].as_str().map(str::to_owned))
        .next_back();
    match last.map(|t| serde_json::from_str::<serde_json::Value>(&t)) {
        Some(Ok(d)) if d.is_object() => Reply::Draft(d),
        _ => Reply::Bad,
    }
}

/// Appends `flag value` when `value` is set; both left out otherwise.
fn option(args: &mut Vec<OsString>, flag: &str, value: Option<&str>) {
    if let Some(v) = value {
        args.push(flag.into());
        args.push(v.into());
    }
}

/// claude's D1 arguments, system text in a file beside the empty working dir.
fn claude_args(
    dir: &Path,
    system: &str,
    schema: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> io::Result<Vec<OsString>> {
    let system_file = dir.join("system.txt");
    std::fs::write(&system_file, system)?;
    let mut args: Vec<OsString> = vec!["-p".into(), "--safe-mode".into()];
    option(&mut args, "--model", model);
    option(&mut args, "--effort", effort);
    args.extend(
        [
            "--tools",
            "",
            "--permission-mode",
            "dontAsk",
            "--permission-prompts",
            "none",
            "--output-format",
            "json",
            "--json-schema",
            schema,
            "--system-prompt-file",
        ]
        .map(OsString::from),
    );
    args.push(system_file.into_os_string());
    args.push("--no-session-persistence".into());
    Ok(args)
}

/// Features switched off for codex (assist-agent D3), in the order of the command.
const CODEX_OFF: [&str; 11] = [
    "shell_tool",
    "code_mode_host",
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "browser_use",
    "computer_use",
    "in_app_browser",
    "image_generation",
    "view_image",
];

/// codex's D3 command, schema file beside the empty working dir, system text as a TOML string.
fn codex_args(
    dir: &Path,
    system: &str,
    schema: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> io::Result<Vec<OsString>> {
    let schema_file = dir.join("schema.json");
    std::fs::write(&schema_file, schema)?;
    let mut args: Vec<OsString> = [
        "exec",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--no-subagents",
        "--skip-git-repo-check",
        "-s",
        "read-only",
        "--web-search",
        "disabled",
    ]
    .map(OsString::from)
    .to_vec();
    for f in CODEX_OFF {
        args.push("--disable".into());
        args.push(f.into());
    }
    option(&mut args, "-m", model);
    option(&mut args, "--effort", effort);
    args.push("--output-schema".into());
    args.push(schema_file.into_os_string());
    args.push("--json".into());
    args.push("-c".into());
    args.push(format!("developer_instructions={}", toml_string(system)).into());
    args.push("-".into());
    Ok(args)
}

/// `<data>/assist.json` or `title.json`: the open run's leader and its temp dir.
#[derive(Serialize, Deserialize)]
struct Leftover {
    pid: u32,
    /// `None`: unreadable, never killed on its word.
    start: Option<u64>,
    dir: PathBuf,
}

/// Ends the runs a hard kill of pernixd left behind, one per record file.
pub fn clear_leftover(data: &Path, start_of: &dyn Fn(u32) -> io::Result<u64>) {
    for name in [LEFTOVER, TITLE_LEFTOVER] {
        clear_record(data, start_of, name);
    }
}

/// Ends the run of record `name` a hard kill of pernixd left behind: kills its group only if the
/// pid's start time still matches (Windows: the job died with pernixd), then deletes its dir and
/// the file. Other records are not touched: a run of another kind may be open now.
fn clear_record(data: &Path, start_of: &dyn Fn(u32) -> io::Result<u64>, name: &str) {
    let file = data.join(name);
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
            remove_run_dir(&l.dir);
        }
    }
    let _ = std::fs::remove_file(&file);
}

const REMOVE_TRIES: u32 = 40;
const REMOVE_WAIT: Duration = Duration::from_millis(50);

/// Deletes a run's temp dir. A process that has just ended can still hold it (Windows), so it
/// retries for up to about 2 s. `true` when the dir is gone; a missing dir counts as removed.
fn remove_run_dir(dir: &Path) -> bool {
    for _ in 0..REMOVE_TRIES {
        match std::fs::remove_dir_all(dir) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(REMOVE_WAIT),
            _ => return true,
        }
    }
    !dir.exists()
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
    /// Starts `agent` with its arguments for `model` and `effort` (left out when `None`);
    /// `system` and `schema` go to the run's files, `prompt` to stdin.
    pub fn start(
        agent: &Agent,
        model: Option<&str>,
        effort: Option<&str>,
        system: &str,
        prompt: &str,
        schema: &str,
    ) -> io::Result<Run> {
        let dir = temp_dir()?;
        let mut run = Run {
            spawned: None,
            dir,
            record: None,
        };
        let work = run.dir.join("work");
        std::fs::create_dir(&work)?;
        let args = (agent.spec.args)(&run.dir, system, schema, model, effort)?;
        let mut cmd = command(agent);
        cmd.args(args).current_dir(&work);
        run.spawned = Some(child::spawn(cmd, Some(prompt.as_bytes()), true)?);
        Ok(run)
    }

    /// Writes `<data>/<name>` for [`clear_leftover`]; deleted after the reap. `name` is
    /// [`LEFTOVER`] for an expert run or [`TITLE_LEFTOVER`] for a title run.
    pub fn record(
        &mut self,
        data: &Path,
        start_of: &dyn Fn(u32) -> io::Result<u64>,
        name: &str,
    ) -> io::Result<()> {
        let Some(pid) = self.pid() else {
            return Ok(());
        };
        // Before the overwrite: an earlier run's dir that stayed would lose its record here.
        clear_record(data, start_of, name);
        let l = Leftover {
            pid,
            start: start_of(pid).ok(),
            dir: self.dir.clone(),
        };
        let file = data.join(name);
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

    /// Blocks until exit, `limit` or `cancel`. `Ok(None)` = cancelled or limit reached: the
    /// caller tells them apart by `cancel`. Either way the tree is gone and the dir deleted when
    /// this returns.
    pub fn wait(mut self, cancel: &AtomicBool, limit: Duration) -> io::Result<Option<Out>> {
        match self.spawned.take() {
            Some(s) => s.wait(limit, Some(cancel)),
            None => Ok(None),
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Some(s) = self.spawned.take() {
            let _ = s.wait(Duration::ZERO, None);
        }
        // Record kept when the dir stays: clear_leftover removes it at the next start.
        if remove_run_dir(&self.dir)
            && let Some(f) = &self.record
        {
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
