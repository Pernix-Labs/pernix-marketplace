//! CLI peer classification by process ancestry, fail closed (DE6, R4.7-R4.11, amended by
//! agent-terminal-identity R5).
//!
//! Hidden env (ER1): a process with zero env strings (macOS 27 omits envp from
//! `KERN_PROCARGS2` for Apple platform binaries, an empty Linux `environ`, `env -i`) reads as
//! `exec_env` `None`. It is neither holder nor non-holder, adds no S2, and is not a read error.
//!
//! Residual risks (R4.11, agent-terminal-identity R6), each with the step an agent takes alone.
//! Verification guards mistakes, not a same-user impersonator.
//! - **R4.11.** A process that detaches from its terminal (double fork + `setsid`, env cleared)
//!   or that another service starts outside its chain passes as `Outside`.
//! - **RR1.** The agent runs `orca terminal send --terminal <plain handle> --text "pernix ..."
//!   --enter` (or `orca terminal create`, then `send`). The command runs under a plain pane's
//!   shell and passes as `Human`. Pernix cannot tell typed from injected input. Accepted (Q3 O1).
//! - **RR2.** Detach (double fork + `setsid` + cleared env, or launchd, `at`, cron, an
//!   AppleScript Terminal.app window): `Outside`, so `Human`. Unchanged from R4.11.
//! - **RR3.** An agent binary not in S3, started by hand in a plain pane with no S2, acts as
//!   `Human` until its first hook row is read (bounded by hook lag + `AGENT_FRESH_MS`).
//! - **RR4.** A same-user process with debugger rights rewrites an ancestor's env region and
//!   defeats S2 and the pane mapping. Same class as R4.11.
//! - **RR5.** An agent whose every process above the peer is an Apple platform binary (a shell
//!   script agent under `/bin/bash`, `/bin/zsh`, `/usr/bin/perl`; macOS 27) has hidden env and
//!   no S3 image, so `env ORCA_TERMINAL_HANDLE=<plain handle> pernix ...` passes as `Human` once
//!   rows show no S1 for that pane. Caught on Linux (env readable). Accepted (Q6, 2026-12-02).
//!
//! The security bar "no step an agent takes alone" is not met while RR1 stands (R6.2).

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use pernix_engine::pernix_orca::InstalledAgent;
use pernix_model::Handle;
use pernix_model::text::parse_handle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Os;
#[cfg(target_os = "macos")]
pub use macos::Os;
#[cfg(windows)]
pub use windows::Os;

/// Ancestry walk cap.
pub const MAX_HOPS: u32 = 64;
/// The env var that marks an Orca terminal.
pub const ORCA_ENV: &str = "ORCA_TERMINAL_HANDLE";
/// The env var that holds the pane key of an Orca terminal.
pub const PANE_ENV: &str = "ORCA_PANE_KEY";
/// Orca agent launch markers (S2): presence of either key marks an agent.
pub const LAUNCH_ENV: [&str; 2] = ["ORCA_AGENT_LAUNCH", "ORCA_AGENT_LAUNCH_TOKEN"];
/// Agent executables (S3), plus `OrcaHint::agent_ids` (Orca catalog).
pub const AGENT_IMAGES: [&str; 4] = ["claude", "codex", "opencode", "agy"];
/// Interpreters whose `argv[1]` names the agent (Node-hosted `claude`, `codex`).
const INTERPRETERS: [&str; 3] = ["node", "bun", "deno"];
/// Path part of a Node-hosted Claude Code entry script.
const CLAUDE_PKG: &str = "/@anthropic-ai/claude-code/";
/// macOS native Claude Code install: the binary is named by its version.
const CLAUDE_VERSIONS: &str = "/claude/versions/";
/// The Orca app executable an install dir holds (Windows, Linux).
const ORCA_APP: &str = if cfg!(windows) { "Orca.exe" } else { "orca" };
const ORCA_CLI: &str = if cfg!(windows) { "orca.exe" } else { "orca" };
/// macOS: Orca's app bundle and its terminal host's bundle (the shell's ancestor via `login`).
const ORCA_BUNDLES: [&str; 2] = ["/Orca.app/", "/Orca Agents.app/"];
/// macOS `p_comm` of those bundles' main executables, matched exactly when the path is unreadable.
const ORCA_COMMS: [&str; 2] = ["Orca", "Orca Agents"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Exe basename; macOS: file name of the `proc_pidpath` path, else `p_comm` (first 16 bytes).
    pub basename: Box<str>,
    pub path: Option<Box<str>>,
}

/// Exec-time env facts of one process.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecEnv {
    /// `ORCA_TERMINAL_HANDLE` value when set.
    pub handle: Option<Box<str>>,
    /// `ORCA_PANE_KEY` value when set.
    pub pane: Option<Box<str>>,
    /// Any `LAUNCH_ENV` key present (S2).
    pub launch: bool,
}

/// Process table reads, no spawn. Scripted in unit tests.
pub trait ProcInfo {
    fn uid(&self, pid: u32) -> io::Result<u32>;
    fn parent(&self, pid: u32) -> io::Result<Option<u32>>;
    /// Exec-time env: `ORCA_TERMINAL_HANDLE` value, any `LAUNCH_ENV` key present.
    /// `Ok(None)` = hidden: zero env strings (macOS 27 platform binary, `env -i`), ER1.
    fn exec_env(&self, pid: u32) -> io::Result<Option<ExecEnv>>;
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>>;
    fn image(&self, pid: u32) -> io::Result<Image>;
    /// `argv[1]`; called only when the image basename is in `INTERPRETERS`.
    fn arg1(&self, pid: u32) -> io::Result<Option<Box<str>>>;
    /// Start time of `pid`: equal on every read of one process, another value for a reused pid.
    /// Unit per OS: macOS microseconds, Linux clock ticks since boot. Default: unsupported.
    fn start(&self, _pid: u32) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// One pass over a process's env strings; `None` when there are none (hidden, ER1).
#[cfg(unix)]
fn env_strings<'a>(strings: impl Iterator<Item = &'a [u8]>) -> Option<ExecEnv> {
    let mut env: Option<ExecEnv> = None;
    for s in strings {
        let e = env.get_or_insert_with(ExecEnv::default);
        let (k, v) = match s.iter().position(|&b| b == b'=') {
            Some(i) => (&s[..i], Some(&s[i + 1..])),
            None => (s, None),
        };
        if k == ORCA_ENV.as_bytes()
            && let Some(v) = v
            && e.handle.is_none()
        {
            e.handle = Some(String::from_utf8_lossy(v).into());
        }
        if k == PANE_ENV.as_bytes()
            && let Some(v) = v
            && e.pane.is_none()
        {
            e.pane = Some(String::from_utf8_lossy(v).into());
        }
        e.launch |= LAUNCH_ENV.iter().any(|l| k == l.as_bytes());
    }
    env
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrcaHint<'a> {
    pub install_dir: Option<&'a Path>,
    /// Any `OrcaState` except `Unavailable { DiscoveryMissing | DiscoveryInvalid }`.
    pub running: bool,
    /// Orca's installed agents: their ids are agent images too (S3).
    pub agent_ids: &'a [InstalledAgent],
}

/// The pane a peer inside Orca sits in, from exec-time env.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneRef {
    /// Value every same-uid readable holder agrees on, parsed.
    Env(Handle),
    /// Holder values disagree or malformed; Windows (no env read, NG3). Agent path.
    Conflict,
    /// macOS/Linux: inside by image, no readable holder (all hidden).
    Unseen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerClass {
    /// `Human` + `cli-human`.
    Outside,
    /// `agent`: S2 or S3 on any same-uid process in the span, or a read error above the first
    /// readable holder.
    Inside { pane: PaneRef, agent: bool },
    /// `NotVerified(PeerUnknown)`.
    Unknown,
}

/// Peer, walk, session leader, else `Outside`. Linux: the walk ends at a foreign or unreadable
/// uid. macOS: a foreign-uid ancestor (`/usr/bin/login`) is skipped, not env-read and not
/// evidence; the walk goes on to launchd. Orca ancestor on macOS: exe path containing
/// `/Orca.app/` or `/Orca Agents.app/`, else (path unreadable) `p_comm` exactly `Orca` or
/// `Orca Agents`. The walk goes past `ORCA_TERMINAL_HANDLE` holders and Orca images to the walk
/// end (root, boundary, cap); every readable holder must agree (DA2), S2/S3 are scanned on every
/// same-uid process on the way (DA3). An Orca image only marks the peer inside.
///
/// Residual risk (R4.11): a process that detaches from its terminal (double fork + `setsid`,
/// env cleared), or that an agent has another service start outside its chain (launchd,
/// `at`/cron, a Terminal.app window via AppleScript), passes as `Outside`; so does a process
/// Orca starts outside a terminal; on Windows also a process whose ancestors exited (ppid
/// reused) or an Orca build under another image name and install dir. Residual risks RR1-RR5,
/// the ER1 hidden-env rule and the unmet security bar (R6.2): see the [module docs](self).
pub fn classify(pid: u32, me: u32, procs: &dyn ProcInfo, hint: &OrcaHint<'_>) -> PeerClass {
    let rules = Rules {
        procs,
        hint,
        os: plat(),
    };
    rules.classify(pid, me).unwrap_or(PeerClass::Unknown)
}

/// The agent process of the caller at `pid` (design "The proof"): nearest agent image with a
/// readable environment sets the handle, the outermost agent image with that handle is the
/// result. `None` = no proof (see `Rules::agent`).
pub fn agent_process(
    pid: u32,
    me: u32,
    procs: &dyn ProcInfo,
    hint: &OrcaHint<'_>,
) -> Option<AgentProc> {
    Rules {
        procs,
        hint,
        os: plat(),
    }
    .agent(pid, me)
}

/// The Orca terminals and processes a caller at `pid` comes from (Help chats 1, design section 2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// `ORCA_TERMINAL_HANDLE` of the caller, its ancestors and its session leader, nearest first.
    pub handles: Vec<Handle>,
    /// The same processes, nearest first.
    pub pids: Vec<u32>,
}

/// Every handle in the exec environments above `pid`. Unlike `classify` it keeps all of them: a
/// child can't change what its ancestor was started with. A process that can't be read or hides
/// its environment adds no handle, and the walk goes on while parents can be read.
pub fn handles(pid: u32, me: u32, procs: &dyn ProcInfo, hint: &OrcaHint<'_>) -> Seen {
    let rules = Rules {
        procs,
        hint,
        os: plat(),
    };
    let mut seen = Seen::default();
    if rules.windows() || !rules.same_uid(pid, me).unwrap_or(false) {
        return seen;
    }
    seen.add(pid, procs);
    let mut p = pid;
    for _ in 0..MAX_HOPS {
        match rules.up(p, me) {
            Ok(Up::Visit(q)) => {
                p = q;
                seen.add(p, procs);
            }
            Ok(Up::Skip(q)) => p = q,
            Ok(Up::End(_)) | Err(()) => break,
        }
    }
    if let Ok(Some(s)) = procs.session_leader(pid)
        && rules.same_uid(s, me).unwrap_or(false)
    {
        seen.add(s, procs);
    }
    seen
}

impl Seen {
    fn add(&mut self, pid: u32, procs: &dyn ProcInfo) {
        if self.pids.contains(&pid) {
            return;
        }
        self.pids.push(pid);
        if let Ok(Some(env)) = procs.exec_env(pid)
            && let Some(h) = env.handle.and_then(|v| parse_handle(&v).ok())
            && !self.handles.contains(&h)
        {
            self.handles.push(h);
        }
    }
}

/// The agent process of a caller, with the facts that identify it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentProc {
    pub pid: u32,
    /// `ProcInfo::start` of `pid`.
    pub start: u64,
    /// `ORCA_TERMINAL_HANDLE` of the nearest agent image: the agent's Pernix identity.
    pub handle: Handle,
    /// `ORCA_PANE_KEY` of `pid`, when set.
    pub pane: Option<Box<str>>,
}

/// `Err(())` = fail closed (`Unknown`).
type Verdict = Result<PeerClass, ()>;

enum End {
    Root,
    Boundary,
    Cap,
}

/// One step of the walk up from a process, see `Rules::up`.
enum Up {
    Visit(u32),
    /// A foreign or `EPERM` ancestor on macOS: no evidence, the walk goes on through it.
    Skip(u32),
    End(End),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Plat {
    Linux,
    Mac,
    /// No uid walk, no env, no session leader; basename and install-dir rules.
    Windows,
}

fn plat() -> Plat {
    if cfg!(windows) {
        Plat::Windows
    } else if cfg!(target_os = "macos") {
        Plat::Mac
    } else {
        Plat::Linux
    }
}

/// Facts gathered over the span walked so far.
#[derive(Default)]
struct Span {
    /// First readable holder's value; `conflict` once another holder disagrees.
    holder: Option<Box<str>>,
    conflict: bool,
    /// Orca app/host image hit: marks `inside` only, never ends the walk (an agent may sit above
    /// a copied host image).
    host: bool,
    agent: bool,
}

impl Span {
    fn inside(&self) -> bool {
        self.holder.is_some() || self.host
    }

    fn verdict(&self, os: Plat) -> PeerClass {
        let pane = match &self.holder {
            _ if os == Plat::Windows || self.conflict => PaneRef::Conflict,
            None => PaneRef::Unseen,
            Some(v) => parse_handle(v).map_or(PaneRef::Conflict, PaneRef::Env),
        };
        PeerClass::Inside {
            pane,
            agent: self.agent && os != Plat::Windows,
        }
    }
}

struct Rules<'a> {
    procs: &'a dyn ProcInfo,
    hint: &'a OrcaHint<'a>,
    os: Plat,
}

impl Rules<'_> {
    fn windows(&self) -> bool {
        self.os == Plat::Windows
    }

    fn classify(&self, pid: u32, me: u32) -> Verdict {
        if !self.windows() && self.procs.uid(pid).map_err(drop)? != me {
            return Err(());
        }
        let mut span = Span::default();
        if self.visit(pid, &mut span)? {
            return Ok(span.verdict(self.os));
        }
        let mut p = pid;
        let mut end = End::Cap;
        for _ in 0..MAX_HOPS {
            match self.up(p, me)? {
                Up::End(e) => {
                    end = e;
                    break;
                }
                Up::Skip(q) => p = q,
                Up::Visit(q) => {
                    p = q;
                    if self.visit(p, &mut span)? {
                        return Ok(span.verdict(self.os));
                    }
                }
            }
        }
        match end {
            // A chain this long (or a ppid cycle) is not explained: above a holder, fail toward
            // agent (DA3), else closed.
            End::Cap if span.inside() => {
                span.agent = true;
                Ok(span.verdict(self.os))
            }
            End::Cap => Err(()),
            _ if span.inside() => Ok(span.verdict(self.os)),
            End::Boundary => Ok(PeerClass::Outside),
            End::Root if self.windows() => {
                let blind = self.hint.install_dir.is_none() && self.hint.running;
                if blind {
                    Err(())
                } else {
                    Ok(PeerClass::Outside)
                }
            }
            End::Root => self.session(pid, me, span),
        }
    }

    /// The parent of `p` and its uid rule, shared by `classify` and `agent`. Windows has no uid
    /// rule. Linux ends the walk at a foreign or unreadable uid; macOS skips it (`Skip`).
    fn up(&self, p: u32, me: u32) -> Result<Up, ()> {
        let q = match self.procs.parent(p).map_err(drop)? {
            Some(q) if q > 1 && q != p => q,
            _ => return Ok(Up::End(End::Root)),
        };
        if self.windows() {
            return Ok(Up::Visit(q));
        }
        let mac = self.os == Plat::Mac;
        Ok(match self.procs.uid(q) {
            Ok(u) if u == me => Up::Visit(q),
            // `q` (foreign or `EPERM` uid) is evidence of neither side; macOS reads every
            // ppid, so the walk goes on.
            Ok(_) if mac => Up::Skip(q),
            Err(e) if mac && e.kind() == io::ErrorKind::PermissionDenied => Up::Skip(q),
            Ok(_) => Up::End(End::Boundary),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Up::End(End::Boundary),
            Err(_) => return Err(()),
        })
    }

    /// `None` = no proof: peer uid not `me`, any read error, the cap, no agent image, a hidden
    /// or handle-less nearest agent image, a failing `start`, or Windows.
    fn agent(&self, pid: u32, me: u32) -> Option<AgentProc> {
        self.walk_agent(pid, me).ok().flatten()
    }

    fn walk_agent(&self, pid: u32, me: u32) -> Result<Option<AgentProc>, ()> {
        if self.windows() || self.procs.uid(pid).map_err(drop)? != me {
            return Ok(None);
        }
        let handle_of = |env: &ExecEnv| env.handle.as_deref().and_then(|v| parse_handle(v).ok());
        // Handle of the nearest agent image; `hit` is the outermost agent image with that handle.
        let mut nearest: Option<Handle> = None;
        let mut hit: Option<(u32, Option<Box<str>>)> = None;
        let mut ended = false;
        let mut p = pid;
        for hop in 0..=MAX_HOPS {
            if hop > 0 {
                match self.up(p, me)? {
                    Up::End(_) => {
                        ended = true;
                        break;
                    }
                    Up::Skip(q) => {
                        p = q;
                        continue;
                    }
                    Up::Visit(q) => p = q,
                }
            }
            let img = self.procs.image(p).map_err(drop)?;
            if !self.agent_image(p, &img)? {
                continue;
            }
            let env = self.procs.exec_env(p).map_err(drop)?;
            match nearest {
                None => {
                    let env = env.ok_or(())?;
                    nearest = Some(handle_of(&env).ok_or(())?);
                    hit = Some((p, env.pane));
                }
                Some(h) => {
                    if let Some(env) = env
                        && handle_of(&env) == Some(h)
                    {
                        hit = Some((p, env.pane));
                    }
                }
            }
        }
        if !ended {
            return Ok(None);
        }
        let (Some(handle), Some((pid, pane))) = (nearest, hit) else {
            return Ok(None);
        };
        let start = self.procs.start(pid).map_err(drop)?;
        Ok(Some(AgentProc {
            pid,
            start,
            handle,
            pane,
        }))
    }

    /// Re-parented peer: Inside rules on a same-uid session leader.
    fn session(&self, pid: u32, me: u32, mut span: Span) -> Verdict {
        match self.procs.session_leader(pid).map_err(drop)? {
            Some(s) if self.same_uid(s, me)? => {
                self.visit(s, &mut span)?;
                Ok(if span.inside() {
                    span.verdict(self.os)
                } else {
                    PeerClass::Outside
                })
            }
            _ => Ok(PeerClass::Outside),
        }
    }

    /// `Ok(false)` = boundary (foreign uid or `EPERM`); other read errors fail closed.
    fn same_uid(&self, p: u32, me: u32) -> Result<bool, ()> {
        match self.procs.uid(p) {
            Ok(u) => Ok(u == me),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(false),
            Err(_) => Err(()),
        }
    }

    /// Adds one same-uid process to `span`; `Ok(true)` = span end (a read error above the first
    /// readable holder, which marks `agent`). Read errors at or below the first readable holder
    /// fail closed.
    fn visit(&self, p: u32, span: &mut Span) -> Result<bool, ()> {
        let above = span.holder.is_some();
        match self.read(p, span) {
            Ok(()) => Ok(false),
            Err(()) if above => {
                span.agent = true;
                Ok(true)
            }
            Err(()) => Err(()),
        }
    }

    fn read(&self, p: u32, span: &mut Span) -> Result<(), ()> {
        if !self.windows()
            && let Some(env) = self.procs.exec_env(p).map_err(drop)?
        {
            span.agent |= env.launch;
            if let Some(v) = env.handle {
                match &span.holder {
                    None => span.holder = Some(v),
                    Some(h) => span.conflict |= *h != v,
                }
            }
        }
        let img = self.procs.image(p).map_err(drop)?;
        if !self.windows() && !span.agent {
            span.agent = self.agent_image(p, &img)?;
        }
        let path = img.path.as_deref();
        let hit = match self.os {
            Plat::Windows => {
                img.basename.eq_ignore_ascii_case("Orca.exe")
                    || path.is_some_and(|x| self.under_install_dir(x))
            }
            // Deliberately loose (not anchored to /Applications): Orca's real terminal host runs
            // from a per-user dir, and a hit only marks `inside`, never ends the walk, so a copied
            // bundle path can only make the verdict stricter (C1).
            Plat::Mac => match path {
                Some(x) => ORCA_BUNDLES.iter().any(|b| x.contains(b)) || self.under_install_dir(x),
                None => ORCA_COMMS.contains(&&*img.basename),
            },
            Plat::Linux => path.is_some_and(|x| self.under_install_dir(x)),
        };
        span.host |= hit;
        Ok(())
    }

    /// S3: a known agent executable, or an interpreter running one. Exact, case-sensitive.
    fn agent_image(&self, p: u32, img: &Image) -> Result<bool, ()> {
        let named =
            |b: &str| AGENT_IMAGES.contains(&b) || self.hint.agent_ids.iter().any(|a| &*a.id == b);
        if named(&img.basename)
            || (self.os == Plat::Mac
                && img
                    .path
                    .as_deref()
                    .is_some_and(|x| x.contains(CLAUDE_VERSIONS)))
        {
            return Ok(true);
        }
        if !INTERPRETERS.contains(&&*img.basename) {
            return Ok(false);
        }
        Ok(self.procs.arg1(p).map_err(drop)?.is_some_and(|a| {
            named(a.rsplit('/').next().unwrap_or_default()) || a.contains(CLAUDE_PKG)
        }))
    }

    fn under_install_dir(&self, path: &str) -> bool {
        let Some(dir) = self.hint.install_dir.and_then(Path::to_str) else {
            return false;
        };
        let dir = dir.trim_end_matches(['/', '\\']);
        let head = path.get(..dir.len());
        let same = if self.windows() {
            head.is_some_and(|h| h.eq_ignore_ascii_case(dir))
        } else {
            head == Some(dir)
        };
        same && matches!(path.as_bytes().get(dir.len()), Some(b'/' | b'\\'))
    }
}

/// Orca install dir, first hit wins: flag, walk up from the `orca` CLI (`orca_cli`, else a
/// `PATH` scan), known per-user / machine paths holding the Orca executable.
pub fn install_dir(
    flag: Option<&Path>,
    orca_cli: Option<&Path>,
    path_var: Option<&OsStr>,
    known: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(f) = flag {
        return Some(f.to_path_buf());
    }
    let cli = orca_cli.map(Path::to_path_buf).or_else(|| {
        path_var
            .into_iter()
            .flat_map(std::env::split_paths)
            .filter(|d| !d.as_os_str().is_empty())
            .map(|d| d.join(ORCA_CLI))
            .find(|p| p.is_file())
    });
    // The CLI's own dir is skipped: there `orca` is the CLI itself (and `orca.exe` matches
    // `Orca.exe` on a case-insensitive file system).
    let from_cli = cli.as_deref().and_then(Path::parent).and_then(|d| {
        d.ancestors()
            .skip(1)
            .find(|a| a.join(ORCA_APP).is_file())
            .map(Path::to_path_buf)
    });
    from_cli.or_else(|| known.iter().find(|d| d.join(ORCA_APP).is_file()).cloned())
}

/// Known per-user / machine install dirs for `install_dir`.
pub fn known_dirs(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    if cfg!(windows) {
        let local = var("LOCALAPPDATA").map(|d| Path::new(&d).join("Programs").join("Orca"));
        let machine = var("ProgramFiles").map(|d| Path::new(&d).join("Orca"));
        local.into_iter().chain(machine).collect()
    } else {
        let home = var("HOME").map(|h| Path::new(&h).join(".local/share/Orca"));
        std::iter::once(PathBuf::from("/opt/Orca"))
            .chain(home)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::fs;

    use super::*;

    const ME: u32 = 501;

    struct P {
        uid: io::Result<u32>,
        ppid: Option<u32>,
        env: io::Result<Option<&'static str>>,
        /// `env` is hidden (`exec_env` = `Ok(None)`) when `None` and `launch` is false.
        launch: bool,
        arg1: io::Result<Option<&'static str>>,
        sid: Option<u32>,
        base: &'static str,
        path: Option<&'static str>,
        /// `image` fails with `EPERM`.
        image_err: bool,
        pane: Option<&'static str>,
        start: io::Result<u64>,
    }

    fn p(uid: u32, ppid: u32, base: &'static str) -> P {
        P {
            uid: Ok(uid),
            ppid: Some(ppid),
            env: Ok(None),
            launch: false,
            arg1: Ok(None),
            sid: None,
            base,
            path: None,
            image_err: false,
            pane: None,
            start: Ok(1),
        }
    }

    fn eperm<T>() -> io::Result<T> {
        Err(io::ErrorKind::PermissionDenied.into())
    }

    fn copy<T: Copy>(r: &io::Result<T>) -> io::Result<T> {
        r.as_ref().map(|v| *v).map_err(|e| e.kind().into())
    }

    /// Injected process table; records every pid it is asked about.
    struct Table {
        rows: HashMap<u32, P>,
        read: std::cell::RefCell<HashSet<u32>>,
    }

    impl Table {
        fn new(rows: impl IntoIterator<Item = (u32, P)>) -> Table {
            Table {
                rows: rows.into_iter().collect(),
                read: Default::default(),
            }
        }
        fn get(&self, pid: u32) -> io::Result<&P> {
            self.read.borrow_mut().insert(pid);
            self.rows
                .get(&pid)
                .ok_or_else(|| io::Error::from_raw_os_error(3)) // ESRCH
        }
        fn was_read(&self, pid: u32) -> bool {
            self.read.borrow().contains(&pid)
        }
    }

    impl ProcInfo for Table {
        fn uid(&self, pid: u32) -> io::Result<u32> {
            copy(&self.get(pid)?.uid)
        }
        fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
            Ok(self.get(pid)?.ppid)
        }
        fn exec_env(&self, pid: u32) -> io::Result<Option<ExecEnv>> {
            let r = self.get(pid)?;
            let handle = copy(&r.env)?;
            Ok((handle.is_some() || r.launch).then(|| ExecEnv {
                handle: handle.map(Box::from),
                pane: r.pane.map(Box::from),
                launch: r.launch,
            }))
        }
        fn start(&self, pid: u32) -> io::Result<u64> {
            copy(&self.get(pid)?.start)
        }
        fn session_leader(&self, pid: u32) -> io::Result<Option<u32>> {
            Ok(self.get(pid)?.sid)
        }
        fn image(&self, pid: u32) -> io::Result<Image> {
            let r = self.get(pid)?;
            if r.image_err {
                return eperm();
            }
            Ok(Image {
                basename: r.base.into(),
                path: r.path.map(Box::from),
            })
        }
        fn arg1(&self, pid: u32) -> io::Result<Option<Box<str>>> {
            copy(&self.get(pid)?.arg1).map(|v| v.map(Box::from))
        }
    }

    const HINT: OrcaHint<'static> = OrcaHint {
        install_dir: None,
        running: false,
        agent_ids: &[],
    };
    const ENV: &str = "term_ab";

    fn run(t: &Table, os: Plat, hint: &OrcaHint<'_>) -> PeerClass {
        let rules = Rules { procs: t, hint, os };
        rules.classify(100, ME).unwrap_or(PeerClass::Unknown)
    }

    fn linux(t: &Table) -> PeerClass {
        run(t, Plat::Linux, &HINT)
    }

    fn mac(t: &Table) -> PeerClass {
        run(t, Plat::Mac, &HINT)
    }

    /// Same verdict on Linux and macOS.
    fn unix(t: &Table) -> PeerClass {
        let v = linux(t);
        assert_eq!(mac(t), v, "macOS differs from Linux");
        v
    }

    fn h(v: &str) -> PaneRef {
        PaneRef::Env(parse_handle(v).unwrap())
    }

    /// Inside by holder `ENV`, no agent hint.
    fn inside() -> PeerClass {
        PeerClass::Inside {
            pane: h(ENV),
            agent: false,
        }
    }

    /// Inside by Orca image only, no readable holder.
    const UNSEEN: PeerClass = PeerClass::Inside {
        pane: PaneRef::Unseen,
        agent: false,
    };

    fn with_env(mut r: P) -> P {
        r.env = Ok(Some(ENV));
        r
    }

    /// Root `login`; its env is `EPERM`, so an env read on it would fail closed.
    fn login(ppid: u32) -> P {
        let mut r = p(0, ppid, "login");
        r.env = eperm();
        r
    }

    /// `pernix(100) -> zsh(101) -> login(102, uid 0) -> Terminal(103) -> launchd(1)`.
    fn mac_chain() -> Vec<(u32, P)> {
        let mut term = p(ME, 1, "Terminal");
        term.path = Some("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal");
        vec![
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, term),
        ]
    }

    #[test]
    fn env_on_grandparent_is_inside() {
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "bash")),
            (102, with_env(p(ME, 1, "zsh"))),
        ]);
        assert_eq!(unix(&t), inside());
    }

    #[test]
    fn orca_app_ancestor_is_inside() {
        let mut orca = p(ME, 1, "Orca");
        orca.path = Some("/Applications/Orca.app/Contents/MacOS/Orca");
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, orca),
        ]);
        assert_eq!(mac(&t), UNSEEN);
        assert_eq!(
            linux(&t),
            PeerClass::Outside,
            "Linux: install-dir rule only"
        );
    }

    #[test]
    fn mac_comm_rule_only_when_path_unreadable() {
        for (comm, want) in [
            ("Orca", UNSEEN),
            ("Orca Agents", UNSEEN),
            ("Orca Helper", PeerClass::Outside),
            ("orca", PeerClass::Outside),
        ] {
            let t = Table::new([(100, p(ME, 101, "pernix")), (101, p(ME, 1, comm))]);
            assert_eq!(mac(&t), want, "{comm}");
        }
        let mut other = p(ME, 1, "Orca");
        other.path = Some("/usr/local/bin/Orca");
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, other)]);
        assert_eq!(mac(&t), PeerClass::Outside, "a readable path decides");
    }

    #[test]
    fn linux_exe_under_install_dir_is_inside() {
        let mut orca = p(ME, 1, "orca");
        orca.path = Some("/opt/Orca/orca");
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, orca)]);
        let hint = OrcaHint {
            install_dir: Some(Path::new("/opt/Orca")),
            running: true,
            agent_ids: &[],
        };
        assert_eq!(run(&t, Plat::Linux, &hint), UNSEEN);
        let sibling = OrcaHint {
            install_dir: Some(Path::new("/opt/Orc")),
            running: true,
            agent_ids: &[],
        };
        assert_eq!(run(&t, Plat::Linux, &sibling), PeerClass::Outside);
    }

    #[test]
    fn mac_terminal_chain_through_root_login_is_outside() {
        let t = Table::new(mac_chain());
        assert_eq!(mac(&t), PeerClass::Outside);
        assert!(t.was_read(103), "the walk passes login to Terminal");
    }

    #[test]
    fn linux_terminal_chain_stops_at_login() {
        let t = Table::new(mac_chain());
        assert_eq!(linux(&t), PeerClass::Outside);
        assert!(!t.was_read(103), "Terminal is above the boundary");
    }

    /// `pernix -> zsh -> login (root) -> Orca Agents` (Orca's terminal host) `-> launchd`.
    #[test]
    fn mac_bare_orca_shell_through_root_login_is_inside() {
        let mut host = p(ME, 1, "Orca Agents");
        host.path = Some("/h/orca/daemon-host/Orca Agents.app/Contents/MacOS/Orca Agents");
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, host),
        ]);
        assert_eq!(mac(&t), UNSEEN);
        assert_eq!(linux(&t), PeerClass::Outside);
    }

    #[test]
    fn mac_terminal_chain_with_env_on_zsh_is_inside() {
        let mut rows = mac_chain();
        rows[1].1 = with_env(p(ME, 102, "zsh"));
        assert_eq!(unix(&Table::new(rows)), inside());
    }

    #[test]
    fn plain_shell_root_login_unreadable_is_human() {
        let mut above = p(ME, 1, "Terminal");
        above.uid = eperm();
        above.env = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, above),
        ]);
        assert_eq!(unix(&t), PeerClass::Outside);
    }

    #[test]
    fn orca_terminal_orca_env_stripped_is_refused() {
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "sh")),
            (102, with_env(p(ME, 103, "zsh"))),
            (103, p(ME, 1, "Orca Helper")),
        ]);
        assert!(matches!(unix(&t), PeerClass::Inside { .. }));
    }

    fn above_login_with_env() -> Table {
        Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, with_env(p(ME, 1, "zsh"))),
        ])
    }

    /// Linux.
    #[test]
    fn foreign_uid_boundary_ends_walk() {
        let t = above_login_with_env();
        assert_eq!(linux(&t), PeerClass::Outside);
        assert!(
            !t.was_read(103),
            "the process above the boundary is never read"
        );
    }

    #[test]
    fn mac_foreign_uid_is_skipped_and_not_env_read() {
        // `login`'s env is EPERM: reading it would give Unknown.
        assert_eq!(mac(&above_login_with_env()), inside());
    }

    #[test]
    fn linux_non_dumpable_same_uid_ancestor_is_unknown() {
        // Non-dumpable: `/proc/p/status` Uid is still `me`, `environ` is EPERM.
        let mut nd = p(ME, 102, "x");
        nd.env = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, nd),
            (102, p(ME, 1, "zsh")),
        ]);
        assert_eq!(linux(&t), PeerClass::Unknown);
    }

    #[test]
    fn unreadable_is_refused() {
        let mut peer = p(ME, 101, "pernix");
        peer.env = eperm();
        let t = Table::new([(100, peer), (101, p(ME, 1, "zsh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);

        let mut shell = p(ME, 102, "zsh");
        shell.env = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, shell),
            (102, p(ME, 1, "x")),
        ]);
        assert_eq!(unix(&t), PeerClass::Unknown);
    }

    #[test]
    fn unreadable_peer_record_is_unknown() {
        let mut peer = p(ME, 101, "pernix");
        peer.uid = eperm();
        assert_eq!(unix(&Table::new([(100, peer)])), PeerClass::Unknown);
        assert_eq!(unix(&Table::new([])), PeerClass::Unknown);
    }

    #[test]
    fn root_peer_is_unknown() {
        let t = Table::new([(100, p(0, 101, "pernix")), (101, p(ME, 1, "zsh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);
    }

    #[test]
    fn ancestor_gone_mid_walk_is_unknown() {
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, p(ME, 102, "zsh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);
    }

    #[test]
    fn ancestor_uid_eperm_is_boundary() {
        let mut odd = p(ME, 103, "x");
        odd.uid = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, odd),
            (103, with_env(p(ME, 1, "zsh"))),
        ]);
        assert_eq!(linux(&t), PeerClass::Outside);
        // design.md: macOS skips `p` and walks on, so the Orca ancestor above it still counts.
        assert_eq!(mac(&t), inside());
    }

    #[test]
    fn root_session_leader_is_skipped() {
        let mut peer = p(ME, 1, "pernix");
        peer.sid = Some(50);
        let t = Table::new([(100, peer), (50, with_env(p(0, 1, "login")))]);
        assert_eq!(unix(&t), PeerClass::Outside);
    }

    #[test]
    fn same_uid_session_leader_with_env_is_inside() {
        let mut peer = p(ME, 1, "pernix");
        peer.sid = Some(50);
        let t = Table::new([(100, peer), (50, with_env(p(ME, 1, "zsh")))]);
        assert_eq!(unix(&t), inside());

        let mut leader = p(ME, 1, "zsh");
        leader.env = eperm();
        let mut peer = p(ME, 1, "pernix");
        peer.sid = Some(50);
        assert_eq!(
            unix(&Table::new([(100, peer), (50, leader)])),
            PeerClass::Unknown
        );
    }

    #[test]
    fn hop_cap_ends_walk() {
        // A ppid cycle that never reaches pid 1.
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, p(ME, 100, "sh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);
        let deep = (100..100 + MAX_HOPS + 5).map(|i| (i, p(ME, i + 1, "sh")));
        assert_eq!(unix(&Table::new(deep)), PeerClass::Unknown);
    }

    #[test]
    fn malformed_holder_value_is_conflict() {
        let mut peer = p(ME, 1, "pernix");
        peer.env = Ok(Some("set-by-orca"));
        let t = Table::new([(100, peer)]);
        assert_eq!(
            unix(&t),
            PeerClass::Inside {
                pane: PaneRef::Conflict,
                agent: false
            }
        );
    }

    const H2: &str = "term_cd";

    fn held(mut r: P, v: &'static str) -> P {
        r.env = Ok(Some(v));
        r
    }

    fn launch(mut r: P) -> P {
        r.launch = true;
        r
    }

    /// `Orca Agents` terminal host, the span end on macOS.
    fn host(ppid: u32) -> P {
        let mut r = p(ME, ppid, "Orca Agents");
        r.path = Some("/h/orca/daemon-host/Orca Agents.app/Contents/MacOS/Orca Agents");
        r
    }

    /// `pernix(100) -> sh(101) -> mid(102) -> zsh(103) -> login(104, root) -> host(105)`.
    fn pane(peer: P, mid: P, shell: P) -> Table {
        Table::new([
            (100, peer),
            (101, p(ME, 102, "sh")),
            (102, mid),
            (103, shell),
            (104, login(105)),
            (105, host(1)),
        ])
    }

    fn agent(pane: PaneRef) -> PeerClass {
        PeerClass::Inside { pane, agent: true }
    }

    #[test]
    fn holders_agree_is_env_handle() {
        let t = pane(
            held(p(ME, 101, "pernix"), ENV),
            p(ME, 103, "make"),
            held(p(ME, 104, "zsh"), ENV),
        );
        assert_eq!(mac(&t), inside());
    }

    #[test]
    fn forged_lower_holder_is_conflict() {
        let t = pane(
            held(p(ME, 101, "pernix"), H2),
            p(ME, 103, "make"),
            held(p(ME, 104, "zsh"), ENV),
        );
        assert_eq!(
            mac(&t),
            PeerClass::Inside {
                pane: PaneRef::Conflict,
                agent: false
            }
        );
    }

    #[test]
    fn launch_marker_anywhere_in_span_is_agent() {
        let peer = || held(p(ME, 101, "pernix"), ENV);
        let mid = || p(ME, 103, "make");
        let shell = || held(p(ME, 104, "zsh"), ENV);
        for t in [
            pane(launch(peer()), mid(), shell()),
            pane(peer(), launch(mid()), shell()),
            pane(peer(), mid(), launch(shell())),
        ] {
            assert_eq!(mac(&t), agent(h(ENV)));
        }
    }

    #[test]
    fn agent_images_are_agent() {
        let ids = [InstalledAgent {
            id: "gemini".into(),
            name: None,
            is_default: false,
        }];
        let hint = OrcaHint {
            agent_ids: &ids,
            ..HINT
        };
        let node = |a: &'static str| {
            let mut r = p(ME, 103, "node");
            r.arg1 = Ok(Some(a));
            r
        };
        let mut native = p(ME, 103, "2.1.0");
        native.path = Some("/h/.local/share/claude/versions/2.1.0");
        for mid in [
            p(ME, 103, "claude"),
            p(ME, 103, "codex"),
            p(ME, 103, "opencode"),
            p(ME, 103, "agy"),
            p(ME, 103, "gemini"),
            node("/h/.npm/bin/claude"),
            node("/h/lib/node_modules/@anthropic-ai/claude-code/cli.js"),
            native,
        ] {
            let base = mid.base;
            let t = pane(held(p(ME, 101, "pernix"), ENV), mid, p(ME, 104, "zsh"));
            assert_eq!(run(&t, Plat::Mac, &hint), agent(h(ENV)), "{base}");
        }
        for (base, a) in [
            ("Claude", None),
            ("claude-x", None),
            ("node", Some("/h/app/server.js")),
            ("node", None),
            ("python3", Some("/h/bin/claude")),
        ] {
            let mut mid = p(ME, 103, base);
            mid.arg1 = Ok(a);
            let t = pane(held(p(ME, 101, "pernix"), ENV), mid, p(ME, 104, "zsh"));
            assert_eq!(run(&t, Plat::Mac, &hint), inside(), "{base} {a:?}");
        }
        let mut native = p(ME, 1, "2.1.0");
        native.path = Some("/h/.local/share/claude/versions/2.1.0");
        let t = Table::new([(100, held(p(ME, 101, "pernix"), ENV)), (101, native)]);
        assert_eq!(linux(&t), inside(), "versions path rule is macOS only");
    }

    #[test]
    fn hints_without_inside_stay_outside() {
        let t = Table::new([
            (100, launch(p(ME, 101, "pernix"))),
            (101, p(ME, 1, "claude")),
        ]);
        assert_eq!(unix(&t), PeerClass::Outside);
    }

    #[test]
    fn read_error_above_first_holder_is_agent_below_is_unknown() {
        let peer = || held(p(ME, 101, "pernix"), ENV);
        let shell = || held(p(ME, 104, "zsh"), ENV);
        let mut env_err = p(ME, 103, "make");
        env_err.env = eperm();
        let mut arg_err = p(ME, 103, "node");
        arg_err.arg1 = eperm();
        let mut img_err = p(ME, 103, "make");
        img_err.image_err = true;
        for mid in [env_err, arg_err, img_err] {
            assert_eq!(mac(&pane(peer(), mid, shell())), agent(h(ENV)));
        }

        // No readable holder below the error.
        let mut env_err = p(ME, 103, "make");
        env_err.env = eperm();
        let t = pane(p(ME, 101, "pernix"), env_err, shell());
        assert_eq!(mac(&t), PeerClass::Unknown);
        let mut arg_err = p(ME, 101, "node");
        arg_err.arg1 = eperm();
        arg_err.env = Ok(Some(ENV));
        let t = pane(arg_err, p(ME, 103, "make"), shell());
        assert_eq!(
            mac(&t),
            PeerClass::Unknown,
            "error on the first holder itself"
        );
    }

    #[test]
    fn hidden_shells_are_skipped() {
        let t = pane(
            held(p(ME, 101, "pernix"), ENV),
            p(ME, 103, "make"),
            p(ME, 104, "zsh"),
        );
        assert_eq!(mac(&t), inside());
    }

    #[test]
    fn all_hidden_with_host_image_is_unseen() {
        let t = pane(p(ME, 101, "pernix"), p(ME, 103, "make"), p(ME, 104, "zsh"));
        assert_eq!(mac(&t), UNSEEN);
    }

    #[test]
    fn forged_peer_under_readable_agent_is_conflict_and_agent() {
        let t = pane(
            held(p(ME, 101, "pernix"), H2),
            held(p(ME, 103, "claude"), ENV),
            p(ME, 104, "zsh"),
        );
        assert_eq!(mac(&t), agent(PaneRef::Conflict));
    }

    /// C1: an Orca image low in the chain does not end the walk; the agent above it counts.
    #[test]
    fn walk_passes_orca_host_image() {
        let t = Table::new([
            (100, held(p(ME, 101, "pernix"), ENV)),
            (101, host(102)),
            (102, launch(p(ME, 1, "claude"))),
        ]);
        assert_eq!(mac(&t), agent(h(ENV)));
        assert!(t.was_read(102), "above the host is read");

        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, host(102)),
            (102, p(ME, 1, "claude")),
        ]);
        assert_eq!(mac(&t), agent(PaneRef::Unseen));
    }

    /// C1: a peer copied into a fake bundle (`/tmp/x/Orca.app/pernix`, not under `/Applications`
    /// or the install dir) with a forged plain handle, under an Orca-launched `claude`, is never
    /// a plain `Inside`. Same with a fake `p_comm` `Orca` and no readable path.
    #[test]
    fn fake_bundle_peer_with_agent_above_is_agent() {
        let mut bundle = held(p(ME, 101, "pernix"), H2);
        bundle.path = Some("/tmp/x/Orca.app/pernix");
        let comm = held(p(ME, 101, "Orca"), H2);
        for peer in [bundle, comm] {
            let t = Table::new([
                (100, peer),
                (101, p(ME, 102, "zsh")),
                (102, launch(held(p(ME, 103, "claude"), ENV))),
                (103, p(ME, 104, "zsh")),
                (104, login(105)),
                (105, host(1)),
            ]);
            assert_eq!(mac(&t), agent(PaneRef::Conflict));
            assert!(t.was_read(102), "the walk reaches claude");
        }
    }

    #[test]
    fn hop_cap_above_holder_is_agent() {
        let t = Table::new([
            (100, held(p(ME, 101, "pernix"), ENV)),
            (101, p(ME, 102, "sh")),
            (102, p(ME, 101, "sh")),
        ]);
        assert_eq!(unix(&t), agent(h(ENV)));
    }

    const WIN: PeerClass = PeerClass::Inside {
        pane: PaneRef::Conflict,
        agent: false,
    };

    const PANE: &str = "pane_ab";
    const OTHER: &str = "term_cd";

    /// Agent image `image` under `parent`: handle `h`, pane `PANE`, start `start`.
    fn agent_at(parent: u32, image: &'static str, h: &'static str, start: u64) -> P {
        let mut r = p(ME, parent, image);
        r.env = Ok(Some(h));
        r.pane = Some(PANE);
        r.start = Ok(start);
        r
    }

    fn found(pid: u32, start: u64, h: &str) -> Option<AgentProc> {
        Some(AgentProc {
            pid,
            start,
            handle: parse_handle(h).unwrap(),
            pane: Some(PANE.into()),
        })
    }

    #[test]
    fn agent_process_table() {
        let root = || p(ME, 1, "zsh");
        let mut peer_other = p(ME, 101, "pernix");
        peer_other.env = Ok(Some(OTHER));
        let mut read_error = p(ME, 103, "opencode");
        read_error.env = eperm();
        let cases = vec![
            (
                "nested claude -> opencode: outer pid",
                vec![
                    (100, p(ME, 101, "pernix")),
                    (101, agent_at(102, "opencode", ENV, 11)),
                    (102, agent_at(103, "claude", ENV, 22)),
                    (103, root()),
                ],
                found(102, 22, ENV),
            ),
            (
                "overridden peer handle: agent's handle",
                vec![
                    (100, peer_other),
                    (101, agent_at(102, "claude", ENV, 11)),
                    (102, root()),
                ],
                found(101, 11, ENV),
            ),
            (
                "agent with another handle above is skipped",
                vec![
                    (100, p(ME, 101, "pernix")),
                    (101, agent_at(102, "claude", ENV, 11)),
                    (102, agent_at(103, "opencode", OTHER, 22)),
                    (103, root()),
                ],
                found(101, 11, ENV),
            ),
            (
                "hidden env of nearest agent",
                vec![
                    (100, p(ME, 101, "pernix")),
                    (101, p(ME, 102, "claude")),
                    (102, agent_at(103, "claude", ENV, 22)),
                    (103, root()),
                ],
                None,
            ),
            (
                "read error above nearest agent",
                vec![
                    (100, p(ME, 101, "pernix")),
                    (101, agent_at(102, "claude", ENV, 11)),
                    (102, read_error),
                    (103, root()),
                ],
                None,
            ),
            (
                "no agent",
                vec![(100, p(ME, 101, "pernix")), (101, root())],
                None,
            ),
        ];
        for (name, rows, want) in cases {
            let t = Table::new(rows);
            for (os, label) in [(Plat::Linux, "linux"), (Plat::Mac, "mac")] {
                let rules = Rules {
                    procs: &t,
                    hint: &HINT,
                    os,
                };
                assert_eq!(rules.agent(100, ME), want.clone(), "{name} ({label})");
            }
        }
    }

    #[test]
    fn windows_inside_is_conflict_never_agent() {
        let t = Table::new([
            (100, launch(held(p(ME, 101, "pernix.exe"), ENV))),
            (101, p(ME, 102, "claude")),
            (102, p(ME, 0, "Orca.exe")),
        ]);
        assert_eq!(win(&t, None, true), WIN);
    }

    fn win(t: &Table, install_dir: Option<&Path>, running: bool) -> PeerClass {
        run(
            t,
            Plat::Windows,
            &OrcaHint {
                install_dir,
                running,
                agent_ids: &[],
            },
        )
    }

    #[test]
    fn windows_orca_exe_above_foreign_owner_is_inside() {
        let mut svc = p(0, 102, "conhost.exe");
        svc.uid = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix.exe")),
            (101, svc),
            (102, p(ME, 0, "ORCA.EXE")),
        ]);
        assert_eq!(win(&t, None, true), WIN);
    }

    #[test]
    fn windows_path_under_install_dir_is_inside() {
        let mut host = p(ME, 0, "pty-host.exe");
        host.path = Some(r"C:\Users\u\AppData\Local\Programs\orca\pty-host.exe");
        let t = Table::new([(100, p(ME, 101, "pernix.exe")), (101, host)]);
        let dir = Path::new(r"C:\Users\u\AppData\Local\Programs\Orca");
        assert_eq!(win(&t, Some(dir), true), WIN);
    }

    #[test]
    fn windows_no_install_dir_orca_running_is_unknown() {
        let t = Table::new([(100, p(ME, 101, "pernix.exe")), (101, p(ME, 0, "cmd.exe"))]);
        assert_eq!(win(&t, None, true), PeerClass::Unknown);
    }

    #[test]
    fn windows_no_install_dir_orca_not_running_is_outside() {
        let t = Table::new([(100, p(ME, 101, "pernix.exe")), (101, p(ME, 0, "cmd.exe"))]);
        assert_eq!(win(&t, None, false), PeerClass::Outside);
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let d = std::env::temp_dir().join(format!("pernix-peer-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            Scratch(d)
        }
        fn file(&self, rel: &str) -> PathBuf {
            let f = self.0.join(rel);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(&f, b"").unwrap();
            f
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn install_dir_flag_wins() {
        let s = Scratch::new("flag");
        let cli = s.file(&format!("app/resources/bin/{ORCA_CLI}"));
        s.file(&format!("app/{ORCA_APP}"));
        let flag = Path::new("/flag/dir");
        assert_eq!(
            install_dir(Some(flag), Some(&cli), None, &[]).as_deref(),
            Some(flag)
        );
    }

    #[test]
    fn install_dir_walks_up_from_cli() {
        let s = Scratch::new("cli");
        let cli = s.file(&format!("app/resources/bin/{ORCA_CLI}"));
        s.file(&format!("app/{ORCA_APP}"));
        let want = s.0.join("app");
        assert_eq!(install_dir(None, Some(&cli), None, &[]), Some(want.clone()));
        let path =
            std::env::join_paths([s.0.join("empty"), s.0.join("app/resources/bin")]).unwrap();
        assert_eq!(install_dir(None, None, Some(&path), &[]), Some(want));
    }

    #[test]
    fn install_dir_known_paths_need_the_executable() {
        let s = Scratch::new("known");
        let empty = s.0.join("empty");
        s.file(&format!("good/{ORCA_APP}"));
        let good = s.0.join("good");
        let known = [empty.clone(), good.clone()];
        assert_eq!(install_dir(None, None, None, &known), Some(good));
        assert_eq!(install_dir(None, None, None, &[empty]), None);
        // CLI found but no app above it: falls through to known paths.
        let cli = s.file(&format!("lone/bin/{ORCA_CLI}"));
        assert_eq!(
            install_dir(None, Some(&cli), None, &known[1..]),
            Some(s.0.join("good"))
        );
    }

    #[test]
    fn known_dirs_per_os() {
        let dirs = known_dirs(|_| Some("/h".into()));
        assert_eq!(dirs.len(), 2);
    }

    /// A hidden environment or an unreadable ancestor hides only itself: the holders above count.
    #[cfg(unix)]
    #[test]
    fn handles_pass_hidden_and_unreadable_processes() {
        let held = |ppid, base, env| P {
            env: Ok(env),
            ..p(ME, ppid, base)
        };
        let t = Table::new([
            (
                100,
                P {
                    sid: Some(200),
                    ..p(ME, 101, "pernix")
                },
            ),
            (
                101,
                P {
                    env: eperm(),
                    ..p(ME, 102, "zsh")
                },
            ),
            (102, held(103, "sh", Some("term_b2"))),
            (103, held(1, "claude", Some("term_a1"))),
            (200, held(1, "zsh", Some("term_c3"))),
        ]);
        let hint = OrcaHint {
            install_dir: None,
            running: true,
            agent_ids: &[],
        };
        let seen = handles(100, ME, &t, &hint);
        let got: Vec<&str> = seen.handles.iter().map(Handle::as_str).collect();
        assert_eq!(got, ["term_b2", "term_a1", "term_c3"]);
        assert_eq!(seen.pids, [100, 101, 102, 103, 200]);
        assert_eq!(handles(100, ME + 1, &t, &hint), Seen::default());
    }
}
