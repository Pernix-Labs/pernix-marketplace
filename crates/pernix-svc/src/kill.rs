//! DS13 identity-checked kill: the last resort after graceful and manager stop. Kills only a
//! pid proven to be the `pernixd` of this data dir; never by name, never via `kill`/`taskkill`.

use std::fmt;
use std::path::Path;

use crate::lock::{InstanceRec, instance_held};
use crate::swap::Daemon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Killed {
    pub pid: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// `run/pernixd.lock` is free: no daemon of this data dir runs.
    LockFree,
    /// `run/pernixd.pid` absent or corrupt.
    NoRecord,
    /// Live start time differs from the record (pid reused).
    StartTime,
    /// Live executable differs from the record.
    Exe,
    /// healthz answers with another pid or boot.
    Boot,
    /// Pid 0 (the process group) or this process.
    Pid,
    /// The pid could not be read or signalled.
    Process(String),
}

impl Reason {
    fn as_str(&self) -> &str {
        match self {
            Reason::LockFree => "lock-free",
            Reason::NoRecord => "no-record",
            Reason::StartTime => "start-time",
            Reason::Exe => "exe",
            Reason::Pid => "pid",
            Reason::Boot => "boot",
            Reason::Process(e) => e,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotProven {
    pub pid: Option<u32>,
    pub reason: Reason,
}

impl fmt::Display for NotProven {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.pid {
            Some(p) => write!(
                f,
                "pernixd pid {p} not proven ({}); stop it by hand",
                self.reason.as_str()
            ),
            None => write!(
                f,
                "pernixd not proven ({}); stop it by hand",
                self.reason.as_str()
            ),
        }
    }
}

impl std::error::Error for NotProven {}

/// Kill the daemon of `data` only when: the instance lock is held, `run/pernixd.pid` exists,
/// the pid is neither 0 nor ours, the live start time and exe equal the record, and healthz is unreachable or answers the
/// record's pid and boot.
pub fn kill_proven(data: &Path, daemon: &dyn Daemon) -> Result<Killed, NotProven> {
    let no = |pid, reason| NotProven { pid, reason };
    match instance_held(data) {
        Ok(true) => {}
        Ok(false) => return Err(no(None, Reason::LockFree)),
        Err(e) => return Err(no(None, Reason::Process(e.to_string()))),
    }
    let rec = InstanceRec::read(data).ok_or_else(|| no(None, Reason::NoRecord))?;
    let pid = Some(rec.pid);
    if rec.pid == 0 || rec.pid == std::process::id() {
        return Err(no(pid, Reason::Pid));
    }
    if let Some(id) = daemon.identity()
        && (id.pid, id.boot) != (rec.pid, rec.boot)
    {
        return Err(no(pid, Reason::Boot));
    }
    imp::kill(&rec).map_err(|reason| no(pid, reason))?;
    Ok(Killed { pid: rec.pid })
}

fn check(
    rec: &InstanceRec,
    start: std::io::Result<u64>,
    exe: std::io::Result<std::path::PathBuf>,
) -> Result<(), Reason> {
    let io = |e: std::io::Error| Reason::Process(e.to_string());
    if start.map_err(io)? != rec.start {
        return Err(Reason::StartTime);
    }
    if exe.map_err(io)? != rec.exe {
        return Err(Reason::Exe);
    }
    Ok(())
}

#[cfg(unix)]
mod imp {
    use super::{Reason, check};
    use crate::lock::InstanceRec;

    pub(super) fn kill(rec: &InstanceRec) -> Result<(), Reason> {
        let pid = libc::pid_t::try_from(rec.pid)
            .map_err(|_| Reason::Process("pid out of range".to_owned()))?;
        check(rec, crate::proc::start(rec.pid), crate::proc::exe(rec.pid))?;
        // Residual race (RK7): the pid could be reused between the check and the syscall.
        #[allow(unsafe_code, reason = "FFI: kill(2) after start-time and exe proof")]
        // SAFETY: plain syscall on a pid value, no memory passed.
        let rc = unsafe { libc::kill(pid, libc::SIGKILL) };
        if rc != 0 {
            return Err(Reason::Process(std::io::Error::last_os_error().to_string()));
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use super::{Reason, check};
    use crate::lock::InstanceRec;

    pub(super) fn kill(rec: &InstanceRec) -> Result<(), Reason> {
        let p = crate::proc::open(rec.pid, true).map_err(|e| Reason::Process(e.to_string()))?;
        check(rec, p.start(), p.exe())?;
        #[allow(unsafe_code, reason = "FFI: TerminateProcess on the proven handle")]
        // SAFETY: `p` is an open handle with PROCESS_TERMINATE, checked above.
        let ok = unsafe { windows_sys::Win32::System::Threading::TerminateProcess(p.0, 1) };
        if ok == 0 {
            return Err(Reason::Process(std::io::Error::last_os_error().to_string()));
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::lock::Instance;
    use crate::lock::tests::scratch;
    use crate::swap::{Identity, StopErr};
    use std::process::{Child, Command};

    struct Sleeper(Child);

    impl Drop for Sleeper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    struct Health(Option<(u32, u64)>);

    impl Daemon for Health {
        fn identity(&self) -> Option<Identity> {
            self.0.map(|(pid, boot)| Identity {
                app: "pernix".to_owned(),
                version: "0.0.1".to_owned(),
                protocol: 2,
                pid,
                boot,
            })
        }
        fn request_stop(&self) -> Result<(), StopErr> {
            Ok(())
        }
        fn gone(&self) -> bool {
            false
        }
    }

    /// Scratch data dir with the instance lock held by this test and a record for a
    /// `/bin/sleep` child.
    fn setup(name: &str) -> (std::path::PathBuf, Instance, Sleeper, InstanceRec) {
        let d = scratch(name);
        let inst = Instance::acquire(&d).unwrap();
        let child = Sleeper(Command::new("/bin/sleep").arg("30").spawn().unwrap());
        let pid = child.0.id();
        let rec = InstanceRec {
            pid,
            start: crate::proc::start(pid).unwrap(),
            exe: crate::proc::exe(pid).unwrap(),
            boot: 99,
        };
        rec.write(&d).unwrap();
        (d, inst, child, rec)
    }

    fn alive(c: &mut Sleeper) -> bool {
        c.0.try_wait().unwrap().is_none()
    }

    #[test]
    fn refused_on_reused_pid_start_time() {
        let (d, _i, mut c, mut rec) = setup("kill-start");
        rec.start += 1;
        rec.write(&d).unwrap();
        let e = kill_proven(&d, &Health(None)).unwrap_err();
        assert_eq!(e.reason, Reason::StartTime);
        assert_eq!(
            e.to_string(),
            format!(
                "pernixd pid {} not proven (start-time); stop it by hand",
                rec.pid
            )
        );
        assert!(alive(&mut c));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refused_on_reused_pid_exe() {
        let (d, _i, mut c, mut rec) = setup("kill-exe");
        rec.exe = "/usr/local/bin/pernixd".into();
        rec.write(&d).unwrap();
        assert_eq!(
            kill_proven(&d, &Health(None)).unwrap_err().reason,
            Reason::Exe
        );
        assert!(alive(&mut c));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refused_without_record() {
        let (d, _i, mut c, _rec) = setup("kill-norec");
        std::fs::remove_file(InstanceRec::path(&d)).unwrap();
        let e = kill_proven(&d, &Health(None)).unwrap_err();
        assert_eq!(
            e,
            NotProven {
                pid: None,
                reason: Reason::NoRecord
            }
        );
        assert!(alive(&mut c));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refused_when_lock_free() {
        let (d, i, mut c, _rec) = setup("kill-free");
        drop(i);
        assert_eq!(
            kill_proven(&d, &Health(None)).unwrap_err().reason,
            Reason::LockFree
        );
        assert!(alive(&mut c));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refused_on_boot_mismatch() {
        let (d, _i, mut c, rec) = setup("kill-boot");
        let e = kill_proven(&d, &Health(Some((rec.pid, rec.boot + 1)))).unwrap_err();
        assert_eq!(e.reason, Reason::Boot);
        let e = kill_proven(&d, &Health(Some((rec.pid + 1, rec.boot)))).unwrap_err();
        assert_eq!(e.reason, Reason::Boot);
        assert!(alive(&mut c));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// F6: pid 0 (the process group) and our own pid are never signalled.
    #[test]
    fn refused_on_pid_zero_or_self() {
        let (d, _i, mut c, mut rec) = setup("kill-pid0");
        for pid in [0, std::process::id()] {
            rec.pid = pid;
            // A wrong start time keeps the pre-fix path harmless (it fails the start check).
            rec.start += 1;
            rec.write(&d).unwrap();
            let e = kill_proven(&d, &Health(None)).unwrap_err();
            assert_eq!(e.reason, Reason::Pid, "{pid}");
        }
        assert!(alive(&mut c));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kills_matching_process() {
        let (d, _i, mut c, rec) = setup("kill-ok");
        assert_eq!(
            kill_proven(&d, &Health(Some((rec.pid, rec.boot)))).unwrap(),
            Killed { pid: rec.pid }
        );
        use std::os::unix::process::ExitStatusExt as _;
        assert_eq!(c.0.wait().unwrap().signal(), Some(libc::SIGKILL));
        let _ = std::fs::remove_dir_all(&d);
    }
}
