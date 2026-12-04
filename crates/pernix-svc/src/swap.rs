//! R4 / C3 install and binary swap, steps S1-S10 with per-step rollback. `pernixd` (or
//! `pernixd.old`) exists at every instant (DS7); a failed install leaves the bin dir
//! byte-equal to before.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::lock::{Busy, InstallLock, InstanceRec, LockError, now_ms, private_dir, write_atomic};
use crate::manager::{Def, Kind, Manager, State, SvcError};
use crate::paths::{BinDir, Os, cli_socket, sun_len_ok};
use crate::record::{self, Record};
use crate::stop::{Bounds, halt, wait_unloaded};

/// `/healthz` as the CLI reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub app: String,
    pub version: String,
    pub protocol: u32,
    pub pid: u32,
    pub boot: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopErr(pub String);

impl fmt::Display for StopErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The running daemon of this data dir, as the CLI reaches it.
pub trait Daemon {
    /// healthz answer, `None` when unreachable.
    fn identity(&self) -> Option<Identity>;
    /// `POST /api/daemon/stop` with the CLI token.
    fn request_stop(&self) -> Result<(), StopErr>;
    /// healthz unreachable and `run/pernixd.lock` free.
    fn gone(&self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Validate,
    Lock,
    Copy,
    Stop,
    Backup,
    Replace,
    Definition,
    Register,
    Start,
    Identity,
    Record,
}

impl Step {
    pub const ALL: [Step; 11] = [
        Step::Validate,
        Step::Lock,
        Step::Copy,
        Step::Stop,
        Step::Backup,
        Step::Replace,
        Step::Definition,
        Step::Register,
        Step::Start,
        Step::Identity,
        Step::Record,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Step::Validate => "validate",
            Step::Lock => "lock",
            Step::Copy => "copy",
            Step::Stop => "stop",
            Step::Backup => "backup",
            Step::Replace => "replace",
            Step::Definition => "definition",
            Step::Register => "register",
            Step::Start => "start",
            Step::Identity => "identity",
            Step::Record => "record",
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Injected step failures: `swap-fail <step>` lines of `<fake dir>/faults`, read only when the
/// fake manager is selected. Empty in production.
#[derive(Default)]
pub struct Faults {
    fail: Vec<Step>,
    #[cfg(test)]
    watch: Option<Box<dyn Fn(Step)>>,
}

impl Faults {
    pub fn none() -> Faults {
        Faults::default()
    }

    /// `fake` = the `PERNIX_SVC_FAKE` dir when the fake is selected, else `None`.
    pub fn read(fake: Option<&Path>) -> Faults {
        let Some(dir) = fake else {
            return Faults::none();
        };
        let text = std::fs::read_to_string(dir.join("faults")).unwrap_or_default();
        let mut f = Faults::none();
        f.fail = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix("swap-fail "))
            .filter_map(|s| Step::ALL.into_iter().find(|st| st.as_str() == s.trim()))
            .collect();
        f
    }

    fn after(&self, step: Step) -> Result<(), String> {
        #[cfg(test)]
        if let Some(w) = &self.watch {
            w(step);
        }
        if self.fail.contains(&step) {
            return Err("fault injected".to_owned());
        }
        Ok(())
    }
}

/// What `install` puts where.
pub struct Plan<'a> {
    /// Directory holding the new `pernixd` and `pernix`.
    pub from: &'a Path,
    pub bin: &'a BinDir,
    pub data: &'a Path,
    pub os: Os,
    pub def: &'a Def,
    /// Rendered definition (plist, unit, task XML, or the `Run` value).
    pub bytes: &'a [u8],
    /// `Run` key command line, `run-key` only.
    pub run_value: Option<&'a str>,
    /// The CLI version; the new `pernixd` must print it.
    pub version: &'a str,
    pub protocol: u32,
    /// For the install lock sidecar.
    pub command: &'a str,
    pub bounds: Bounds,
    /// [`crate::version::probe`] in production.
    pub probe: fn(&Path) -> Result<String, SvcError>,
    /// `--respect-uninstall`: an uninstall marker skips the install (R11.4).
    pub respect_uninstall: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// R4.5 no-op: nothing changed.
    pub unchanged: bool,
    /// R11.4: `--respect-uninstall` found the uninstall marker; nothing changed.
    pub skipped: bool,
    /// No binaries were installed before.
    pub fresh: bool,
    /// Definition bytes were written.
    pub definition: bool,
    /// The record's version before, when one existed.
    pub previous: Option<String>,
    /// The daemon now running.
    pub identity: Identity,
    pub warnings: Vec<String>,
}

#[derive(Debug)]
pub enum Failed {
    /// S1: missing source binary, version mismatch, socket path too long (exit 2).
    Usage(String),
    /// S2: another install holds the lock (exit 75).
    Busy(Busy),
    /// Rolled back, or rollback failed too (exit 5).
    Step {
        step: Step,
        reason: String,
        /// `Ok(version restored)` (`None`: nothing was installed), or the rollback failure.
        rollback: Result<Option<String>, String>,
        /// The old daemon ran by hand and was not restarted.
        by_hand: bool,
    },
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failed::Usage(m) => f.write_str(m),
            Failed::Busy(b) => b.fmt(f),
            Failed::Step {
                step,
                reason,
                rollback,
                by_hand,
            } => {
                write!(f, "install failed at {step}: {reason}; ")?;
                match rollback {
                    Ok(Some(v)) => write!(f, "rolled back to {v}")?,
                    Ok(None) => f.write_str("rolled back to nothing installed")?,
                    Err(e) => write!(f, "rollback failed: {e}; run pernix daemon status")?,
                }
                if *by_hand {
                    f.write_str("; pernixd was running by hand; start it again with pernixd run")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Failed {}

fn names(os: Os) -> [&'static str; 2] {
    if os == Os::Windows {
        ["pernixd.exe", "pernix.exe"]
    } else {
        ["pernixd", "pernix"]
    }
}

fn suffixed(p: &Path, s: &str) -> PathBuf {
    let mut o = p.as_os_str().to_owned();
    o.push(s);
    PathBuf::from(o)
}

fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

fn remove(p: &Path) -> io::Result<()> {
    match std::fs::remove_file(p) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// S1 recovery (under the lock): `*.old` with current missing goes back; other `*.old` and
/// every `*.new` are leftovers.
fn recover(bin: &Path, os: Os) -> io::Result<()> {
    for n in names(os) {
        let cur = bin.join(n);
        let old = suffixed(&cur, ".old");
        if exists(&old) {
            if exists(&cur) {
                remove(&old)?;
            } else {
                std::fs::rename(&old, &cur)?;
            }
        }
        remove(&suffixed(&cur, ".new"))?;
    }
    Ok(())
}

fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::copy(from, to)?;
    let f = std::fs::OpenOptions::new().write(true).open(to)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        f.set_permissions(std::fs::Permissions::from_mode(0o755))?;
    }
    f.sync_all()
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    matches!((std::fs::read(a), std::fs::read(b)), (Ok(x), Ok(y)) if x == y)
}

/// The registration runs the daemon. Task Scheduler and the `Run` key report no pid, so for
/// them loaded and recorded enabled (plus the old identity answering, checked by callers)
/// counts as running: a stopped (disabled) registration never runs a by-hand daemon.
fn managed(kind: Kind, s: State, enabled: bool) -> bool {
    s.loaded
        && (s.running.is_some() || (enabled && matches!(kind, Kind::TaskScheduler | Kind::RunKey)))
}

/// Polls `identity` until it is the new daemon: `pernix`, `version`, a boot other than `old`,
/// and `run/pernixd.pid` names it.
fn wait_new(
    daemon: &dyn Daemon,
    data: &Path,
    version: &str,
    old: Option<u64>,
    b: Bounds,
) -> Result<Identity, String> {
    let deadline = Instant::now() + b.identity;
    let mut last = None;
    loop {
        if let Some(id) = daemon.identity() {
            if id.app == "pernix" && id.version == version && Some(id.boot) != old {
                if InstanceRec::names(data, id.pid, id.boot) {
                    return Ok(id);
                }
                if Instant::now() >= deadline {
                    return Err(format!(
                        "daemon pid {} boot {:016x} has no matching {}",
                        id.pid,
                        id.boot,
                        InstanceRec::path(data).display()
                    ));
                }
            }
            last = Some(id);
        }
        if Instant::now() >= deadline {
            return Err(match last {
                Some(id) => format!(
                    "daemon answers {} {} boot {:016x}, want {version} with a new boot",
                    id.app, id.version, id.boot
                ),
                None => format!("no answer within {}s", b.identity.as_secs()),
            });
        }
        std::thread::sleep(b.poll);
    }
}

/// State one install run needs for rollback.
struct Run<'p, 'a> {
    p: &'p Plan<'a>,
    /// Current binary existed before, per [`names`].
    had: [bool; 2],
    created_bin: bool,
    prev_bytes: Option<Vec<u8>>,
    prev_state: State,
    prev_record: Option<Record>,
    old: Option<Identity>,
    def_written: bool,
}

impl Run<'_, '_> {
    fn cur(&self, i: usize) -> PathBuf {
        self.p.bin.path().join(names(self.p.os)[i])
    }

    fn old_managed(&self) -> bool {
        self.old.is_some()
            && managed(
                self.p.def.kind,
                self.prev_state,
                self.prev_record.as_ref().is_some_and(|r| r.enabled),
            )
    }

    fn bins_equal(&self) -> bool {
        names(self.p.os)
            .iter()
            .all(|n| same_bytes(&self.p.from.join(n), &self.p.bin.path().join(n)))
    }

    fn copy(&self) -> io::Result<()> {
        for (i, n) in names(self.p.os).iter().enumerate() {
            copy_new(&self.p.from.join(n), &suffixed(&self.cur(i), ".new"))?;
        }
        Ok(())
    }

    fn backup(&self) -> io::Result<()> {
        for i in 0..2 {
            let cur = self.cur(i);
            if !exists(&cur) {
                continue;
            }
            let old = suffixed(&cur, ".old");
            // A running `pernix.exe` cannot be replaced on Windows: rename it aside (DS7).
            if self.p.os == Os::Windows && i == 1 {
                std::fs::rename(&cur, &old)?;
            } else if std::fs::hard_link(&cur, &old).is_err() {
                std::fs::copy(&cur, &old)?;
            }
        }
        Ok(())
    }

    fn replace(&self) -> io::Result<()> {
        for i in 0..2 {
            let cur = self.cur(i);
            std::fs::rename(suffixed(&cur, ".new"), &cur)?;
        }
        Ok(())
    }

    fn write_definition(&mut self) -> io::Result<()> {
        let Some(file) = &self.p.def.file else {
            return Ok(());
        };
        if self.prev_bytes.as_deref() == Some(self.p.bytes) {
            return Ok(());
        }
        let parent = file.parent().unwrap_or_else(|| Path::new("."));
        // launchd refuses group/world-writable plists; the task XML copy is private (C4).
        let mode = if self.p.def.kind == Kind::TaskScheduler {
            private_dir(parent)?;
            0o600
        } else {
            std::fs::create_dir_all(parent)?;
            0o644
        };
        self.def_written = true;
        write_atomic(file, self.p.bytes, mode)
    }

    fn record(&self) -> io::Result<()> {
        let d = self.p.def;
        let rec = Record {
            schema: record::SCHEMA,
            manager: d.kind,
            name: d.name.to_owned(),
            definition: d
                .file
                .as_ref()
                .map_or_else(|| d.name.to_owned(), |f| f.display().to_string()),
            bin_dir: self.p.bin.path().to_path_buf(),
            version: self.p.version.to_owned(),
            protocol: self.p.protocol,
            data_dir: d.data_dir.clone(),
            enabled: true,
            installed_at: now_ms(),
            run_value: self.p.run_value.map(str::to_owned),
            rest: self
                .prev_record
                .as_ref()
                .map(|r| r.rest.clone())
                .unwrap_or_default(),
        };
        record::write(self.p.data, &rec)
    }

    fn restore_bins(&self) -> Vec<String> {
        let mut errs = Vec::new();
        for i in 0..2 {
            let cur = self.cur(i);
            let old = suffixed(&cur, ".old");
            let r = if exists(&old) {
                // rename(2) between two links of one inode is a no-op: drop the link after.
                std::fs::rename(&old, &cur).and_then(|()| remove(&old))
            } else if !self.had[i] {
                remove(&cur)
            } else {
                Ok(())
            };
            if let Err(e) = r.and_then(|()| remove(&suffixed(&cur, ".new"))) {
                errs.push(format!("{}: {e}", cur.display()));
            }
        }
        if self.created_bin {
            let _ = std::fs::remove_dir(self.p.bin.path());
        }
        errs
    }

    /// Undo everything up to and including `at`, newest first.
    fn rollback(&self, at: Step, mgr: &mut dyn Manager, daemon: &dyn Daemon) -> Result<(), String> {
        let def = self.p.def;
        let mut errs: Vec<String> = Vec::new();
        let mut note = |r: Result<(), String>| {
            if let Err(e) = r {
                errs.push(e);
            }
        };
        if at >= Step::Record {
            note(
                match &self.prev_record {
                    Some(r) => record::write(self.p.data, r),
                    None => remove(&record::path(self.p.data)),
                }
                .map_err(|e| format!("record: {e}")),
            );
        }
        if at >= Step::Register {
            // Stop whatever the new registration started before unregistering it; the `Run`
            // key has no manager stop, so the graceful request and the proven kill are needed.
            note(
                halt(self.p.data, def, mgr, daemon, self.p.bounds)
                    .map(drop)
                    .map_err(|e| e.to_string()),
            );
            note(mgr.unregister(def).map_err(|e| e.to_string()));
        }
        if at >= Step::Definition
            && self.def_written
            && let Some(file) = &def.file
        {
            note(
                match &self.prev_bytes {
                    Some(b) => write_atomic(
                        file,
                        b,
                        if def.kind == Kind::TaskScheduler {
                            0o600
                        } else {
                            0o644
                        },
                    ),
                    None => remove(file),
                }
                .map_err(|e| format!("definition: {e}")),
            );
        }
        // Before the re-register: launchd RunAtLoad starts what is in the bin dir at bootstrap.
        if at >= Step::Copy {
            for e in self.restore_bins() {
                note(Err(e));
            }
        }
        // S4 disabled the old registration; restore its enabled state, then restart old.
        let enabled = self.prev_record.as_ref().is_some_and(|r| r.enabled) || self.old_managed();
        if at >= Step::Register && self.prev_state.loaded {
            let prev = self.prev_bytes.as_deref().unwrap_or_default();
            note(load(def, prev, enabled, mgr, self.p.bounds).map_err(|e| e.to_string()));
        }
        if at >= Step::Stop && self.prev_state.loaded && enabled {
            note(mgr.enable(def).map_err(|e| e.to_string()));
        }
        if at >= Step::Stop && self.old_managed() {
            note(mgr.start(def).map_err(|e| e.to_string()));
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs.join("; "))
        }
    }
}

/// S1-S10 (design "Install and swap").
pub fn install(
    p: &Plan<'_>,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
    faults: &Faults,
) -> Result<Report, Failed> {
    // S1 validate: nothing changes before the lock.
    for n in names(p.os) {
        if !p.from.join(n).is_file() {
            return Err(Failed::Usage(format!("{} has no {n}", p.from.display())));
        }
    }
    let src = p.from.join(names(p.os)[0]);
    match (p.probe)(&src) {
        Ok(v) if v == p.version => {}
        Ok(v) => {
            return Err(Failed::Usage(format!(
                "{} --version prints {v}, pernix is {}",
                src.display(),
                p.version
            )));
        }
        Err(e) => return Err(Failed::Usage(e.to_string())),
    }
    let d = p.def;
    for path in [
        Some(p.data),
        Some(d.exe.as_path()),
        d.file.as_deref(),
        d.data_dir.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if crate::render::has_control(path.as_os_str()) {
            return Err(Failed::Usage(format!(
                "path holds a control character: {path:?}"
            )));
        }
    }
    let sock = cli_socket(p.data);
    if !sun_len_ok(p.os, &sock) {
        return Err(Failed::Usage(format!(
            "socket path too long: {}; use a shorter --data-dir",
            sock.display()
        )));
    }
    let fail0 = |step, reason: String| Failed::Step {
        step,
        reason,
        rollback: Ok(None),
        by_hand: false,
    };
    faults
        .after(Step::Validate)
        .map_err(|r| fail0(Step::Validate, r))?;

    // S2 lock, then interrupted-install recovery.
    private_dir(p.data).map_err(|e| fail0(Step::Lock, e.to_string()))?;
    let lock = match InstallLock::acquire(p.data, p.command) {
        Ok(l) => l,
        Err(LockError::Busy(b)) => return Err(Failed::Busy(b)),
        Err(LockError::Io(e)) => return Err(fail0(Step::Lock, e.to_string())),
    };
    let created_bin = !p.bin.path().exists();
    let prev_record = record::read(p.data);
    let previous = prev_record.as_ref().map(|r| r.version.clone());
    let fail_early = |step, reason: String| Failed::Step {
        step,
        reason,
        rollback: Ok(previous.clone()),
        by_hand: false,
    };
    // R11.3-R11.5 uninstall marker, before any other change.
    let marker = p.data.join(crate::purge::UNINSTALLED);
    if p.respect_uninstall {
        match std::fs::symlink_metadata(&marker) {
            Ok(m) if m.is_file() => {
                drop(lock);
                return Ok(Report {
                    unchanged: false,
                    skipped: true,
                    fresh: false,
                    definition: false,
                    previous: previous.clone(),
                    identity: Identity::default(),
                    warnings: Vec::new(),
                });
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(fail_early(
                    Step::Lock,
                    format!("cannot read {}: not a regular file", marker.display()),
                ));
            }
            Err(e) => {
                return Err(fail_early(
                    Step::Lock,
                    format!("cannot read {}: {e}", marker.display()),
                ));
            }
        }
    } else {
        remove(&marker).map_err(|e| {
            fail_early(
                Step::Lock,
                format!("cannot remove {}: {e}", marker.display()),
            )
        })?;
    }
    std::fs::create_dir_all(p.bin.path()).map_err(|e| fail_early(Step::Lock, e.to_string()))?;
    recover(p.bin.path(), p.os).map_err(|e| fail_early(Step::Lock, format!("recover: {e}")))?;
    let prev_state = mgr
        .query(p.def)
        .map_err(|e| fail_early(Step::Lock, e.to_string()))?;
    let prev_bytes = match &p.def.file {
        Some(f) => std::fs::read(f).ok(),
        None => prev_record
            .as_ref()
            .and_then(|r| r.run_value.as_ref())
            .map(|v| v.as_bytes().to_vec()),
    };
    let mut run = Run {
        p,
        had: [0, 1].map(|i| exists(&p.bin.path().join(names(p.os)[i]))),
        created_bin,
        prev_bytes,
        prev_state,
        prev_record,
        old: daemon.identity(),
        def_written: false,
    };

    // R4.5 no-op.
    if run
        .prev_record
        .as_ref()
        .is_some_and(|r| r.version == p.version && r.enabled)
        && run.bins_equal()
        && run.prev_bytes.as_deref() == Some(p.bytes)
        && managed(p.def.kind, prev_state, true)
        && let Some(id) = run.old.clone().filter(|i| i.version == p.version)
    {
        drop(lock);
        return Ok(Report {
            unchanged: true,
            skipped: false,
            fresh: false,
            definition: false,
            previous: previous.clone(),
            identity: id,
            warnings: Vec::new(),
        });
    }
    faults
        .after(Step::Lock)
        .map_err(|r| fail_early(Step::Lock, r))?;

    let result = steps(&mut run, mgr, daemon, faults);
    match result {
        Ok(identity) => {
            let mut warnings = Vec::new();
            for i in 0..2 {
                let old = suffixed(&run.cur(i), ".old");
                if let Err(e) = remove(&old) {
                    warnings.push(format!("could not delete {}: {e}", old.display()));
                }
            }
            drop(lock);
            Ok(Report {
                unchanged: false,
                skipped: false,
                fresh: !run.had[0],
                definition: run.def_written,
                previous,
                identity,
                warnings,
            })
        }
        Err((step, reason)) => {
            let rollback = run.rollback(step, mgr, daemon).map(|()| previous.clone());
            let by_hand = step >= Step::Stop && run.old.is_some() && !run.old_managed();
            drop(lock);
            Err(Failed::Step {
                step,
                reason,
                rollback,
                by_hand,
            })
        }
    }
}

/// After an install under another manager than the record's: disable the old registration
/// (so `pernix daemon stop` stays stopped, Q2), then unregister it if still loaded, and remove
/// its definition file. Never stops the daemon. Each failure is a warning line.
pub fn retire(def: &Def, mgr: &mut dyn Manager) -> Vec<String> {
    let mut w = Vec::new();
    let what = def.kind.as_str();
    if let Err(e) = mgr.disable(def) {
        w.push(format!("old {what} registration: {e}"));
    }
    match mgr.query(def) {
        Ok(s) if s.loaded => {
            if let Err(e) = mgr.unregister(def) {
                w.push(format!("old {what} registration: {e}"));
            }
        }
        Ok(_) => {}
        Err(e) => w.push(format!("old {what} registration: {e}")),
    }
    if let Some(f) = &def.file
        && let Err(e) = remove(f)
    {
        w.push(format!("could not delete {}: {e}", f.display()));
    }
    w
}

/// Register `def`. launchd refuses `bootstrap` with EIO (5) while the label is disabled (S4
/// disabled it) or still loaded, so there: enable, unload and wait until the label is gone,
/// then disable again unless `enabled`.
fn load(
    def: &Def,
    bytes: &[u8],
    enabled: bool,
    mgr: &mut dyn Manager,
    b: Bounds,
) -> Result<(), SvcError> {
    if def.kind != Kind::Launchd {
        return mgr.register(def, bytes);
    }
    mgr.enable(def)?;
    if mgr.query(def)?.loaded {
        // Ignored like the tolerated bootout in argv: the wait decides.
        let _ = mgr.unregister(def);
        wait_unloaded("register", def, mgr, b, "left it as it is")?;
    }
    mgr.register(def, bytes)?;
    if !enabled {
        mgr.disable(def)?;
    }
    Ok(())
}

/// S3-S10; the error names the step to roll back from.
fn steps(
    run: &mut Run<'_, '_>,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
    faults: &Faults,
) -> Result<Identity, (Step, String)> {
    let p = run.p;
    let at = |step: Step| move |e: String| (step, e);
    let io = |step: Step| move |e: io::Error| (step, e.to_string());
    let svc = |step: Step| move |e: SvcError| (step, e.to_string());

    run.copy().map_err(io(Step::Copy))?;
    faults.after(Step::Copy).map_err(at(Step::Copy))?;

    if run.old.is_some() || !daemon.gone() {
        if run.prev_state.loaded {
            mgr.disable(p.def).map_err(svc(Step::Stop))?;
        }
        halt(p.data, p.def, mgr, daemon, p.bounds).map_err(|e| (Step::Stop, e.to_string()))?;
    }
    faults.after(Step::Stop).map_err(at(Step::Stop))?;

    run.backup().map_err(io(Step::Backup))?;
    faults.after(Step::Backup).map_err(at(Step::Backup))?;

    run.replace().map_err(io(Step::Replace))?;
    faults.after(Step::Replace).map_err(at(Step::Replace))?;

    run.write_definition().map_err(io(Step::Definition))?;
    faults
        .after(Step::Definition)
        .map_err(at(Step::Definition))?;

    load(p.def, p.bytes, true, mgr, p.bounds).map_err(svc(Step::Register))?;
    mgr.enable(p.def).map_err(svc(Step::Register))?;
    faults.after(Step::Register).map_err(at(Step::Register))?;

    mgr.start(p.def).map_err(svc(Step::Start))?;
    faults.after(Step::Start).map_err(at(Step::Start))?;

    let id = wait_new(
        daemon,
        p.data,
        p.version,
        run.old.as_ref().map(|o| o.boot),
        p.bounds,
    )
    .map_err(at(Step::Identity))?;
    faults.after(Step::Identity).map_err(at(Step::Identity))?;

    run.record().map_err(io(Step::Record))?;
    faults.after(Step::Record).map_err(at(Step::Record))?;
    Ok(id)
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use super::*;
    use crate::lock::tests::scratch;
    use crate::paths::{Base, bin_dir, definition};
    use std::borrow::Cow;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::ffi::OsStr;
    use std::rc::Rc;
    use std::time::Duration;

    /// One simulated machine: the registration, the daemon (whose version is the content of
    /// `<bin>/pernixd` when started) and an event log shared by the fake manager and daemon.
    #[derive(Default)]
    pub(crate) struct World {
        pub(crate) events: Vec<String>,
        pub(crate) registered: Option<Vec<u8>>,
        pub(crate) enabled: bool,
        pub(crate) running: Option<Identity>,
        pub(crate) by_hand: bool,
        pub(crate) boots: u64,
        pub(crate) start_noop: bool,
        /// Identity answers this version instead of the real one.
        pub(crate) lie_version: Option<String>,
        pub(crate) exe: PathBuf,
        /// The daemon's data dir, where it publishes `run/pernixd.pid`.
        pub(crate) data: PathBuf,
        /// Identity answers before the running daemon publishes its record.
        pub(crate) unpublished: u32,
        /// launchd model: `disable` is kept by launchd and refuses `bootstrap` (EIO).
        pub(crate) disabled: bool,
        /// launchd model: polls a `bootout` takes to remove the job (`u32::MAX`: never).
        pub(crate) unload_polls: u32,
        /// launchd model: polls left until the label is gone.
        pub(crate) unloading: u32,
        /// launchd model: `start` ran while a `bootout` was still removing the job.
        pub(crate) started_while_unloading: bool,
        /// The daemon ignores the graceful stop request.
        pub(crate) ignore_stop: bool,
    }

    impl World {
        /// launchd `bootout`: the label stays loaded for `unload_polls` queries.
        fn bootout(&mut self) {
            if self.registered.is_none() || self.unloading > 0 {
                return;
            }
            if self.unload_polls == 0 {
                self.registered = None;
            } else {
                self.unloading = self.unload_polls;
            }
        }

        fn boot(&mut self) {
            self.boots += 1;
            let version = std::fs::read_to_string(&self.exe).unwrap_or_default();
            self.running = Some(Identity {
                app: "pernix".to_owned(),
                version,
                protocol: 2,
                pid: 1000 + u32::try_from(self.boots).unwrap(),
                boot: self.boots,
            });
        }
    }

    pub(crate) struct Mgr(pub(crate) Rc<RefCell<World>>);
    pub(crate) struct Dmn(pub(crate) Rc<RefCell<World>>);

    impl Mgr {
        fn ev(&self, op: &str) {
            self.0.borrow_mut().events.push(op.to_owned());
        }
    }

    impl Manager for Mgr {
        fn register(&mut self, def: &Def, bytes: &[u8]) -> Result<(), SvcError> {
            self.ev(&format!("register {}", String::from_utf8_lossy(bytes)));
            let mut w = self.0.borrow_mut();
            if def.kind == Kind::Launchd {
                // argv: `bootout` (failure ignored), then `bootstrap`.
                w.bootout();
                if w.disabled || w.registered.is_some() {
                    return Err(SvcError::Op {
                        op: "register",
                        detail: "exit status: 5: Bootstrap failed: 5: Input/output error"
                            .to_owned(),
                    });
                }
            }
            w.registered = Some(bytes.to_vec());
            // launchd RunAtLoad: bootstrap starts the job from the bin dir as it is now.
            if def.kind == Kind::Launchd && w.running.is_none() && !w.start_noop {
                w.by_hand = false;
                w.boot();
            }
            Ok(())
        }
        fn unregister(&mut self, def: &Def) -> Result<(), SvcError> {
            self.ev("unregister");
            let mut w = self.0.borrow_mut();
            if def.kind == Kind::Launchd {
                w.bootout();
            } else {
                w.registered = None;
            }
            w.enabled = false;
            Ok(())
        }
        fn enable(&mut self, _def: &Def) -> Result<(), SvcError> {
            self.ev("enable");
            let mut w = self.0.borrow_mut();
            w.enabled = true;
            w.disabled = false;
            Ok(())
        }
        fn disable(&mut self, _def: &Def) -> Result<(), SvcError> {
            self.ev("disable");
            let mut w = self.0.borrow_mut();
            w.enabled = false;
            w.disabled = true;
            Ok(())
        }
        fn start(&mut self, def: &Def) -> Result<(), SvcError> {
            self.ev("start");
            let mut w = self.0.borrow_mut();
            if def.kind == Kind::Launchd {
                w.started_while_unloading |= w.unloading > 0;
                // argv: `bootstrap` from the plist (failure ignored), then `kickstart`.
                if w.registered.is_none() && !w.disabled {
                    w.registered = std::fs::read(def.file.as_ref().unwrap()).ok();
                }
            }
            if w.registered.is_none() || !w.enabled {
                return Err(SvcError::Op {
                    op: "start",
                    detail: "not registered or disabled".to_owned(),
                });
            }
            if w.running.is_none() && !w.start_noop {
                w.by_hand = false;
                w.boot();
            }
            Ok(())
        }
        fn stop(&mut self, def: &Def) -> Result<(), SvcError> {
            self.ev("stop");
            let mut w = self.0.borrow_mut();
            // The `Run` key has no stop command (argv is empty).
            if !w.by_hand && def.kind != Kind::RunKey {
                w.running = None;
            }
            if def.kind == Kind::Launchd {
                w.bootout();
            }
            Ok(())
        }
        fn query(&mut self, def: &Def) -> Result<State, SvcError> {
            let mut w = self.0.borrow_mut();
            if w.unloading > 0 && w.unloading < u32::MAX {
                w.unloading -= 1;
                if w.unloading == 0 {
                    w.registered = None;
                }
            }
            // Task Scheduler and the `Run` key report no pid (exec.rs).
            let pid = !matches!(def.kind, Kind::TaskScheduler | Kind::RunKey);
            Ok(State {
                loaded: w.registered.is_some(),
                running: w
                    .running
                    .as_ref()
                    .filter(|_| !w.by_hand && pid)
                    .map(|i| i.pid),
            })
        }
    }

    impl Daemon for Dmn {
        fn identity(&self) -> Option<Identity> {
            let mut w = self.0.borrow_mut();
            let mut id = w.running.clone()?;
            if w.unpublished > 0 {
                w.unpublished -= 1;
            } else {
                std::fs::create_dir_all(w.data.join(crate::lock::RUN_DIR)).unwrap();
                InstanceRec {
                    pid: id.pid,
                    start: 0,
                    exe: w.exe.clone(),
                    boot: id.boot,
                }
                .write(&w.data)
                .unwrap();
            }
            if let Some(v) = &w.lie_version {
                id.version.clone_from(v);
            }
            Some(id)
        }
        fn request_stop(&self) -> Result<(), StopErr> {
            let mut w = self.0.borrow_mut();
            w.events.push("request_stop".to_owned());
            if !w.ignore_stop {
                w.running = None;
            }
            Ok(())
        }
        fn gone(&self) -> bool {
            self.0.borrow().running.is_none()
        }
    }

    pub(crate) const FAST: Bounds = Bounds {
        graceful: Duration::from_millis(200),
        manager: Duration::from_millis(200),
        kill: Duration::from_millis(200),
        identity: Duration::from_millis(300),
        poll: Duration::from_millis(10),
    };

    pub(crate) struct Env {
        pub(crate) root: PathBuf,
        pub(crate) home: PathBuf,
        pub(crate) data: PathBuf,
        pub(crate) from: PathBuf,
        pub(crate) bin: BinDir,
        pub(crate) def: Def,
        pub(crate) world: Rc<RefCell<World>>,
    }

    impl Drop for Env {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    pub(crate) fn env(name: &str) -> Env {
        env_kind(name, Kind::Systemd)
    }

    /// `kind` definition paths on a Linux base (Windows kinds: text paths only).
    pub(crate) fn env_kind(name: &str, kind: Kind) -> Env {
        // Short root: the socket path must fit `sun_path` (`sun_len_ok`).
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("psw{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = name;
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let base = Base {
            os: Os::Linux,
            home: Some(Cow::Owned(home.clone().into_os_string())),
            userprofile: None,
            localappdata: None,
            xdg_config_home: None,
        };
        let bin = bin_dir(&base).unwrap();
        let def = definition(&base, kind, None).unwrap();
        let world = Rc::new(RefCell::new(World {
            exe: def.exe.clone(),
            data: home.join(".pernix"),
            ..World::default()
        }));
        let from = root.join("from");
        std::fs::create_dir_all(&from).unwrap();
        Env {
            data: home.join(".pernix"),
            root,
            home,
            from,
            bin,
            def,
            world,
        }
    }

    fn probe(p: &Path) -> Result<String, SvcError> {
        Ok(std::fs::read_to_string(p).unwrap())
    }

    impl Env {
        /// New binaries of `version` in `from`; their content is the version.
        pub(crate) fn source(&self, version: &str) {
            for n in names(Os::Linux) {
                std::fs::write(self.from.join(n), version).unwrap();
            }
        }

        pub(crate) fn install(&self, version: &str, faults: &Faults) -> Result<Report, Failed> {
            self.install_with(version, faults, false)
        }

        fn install_with(
            &self,
            version: &str,
            faults: &Faults,
            respect: bool,
        ) -> Result<Report, Failed> {
            self.source(version);
            let bytes = format!("unit {version}");
            let plan = Plan {
                from: &self.from,
                bin: &self.bin,
                data: &self.data,
                os: Os::Linux,
                def: &self.def,
                bytes: bytes.as_bytes(),
                run_value: (self.def.kind == Kind::RunKey).then_some(bytes.as_str()),
                version,
                protocol: 2,
                command: "pernix daemon install",
                bounds: FAST,
                probe,
                respect_uninstall: respect,
            };
            let mut m = Mgr(Rc::clone(&self.world));
            install(&plan, &mut m, &Dmn(Rc::clone(&self.world)), faults)
        }

        /// File name → bytes of the bin dir.
        fn bin_snapshot(&self) -> BTreeMap<String, Vec<u8>> {
            std::fs::read_dir(self.bin.path())
                .map(|rd| {
                    rd.map(|e| {
                        let e = e.unwrap();
                        (
                            e.file_name().into_string().unwrap(),
                            std::fs::read(e.path()).unwrap(),
                        )
                    })
                    .collect()
                })
                .unwrap_or_default()
        }

        fn unit(&self) -> Option<String> {
            std::fs::read_to_string(self.def.file.as_ref().unwrap()).ok()
        }

        fn events(&self) -> Vec<String> {
            std::mem::take(&mut self.world.borrow_mut().events)
        }

        fn running(&self) -> Option<String> {
            self.world
                .borrow()
                .running
                .as_ref()
                .map(|i| i.version.clone())
        }
    }

    fn fail(step: Step) -> Faults {
        Faults {
            fail: vec![step],
            ..Faults::default()
        }
    }

    #[test]
    fn fresh_upgrade_noop() {
        let e = env("fresh");
        let r = e.install("0.0.1", &Faults::none()).unwrap();
        assert!(r.fresh && r.definition && !r.unchanged);
        assert_eq!(r.identity.version, "0.0.1");
        assert_eq!(e.events(), ["register unit 0.0.1", "enable", "start"]);
        assert_eq!(e.unit().as_deref(), Some("unit 0.0.1"));
        let rec = record::read(&e.data).unwrap();
        assert_eq!(
            (rec.version.as_str(), rec.enabled, rec.manager),
            ("0.0.1", true, Kind::Systemd)
        );
        assert_eq!(rec.bin_dir, e.bin.path());
        assert_eq!(
            e.bin_snapshot().keys().collect::<Vec<_>>(),
            ["pernix", "pernixd"],
            "no .new/.old left"
        );
        use std::os::unix::fs::PermissionsExt as _;
        let m = std::fs::metadata(e.bin.path().join("pernixd")).unwrap();
        assert_eq!(m.permissions().mode() & 0o777, 0o755);
        let m = std::fs::metadata(e.def.file.as_ref().unwrap()).unwrap();
        assert_eq!(m.permissions().mode() & 0o777, 0o644);
        assert!(!e.data.join("install.lock.json").exists(), "lock released");

        let r = e.install("0.0.2", &Faults::none()).unwrap();
        assert!(!r.fresh && r.definition && !r.unchanged);
        assert_eq!(r.previous.as_deref(), Some("0.0.1"));
        assert_eq!((r.identity.version.as_str(), r.identity.boot), ("0.0.2", 2));
        assert_eq!(
            e.events(),
            [
                "disable",
                "request_stop",
                "register unit 0.0.2",
                "enable",
                "start"
            ]
        );
        assert_eq!(
            std::fs::read(e.bin.path().join("pernixd")).unwrap(),
            b"0.0.2"
        );
        assert_eq!(record::read(&e.data).unwrap().version, "0.0.2");
        assert_eq!(e.bin_snapshot().len(), 2);

        let r = e.install("0.0.2", &Faults::none()).unwrap();
        assert!(r.unchanged);
        assert_eq!(r.identity.boot, 2);
        assert_eq!(e.events(), Vec::<String>::new(), "no-op touches nothing");
    }

    /// macOS upgrade report 2026-12-04: S4 disabled the label, and `bootout` returns before
    /// launchd has removed the job; either makes `bootstrap` fail with EIO (5).
    #[test]
    fn launchd_upgrade_waits_for_unload() {
        // 0 polls: the disabled label alone refuses bootstrap.
        for polls in [0, 3] {
            let e = env_kind("ld-upgrade", Kind::Launchd);
            e.install("0.0.1", &Faults::none()).unwrap();
            e.world.borrow_mut().unload_polls = polls;
            e.events();
            let r = e.install("0.0.2", &Faults::none()).unwrap();
            assert_eq!(r.identity.version, "0.0.2", "{polls}");
            assert_eq!(
                e.events(),
                [
                    "disable",
                    "request_stop",
                    "enable",
                    "unregister",
                    "register unit 0.0.2",
                    "enable",
                    "start"
                ]
            );
            assert_eq!(record::read(&e.data).unwrap().version, "0.0.2");
        }
    }

    /// The label never leaves launchd: register fails naming it, and rollback restarts 0.0.1.
    #[test]
    fn launchd_unload_timeout_keeps_old() {
        let e = env_kind("ld-stuck", Kind::Launchd);
        e.install("0.0.1", &Faults::none()).unwrap();
        let rec = std::fs::read(record::path(&e.data)).unwrap();
        let before = e.bin_snapshot();
        e.world.borrow_mut().unload_polls = u32::MAX;
        let err = e.install("0.0.2", &Faults::none()).unwrap_err().to_string();
        let stuck = format!(
            "install failed at register: register failed: launchd label {} still loaded after bootout (",
            e.def.name
        );
        assert!(
            err.starts_with(&stuck) && err.contains(" ms); left it as it is; "),
            "{err}"
        );
        assert_eq!(
            e.running().as_deref(),
            Some("0.0.1"),
            "old job kept running"
        );
        assert_eq!(e.bin_snapshot(), before);
        assert_eq!(e.unit().as_deref(), Some("unit 0.0.1"));
        assert_eq!(std::fs::read(record::path(&e.data)).unwrap(), rec);
    }

    /// launchd rollback re-bootstraps the old plist, and RunAtLoad starts what is in the bin
    /// dir then: the old binaries must be back first.
    #[test]
    fn launchd_rollback_runs_old_binary() {
        for step in [Step::Register, Step::Start, Step::Identity, Step::Record] {
            let e = env_kind("ld-rollback", Kind::Launchd);
            e.install("0.0.1", &Faults::none()).unwrap();
            let before = e.bin_snapshot();
            let err = e.install("0.0.2", &fail(step)).unwrap_err().to_string();
            assert!(err.ends_with("rolled back to 0.0.1"), "{step}: {err}");
            assert_eq!(e.running().as_deref(), Some("0.0.1"), "{step}");
            assert_eq!(e.bin_snapshot(), before, "{step}");
            let w = e.world.borrow();
            assert!(w.enabled && !w.disabled, "{step}");
        }
    }

    /// `pernix daemon stop` (graceful: label loaded, disabled), then a failed upgrade: the
    /// rollback re-registers the old plist and leaves the label disabled.
    #[test]
    fn launchd_rollback_keeps_disabled() {
        let e = env_kind("ld-disabled", Kind::Launchd);
        e.install("0.0.1", &Faults::none()).unwrap();
        let t = crate::stop::Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon stop",
            bounds: FAST,
        };
        let mut m = Mgr(Rc::clone(&e.world));
        crate::stop::stop(&t, &mut m, &Dmn(Rc::clone(&e.world))).unwrap();
        let rec = std::fs::read(record::path(&e.data)).unwrap();
        let err = e.install("0.0.2", &fail(Step::Start)).unwrap_err();
        assert!(err.to_string().ends_with("rolled back to 0.0.1"), "{err}");
        assert_eq!(std::fs::read(record::path(&e.data)).unwrap(), rec);
        let w = e.world.borrow();
        assert!(w.disabled && !w.enabled, "label left disabled");
        assert_eq!(w.registered.as_deref(), Some(&b"unit 0.0.1"[..]));
    }

    /// Install 0.0.1, then 0.0.2 with `step` failing: everything is as after 0.0.1.
    fn rollback_upgrade(name: &str, step: Step) -> Env {
        let e = env(name);
        e.install("0.0.1", &Faults::none()).unwrap();
        let rec = std::fs::read(record::path(&e.data)).unwrap();
        let before = e.bin_snapshot();
        e.events();
        let err = e.install("0.0.2", &fail(step)).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!("install failed at {step}: fault injected; rolled back to 0.0.1")
        );
        assert_eq!(e.bin_snapshot(), before, "bin dir byte-equal after {step}");
        assert_eq!(e.unit().as_deref(), Some("unit 0.0.1"));
        assert_eq!(std::fs::read(record::path(&e.data)).unwrap(), rec);
        let w = e.world.borrow();
        assert_eq!(w.registered.as_deref(), Some(&b"unit 0.0.1"[..]));
        assert!(w.enabled);
        drop(w);
        if step >= Step::Stop {
            assert_eq!(
                e.running().as_deref(),
                Some("0.0.1"),
                "old restarted after {step}"
            );
        }
        e
    }

    #[test]
    fn rollback_copy() {
        let e = rollback_upgrade("copy", Step::Copy);
        assert_eq!(e.events(), Vec::<String>::new());
        assert_eq!(
            e.world.borrow().running.as_ref().unwrap().boot,
            1,
            "old never stopped"
        );
    }

    #[test]
    fn rollback_stop() {
        let e = rollback_upgrade("stop", Step::Stop);
        assert_eq!(e.events(), ["disable", "request_stop", "enable", "start"]);
    }

    #[test]
    fn rollback_backup() {
        let e = rollback_upgrade("backup", Step::Backup);
        assert_eq!(e.events(), ["disable", "request_stop", "enable", "start"]);
    }

    #[test]
    fn rollback_replace() {
        rollback_upgrade("replace", Step::Replace);
    }

    #[test]
    fn rollback_definition() {
        let e = rollback_upgrade("definition", Step::Definition);
        assert_eq!(e.events(), ["disable", "request_stop", "enable", "start"]);
    }

    #[test]
    fn rollback_register() {
        let e = rollback_upgrade("register", Step::Register);
        assert_eq!(
            e.events(),
            [
                "disable",
                "request_stop",
                "register unit 0.0.2",
                "enable",
                "unregister",
                "register unit 0.0.1",
                "enable",
                "start"
            ]
        );
    }

    /// healthz answers before `run/pernixd.pid` exists: install and start wait for the record.
    #[test]
    fn identity_waits_for_instance_record() {
        let published = |e: &Env, id: &Identity| {
            InstanceRec::read(&e.data).is_some_and(|r| (r.pid, r.boot) == (id.pid, id.boot))
        };
        let e = env("published");
        e.world.borrow_mut().unpublished = 2;
        let r = e.install("0.0.1", &Faults::none()).unwrap();
        assert!(published(&e, &r.identity), "install");
        let t = crate::stop::Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon start",
            bounds: FAST,
        };
        let mut m = Mgr(Rc::clone(&e.world));
        let d = Dmn(Rc::clone(&e.world));
        crate::stop::stop(&t, &mut m, &d).unwrap();
        e.world.borrow_mut().unpublished = 2;
        let id = crate::stop::start(&t, &mut m, &d).unwrap();
        assert!(published(&e, &id), "start");
        // Never published: install fails at identity.
        e.world.borrow_mut().unpublished = u32::MAX;
        let err = e.install("0.0.2", &Faults::none()).unwrap_err();
        assert!(
            matches!(
                err,
                Failed::Step {
                    step: Step::Identity,
                    ..
                }
            ),
            "{err}"
        );
    }

    #[test]
    fn rollback_start() {
        rollback_upgrade("start", Step::Start);
        // The new daemon never answers: start is a no-op.
        let e = env("start-noop");
        e.install("0.0.1", &Faults::none()).unwrap();
        let before = e.bin_snapshot();
        e.world.borrow_mut().start_noop = true;
        let err = e.install("0.0.2", &Faults::none()).unwrap_err();
        assert!(
            matches!(
                err,
                Failed::Step {
                    step: Step::Identity,
                    rollback: Ok(_),
                    ..
                }
            ),
            "{err}"
        );
        assert_eq!(e.bin_snapshot(), before);
    }

    #[test]
    fn rollback_identity_mismatch() {
        let e = env("identity");
        e.install("0.0.1", &Faults::none()).unwrap();
        let before = e.bin_snapshot();
        e.world.borrow_mut().lie_version = Some("0.0.1".to_owned());
        let err = e.install("0.0.2", &Faults::none()).unwrap_err();
        assert_eq!(
            err.to_string(),
            "install failed at identity: daemon answers pernix 0.0.1 boot 0000000000000002, \
             want 0.0.2 with a new boot; rolled back to 0.0.1"
        );
        assert_eq!(e.bin_snapshot(), before);
        e.world.borrow_mut().lie_version = None;
        assert_eq!(e.running().as_deref(), Some("0.0.1"));
        assert_eq!(
            e.world.borrow().running.as_ref().unwrap().boot,
            3,
            "old restarted"
        );
        // Identity then record failures roll back the same way.
        rollback_upgrade("record", Step::Record);
        rollback_upgrade("identity-fault", Step::Identity);
    }

    #[test]
    fn fresh_rollback_leaves_nothing() {
        for step in [Step::Copy, Step::Replace, Step::Register, Step::Record] {
            let e = env(&format!("fresh-rb-{step}"));
            let err = e.install("0.0.1", &fail(step)).unwrap_err();
            assert!(
                err.to_string()
                    .ends_with("rolled back to nothing installed"),
                "{err}"
            );
            assert!(!e.bin.path().exists(), "{step}");
            assert_eq!(e.unit(), None);
            assert!(record::read(&e.data).is_none());
            assert!(e.world.borrow().registered.is_none());
            assert!(e.world.borrow().running.is_none());
        }
    }

    #[test]
    fn binary_always_present() {
        for step in Step::ALL {
            let e = env(&format!("present-{step}"));
            e.install("0.0.1", &Faults::none()).unwrap();
            let before = e.bin_snapshot();
            let bin = e.bin.path().to_path_buf();
            let mut f = fail(step);
            f.watch = Some(Box::new(move |s| {
                assert!(
                    bin.join("pernixd").exists() || bin.join("pernixd.old").exists(),
                    "no pernixd after {s}"
                );
            }));
            assert!(e.install("0.0.2", &f).is_err());
            assert_eq!(e.bin_snapshot(), before, "fault at {step}");
        }
    }

    #[test]
    fn interrupted_install_recovery() {
        let e = env("interrupted");
        e.install("0.0.1", &Faults::none()).unwrap();
        // Crash between S5 and S6 on a copy fallback: current gone, `.old` and `.new` left.
        let bin = e.bin.path();
        std::fs::rename(bin.join("pernixd"), bin.join("pernixd.old")).unwrap();
        std::fs::write(bin.join("pernixd.new"), b"junk").unwrap();
        std::fs::write(bin.join("pernix.old"), b"stale").unwrap();
        let err = e.install("0.0.2", &fail(Step::Copy)).unwrap_err();
        assert!(matches!(
            err,
            Failed::Step {
                step: Step::Copy,
                ..
            }
        ));
        let snap = e.bin_snapshot();
        assert_eq!(snap.keys().collect::<Vec<_>>(), ["pernix", "pernixd"]);
        assert_eq!(snap["pernixd"], b"0.0.1", "recovered");
        e.install("0.0.2", &Faults::none()).unwrap();
        assert_eq!(e.bin_snapshot()["pernixd"], b"0.0.2");
    }

    #[test]
    fn validate_and_busy() {
        let e = env("validate");
        let plan_err = |e: &Env| {
            let bytes = b"u";
            let plan = Plan {
                from: &e.from,
                bin: &e.bin,
                data: &e.data,
                os: Os::Linux,
                def: &e.def,
                bytes,
                run_value: None,
                version: "0.0.9",
                protocol: 2,
                command: "pernix daemon install",
                bounds: FAST,
                probe,
                respect_uninstall: false,
            };
            let mut m = Mgr(Rc::clone(&e.world));
            install(&plan, &mut m, &Dmn(Rc::clone(&e.world)), &Faults::none()).unwrap_err()
        };
        assert!(matches!(plan_err(&e), Failed::Usage(m) if m.ends_with("has no pernixd")));
        e.source("0.0.1");
        assert!(
            matches!(plan_err(&e), Failed::Usage(m) if m.ends_with("--version prints 0.0.1, pernix is 0.0.9"))
        );
        std::fs::create_dir_all(&e.data).unwrap();
        let _held = InstallLock::acquire(&e.data, "pernix daemon stop").unwrap();
        let err = e.install("0.0.1", &Faults::none()).unwrap_err();
        assert!(
            matches!(&err, Failed::Busy(b) if b.command.as_deref() == Some("pernix daemon stop"))
        );
        assert!(!e.bin.path().exists(), "nothing changed");
        let _ = &e.home;
    }

    /// F2: Task Scheduler and the `Run` key report no pid; a loaded registration with an
    /// answering old daemon is managed (R4.5 no-op, C3 restart old).
    #[test]
    fn windows_old_daemon_counts_as_managed() {
        for kind in [Kind::TaskScheduler, Kind::RunKey] {
            let e = env_kind("win-managed", kind);
            e.install("0.0.1", &Faults::none()).unwrap();
            e.events();
            let r = e.install("0.0.1", &Faults::none()).unwrap();
            assert!(r.unchanged, "{kind:?}: R4.5 no-op");
            assert_eq!(e.events(), Vec::<String>::new(), "{kind:?}");
            let err = e.install("0.0.2", &fail(Step::Stop)).unwrap_err();
            assert_eq!(
                err.to_string(),
                "install failed at stop: fault injected; rolled back to 0.0.1",
                "{kind:?}"
            );
            assert_eq!(
                e.running().as_deref(),
                Some("0.0.1"),
                "{kind:?}: old restarted"
            );
        }
    }

    /// Round 2: after `daemon stop` (disabled, record `enabled=false`) and `pernixd run` by
    /// hand, a failed upgrade leaves the registration disabled and keeps the by-hand note, on
    /// every manager.
    #[test]
    fn stopped_then_by_hand_stays_disabled() {
        for kind in Kind::ALL {
            let e = env_kind("win-byhand", kind);
            e.install("0.0.1", &Faults::none()).unwrap();
            let mut rec = record::read(&e.data).unwrap();
            rec.enabled = false;
            record::write(&e.data, &rec).unwrap();
            {
                let mut w = e.world.borrow_mut();
                w.enabled = false;
                w.by_hand = true;
                w.boot();
            }
            e.events();
            let err = e.install("0.0.2", &fail(Step::Stop)).unwrap_err();
            assert_eq!(
                err.to_string(),
                "install failed at stop: fault injected; rolled back to 0.0.1; \
                 pernixd was running by hand; start it again with pernixd run",
                "{kind:?}"
            );
            let ev = e.events();
            assert!(
                !ev.iter().any(|x| x == "enable" || x == "start"),
                "{kind:?}: {ev:?}"
            );
            assert!(!e.world.borrow().enabled, "{kind:?}: still disabled");
            assert!(!record::read(&e.data).unwrap().enabled, "{kind:?}");
        }
    }

    /// F3: rollback after S8 stops the new daemon even when the manager cannot (`Run` key).
    #[test]
    fn run_key_rollback_halts_new_daemon() {
        for step in [Step::Start, Step::Identity, Step::Record] {
            let e = env_kind("runkey-rb", Kind::RunKey);
            e.install("0.0.1", &Faults::none()).unwrap();
            let before = e.bin_snapshot();
            let err = e.install("0.0.2", &fail(step)).unwrap_err();
            assert_eq!(
                err.to_string(),
                format!("install failed at {step}: fault injected; rolled back to 0.0.1")
            );
            assert_eq!(e.bin_snapshot(), before, "{step}");
            assert_eq!(e.running().as_deref(), Some("0.0.1"), "{step}: old running");
        }
    }

    /// F4: the registration of the record's other manager is disabled, then unregistered,
    /// and its definition file removed.
    #[test]
    fn retire_disables_then_unregisters() {
        let e = env_kind("retire", Kind::TaskScheduler);
        e.install("0.0.1", &Faults::none()).unwrap();
        e.events();
        let mut m = Mgr(Rc::clone(&e.world));
        assert_eq!(retire(&e.def, &mut m), Vec::<String>::new());
        assert_eq!(e.events(), ["disable", "unregister"]);
        assert!(e.world.borrow().registered.is_none());
        assert_eq!(e.unit(), None, "task XML copy removed");
        assert_eq!(
            e.running().as_deref(),
            Some("0.0.1"),
            "never stops the daemon"
        );
        // Disable already removed it (`Run` key): no unregister.
        assert_eq!(retire(&e.def, &mut m), Vec::<String>::new());
        assert_eq!(e.events(), ["disable"]);
    }

    /// F5: a control character in a definition path is refused before anything changes.
    #[test]
    fn control_char_paths_refused() {
        let e = env("ctl");
        e.source("0.0.1");
        let mut def = e.def.clone();
        def.data_dir = Some(e.root.join("a\nb"));
        let plan = Plan {
            from: &e.from,
            bin: &e.bin,
            data: &e.data,
            os: Os::Linux,
            def: &def,
            bytes: b"u",
            run_value: None,
            version: "0.0.1",
            protocol: 2,
            command: "pernix daemon install",
            bounds: FAST,
            probe,
            respect_uninstall: false,
        };
        let mut m = Mgr(Rc::clone(&e.world));
        let err = install(&plan, &mut m, &Dmn(Rc::clone(&e.world)), &Faults::none()).unwrap_err();
        assert!(
            matches!(&err, Failed::Usage(m) if m.starts_with("path holds a control character: ")),
            "{err}"
        );
        assert!(
            !e.bin.path().exists() && !e.data.exists(),
            "nothing changed"
        );
    }

    fn marker(e: &Env) -> PathBuf {
        e.data.join(crate::purge::UNINSTALLED)
    }

    fn write_marker(e: &Env) {
        std::fs::create_dir_all(&e.data).unwrap();
        std::fs::write(marker(e), "uninstalled by pernix daemon uninstall at 1\n").unwrap();
    }

    #[test]
    fn install_clears_marker() {
        let e = env("mk-clear");
        write_marker(&e);
        let r = e.install("0.0.1", &Faults::none()).unwrap();
        assert!(r.fresh && !r.skipped);
        assert!(!marker(&e).exists());
    }

    #[test]
    fn install_marker_remove_error_changes_nothing() {
        let e = env("mk-rmerr");
        e.install("0.0.1", &Faults::none()).unwrap();
        let before = e.bin_snapshot();
        e.events();
        std::fs::create_dir_all(marker(&e).join("x")).unwrap();
        let err = e.install("0.0.2", &Faults::none()).unwrap_err();
        let want = format!(
            "install failed at lock: cannot remove {}: ",
            marker(&e).display()
        );
        assert!(err.to_string().starts_with(&want), "{err}");
        assert!(err.to_string().ends_with("; rolled back to 0.0.1"), "{err}");
        assert_eq!(e.bin_snapshot(), before, "bin dir byte-identical");
        assert_eq!(e.events(), Vec::<String>::new());
        assert_eq!(record::read(&e.data).unwrap().version, "0.0.1");
        assert!(!e.data.join("install.lock.json").exists(), "lock released");
    }

    #[test]
    fn respect_uninstall_skips_with_marker() {
        let e = env("mk-skip");
        write_marker(&e);
        let r = e.install_with("0.0.1", &Faults::none(), true).unwrap();
        assert!(r.skipped && !r.unchanged);
        assert!(marker(&e).is_file(), "marker kept");
        assert!(!e.bin.path().exists(), "no binaries");
        assert!(record::read(&e.data).is_none());
        assert_eq!(e.events(), Vec::<String>::new(), "fake manager saw no op");
        assert!(!e.data.join("install.lock.json").exists(), "lock released");
    }

    #[test]
    fn respect_uninstall_fails_closed_on_unreadable() {
        let e = env("mk-closed");
        std::fs::create_dir_all(marker(&e)).unwrap();
        let err = e.install_with("0.0.1", &Faults::none(), true).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "install failed at lock: cannot read {}: not a regular file; \
                 rolled back to nothing installed",
                marker(&e).display()
            )
        );
        std::fs::remove_dir(marker(&e)).unwrap();
        std::os::unix::fs::symlink("elsewhere", marker(&e)).unwrap();
        let err = e.install_with("0.0.1", &Faults::none(), true).unwrap_err();
        assert!(err.to_string().contains("not a regular file"), "{err}");
        assert!(!e.bin.path().exists(), "nothing installed");
        assert_eq!(e.events(), Vec::<String>::new());
    }

    #[test]
    fn respect_uninstall_without_marker_installs() {
        let e = env("mk-none");
        let r = e.install_with("0.0.1", &Faults::none(), true).unwrap();
        assert!(r.fresh && !r.skipped && !r.unchanged);
        assert_eq!(e.running().as_deref(), Some("0.0.1"));
        let r = e.install_with("0.0.1", &Faults::none(), true).unwrap();
        assert!(r.unchanged && !r.skipped, "R4.5 no-op as plain install");
    }

    #[test]
    fn respect_uninstall_upgrade_unaffected() {
        let e = env("mk-up");
        e.install("0.0.1", &Faults::none()).unwrap();
        let r = e.install_with("0.0.2", &Faults::none(), true).unwrap();
        assert!(!r.skipped && !r.fresh);
        assert_eq!(r.previous.as_deref(), Some("0.0.1"));
        assert_eq!(e.running().as_deref(), Some("0.0.2"));
        assert_eq!(record::read(&e.data).unwrap().version, "0.0.2");
    }

    #[test]
    fn faults_read_only_swap_lines() {
        let d = scratch("faults-read");
        std::fs::write(
            d.join("faults"),
            "fail enable\nswap-fail replace\nswap-fail nope\nstart-noop\n",
        )
        .unwrap();
        assert_eq!(Faults::read(Some(&d)).fail, [Step::Replace]);
        assert!(Faults::read(None).fail.is_empty());
        let _ = std::fs::remove_dir_all(&d);
        let _ = OsStr::new("");
    }
}
