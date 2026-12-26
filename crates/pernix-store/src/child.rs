//! Child process runner shared by git, `gh` and the assist run: timeout or cancel kill, reap,
//! pipe drain with grandchild grace, no console window on Windows. [`spawn`] with `tree` kills
//! the whole process tree: own process group on Unix, job object with kill on close on Windows.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(20);
/// Exit check spacing once both pipes hit EOF: exit is imminent, so poll tightly.
const EXIT_POLL: Duration = Duration::from_micros(200);
/// How long a finished child's pipes may stay open (a grandchild holds them) before we stop
/// waiting and return what was drained.
pub(crate) const DRAIN_GRACE: Duration = Duration::from_secs(1);
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// `limit` that never ends the run: only exit or `cancel` do.
pub const NO_LIMIT: Duration = Duration::MAX;

/// What a finished child left behind.
#[derive(Debug)]
pub struct Out {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Runs to exit, `limit` or `cancel`; `Ok(None)` = killed and reaped. Pipes drain on detached
/// threads and are awaited at most `DRAIN_GRACE` after exit, so a grandchild that keeps them open
/// (an ssh ControlMaster) cannot stall the call.
pub fn run(
    cmd: Command,
    input: Option<&[u8]>,
    limit: Duration,
    cancel: Option<&AtomicBool>,
) -> std::io::Result<Option<Out>> {
    spawn(cmd, input, false)?.wait(limit, cancel)
}

/// A started child; [`Spawned::wait`] reaps it.
pub struct Spawned {
    child: Child,
    eof: Receiver<()>,
    stdout: Arc<Mutex<Buf>>,
    stderr: Arc<Mutex<Buf>>,
    tree: Option<tree::Tree>,
}

/// Starts `cmd` with piped stdout and stderr, `input` written to stdin. `tree`: every process it
/// starts ends with it, on kill and on exit.
pub fn spawn(mut cmd: Command, input: Option<&[u8]>, tree: bool) -> std::io::Result<Spawned> {
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW | if tree { tree::SUSPENDED } else { 0 });
    }
    #[cfg(unix)]
    if tree {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn()?;
    let tree = if tree {
        Some(tree::Tree::adopt(&mut child)?)
    } else {
        None
    };
    let (eof_tx, eof) = mpsc::channel();
    let stdout = drain(child.stdout.take(), eof_tx.clone());
    let stderr = drain(child.stderr.take(), eof_tx);
    if let (Some(mut pipe), Some(bytes)) = (child.stdin.take(), input) {
        let bytes = bytes.to_vec();
        // Detached: write errors (child exited early) surface as the child's own exit status, and
        // a grandchild holding stdin must not stall the call.
        thread::spawn(move || drop(pipe.write_all(&bytes)));
    }
    Ok(Spawned {
        child,
        eof,
        stdout,
        stderr,
        tree,
    })
}

impl Spawned {
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Runs to exit, `limit` ([`NO_LIMIT`]: none) or `cancel`; `Ok(None)` = killed and reaped.
    pub fn wait(
        mut self,
        limit: Duration,
        cancel: Option<&AtomicBool>,
    ) -> std::io::Result<Option<Out>> {
        let waited = wait(
            &mut self.child,
            &self.eof,
            limit,
            cancel,
            self.tree.as_ref(),
        );
        // `wait` failed before the reap: the leader's pid still holds the group id.
        if let (Err(_), Some(t)) = (&waited, &self.tree) {
            t.kill();
        }
        let Some(code) = waited? else {
            return Ok(None);
        };
        // Both drains done disconnects the channel; a held pipe times out instead.
        let _ = self.eof.recv_timeout(DRAIN_GRACE);
        let take = |b: &Arc<Mutex<Buf>>| {
            std::mem::take(&mut b.lock().unwrap_or_else(|e| e.into_inner()).0)
        };
        Ok(Some(Out {
            code,
            stdout: take(&self.stdout),
            stderr: take(&self.stderr),
        }))
    }
}

/// Drained pipe bytes, zeroed on drop: output never taken (a killed token read) is not left in
/// freed memory.
#[derive(Default)]
pub(crate) struct Buf(pub(crate) Vec<u8>);

impl Drop for Buf {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

/// Reads `pipe` to EOF into the shared buffer; dropping `eof` at the end wakes `wait`.
fn drain(pipe: Option<impl Read + Send + 'static>, eof: Sender<()>) -> Arc<Mutex<Buf>> {
    let buf = Arc::new(Mutex::new(Buf::default()));
    let out = Arc::clone(&buf);
    thread::spawn(move || {
        if let Some(mut p) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match p.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => out
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .0
                        .extend_from_slice(&chunk[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            chunk.fill(0);
            std::hint::black_box(&chunk);
        }
        drop(eof);
    });
    buf
}

/// Sleeps until both pipes close (the child is exiting) or 20 ms pass, then checks for exit;
/// kills at `limit` or once `cancel` is set and returns `None`. No fixed floor per call.
fn wait(
    child: &mut Child,
    eof: &Receiver<()>,
    limit: Duration,
    cancel: Option<&AtomicBool>,
    tree: Option<&tree::Tree>,
) -> std::io::Result<Option<Option<i32>>> {
    let start = Instant::now();
    loop {
        let exited = match tree {
            Some(t) => t.exited(child)?,
            None => child.try_wait()?.is_some(),
        };
        if exited {
            // What the child left running ends with it, before the reap: once reaped, the
            // group id may belong to an unrelated new group.
            if let Some(t) = tree {
                t.kill();
            }
            return Ok(Some(child.wait()?.code()));
        }
        let left = limit.saturating_sub(start.elapsed());
        if left.is_zero() || cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            // The tree before the reap: an unreaped leader keeps its group id from reuse.
            match tree {
                Some(t) => t.kill(),
                None => drop(child.kill()),
            }
            let _ = child.wait();
            return Ok(None);
        }
        match eof.recv_timeout(left.min(POLL)) {
            Err(RecvTimeoutError::Disconnected) => thread::sleep(left.min(EXIT_POLL)),
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Unix: the child leads its own process group, kill goes to the group.
#[cfg(unix)]
#[allow(unsafe_code, reason = "libc FFI: kill of a process group")]
mod tree {
    use std::process::Child;

    pub(super) struct Tree(libc::pid_t);

    impl Tree {
        pub(super) fn adopt(child: &mut Child) -> std::io::Result<Tree> {
            libc::pid_t::try_from(child.id())
                .map(Tree)
                .map_err(std::io::Error::other)
        }

        /// Leader exited, not reaped (`WNOWAIT`): its pid, so the group id, stays taken.
        pub(super) fn exited(&self, _: &mut Child) -> std::io::Result<bool> {
            // SAFETY: all-zero is a valid value of this plain C struct.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let id = libc::id_t::try_from(self.0).map_err(std::io::Error::other)?;
            let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
            // SAFETY: `info` lives for the call.
            if unsafe { libc::waitid(libc::P_PID, id, &mut info, flags) } != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // SAFETY: zeroed above, set by a reported child: a zero pid means none.
            Ok(unsafe { info.si_pid() } != 0)
        }

        /// SIGKILL to the group. Only while the leader is unreaped: its pid keeps the group id
        /// from reuse. An empty group gets `ESRCH`, ignored.
        pub(super) fn kill(&self) {
            kill_group(self.0);
        }
    }

    /// SIGKILL to group `pgid`.
    pub(crate) fn kill_group(pgid: libc::pid_t) {
        // SAFETY: plain syscall on a pid value, no memory passed.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
    }
}

#[cfg(unix)]
pub(crate) use tree::kill_group;

/// Windows: a job object with kill on close. The child starts suspended and runs only once it
/// is in the job, so nothing it starts escapes.
#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 FFI: job object, thread resume")]
mod tree {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, QueryInformationJobObject,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_SUSPENDED, INFINITE, OpenProcess, OpenThread, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, ResumeThread, THREAD_SUSPEND_RESUME, WaitForSingleObject,
    };

    pub(super) const SUSPENDED: u32 = CREATE_SUSPENDED;

    impl Tree {
        /// Not a reap: the job kills by handle, so no pid reuse can be hit.
        pub(super) fn exited(&self, child: &mut Child) -> io::Result<bool> {
            Ok(child.try_wait()?.is_some())
        }
    }

    /// Owned handle, closed on drop.
    struct Owned(HANDLE);

    // SAFETY: a kernel handle is usable from any thread.
    unsafe impl Send for Owned {}

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: we own the handle and close it once.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Dropping it closes the job, which kills every process still in it.
    pub(super) struct Tree(Owned);

    impl Tree {
        /// Puts the suspended `child` into a new job, then resumes it. Any failure kills it.
        pub(super) fn adopt(child: &mut Child) -> io::Result<Tree> {
            let r = Self::job().and_then(|job| {
                // SAFETY: both handles are valid for the call.
                if unsafe { AssignProcessToJobObject(job.0.0, child.as_raw_handle() as HANDLE) }
                    == 0
                {
                    return Err(io::Error::last_os_error());
                }
                resume(child.id())?;
                Ok(job)
            });
            if r.is_err() {
                let _ = child.kill();
                let _ = child.wait();
            }
            r
        }

        fn job() -> io::Result<Tree> {
            // SAFETY: null attributes and name are allowed.
            let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Tree(Owned(h));
            // SAFETY: all-zero is a valid value of this plain C struct.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `info` lives for the call and the size matches its type.
            let ok = unsafe {
                SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast::<c_void>(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        /// Kills every process in the job and blocks until each has exited, no sleep: the
        /// kill is asynchronous, and a dying member still holds its cwd and open files.
        pub(super) fn kill(&self) {
            let job = self.0.0;
            loop {
                // SAFETY: valid job handle. Each round: a member may have started one mid-kill.
                unsafe { TerminateJobObject(job, 1) };
                let mut ids = Ids {
                    _assigned: 0,
                    listed: 0,
                    ids: [0; 64],
                };
                // SAFETY: `ids` lives for the call and the size matches it. Over 64 members the
                // call fails but fills the first 64; the next round gets the rest.
                unsafe {
                    QueryInformationJobObject(
                        job,
                        JobObjectBasicProcessIdList,
                        (&raw mut ids).cast::<c_void>(),
                        size_of::<Ids>() as u32,
                        std::ptr::null_mut(),
                    )
                };
                let listed = ids.ids.len().min(ids.listed as usize);
                let mut alive = false;
                for &pid in &ids.ids[..listed] {
                    let Ok(pid) = u32::try_from(pid) else {
                        continue;
                    };
                    // SAFETY: plain call; a null handle (process gone) is checked below.
                    let h = unsafe {
                        OpenProcess(
                            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                            0,
                            pid,
                        )
                    };
                    if h.is_null() {
                        continue;
                    }
                    let h = Owned(h);
                    let mut inside = 0;
                    // SAFETY: valid handles, `inside` lives for the call. A pid reused outside the
                    // job is never waited on.
                    if unsafe { IsProcessInJob(h.0, job, &mut inside) } == 0 || inside == 0 {
                        continue;
                    }
                    // SAFETY: valid handle with synchronize access.
                    if unsafe { WaitForSingleObject(h.0, 0) } == WAIT_TIMEOUT {
                        alive = true;
                        // SAFETY: as above. The handle is signaled after the handle table closes.
                        unsafe { WaitForSingleObject(h.0, INFINITE) };
                    }
                }
                if !alive {
                    return;
                }
            }
        }
    }

    /// `JOBOBJECT_BASIC_PROCESS_ID_LIST` with room for 64 ids.
    #[repr(C)]
    struct Ids {
        _assigned: u32,
        listed: u32,
        ids: [usize; 64],
    }

    /// Resumes the one thread of a process started suspended; std keeps no handle to it.
    fn resume(pid: u32) -> io::Result<()> {
        // SAFETY: snapshot of all threads; the handle is closed by `Owned`.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snap == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snap = Owned(snap);
        // SAFETY: all-zero is a valid value of this plain C struct.
        let mut e: THREADENTRY32 = unsafe { std::mem::zeroed() };
        e.dwSize = size_of::<THREADENTRY32>() as u32;
        // SAFETY: `e` is a valid THREADENTRY32 with `dwSize` set.
        let mut more = unsafe { Thread32First(snap.0, &mut e) } != 0;
        while more {
            if e.th32OwnerProcessID == pid {
                // SAFETY: plain call; a null handle is checked below.
                let t = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, e.th32ThreadID) };
                if t.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let t = Owned(t);
                // SAFETY: valid thread handle with resume access.
                if unsafe { ResumeThread(t.0) } == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                return Ok(());
            }
            // SAFETY: as for `Thread32First`.
            more = unsafe { Thread32Next(snap.0, &mut e) } != 0;
        }
        Err(io::Error::other("suspended child has no thread"))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sleep5() -> Command {
        let mut cmd = Command::new("sleep");
        cmd.arg("5");
        cmd
    }

    #[test]
    fn child_run_cancel_kills() {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let setter = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            flag.store(true, Ordering::Relaxed);
        });
        let t = Instant::now();
        let out = run(sleep5(), None, Duration::from_secs(30), Some(&cancel)).expect("spawns");
        assert!(out.is_none());
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        setter.join().expect("setter");
        // Reaped, not a zombie: `ps -p` finds no such process.
        let mut child = sleep5().spawn().expect("spawns");
        let pid = child.id().to_string();
        let (_tx, rx) = mpsc::channel();
        let set = AtomicBool::new(true);
        let waited =
            wait(&mut child, &rx, Duration::from_secs(30), Some(&set), None).expect("waits");
        assert_eq!(waited, None);
        let ps = Command::new("ps").args(["-p", &pid]).output().expect("ps");
        assert!(!ps.status.success(), "child {pid} not reaped");
    }

    #[test]
    fn child_run_timeout_kills() {
        let unset = AtomicBool::new(false);
        for cancel in [None, Some(&unset)] {
            let t = Instant::now();
            let out = run(sleep5(), None, Duration::from_millis(100), cancel).expect("spawns");
            assert!(out.is_none());
            assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        }
    }
}
