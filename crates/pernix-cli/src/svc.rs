//! `pernix daemon install|uninstall|start|stop|restart|status`: local orchestration over
//! `pernix-svc` (design "`pernix-cli`"). The daemon is reached only for `/healthz` and
//! `POST /api/daemon/stop`, one connection each, never to start it (Q3).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::wire::Health;
use pernix_svc::purge::{self, Uninstall};
use pernix_svc::swap::{self, Failed};
use pernix_svc::{
    Base, Bounds, Daemon as SvcDaemon, Def, Faults, Identity, InstallLock, Kind, LockError,
    Manager, OpError, Os, Record, StopErr, Stopped, Target, paths, record,
};
use serde::Serialize;

use crate::Env;
use crate::build::{Plan, Route, Step, agent, claim};
use crate::cli::{Daemon, Global};
use crate::conn::{self, Conn, PROTOCOL};
use crate::exit::Local;
use crate::forms;
use crate::http::{self, Body, Headers, Method};
use crate::out::Shape;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Bound of each daemon round trip (healthz, stop request).
const IO: Duration = Duration::from_secs(2);
/// R11.3: wait for a busy install lock up to the R4.3 identity bound.
const MISMATCH_LOCK_WAIT: Duration = Duration::from_secs(15);

pub fn run(d: &Daemon, global: &Global, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let ctx = match Ctx::new(global, env) {
        Ok(c) => c,
        // No data dir: the P6 read prints its own line.
        Err(_) if matches!(d, Daemon::Status) => return health_only(global, env, out, err),
        Err(line) => return fail(err, Local::Usage, &line),
    };
    let r = match d {
        Daemon::Status => return status(&ctx, global, out, err),
        Daemon::Install {
            from,
            respect_uninstall,
        } => install(&ctx, from.as_deref(), *respect_uninstall),
        Daemon::Uninstall { purge } => uninstall(&ctx, *purge),
        Daemon::Start => op(&ctx, Verb::Start),
        Daemon::Stop => op(&ctx, Verb::Stop),
        Daemon::Restart => op(&ctx, Verb::Restart),
    };
    match r {
        Ok(rep) => print(out, err, global.json, &rep),
        Err((code, line)) => fail(err, code, &line),
    }
}

fn fail(err: &mut dyn Write, code: Local, line: &str) -> u8 {
    let _ = writeln!(err, "{line}");
    code.code()
}

type Res = Result<SvcReport, (Local, String)>;

fn local(e: impl std::fmt::Display) -> (Local, String) {
    (Local::Local, e.to_string())
}

/// `Bounds::FAST` only in fake builds that ask for it; product builds always wait `DEFAULT`.
fn bounds(env: &Env) -> Bounds {
    if cfg!(feature = "fake") && env.pernix_test_svc_fast.is_some() {
        Bounds::FAST
    } else {
        Bounds::DEFAULT
    }
}

/// What every verb reads: data dir, path table, fake manager dir.
struct Ctx<'e> {
    env: &'e Env,
    data: PathBuf,
    /// `--data-dir` when it is not the default (it then enters the definition, R2.2).
    custom: Option<PathBuf>,
    base: Base<'e>,
    fake: Option<&'e Path>,
}

impl<'e> Ctx<'e> {
    fn new(global: &Global, env: &'e Env) -> Result<Ctx<'e>, String> {
        let base = env.base();
        let default = paths::data_dir(&base);
        let flag = match &global.data_dir {
            Some(d) => Some(std::path::absolute(d).map_err(|e| format!("--data-dir: {e}"))?),
            None => None,
        };
        let data = flag
            .clone()
            .or_else(|| default.clone())
            .ok_or("no data dir: set HOME or pass --data-dir")?;
        Ok(Ctx {
            env,
            custom: flag.filter(|d| Some(d) != default.as_ref()),
            data,
            base,
            fake: env.pernix_svc_fake.as_deref().map(Path::new),
        })
    }

    fn os(&self) -> Os {
        self.base.os
    }

    fn def(&self, kind: Kind, data_dir: Option<&Path>) -> Result<Def, (Local, String)> {
        paths::definition(&self.base, kind, data_dir).ok_or_else(|| {
            (
                Local::Usage,
                "no HOME (USERPROFILE): cannot place the service".into(),
            )
        })
    }

    fn manager(&self, kind: Kind) -> Result<Box<dyn Manager>, (Local, String)> {
        pernix_svc::select(kind, self.fake).map_err(local)
    }

    fn daemon(&self) -> CliDaemon<'_> {
        CliDaemon::new(&self.data, self.env, self.fake)
    }
}

/// `pernix_svc::Daemon` over the CLI listener of one data dir.
pub(crate) struct CliDaemon<'a> {
    data: &'a Path,
    terminal: Option<Box<str>>,
    agent: Option<Box<str>>,
    /// `ignore-stop-route` line of `<fake>/faults` (fake manager only): the request is not sent.
    ignore_stop: bool,
}

/// `/healthz` as status prints it.
struct Healthz {
    id: Identity,
    ui: String,
}

impl<'a> CliDaemon<'a> {
    fn new(data: &'a Path, env: &Env, fake: Option<&Path>) -> CliDaemon<'a> {
        let ignore_stop = fake.is_some_and(|f| {
            std::fs::read_to_string(f.join("faults"))
                .is_ok_and(|t| t.lines().any(|l| l.trim() == "ignore-stop-route"))
        });
        CliDaemon {
            data,
            terminal: claim(env),
            agent: agent(env),
            ignore_stop,
        }
    }

    fn connect(&self) -> io::Result<Conn> {
        let c = conn::connect(&conn::listener(self.data)?, IO)?;
        c.set_read_timeout(Some(IO))?;
        Ok(c)
    }

    fn healthz(&self) -> Option<Healthz> {
        let mut c = self.connect().ok()?;
        let h = Headers::default();
        let head = http::request(&mut c, Method::Get, "/healthz", &h, Body::Empty).ok()?;
        if head.status != 200 {
            return None;
        }
        let body = http::read_body(&mut c, &head).ok()?;
        let v: Health<'_> = serde_json::from_slice(&body).ok()?;
        Some(Healthz {
            id: Identity {
                app: v.app.to_owned(),
                version: v.version.to_owned(),
                protocol: v.protocol,
                pid: v.pid,
                boot: v.boot,
            },
            ui: crate::out::name(&v.ui),
        })
    }
}

impl SvcDaemon for CliDaemon<'_> {
    fn identity(&self) -> Option<Identity> {
        self.healthz().map(|h| h.id)
    }

    fn request_stop(&self) -> Result<(), StopErr> {
        if self.ignore_stop {
            return Ok(());
        }
        let e = |s: String| StopErr(s);
        let token = conn::token(self.data).map_err(|x| e(format!("cli.token: {x}")))?;
        let mut c = self.connect().map_err(|x| e(x.to_string()))?;
        let h = Headers {
            token: &token,
            terminal: self.terminal.as_deref(),
            agent: self.agent.as_deref(),
            key: None,
        };
        let (method, path) = forms::DAEMON_STOP;
        let head = http::request(&mut c, http_method(method), path, &h, Body::Empty)
            .map_err(|x| e(format!("{x:?}")))?;
        if head.status == 204 {
            Ok(())
        } else {
            let detail = http::read_body(&mut c, &head)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            Err(e(format!("HTTP {} {detail}", head.status)))
        }
    }

    fn gone(&self) -> bool {
        // A lock probe error counts as held: never report gone on doubt.
        self.identity().is_none() && pernix_svc::lock::instance_held(self.data).is_ok_and(|h| !h)
    }
}

fn http_method(m: &str) -> Method {
    if m == "POST" {
        Method::Post
    } else {
        Method::Get
    }
}

/// R11.2 / R11.3: protocol mismatch. A record of this CLI's version means the service binary is
/// new and the running daemon old: restart once under the install lock, then the caller reruns.
/// Otherwise exit 4 naming both versions.
pub(crate) fn mismatch(
    data: &Path,
    env: &Env,
    err: &mut dyn Write,
    restarted: bool,
) -> Result<(), u8> {
    let fake = env.pernix_svc_fake.as_deref().map(Path::new);
    let daemon = CliDaemon::new(data, env, fake);
    let theirs = daemon.healthz();
    let rec = record::read(data);
    if !restarted && let Some(rec) = rec.filter(|r| r.version == VERSION) {
        return restart_for_mismatch(data, env, &rec, &daemon)
            .map_err(|(code, line)| fail(err, code, &line));
    }
    let (v, p) = theirs.map_or_else(
        || ("?".to_owned(), "?".to_owned()),
        |h| (h.id.version, h.id.protocol.to_string()),
    );
    Err(fail(
        err,
        Local::Protocol,
        &format!(
            "pernixd {v} speaks protocol {p}, pernix {VERSION} speaks {PROTOCOL}; run: pernix daemon install"
        ),
    ))
}

fn restart_for_mismatch(
    data: &Path,
    env: &Env,
    rec: &Record,
    daemon: &CliDaemon<'_>,
) -> Result<(), (Local, String)> {
    let command = "pernix (protocol mismatch restart)";
    // shortcut: the lock is released before `restart` takes it again (it cannot be handed over);
    // another installer may win that gap, and `restart` then exits 75 as a busy lock would.
    drop(InstallLock::wait(data, command, MISMATCH_LOCK_WAIT).map_err(lock_err)?);
    let base = env.base();
    let def = paths::definition(&base, rec.manager, rec.data_dir.as_deref())
        .ok_or_else(|| local("no HOME (USERPROFILE): cannot place the service"))?;
    let fake = env.pernix_svc_fake.as_deref().map(Path::new);
    let mut mgr = pernix_svc::select(rec.manager, fake).map_err(local)?;
    let t = Target {
        data,
        def: &def,
        command,
        bounds: bounds(env),
    };
    pernix_svc::stop::restart(&t, &mut *mgr, daemon).map_err(op_err)?;
    Ok(())
}

fn lock_err(e: LockError) -> (Local, String) {
    match e {
        LockError::Busy(b) => (Local::Locked, b.to_string()),
        LockError::Io(e) => local(e),
    }
}

fn op_err(e: OpError) -> (Local, String) {
    match e {
        OpError::Busy(b) => (Local::Locked, b.to_string()),
        e => local(e),
    }
}

/// `--json` document of install, uninstall, start, stop, restart.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SvcReport {
    verb: &'static str,
    /// R4.5 no-op, or nothing to uninstall.
    unchanged: bool,
    /// R11.4: `--respect-uninstall` found the uninstall marker.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    skipped: bool,
    /// The human lines, in order.
    lines: Vec<String>,
    daemon: Option<DaemonOut>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DaemonOut {
    version: String,
    pid: u32,
    boot: String,
}

impl From<&Identity> for DaemonOut {
    fn from(i: &Identity) -> Self {
        DaemonOut {
            version: i.version.clone(),
            pid: i.pid,
            boot: format!("{:016x}", i.boot),
        }
    }
}

fn print(out: &mut dyn Write, err: &mut dyn Write, json: bool, rep: &SvcReport) -> u8 {
    let r = if json {
        serde_json::to_writer(&mut *out, rep)
            .map_err(io::Error::other)
            .and_then(|()| writeln!(out))
    } else {
        rep.lines.iter().try_for_each(|l| writeln!(out, "{l}"))
    };
    match r {
        Ok(()) => 0,
        Err(e) => fail(err, Local::Local, &format!("stdout: {e}")),
    }
}

fn running(id: &Identity) -> String {
    format!("daemon: running pid {} boot {:016x}", id.pid, id.boot)
}

fn install(ctx: &Ctx<'_>, from: Option<&Path>, respect_uninstall: bool) -> Res {
    let from = match from {
        Some(f) => f.to_path_buf(),
        None => std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf))
            .ok_or_else(|| {
                (
                    Local::Usage,
                    "cannot find the pernix executable; pass --from".into(),
                )
            })?,
    };
    let bin = paths::bin_dir(&ctx.base).ok_or_else(|| {
        (
            Local::Usage,
            "no HOME (USERPROFILE): cannot place binaries".to_owned(),
        )
    })?;
    let kind = ctx.os().default_kind();
    // `NotLive` / `FakeInLiveBuild` as its own line, before anything is validated or changed.
    ctx.manager(kind)?;
    let daemon = ctx.daemon();
    let faults = Faults::read(ctx.fake);
    let prev = record::read(&ctx.data);
    let attempt = |kind: Kind| -> Result<(swap::Report, Def), Failed> {
        let def = ctx
            .def(kind, ctx.custom.as_deref())
            .map_err(|(_, l)| Failed::Usage(l))?;
        let mut mgr = ctx.manager(kind).map_err(|(_, l)| step_fail(l))?;
        let path_env = pernix_svc::capture::path_env(
            ctx.env.path.as_deref().unwrap_or_default(),
            ctx.os(),
            Path::is_file,
        );
        let user = match (&ctx.env.userdomain, &ctx.env.username) {
            (Some(d), Some(u)) => Some(format!("{}\\{}", d.to_string_lossy(), u.to_string_lossy())),
            _ => None,
        };
        let spec = pernix_svc::Spec::of(&def, path_env.as_deref(), user.as_deref());
        let run_value = (kind == Kind::RunKey).then(|| pernix_svc::render::run_value(&spec));
        let bytes = pernix_svc::render::bytes(&spec)
            .unwrap_or_else(|| run_value.clone().unwrap_or_default().into_bytes());
        let plan = swap::Plan {
            from: &from,
            bin: &bin,
            data: &ctx.data,
            os: ctx.os(),
            def: &def,
            bytes: &bytes,
            run_value: run_value.as_deref(),
            version: VERSION,
            protocol: PROTOCOL,
            command: "pernix daemon install",
            bounds: bounds(ctx.env),
            probe: pernix_svc::version::probe,
            respect_uninstall,
        };
        swap::install(&plan, &mut *mgr, &daemon, &faults).map(|r| (r, def))
    };
    let mut fallback = None;
    let result = match attempt(kind) {
        // R2.5: Task Scheduler refused the registration; the HKCU `Run` value takes over.
        Err(Failed::Step {
            step: swap::Step::Register,
            reason,
            rollback: Ok(_),
            ..
        }) if kind == Kind::TaskScheduler => {
            fallback = Some(reason);
            attempt(Kind::RunKey)
        }
        r => r,
    };
    let (rep, def) = result.map_err(|f| match f {
        Failed::Usage(m) => (Local::Usage, m),
        Failed::Busy(b) => (Local::Locked, b.to_string()),
        f @ Failed::Step { .. } => local(f),
    })?;
    if rep.skipped {
        return Ok(SvcReport {
            verb: "install",
            unchanged: false,
            skipped: true,
            lines: vec!["skipped: uninstalled by the user".to_owned()],
            daemon: None,
        });
    }
    // Windows only: a Run key fallback before (or now) leaves the other manager's registration,
    // which would restart a stopped daemon at login (Q2) or outlive uninstall (R5).
    let mut warnings = rep.warnings.clone();
    if let Some(old) = prev.filter(|r| r.manager != def.kind) {
        match ctx
            .def(old.manager, old.data_dir.as_deref())
            .and_then(|d| Ok((ctx.manager(old.manager)?, d)))
        {
            Ok((mut m, d)) => warnings.extend(swap::retire(&d, &mut *m)),
            Err((_, line)) => warnings.push(line),
        }
    }
    let mut lines = Vec::new();
    if rep.unchanged {
        lines.push("unchanged".to_owned());
    } else {
        lines.push(match &rep.previous {
            Some(p) if !rep.fresh => format!(
                "binaries: replaced {p} with {VERSION} in {}",
                bin.path().display()
            ),
            _ => format!("binaries: installed {VERSION} to {}", bin.path().display()),
        });
        lines.push(match (&def.file, rep.definition) {
            (Some(f), true) => format!("definition: written {}", f.display()),
            (Some(_), false) => "definition: unchanged".to_owned(),
            (None, _) => format!("definition: run value {}", def.name),
        });
        lines.push(match &fallback {
            Some(why) => {
                format!("registration: run-key (Task Scheduler refused: {why}); no crash restart")
            }
            None => format!("registration: {} loaded, enabled", def.kind.as_str()),
        });
    }
    lines.push(running(&rep.identity));
    lines.extend(warnings.iter().map(|w| format!("warning: {w}")));
    lines.push("open the board: pernix open".to_owned());
    Ok(SvcReport {
        verb: "install",
        unchanged: rep.unchanged,
        skipped: false,
        lines,
        daemon: Some((&rep.identity).into()),
    })
}

fn step_fail(reason: String) -> Failed {
    Failed::Step {
        step: swap::Step::Validate,
        reason,
        rollback: Ok(None),
        by_hand: false,
    }
}

/// Manager and definition of the install record; the OS default when none.
fn recorded(ctx: &Ctx<'_>, rec: Option<&Record>) -> Result<(Kind, Def), (Local, String)> {
    let kind = rec.map_or_else(|| ctx.os().default_kind(), |r| r.manager);
    let dd = rec.map_or(ctx.custom.as_deref(), |r| r.data_dir.as_deref());
    Ok((kind, ctx.def(kind, dd)?))
}

fn uninstall(ctx: &Ctx<'_>, purge: bool) -> Res {
    // C2 checks run before anything else, for plain uninstall too. A default data dir with no
    // pernix marker: plain uninstall skips only the data dir step and prints the refusal.
    let (resolved, skipped) = match purge::resolve(&ctx.data, &ctx.base, pernix_svc::owner::euid())
    {
        Ok(r) => (r, None),
        Err(e) => match e.skip_data().filter(|_| !purge && ctx.custom.is_none()) {
            Some(r) => (r, Some(e.to_string())),
            None => return Err(local(e)),
        },
    };
    let rec = record::read(&ctx.data);
    let (kind, def) = recorded(ctx, rec.as_ref())?;
    let bin = paths::bin_dir(&ctx.base).ok_or_else(|| {
        (
            Local::Usage,
            "no HOME (USERPROFILE): cannot find binaries".to_owned(),
        )
    })?;
    let mut mgr = ctx.manager(kind)?;
    let systemroot = ctx.env.systemroot.as_deref().map(Path::new);
    let u = Uninstall {
        resolved: &resolved,
        def: &def,
        bin: &bin,
        os: ctx.os(),
        purge,
        command: "pernix daemon uninstall",
        bounds: bounds(ctx.env),
        systemroot,
    };
    let rep = purge::uninstall(&u, &mut *mgr, &ctx.daemon()).map_err(op_err)?;
    let mut lines = Vec::new();
    if rep.nothing() {
        lines.push("nothing to uninstall".to_owned());
    } else {
        if let Some(s) = rep.stopped.filter(|s| *s != Stopped::NotRunning) {
            lines.push(stopped_line(s, ""));
        }
        if rep.unregistered {
            lines.push(format!("unregistered {} {}", kind.as_str(), def.name));
        }
        lines.extend(
            rep.removed
                .iter()
                .map(|p| format!("removed {}", p.display())),
        );
    }
    lines.extend(rep.notes.iter().cloned());
    lines.extend(skipped);
    if let Some(m) = &rep.marker {
        let data = ctx.data.display();
        let win = ctx.os() == Os::Windows;
        // R3: with unknown entries kept, a whole-dir delete would remove what purge refused to.
        let undo = match (rep.kept.is_empty(), win) {
            (true, false) => format!("to remove it run rm -rf {data}"),
            (true, true) => format!("to remove it run Remove-Item -Recurse -Force \"{data}\""),
            (false, false) => {
                format!("to remove them run rm -f {data}/install.lock {data}/uninstalled")
            }
            (false, true) => format!(
                "to remove them run Remove-Item -Force \"{data}\\install.lock\", \
                 \"{data}\\uninstalled\""
            ),
        };
        lines.push(if rep.purge_kept_marker {
            format!(
                "data: kept {data} with install.lock and uninstalled (the uninstall marker stops \
                 the plugin reinstalling); {undo}, or reinstall with pernix daemon install"
            )
        } else {
            format!(
                "marker: wrote {} (the plugin will not reinstall; run pernix daemon install to undo)",
                m.display()
            )
        });
    }
    Ok(SvcReport {
        verb: "uninstall",
        unchanged: rep.nothing(),
        skipped: false,
        lines,
        daemon: None,
    })
}

fn stopped_line(s: Stopped, how: &str) -> String {
    match s {
        Stopped::NotRunning => format!("stopped{how}; it was not running"),
        Stopped::Graceful => format!("stopped{how}"),
        Stopped::Manager => format!("stopped{how} by the service manager"),
        Stopped::Killed(pid) => format!("stopped{how}: killed pid {pid}"),
    }
}

#[derive(Clone, Copy)]
enum Verb {
    Start,
    Stop,
    Restart,
}

/// R6: start, stop, restart through the manager of the install record.
fn op(ctx: &Ctx<'_>, verb: Verb) -> Res {
    let Some(rec) = record::read(&ctx.data) else {
        return Err(local(OpError::NotInstalled));
    };
    let (kind, def) = recorded(ctx, Some(&rec))?;
    let mut mgr = ctx.manager(kind)?;
    let daemon = ctx.daemon();
    let (name, command) = match verb {
        Verb::Start => ("start", "pernix daemon start"),
        Verb::Stop => ("stop", "pernix daemon stop"),
        Verb::Restart => ("restart", "pernix daemon restart"),
    };
    let t = Target {
        data: &ctx.data,
        def: &def,
        command,
        bounds: bounds(ctx.env),
    };
    let (stopped, id) = match verb {
        Verb::Stop => (
            Some(pernix_svc::stop::stop(&t, &mut *mgr, &daemon).map_err(op_err)?),
            None,
        ),
        Verb::Start => (
            None,
            Some(pernix_svc::stop::start(&t, &mut *mgr, &daemon).map_err(op_err)?),
        ),
        Verb::Restart => {
            let (s, id) = pernix_svc::stop::restart(&t, &mut *mgr, &daemon).map_err(op_err)?;
            (Some(s), Some(id))
        }
    };
    // R6: stop and restart disable first; uninstall stops without disable.
    let mut lines: Vec<String> = stopped
        .map(|s| stopped_line(s, " (disabled)"))
        .into_iter()
        .collect();
    lines.extend(id.as_ref().map(running));
    Ok(SvcReport {
        verb: name,
        unchanged: false,
        skipped: false,
        lines,
        daemon: id.as_ref().map(Into::into),
    })
}

/// `--json` document of `daemon status` (R7.1).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SvcStatus {
    /// `None` when unreachable.
    health: Option<HealthOut>,
    /// `None` when not installed.
    service: Option<ServiceOut>,
    /// `None` without HOME (USERPROFILE) and no install record.
    bin_dir: Option<PathBuf>,
    installed_version: Option<String>,
    cli_version: &'static str,
    data_dir: PathBuf,
    log_file: PathBuf,
    socket: PathBuf,
    /// `*.old` left by an interrupted install.
    interrupted: bool,
    /// Next command when the daemon is down.
    next: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthOut {
    app: String,
    version: String,
    protocol: u32,
    pid: u32,
    boot: String,
    ui: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceOut {
    manager: Kind,
    name: String,
    enabled: bool,
    crash_restart: bool,
    /// From the one manager query; `None` when it failed (`error`).
    loaded: Option<bool>,
    running: Option<u32>,
    error: Option<String>,
    definition: String,
    /// The definition file is on disk (`None` for the `Run` key).
    definition_present: Option<bool>,
}

/// R7: one healthz, one manager query (none without an install record).
fn status(ctx: &Ctx<'_>, global: &Global, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let rec = record::read(&ctx.data);
    let health = ctx.daemon().healthz();
    let service = rec.as_ref().map(|rec| {
        let (loaded, running, error) = match recorded(ctx, Some(rec))
            .and_then(|(kind, def)| Ok((ctx.manager(kind)?, def)))
            .and_then(|(mut m, def)| m.query(&def).map_err(local))
        {
            Ok(s) => (Some(s.loaded), s.running, None),
            Err((_, e)) => (None, None, Some(e)),
        };
        let def_file = (rec.manager != Kind::RunKey).then(|| PathBuf::from(&rec.definition));
        ServiceOut {
            manager: rec.manager,
            name: rec.name.clone(),
            enabled: rec.enabled,
            crash_restart: rec.manager != Kind::RunKey,
            loaded,
            running,
            error,
            definition: rec.definition.clone(),
            definition_present: def_file.as_ref().map(|f| f.is_file()),
        }
    });
    let bin_dir = rec.as_ref().map_or_else(
        || paths::bin_dir(&ctx.base).map(|b| b.path().to_owned()),
        |r| Some(r.bin_dir.clone()),
    );
    let exe = if ctx.os() == Os::Windows {
        "pernixd.exe"
    } else {
        "pernixd"
    };
    let interrupted = bin_dir
        .as_ref()
        .is_some_and(|b| b.join(format!("{exe}.old")).exists());
    let next = health.is_none().then_some(if rec.is_some() {
        "pernix daemon start"
    } else {
        "pernix daemon install"
    });
    let s = SvcStatus {
        health: health.as_ref().map(|h| HealthOut {
            app: h.id.app.clone(),
            version: h.id.version.clone(),
            protocol: h.id.protocol,
            pid: h.id.pid,
            boot: format!("{:016x}", h.id.boot),
            ui: h.ui.clone(),
        }),
        service,
        bin_dir,
        installed_version: rec.map(|r| r.version),
        cli_version: VERSION,
        data_dir: ctx.data.clone(),
        log_file: paths::log_file(&ctx.data),
        socket: paths::cli_socket(&ctx.data),
        interrupted,
        next,
    };
    let r = if global.json {
        serde_json::to_writer(&mut *out, &s)
            .map_err(io::Error::other)
            .and_then(|()| writeln!(out))
    } else {
        status_lines(out, &s)
    };
    if let Err(e) = r {
        return fail(err, Local::Local, &format!("stdout: {e}"));
    }
    if s.health.is_some() {
        0
    } else {
        Local::Unreachable.code()
    }
}

fn status_lines(out: &mut dyn Write, s: &SvcStatus) -> io::Result<()> {
    match &s.health {
        Some(h) => writeln!(
            out,
            "pernixd   {} · protocol {} · pid {} · boot {} · ui {}",
            h.version, h.protocol, h.pid, h.boot, h.ui
        )?,
        None => writeln!(out, "pernixd not reachable at {}", s.socket.display())?,
    }
    match &s.service {
        Some(v) => service_lines(out, v)?,
        None => writeln!(out, "service   not installed")?,
    }
    if let Some(bin) = &s.bin_dir {
        match &s.installed_version {
            Some(v) => writeln!(
                out,
                "binaries  {} · installed {v} · cli {}",
                bin.display(),
                s.cli_version
            )?,
            None => writeln!(out, "binaries  {} · cli {}", bin.display(), s.cli_version)?,
        }
    }
    writeln!(
        out,
        "data      {} · log {} · socket {}",
        s.data_dir.display(),
        s.log_file.display(),
        s.socket.display()
    )?;
    if s.interrupted {
        writeln!(out, "interrupted install: run pernix daemon install")?;
    }
    if let Some(n) = s.next {
        writeln!(out, "next: {n}")?;
    }
    Ok(())
}

fn service_lines(out: &mut dyn Write, v: &ServiceOut) -> io::Result<()> {
    let enabled = if v.enabled { "enabled" } else { "disabled" };
    let state = match (&v.error, v.loaded, v.running) {
        (Some(e), _, _) => format!("query failed: {e}"),
        (None, _, Some(pid)) => format!("running pid {pid}"),
        (None, Some(true), None) => "loaded, not running".to_owned(),
        (None, _, None) => "not loaded".to_owned(),
    };
    let crash = if v.crash_restart {
        ""
    } else {
        " · no crash restart"
    };
    writeln!(
        out,
        "service   {} {} · {enabled} · {state}{crash}",
        v.manager.as_str(),
        v.name
    )?;
    let missing = if v.definition_present == Some(false) {
        " (missing)"
    } else {
        ""
    };
    writeln!(out, "          definition {}{missing}", v.definition)
}

/// No data dir: the P6 health read (R1.4), whose unreachable line names `pernix daemon install`.
fn health_only(global: &Global, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let (method, path) = forms::HEALTH;
    let plan = Plan {
        steps: vec![Step::Read(Route {
            method,
            path,
            id: None,
            query: None,
            thread: None,
        })],
        terminal: claim(env),
        agent: agent(env),
        file: None,
        html: false,
        output: None,
        browser: false,
        shape: Shape::Health,
    };
    crate::run::execute(&plan, global, env, out, err)
}
