//! Discovery, token, connect, watchdog (DC6).

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use crate::Env;
use crate::exit::Local;

/// Equals `pernix_api::PROTOCOL` (test).
pub const PROTOCOL: u32 = 12;

/// Response head buffer (`http.rs`); bytes read past the head stay here for the body.
pub(crate) const HEAD_MAX: usize = 4096;

/// `--data-dir`, else [`pernix_svc::paths::data_dir`] over the injected env (one source, DS10).
pub fn data_dir(flag: Option<&Path>, env: &Env) -> Option<PathBuf> {
    if let Some(p) = flag {
        return Some(p.to_path_buf());
    }
    pernix_svc::paths::data_dir(&env.base())
}

/// CLI listener: `<data>/run/pernixd.sock`, Windows pipe name from `<data>/run/pipe`.
pub fn listener(data: &Path) -> io::Result<PathBuf> {
    let mut p = data.join("run"); // one allocation; `push` grows it in place
    #[cfg(windows)]
    {
        p.push("pipe");
        let mut buf = [0u8; 256];
        let name = read_small(&p, &mut buf)?;
        let name = std::str::from_utf8(name).map_err(|_| invalid("run/pipe not UTF-8"))?;
        // The pipe name reuses the path's buffer: no second allocation (K18).
        let s = p.as_mut_os_string();
        s.clear();
        s.push(name);
    }
    #[cfg(not(windows))]
    p.push("pernixd.sock");
    Ok(p)
}

/// `<data>/cli.token`: 64 hex chars, trimmed.
pub fn token(data: &Path) -> io::Result<[u8; 64]> {
    let mut buf = [0u8; 80];
    let t = read_small(&data.join("cli.token"), &mut buf)?;
    let mut out = [0u8; 64];
    if t.len() != out.len() || !t.iter().all(u8::is_ascii_hexdigit) {
        return Err(invalid("cli.token is not 64 hex chars"));
    }
    out.copy_from_slice(t);
    Ok(out)
}

/// Whole file into `buf`, trimmed; longer than `buf` -> `InvalidData`.
fn read_small<'b>(path: &Path, buf: &'b mut [u8]) -> io::Result<&'b [u8]> {
    #[cfg(windows)]
    let mut f = win::open(path, false, 0)?;
    #[cfg(not(windows))]
    let mut f = std::fs::File::open(path)?;
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => return Ok(buf[..n].trim_ascii()),
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Err(invalid("file too long"))
}

fn invalid(msg: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "CreateFileW FFI: std's File::open heap-encodes every Windows path (K18), no new dependency"
)]
mod win {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::FromRawHandle as _;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        SECURITY_SQOS_PRESENT,
    };

    /// std rewrites a path this long or longer to `\\?\` form; such paths go through std.
    const SHORT: usize = 248;

    /// `OpenOptions::new().read(true).write(write).security_qos_flags(sqos).open(path)` with
    /// the UTF-16 path on the stack. Long paths and paths with a NUL take std's path.
    pub(super) fn open(path: &Path, write: bool, sqos: u32) -> io::Result<File> {
        let mut w = [0u16; SHORT];
        for (n, u) in path.as_os_str().encode_wide().enumerate() {
            if u == 0 || n + 1 == SHORT {
                return OpenOptions::new()
                    .read(true)
                    .write(write)
                    .security_qos_flags(sqos)
                    .open(path);
            }
            w[n] = u;
        }
        let access = if write {
            GENERIC_READ | GENERIC_WRITE
        } else {
            GENERIC_READ
        };
        let flags = if sqos == 0 {
            0
        } else {
            sqos | SECURITY_SQOS_PRESENT
        };
        // SAFETY: `w` is NUL-terminated (path under `SHORT` units, zero-filled); null security attributes
        // and template handle are allowed.
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                flags,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `h` is a fresh, valid handle this `File` now owns.
        Ok(unsafe { File::from_raw_handle(h) })
    }
}

/// R1.3 line: `pernixd not reachable at <path>[: <reason>]; next: <command>`, the command from
/// the install record of `data` (R11.1, no spawn). The reason is left out only for a daemon
/// that is down (missing or refused); any other cause is printed, such as a socket path over
/// `SUN_LEN` or a sandbox that denies the connect (R4-5).
pub fn unreachable(err: &mut dyn Write, data: &Path, listener: &Path, e: &io::Error) {
    let path = listener.display();
    let next = next(data);
    let down = matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    );
    let _ = if !down {
        writeln!(err, "pernixd not reachable at {path}: {e}; next: {next}")
    } else {
        writeln!(err, "pernixd not reachable at {path}; next: {next}")
    };
}

/// R11.1 / R7.2: installed and enabled -> `status`, installed and stopped -> `start`, else `install`.
pub fn next(data: &Path) -> &'static str {
    match pernix_svc::record::read(data) {
        None => "pernix daemon install",
        Some(r) if r.enabled => "pernix daemon status",
        Some(_) => "pernix daemon start",
    }
}

/// One keep-alive connection to the CLI listener.
#[derive(Debug)]
pub struct Conn {
    #[cfg(unix)]
    io: std::os::unix::net::UnixStream,
    #[cfg(windows)]
    io: std::fs::File,
    /// Head parse buffer; `buf[start..end]` = bytes read but not yet consumed.
    pub(crate) buf: [u8; HEAD_MAX],
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// `timeout` bounds the `ERROR_PIPE_BUSY` retries on Windows; the watchdog bounds the rest.
pub fn connect(listener: &Path, timeout: Duration) -> io::Result<Conn> {
    #[cfg(unix)]
    let io = {
        let _ = timeout;
        std::os::unix::net::UnixStream::connect(listener).map_err(|e| {
            if e.kind() == io::ErrorKind::InvalidInput {
                let n = listener.as_os_str().len();
                io::Error::new(e.kind(), format!("socket path too long ({n} bytes)"))
            } else {
                e
            }
        })?
    };
    #[cfg(windows)]
    let io = {
        /// `SecurityIdentification << 16`; `win::open` adds `SECURITY_SQOS_PRESENT`.
        const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
        const ERROR_PIPE_BUSY: i32 = 231;
        let deadline = std::time::Instant::now() + timeout;
        loop {
            match win::open(listener, true, SECURITY_IDENTIFICATION) {
                Ok(f) => break f,
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY)
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    };
    Ok(Conn {
        io,
        buf: [0; HEAD_MAX],
        start: 0,
        end: 0,
    })
}

impl Conn {
    /// One read from the socket/pipe into `buf[end..]`; returns the byte count (0 = EOF).
    pub(crate) fn fill(&mut self) -> io::Result<usize> {
        let n = self.io.read(&mut self.buf[self.end..])?;
        self.end += n;
        Ok(n)
    }

    /// Socket read timeout (`pernix watch` burst window and outage).
    pub(crate) fn set_read_timeout(&self, t: Option<Duration>) -> io::Result<()> {
        #[cfg(unix)]
        return self.io.set_read_timeout(t);
        // shortcut: no read timeout on a Windows pipe (watch flushes after each read, outage = EOF only); upgrade with overlapped reads if Windows watch ships.
        #[cfg(windows)]
        {
            let _ = t;
            Ok(())
        }
    }
}

impl Read for Conn {
    /// Buffered bytes left over from the head parse first.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.start < self.end {
            let n = buf.len().min(self.end - self.start);
            buf[..n].copy_from_slice(&self.buf[self.start..self.start + n]);
            self.start += n;
            return Ok(n);
        }
        self.io.read(buf)
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.io.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.io.flush()
    }
}

const ARMED: u8 = 0;
const DISARMED: u8 = 1;
const FIRED: u8 = 2;

/// A clone of the stderr handle: the caller may hold `io::stderr().lock()` while it blocks on
/// the daemon, and the watchdog must still get its line out.
fn raw_stderr() -> io::Result<std::fs::File> {
    #[cfg(unix)]
    let h = std::os::fd::AsFd::as_fd(&io::stderr()).try_clone_to_owned()?;
    #[cfg(windows)]
    let h = std::os::windows::io::AsHandle::as_handle(&io::stderr()).try_clone_to_owned()?;
    Ok(h.into())
}

/// Request timeout thread: exactly one of `disarm` and the deadline wins (DC6).
#[derive(Debug)]
pub struct Watchdog {
    // Per arm, not a static: an in-process caller's earlier watchdog must never see a later arm.
    state: Arc<AtomicU8>,
    armed: Instant,
}

impl Watchdog {
    /// Prints `line` to stderr and exits 3 at the deadline unless disarmed first.
    pub fn arm<L: std::fmt::Display + Send + 'static>(timeout: Duration, line: L) -> Watchdog {
        let state = Arc::new(AtomicU8::new(ARMED));
        let s = Arc::clone(&state);
        std::thread::spawn(move || {
            std::thread::sleep(timeout);
            if s.compare_exchange(ARMED, FIRED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                if let Ok(mut e) = raw_stderr() {
                    let _ = writeln!(e, "{line}");
                }
                std::process::exit(3);
            }
        });
        Watchdog {
            state,
            armed: Instant::now(),
        }
    }

    /// Time since this arm (the daemon I/O budget spent while armed).
    pub fn armed_for(&self) -> Duration {
        self.armed.elapsed()
    }

    /// Called after the last body byte, before any output byte; parks if the watchdog won.
    pub fn disarm(&self) {
        if self
            .state
            .compare_exchange(ARMED, DISARMED, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            loop {
                std::thread::park(); // the watchdog's exit(3) ends the process
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_matches_daemon() {
        assert_eq!(PROTOCOL, pernix_api::PROTOCOL);
    }

    #[test]
    fn default_data_dir_matches_svc() {
        let env = Env {
            home: std::env::var_os("HOME"),
            userprofile: std::env::var_os("USERPROFILE"),
            ..Env::default()
        };
        assert_eq!(
            data_dir(None, &env),
            pernix_svc::paths::data_dir(&pernix_svc::Base::from_os())
        );
        assert_eq!(
            data_dir(Some(Path::new("x")), &env),
            Some(PathBuf::from("x"))
        );
        assert_eq!(data_dir(None, &Env::default()), None);
    }

    #[test]
    fn token_is_64_hex_trimmed() {
        let d = crate::testutil::Scratch::new("token");
        let hex = "0123456789abcdef".repeat(4);
        std::fs::write(d.join("cli.token"), format!("{hex}\n")).unwrap();
        assert_eq!(&token(&d).unwrap()[..], hex.as_bytes());
        for bad in [
            "abc",
            &format!("{hex}0"),
            &"zz".repeat(32),
            &"0".repeat(100),
        ] {
            std::fs::write(d.join("cli.token"), bad).unwrap();
            assert!(token(&d).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(&*d).unwrap();
        assert!(token(&d).is_err());
    }

    /// R4-5: a denied connect (an agent sandbox) names its cause, unlike a daemon that is down.
    #[test]
    fn denied_connect_names_its_cause() {
        let p = Path::new("/nonexistent-pernix-data/run/pernixd.sock");
        let data = Path::new("/nonexistent-pernix-data");
        let line = |e: io::Error| {
            let mut out = Vec::new();
            unreachable(&mut out, data, p, &e);
            String::from_utf8(out).unwrap()
        };
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(
            line(denied),
            format!(
                "pernixd not reachable at {}: permission denied; next: pernix daemon install\n",
                p.display()
            )
        );
        let down = line(io::Error::from(io::ErrorKind::ConnectionRefused));
        assert!(
            down.ends_with(".sock; next: pernix daemon install\n"),
            "{down}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn long_socket_path_names_its_length() {
        let p = PathBuf::from(format!("/{}", "a".repeat(200)));
        let e = connect(&p, Duration::from_secs(1)).unwrap_err();
        assert_eq!(e.to_string(), "socket path too long (201 bytes)");
        let mut line = Vec::new();
        unreachable(&mut line, Path::new("/nonexistent-pernix-data"), &p, &e);
        let line = String::from_utf8(line).unwrap();
        assert!(
            line.ends_with(": socket path too long (201 bytes); next: pernix daemon install\n")
        );
    }
}

/// Prints a transport failure of any command; returns its code. Every `Local` a request can
/// end with is handled here once.
pub(crate) fn lost(err: &mut dyn io::Write, l: Local, data: &Path, listener: &Path) -> u8 {
    match l {
        Local::Unreachable => unreachable(err, data, listener, &io::Error::other("lost")),
        Local::Protocol => {} // `healthz` printed the mismatch line
        Local::ExpertRun => {
            let _ = writeln!(err, "{}", crate::http::EXPERT_RUN_REFUSED);
        }
        _ => {
            let _ = writeln!(err, "internal: unexpected response from pernixd");
        }
    }
    l.code()
}
