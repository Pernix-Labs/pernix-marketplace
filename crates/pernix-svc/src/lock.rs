//! DS8 OS file locks: `<data>/install.lock` (install, uninstall, start, stop, restart) and
//! `<data>/run/pernixd.lock` (single instance, R8). The OS releases both when the holder dies,
//! and a lock held by a live process is never stolen (DQ1 = a). Holder info lives in sidecars
//! (`install.lock.json`, `run/pernixd.pid`) because a locked file is unreadable on Windows.

use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const INSTALL_LOCK: &str = "install.lock";
pub const INSTALL_SIDECAR: &str = "install.lock.json";
pub const RUN_DIR: &str = "run";
pub const INSTANCE_LOCK: &str = "pernixd.lock";
pub const INSTANCE_PID: &str = "pernixd.pid";

/// `install.lock.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Holder {
    pub pid: u32,
    pub command: String,
    /// Unix millis.
    pub started_at: u64,
}

/// Install lock held by a live process. Fields are `None` while the holder has not yet
/// written its sidecar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Busy {
    pub pid: Option<u32>,
    pub command: Option<String>,
    pub age: Option<Duration>,
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("another install is in progress (pid ")?;
        match self.pid {
            Some(p) => write!(f, "{p}")?,
            None => f.write_str("unknown")?,
        }
        write!(
            f,
            ", {}, ",
            self.command.as_deref().unwrap_or("unknown command")
        )?;
        match self.age {
            Some(a) => fmt_age(f, a)?,
            None => f.write_str("age unknown")?,
        }
        f.write_str("); nothing changed")
    }
}

fn fmt_age(f: &mut fmt::Formatter<'_>, a: Duration) -> fmt::Result {
    let s = a.as_secs();
    match s {
        0..60 => write!(f, "{s}s"),
        60..3600 => write!(f, "{}m {}s", s / 60, s % 60),
        _ => write!(f, "{}h {}m", s / 3600, s % 3600 / 60),
    }
}

#[derive(Debug)]
pub enum LockError {
    Busy(Busy),
    Io(io::Error),
}

impl fmt::Display for LockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LockError::Busy(b) => b.fmt(f),
            LockError::Io(e) => write!(f, "install lock: {e}"),
        }
    }
}

impl std::error::Error for LockError {}

impl From<io::Error> for LockError {
    fn from(e: io::Error) -> Self {
        LockError::Io(e)
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// `create_dir_all`, then 0700 on unix.
pub(crate) fn private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// tmp + fsync + rename with `mode` on unix (readers never see a partial file).
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    let mut f = opts.open(&tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        f.set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

fn open_lock(path: &Path) -> io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    opts.open(path)
}

/// `Ok(true)` when we now hold `file`'s lock, `Ok(false)` when another holder has it.
/// A child that another thread is spawning shares every open fd until its exec closes them
/// (measured ≤ 120 µs on macOS), so `WouldBlock` is retried for up to 50 ms before it counts.
fn try_lock(file: &File) -> io::Result<bool> {
    for _ in 0..10 {
        match file.try_lock() {
            Ok(()) => return Ok(true),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
    Ok(false)
}

/// `<data>/install.lock`, held for the life of the value.
#[derive(Debug)]
pub struct InstallLock {
    _file: File,
    sidecar: PathBuf,
}

impl InstallLock {
    /// Takes the lock or reports the live holder. Never steals (DQ1 = a).
    pub fn acquire(data: &Path, command: &str) -> Result<InstallLock, LockError> {
        let file = open_lock(&data.join(INSTALL_LOCK))?;
        let sidecar = data.join(INSTALL_SIDECAR);
        if !try_lock(&file)? {
            return Err(LockError::Busy(busy(&sidecar)));
        }
        let holder = Holder {
            pid: std::process::id(),
            command: command.to_owned(),
            started_at: now_ms(),
        };
        let bytes = serde_json::to_vec(&holder).map_err(io::Error::other)?;
        write_atomic(&sidecar, &bytes, 0o600)?;
        Ok(InstallLock {
            _file: file,
            sidecar,
        })
    }

    /// `acquire`, retried every 100 ms until `bound`; then the last `Busy`.
    pub fn wait(data: &Path, command: &str, bound: Duration) -> Result<InstallLock, LockError> {
        let deadline = Instant::now() + bound;
        loop {
            match Self::acquire(data, command) {
                Err(LockError::Busy(_)) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                r => return r,
            }
        }
    }
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        // Sidecar first; the OS lock goes with `_file` right after.
        let _ = std::fs::remove_file(&self.sidecar);
    }
}

fn busy(sidecar: &Path) -> Busy {
    let h: Option<Holder> = std::fs::read(sidecar)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    match h {
        Some(h) => Busy {
            pid: Some(h.pid),
            command: Some(h.command),
            age: Some(Duration::from_millis(now_ms().saturating_sub(h.started_at))),
        },
        None => Busy {
            pid: None,
            command: None,
            age: None,
        },
    }
}

/// `run/pernixd.pid`: what `kill::kill_proven` checks a live pid against (DS13).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceRec {
    pub pid: u32,
    /// [`crate::proc::start`].
    pub start: u64,
    /// [`crate::proc::exe`].
    pub exe: PathBuf,
    pub boot: u64,
}

impl InstanceRec {
    pub fn path(data: &Path) -> PathBuf {
        data.join(RUN_DIR).join(INSTANCE_PID)
    }

    /// `None` when absent or corrupt.
    pub fn read(data: &Path) -> Option<InstanceRec> {
        std::fs::read(Self::path(data))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
    }

    /// `run/pernixd.pid` names this daemon. `pernixd` publishes it after healthz first answers,
    /// so identity waits on both: a stop right after would refuse the kill (S9, DS13).
    pub fn names(data: &Path, pid: u32, boot: u64) -> bool {
        Self::read(data).is_some_and(|r| (r.pid, r.boot) == (pid, boot))
    }

    pub(crate) fn write(&self, data: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        write_atomic(&Self::path(data), &bytes, 0o600)
    }
}

/// Another `pernixd` holds `run/pernixd.lock`.
#[derive(Debug)]
pub enum InstanceError {
    Held { rec: Option<InstanceRec> },
    Io(io::Error),
}

impl fmt::Display for InstanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstanceError::Held { rec: Some(r) } => write!(f, "already running (pid {})", r.pid),
            InstanceError::Held { rec: None } => f.write_str("already running"),
            InstanceError::Io(e) => write!(f, "instance lock: {e}"),
        }
    }
}

impl std::error::Error for InstanceError {}

/// `<data>/run/pernixd.lock`, held for the daemon's life (R8).
#[derive(Debug)]
pub struct Instance {
    _file: File,
    data: PathBuf,
    published: bool,
}

impl Instance {
    pub fn acquire(data: &Path) -> Result<Instance, InstanceError> {
        let run = data.join(RUN_DIR);
        private_dir(&run).map_err(InstanceError::Io)?;
        let file = open_lock(&run.join(INSTANCE_LOCK)).map_err(InstanceError::Io)?;
        if !try_lock(&file).map_err(InstanceError::Io)? {
            return Err(InstanceError::Held {
                rec: InstanceRec::read(data),
            });
        }
        Ok(Instance {
            _file: file,
            data: data.to_path_buf(),
            published: false,
        })
    }

    /// Writes `run/pernixd.pid` = `{pid, start, exe, boot}` of this process (0600).
    pub fn publish(&mut self, boot: u64) -> io::Result<()> {
        let pid = std::process::id();
        let rec = InstanceRec {
            pid,
            start: crate::proc::start(pid)?,
            exe: crate::proc::exe(pid)?,
            boot,
        };
        rec.write(&self.data)?;
        self.published = true;
        Ok(())
    }

    /// Removes the record but keeps the lock until the process exits, so lock free means exited.
    pub fn hold_until_exit(self) {
        if self.published {
            let _ = std::fs::remove_file(InstanceRec::path(&self.data));
        }
        std::mem::forget(self);
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if self.published {
            let _ = std::fs::remove_file(InstanceRec::path(&self.data));
        }
    }
}

/// `true` when some process holds `<data>/run/pernixd.lock`. Probes with a short-lived lock.
pub fn instance_held(data: &Path) -> io::Result<bool> {
    let path = data.join(RUN_DIR).join(INSTANCE_LOCK);
    let file = match OpenOptions::new().read(true).write(true).open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    Ok(!try_lock(&file)?)
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};

    pub(crate) fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pernix-svc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const HOLD: &str = "PERNIX_SVC_TEST_HOLD";

    /// A child copy of this test binary holding one lock on `data` until killed.
    pub(crate) struct Holding(pub(crate) Child);

    impl Drop for Holding {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub(crate) fn hold(kind: &str, data: &Path) -> Holding {
        let ready = data.join(format!("{kind}.ready"));
        let _ = std::fs::remove_file(&ready);
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "lock::tests::hold_child",
                "--ignored",
                "--test-threads=1",
            ])
            .env_clear()
            .env(HOLD, format!("{kind}:{}", data.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let h = Holding(child);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !ready.exists() {
            assert!(Instant::now() < deadline, "holder never ready");
            std::thread::sleep(Duration::from_millis(20));
        }
        h
    }

    /// Body of the holder child; a no-op unless spawned by [`hold`].
    #[test]
    #[ignore = "helper process for lock tests"]
    fn hold_child() {
        let Some(v) = std::env::var_os(HOLD) else {
            return;
        };
        let v = v.into_string().unwrap();
        let (kind, data) = v.split_once(':').unwrap();
        let data = Path::new(data);
        let _held: Box<dyn std::any::Any> = match kind {
            "install" => Box::new(InstallLock::acquire(data, "pernix daemon install").unwrap()),
            _ => {
                let mut i = Instance::acquire(data).unwrap();
                i.publish(7).unwrap();
                Box::new(i)
            }
        };
        std::fs::write(data.join(format!("{kind}.ready")), b"").unwrap();
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn install_acquire_sidecar_and_release() {
        let d = scratch("lock-own");
        let l = InstallLock::acquire(&d, "pernix daemon stop").unwrap();
        let h: Holder =
            serde_json::from_slice(&std::fs::read(d.join(INSTALL_SIDECAR)).unwrap()).unwrap();
        assert_eq!(h.pid, std::process::id());
        assert_eq!(h.command, "pernix daemon stop");
        assert!(now_ms() - h.started_at < 60_000);
        {
            use std::os::unix::fs::PermissionsExt as _;
            let m = std::fs::metadata(d.join(INSTALL_SIDECAR)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
            let m = std::fs::metadata(d.join(INSTALL_LOCK)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
        }
        // A second open file description in this process is a second holder.
        match InstallLock::acquire(&d, "x") {
            Err(LockError::Busy(b)) => assert_eq!(b.pid, Some(std::process::id())),
            other => panic!("{other:?}"),
        }
        drop(l);
        assert!(!d.join(INSTALL_SIDECAR).exists());
        InstallLock::acquire(&d, "x").unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn install_busy_never_stolen() {
        let d = scratch("lock-stolen");
        let mut holder = hold("install", &d);
        let two_h_ago = now_ms() - 2 * 3600 * 1000;
        let rec = Holder {
            pid: holder.0.id(),
            command: "pernix daemon install".to_owned(),
            started_at: two_h_ago,
        };
        std::fs::write(d.join(INSTALL_SIDECAR), serde_json::to_vec(&rec).unwrap()).unwrap();
        for _ in 0..3 {
            match InstallLock::acquire(&d, "pernix daemon install") {
                Err(LockError::Busy(b)) => {
                    assert_eq!(b.pid, Some(holder.0.id()));
                    assert!(b.age.unwrap() >= Duration::from_secs(2 * 3600));
                }
                other => panic!("stolen: {other:?}"),
            }
        }
        assert!(holder.0.try_wait().unwrap().is_none(), "holder alive");
        match InstallLock::wait(&d, "x", Duration::from_millis(300)) {
            Err(LockError::Busy(_)) => {}
            other => panic!("{other:?}"),
        }
        // Holder death frees the lock.
        holder.0.kill().unwrap();
        holder.0.wait().unwrap();
        InstallLock::acquire(&d, "x").unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn busy_message_names_pid_command_age() {
        let b = Busy {
            pid: Some(4242),
            command: Some("pernix daemon install".to_owned()),
            age: Some(Duration::from_secs(2 * 3600 + 3 * 60 + 4)),
        };
        assert_eq!(
            b.to_string(),
            "another install is in progress (pid 4242, pernix daemon install, 2h 3m); nothing changed"
        );
        let b = Busy {
            age: Some(Duration::from_secs(125)),
            ..b
        };
        assert_eq!(
            b.to_string(),
            "another install is in progress (pid 4242, pernix daemon install, 2m 5s); nothing changed"
        );
        let b = Busy {
            age: Some(Duration::from_millis(9_900)),
            ..b
        };
        assert!(b.to_string().contains(", 9s); nothing changed"));
        let b = Busy {
            pid: None,
            command: None,
            age: None,
        };
        assert_eq!(
            b.to_string(),
            "another install is in progress (pid unknown, unknown command, age unknown); nothing changed"
        );
    }

    #[test]
    fn instance_held_rec_publish_and_holder_death() {
        let d = scratch("lock-instance");
        assert!(!instance_held(&d).unwrap());
        let mut holder = hold("instance", &d);
        assert!(instance_held(&d).unwrap());
        match Instance::acquire(&d) {
            Err(InstanceError::Held { rec: Some(r) }) => {
                assert_eq!(r.pid, holder.0.id());
                assert_eq!(r.boot, 7);
                assert_eq!(r.start, crate::proc::start(r.pid).unwrap());
                assert_eq!(r.exe, crate::proc::exe(r.pid).unwrap());
            }
            other => panic!("{other:?}"),
        }
        holder.0.kill().unwrap();
        holder.0.wait().unwrap();
        assert!(!instance_held(&d).unwrap());
        let mut i = Instance::acquire(&d).unwrap();
        assert!(instance_held(&d).unwrap());
        i.publish(0xabc).unwrap();
        let me = std::process::id();
        assert_eq!(
            InstanceRec::read(&d).unwrap(),
            InstanceRec {
                pid: me,
                start: crate::proc::start(me).unwrap(),
                exe: crate::proc::exe(me).unwrap(),
                boot: 0xabc,
            }
        );
        {
            use std::os::unix::fs::PermissionsExt as _;
            let m = std::fs::metadata(InstanceRec::path(&d)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
            let m = std::fs::metadata(d.join(RUN_DIR)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o700);
        }
        drop(i);
        assert!(InstanceRec::read(&d).is_none(), "removed on drop");
        assert!(!instance_held(&d).unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }
}
