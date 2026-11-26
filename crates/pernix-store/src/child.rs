//! Child process runner shared by git and `gh`: timeout or cancel kill, reap, pipe drain with
//! grandchild grace, no console window on Windows.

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
    mut cmd: Command,
    input: Option<&[u8]>,
    limit: Duration,
    cancel: Option<&AtomicBool>,
) -> std::io::Result<Option<Out>> {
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
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    let (eof_tx, eof) = mpsc::channel();
    let stdout = drain(child.stdout.take(), eof_tx.clone());
    let stderr = drain(child.stderr.take(), eof_tx);
    if let (Some(mut pipe), Some(bytes)) = (child.stdin.take(), input) {
        let bytes = bytes.to_vec();
        // Detached: write errors (child exited early) surface as the child's own exit status, and
        // a grandchild holding stdin must not stall the call.
        thread::spawn(move || drop(pipe.write_all(&bytes)));
    }
    let Some(code) = wait(&mut child, &eof, limit, cancel)? else {
        return Ok(None);
    };
    // Both drains done disconnects the channel; a held pipe times out instead.
    let _ = eof.recv_timeout(DRAIN_GRACE);
    let take =
        |b: &Arc<Mutex<Buf>>| std::mem::take(&mut b.lock().unwrap_or_else(|e| e.into_inner()).0);
    Ok(Some(Out {
        code,
        stdout: take(&stdout),
        stderr: take(&stderr),
    }))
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
) -> std::io::Result<Option<Option<i32>>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status.code()));
        }
        let left = limit.saturating_sub(start.elapsed());
        if left.is_zero() || cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        match eof.recv_timeout(left.min(POLL)) {
            Err(RecvTimeoutError::Disconnected) => thread::sleep(left.min(EXIT_POLL)),
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
        }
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
        let waited = wait(&mut child, &rx, Duration::from_secs(30), Some(&set)).expect("waits");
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
