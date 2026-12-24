//! R6 / DS5 stop, start, restart. Stop order: disable, graceful stop request, manager stop,
//! identity-checked kill, so no manager restarts the daemon in between (Q2).

use std::fmt;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::kill::{NotProven, kill_proven};
use crate::lock::{Busy, InstallLock, InstanceRec, LockError};
use crate::manager::{Def, Kind, Manager, SvcError};
use crate::record::{self, Record};
use crate::swap::{Daemon, Identity};

/// Waits (design "Stop, start, restart" and S9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// After the stop request.
    pub graceful: Duration,
    /// After `Manager::stop`.
    pub manager: Duration,
    /// After the kill.
    pub kill: Duration,
    /// For the identity answer after start.
    pub identity: Duration,
    pub poll: Duration,
}

impl Bounds {
    pub const DEFAULT: Bounds = Bounds {
        graceful: Duration::from_secs(10),
        manager: Duration::from_secs(5),
        kill: Duration::from_secs(5),
        identity: Duration::from_secs(15),
        poll: Duration::from_millis(100),
    };

    /// Test bound, honoured only by fake builds: hang waits shrink, identity and poll stay.
    pub const FAST: Bounds = Bounds {
        graceful: Duration::from_secs(1),
        manager: Duration::from_secs(1),
        kill: Duration::from_secs(2),
        identity: Duration::from_secs(15),
        poll: Duration::from_millis(100),
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Nothing answered and the instance lock was free.
    NotRunning,
    Graceful,
    Manager,
    Killed(u32),
}

#[derive(Debug)]
pub enum OpError {
    /// No install record.
    NotInstalled,
    Busy(Busy),
    Svc(SvcError),
    NotProven(NotProven),
    Io(io::Error),
    /// `what` did not happen within its bound.
    Timeout(&'static str),
}

impl fmt::Display for OpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpError::NotInstalled => f.write_str("not installed; run pernix daemon install"),
            OpError::Busy(b) => b.fmt(f),
            OpError::Svc(e) => e.fmt(f),
            OpError::NotProven(e) => e.fmt(f),
            OpError::Io(e) => e.fmt(f),
            OpError::Timeout(what) => write!(
                f,
                "pernixd did not {what} in time; run pernix daemon status"
            ),
        }
    }
}

impl std::error::Error for OpError {}

impl From<SvcError> for OpError {
    fn from(e: SvcError) -> Self {
        OpError::Svc(e)
    }
}

impl From<io::Error> for OpError {
    fn from(e: io::Error) -> Self {
        OpError::Io(e)
    }
}

impl From<LockError> for OpError {
    fn from(e: LockError) -> Self {
        match e {
            LockError::Busy(b) => OpError::Busy(b),
            LockError::Io(e) => OpError::Io(e),
        }
    }
}

/// What a verb acts on.
#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
    pub data: &'a Path,
    pub def: &'a Def,
    /// For the install lock sidecar.
    pub command: &'a str,
    pub bounds: Bounds,
}

fn wait_gone(daemon: &dyn Daemon, bound: Duration, poll: Duration) -> bool {
    let deadline = Instant::now() + bound;
    loop {
        if daemon.gone() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(poll);
    }
}

/// launchd only: `bootout` returns before launchd has removed the job, and `bootstrap` fails
/// with EIO (5) while the label is still loaded. Polls `query` (launchd `print`) until the
/// label is gone. The ceiling, `manager` + `kill` (10 s by default), is a chosen bound and is
/// not derived from the daemon: no measured unload time exists. `state` ends the error and
/// says what the caller left behind.
pub(crate) fn wait_unloaded(
    op: &'static str,
    def: &Def,
    mgr: &mut dyn Manager,
    b: Bounds,
    state: &str,
) -> Result<(), SvcError> {
    if def.kind != Kind::Launchd {
        return Ok(());
    }
    let t0 = Instant::now();
    let deadline = t0 + b.manager + b.kill;
    let mut queries = 0u32;
    loop {
        queries += 1;
        if !mgr.query(def)?.loaded {
            return Ok(());
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(b.poll);
    }
    Err(SvcError::Op {
        op,
        detail: format!(
            "launchd label {} still loaded after bootout ({queries} queries in {} ms); {state}",
            def.name,
            t0.elapsed().as_millis()
        ),
    })
}

/// Graceful request (when healthz answers), then manager stop, then `kill_proven`. No disable:
/// callers disable first (stop, install S4) or unregister after (uninstall).
pub(crate) fn halt(
    data: &Path,
    def: &Def,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
    b: Bounds,
) -> Result<Stopped, OpError> {
    halt_by(data, def, mgr, daemon, b).map(|(s, _)| s)
}

/// [`halt`], and whether the manager stop ran and succeeded.
fn halt_by(
    data: &Path,
    def: &Def,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
    b: Bounds,
) -> Result<(Stopped, bool), OpError> {
    let answers = daemon.identity().is_some();
    if !answers && daemon.gone() {
        return Ok((Stopped::NotRunning, false));
    }
    if answers && daemon.request_stop().is_ok() && wait_gone(daemon, b.graceful, b.poll) {
        return Ok((Stopped::Graceful, false));
    }
    // A manager stop error (not loaded, run key) leaves the kill path.
    let by_mgr = mgr.stop(def).is_ok();
    if wait_gone(daemon, b.manager, b.poll) {
        return Ok((Stopped::Manager, by_mgr));
    }
    let k = kill_proven(data, daemon).map_err(OpError::NotProven)?;
    if wait_gone(daemon, b.kill, b.poll) {
        return Ok((Stopped::Killed(k.pid), by_mgr));
    }
    Err(OpError::Timeout("exit after kill"))
}

/// Record check before the lock, so a missing data dir or record creates nothing; re-read
/// under the lock.
fn installed(t: &Target<'_>) -> Result<(InstallLock, Record), OpError> {
    record::read(t.data).ok_or(OpError::NotInstalled)?;
    let lock = InstallLock::acquire(t.data, t.command)?;
    let rec = record::read(t.data).ok_or(OpError::NotInstalled)?;
    Ok((lock, rec))
}

fn set_enabled(data: &Path, rec: &mut Record, on: bool) -> Result<(), OpError> {
    rec.enabled = on;
    Ok(record::write(data, rec)?)
}

fn stop_locked(
    t: &Target<'_>,
    rec: &mut Record,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
) -> Result<Stopped, OpError> {
    mgr.disable(t.def)?;
    set_enabled(t.data, rec, false)?;
    let (s, by_mgr) = halt_by(t.data, t.def, mgr, daemon, t.bounds)?;
    // The manager stop is a launchd `bootout`: wait until it finished, so a start (now or a
    // later `pernix daemon start`) cannot bootstrap and kickstart a label still unloading. A
    // failed `bootout` left the label loaded: nothing to wait for.
    if by_mgr {
        wait_unloaded(
            "stop",
            t.def,
            mgr,
            t.bounds,
            "pernixd is stopped and disabled (enabled=false); run pernix daemon start",
        )?;
    }
    Ok(s)
}

fn start_locked(
    t: &Target<'_>,
    rec: &mut Record,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
) -> Result<Identity, OpError> {
    mgr.enable(t.def)?;
    set_enabled(t.data, rec, true)?;
    mgr.start(t.def)?;
    let deadline = Instant::now() + t.bounds.identity;
    loop {
        if let Some(id) = daemon
            .identity()
            .filter(|i| i.app == "pernix" && InstanceRec::names(t.data, i.pid, i.boot))
        {
            return Ok(id);
        }
        if Instant::now() >= deadline {
            return Err(OpError::Timeout("answer after start"));
        }
        std::thread::sleep(t.bounds.poll);
    }
}

/// `pernix daemon stop`: lock, disable, record `enabled=false`, then [`halt`].
pub fn stop(
    t: &Target<'_>,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
) -> Result<Stopped, OpError> {
    let (_lock, mut rec) = installed(t)?;
    stop_locked(t, &mut rec, mgr, daemon)
}

/// `pernix daemon start`: lock, enable, record `enabled=true`, start, identity.
pub fn start(
    t: &Target<'_>,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
) -> Result<Identity, OpError> {
    let (_lock, mut rec) = installed(t)?;
    start_locked(t, &mut rec, mgr, daemon)
}

/// `pernix daemon restart`: stop then start under one lock.
pub fn restart(
    t: &Target<'_>,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
) -> Result<(Stopped, Identity), OpError> {
    let (_lock, mut rec) = installed(t)?;
    let s = stop_locked(t, &mut rec, mgr, daemon)?;
    let id = start_locked(t, &mut rec, mgr, daemon)?;
    Ok((s, id))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::lock::{Instance, instance_held};
    use crate::manager::{Kind, State};
    use crate::swap::StopErr;
    use crate::swap::tests::{Dmn, FAST, Mgr, env};
    use std::cell::RefCell;
    use std::process::{Child, Command};
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<String>>>;

    /// Records ops; `stop` never stops anything (the hang path).
    struct HangMgr {
        log: Log,
        data: std::path::PathBuf,
    }

    impl Manager for HangMgr {
        fn register(&mut self, _: &Def, _: &[u8]) -> Result<(), SvcError> {
            unreachable!()
        }
        fn unregister(&mut self, _: &Def) -> Result<(), SvcError> {
            unreachable!()
        }
        fn enable(&mut self, _: &Def) -> Result<(), SvcError> {
            self.log.borrow_mut().push("enable".into());
            Ok(())
        }
        fn disable(&mut self, _: &Def) -> Result<(), SvcError> {
            let mut l = self.log.borrow_mut();
            if InstallLock::acquire(&self.data, "probe").is_err() {
                l.push("lock".into());
            }
            l.push("disable".into());
            Ok(())
        }
        fn start(&mut self, _: &Def) -> Result<(), SvcError> {
            unreachable!()
        }
        fn stop(&mut self, _: &Def) -> Result<(), SvcError> {
            self.log.borrow_mut().push("stop".into());
            Ok(())
        }
        fn query(&mut self, _: &Def) -> Result<State, SvcError> {
            unreachable!()
        }
    }

    /// A `/bin/sleep` child standing in for `pernixd`, its instance record and lock.
    struct FakeDaemon {
        log: Log,
        data: std::path::PathBuf,
        child: RefCell<Child>,
        rec: InstanceRec,
        hang: bool,
        stopped: RefCell<bool>,
    }

    impl Daemon for FakeDaemon {
        fn identity(&self) -> Option<Identity> {
            let mut l = self.log.borrow_mut();
            if !l.iter().any(|e| e.starts_with("record"))
                && record::read(&self.data).is_some_and(|r| !r.enabled)
            {
                l.push("record enabled=false".into());
            }
            l.push("identity".into());
            (!*self.stopped.borrow()).then(|| Identity {
                app: "pernix".into(),
                version: "0.0.1".into(),
                protocol: 2,
                pid: self.rec.pid,
                boot: self.rec.boot,
            })
        }
        fn request_stop(&self) -> Result<(), StopErr> {
            self.log.borrow_mut().push("request_stop".into());
            if !self.hang {
                *self.stopped.borrow_mut() = true;
            }
            Ok(())
        }
        fn gone(&self) -> bool {
            if !self.hang {
                self.log.borrow_mut().push("gone".into());
                return true;
            }
            let dead = self.child.borrow_mut().try_wait().unwrap().is_some();
            if dead && !self.log.borrow().iter().any(|e| e == "kill") {
                self.log.borrow_mut().push("kill".into());
            }
            dead
        }
    }

    impl Drop for FakeDaemon {
        fn drop(&mut self) {
            let c = self.child.get_mut();
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn run(hang: bool) -> Vec<String> {
        let e = env("stop-order");
        e.install("0.0.1", &crate::swap::Faults::none()).unwrap();
        let _inst = Instance::acquire(&e.data).unwrap();
        let child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        let rec = InstanceRec {
            pid,
            start: crate::proc::start(pid).unwrap(),
            exe: crate::proc::exe(pid).unwrap(),
            boot: 5,
        };
        rec.write(&e.data).unwrap();
        let log: Log = Rc::default();
        let mut m = HangMgr {
            log: Rc::clone(&log),
            data: e.data.clone(),
        };
        let d = FakeDaemon {
            log: Rc::clone(&log),
            data: e.data.clone(),
            child: RefCell::new(child),
            rec,
            hang,
            stopped: RefCell::new(false),
        };
        let t = Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon stop",
            bounds: Bounds {
                kill: Duration::from_secs(5),
                ..FAST
            },
        };
        let s = stop(&t, &mut m, &d).unwrap();
        assert_eq!(
            s,
            if hang {
                Stopped::Killed(pid)
            } else {
                Stopped::Graceful
            }
        );
        assert!(!record::read(&e.data).unwrap().enabled);
        assert!(instance_held(&e.data).unwrap(), "the test still holds it");
        log.take()
    }

    #[test]
    fn disable_before_request_stop() {
        assert_eq!(
            run(false),
            [
                "lock",
                "disable",
                "record enabled=false",
                "identity",
                "request_stop",
                "gone"
            ]
        );
        assert_eq!(
            run(true),
            [
                "lock",
                "disable",
                "record enabled=false",
                "identity",
                "request_stop",
                "stop",
                "identity",
                "kill"
            ]
        );
    }

    #[test]
    fn not_installed_and_busy() {
        let e = env("stop-none");
        std::fs::create_dir_all(&e.data).unwrap();
        let mut m = Mgr(Rc::clone(&e.world));
        let d = Dmn(Rc::clone(&e.world));
        let t = Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon stop",
            bounds: FAST,
        };
        let err = stop(&t, &mut m, &d).unwrap_err();
        assert_eq!(err.to_string(), "not installed; run pernix daemon install");
        assert!(matches!(start(&t, &mut m, &d), Err(OpError::NotInstalled)));
        e.install("0.0.1", &crate::swap::Faults::none()).unwrap();
        let _held = InstallLock::acquire(&e.data, "pernix daemon install").unwrap();
        assert!(matches!(restart(&t, &mut m, &d), Err(OpError::Busy(_))));
    }

    #[test]
    fn not_installed_without_data_dir() {
        let e = env("stop-nodir");
        assert!(!e.data.exists());
        let mut m = Mgr(Rc::clone(&e.world));
        let d = Dmn(Rc::clone(&e.world));
        let t = Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon stop",
            bounds: FAST,
        };
        assert!(matches!(stop(&t, &mut m, &d), Err(OpError::NotInstalled)));
        assert!(matches!(start(&t, &mut m, &d), Err(OpError::NotInstalled)));
        assert!(matches!(
            restart(&t, &mut m, &d),
            Err(OpError::NotInstalled)
        ));
        assert!(!e.data.exists(), "no data dir created");
        assert!(e.world.borrow().events.is_empty());
    }

    /// launchd restart after a manager stop (`bootout`): start waits until the label is gone.
    #[test]
    fn launchd_restart_waits_for_unload() {
        let e = crate::swap::tests::env_kind("stop-ld", Kind::Launchd);
        e.install("0.0.1", &crate::swap::Faults::none()).unwrap();
        {
            let mut w = e.world.borrow_mut();
            w.unload_polls = 3;
            w.ignore_stop = true;
        }
        let mut m = Mgr(Rc::clone(&e.world));
        let d = Dmn(Rc::clone(&e.world));
        let t = Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon restart",
            bounds: FAST,
        };
        let (s, id) = restart(&t, &mut m, &d).unwrap();
        assert_eq!((s, id.version.as_str()), (Stopped::Manager, "0.0.1"));
        let w = e.world.borrow();
        assert!(!w.started_while_unloading);
        assert!(w.registered.is_some() && w.running.is_some());
    }

    /// `pernix daemon stop` through the manager (`bootout`), then `pernix daemon start`: stop
    /// returns only once the label is gone, so start cannot race the unload.
    #[test]
    fn launchd_stop_waits_for_unload() {
        let e = crate::swap::tests::env_kind("stop-ld2", Kind::Launchd);
        e.install("0.0.1", &crate::swap::Faults::none()).unwrap();
        {
            let mut w = e.world.borrow_mut();
            w.unload_polls = 3;
            w.ignore_stop = true;
        }
        let mut m = Mgr(Rc::clone(&e.world));
        let d = Dmn(Rc::clone(&e.world));
        let t = Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon stop",
            bounds: FAST,
        };
        assert_eq!(stop(&t, &mut m, &d).unwrap(), Stopped::Manager);
        assert_eq!(start(&t, &mut m, &d).unwrap().version, "0.0.1");
        assert!(!e.world.borrow().started_while_unloading);
    }

    /// The label never leaves launchd: restart fails and says the daemon is stopped and
    /// disabled.
    #[test]
    fn launchd_restart_unload_timeout_says_stopped() {
        let e = crate::swap::tests::env_kind("stop-ld3", Kind::Launchd);
        e.install("0.0.1", &crate::swap::Faults::none()).unwrap();
        {
            let mut w = e.world.borrow_mut();
            w.unload_polls = u32::MAX;
            w.ignore_stop = true;
        }
        let mut m = Mgr(Rc::clone(&e.world));
        let d = Dmn(Rc::clone(&e.world));
        let t = Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon restart",
            bounds: FAST,
        };
        let err = restart(&t, &mut m, &d).unwrap_err().to_string();
        assert!(
            err.ends_with(
                "pernixd is stopped and disabled (enabled=false); run pernix daemon start"
            ),
            "{err}"
        );
        assert!(!record::read(&e.data).unwrap().enabled);
        assert!(e.world.borrow().running.is_none());
    }

    #[test]
    fn stop_start_restart_through_manager() {
        let e = env("stop-cycle");
        e.install("0.0.1", &crate::swap::Faults::none()).unwrap();
        e.world.borrow_mut().events.clear();
        let mut m = Mgr(Rc::clone(&e.world));
        let d = Dmn(Rc::clone(&e.world));
        let t = Target {
            data: &e.data,
            def: &e.def,
            command: "pernix daemon stop",
            bounds: FAST,
        };
        assert_eq!(stop(&t, &mut m, &d).unwrap(), Stopped::Graceful);
        assert_eq!(stop(&t, &mut m, &d).unwrap(), Stopped::NotRunning);
        assert!(!e.world.borrow().enabled, "stop persists: disabled");
        assert!(
            m.start(&e.def).is_err(),
            "a relogin start refuses while disabled"
        );
        let id = start(&t, &mut m, &d).unwrap();
        assert_eq!(id.version, "0.0.1");
        assert!(record::read(&e.data).unwrap().enabled);
        let (s, id2) = restart(&t, &mut m, &d).unwrap();
        assert_eq!(s, Stopped::Graceful);
        assert_ne!(id.boot, id2.boot);
        assert_eq!(
            std::mem::take(&mut e.world.borrow_mut().events),
            [
                "disable",
                "request_stop",
                "disable",
                "start",
                "enable",
                "start",
                "disable",
                "request_stop",
                "enable",
                "start"
            ]
        );
        assert_eq!(e.def.kind, Kind::Systemd);
    }
}
