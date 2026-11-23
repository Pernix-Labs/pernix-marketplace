//! R9 / DS9 stderr logger: stderr is redirected into a pipe drained by one thread that
//! prefixes a UTC timestamp, appends to `<data>/logs/pernixd.log` and rotates past [`LOG_MAX`].
//! The thread never blocks writers: on a write error it keeps draining and counts drops.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

/// Rotate `pernixd.log` to `pernixd.log.1` past this size.
pub const LOG_MAX: u64 = 4 << 20;

const BUF: usize = 8192;

/// The running drain thread; stderr stays redirected for the process life.
pub struct Logger {
    sink: Arc<Mutex<Sink>>,
    _thread: JoinHandle<()>,
}

impl std::fmt::Debug for Logger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Logger").finish_non_exhaustive()
    }
}

impl Logger {
    /// Creates the log dir (0700), redirects fd 2 / the Windows stderr handle into a pipe and
    /// starts the drain thread. Lines are only appended until [`Logger::rotate`] (R8.2: a second
    /// start on a held data dir must not rotate the holder's live log).
    pub fn install(file: &Path) -> io::Result<Logger> {
        if let Some(dir) = file.parent() {
            crate::lock::private_dir(dir)?;
        }
        let sink = Arc::new(Mutex::new(Sink::open(file, u64::MAX)?));
        let (reader, writer) = io::pipe()?;
        redirect(writer)?;
        let s = Arc::clone(&sink);
        let thread = std::thread::Builder::new()
            .name("pernixd-log".to_owned())
            .spawn(move || drain(reader, &s))?;
        Ok(Logger {
            sink,
            _thread: thread,
        })
    }

    /// Call once the instance lock is held: rotates a file over [`LOG_MAX`] and turns on
    /// rotation past it from here on.
    pub fn rotate(&self) {
        lock(&self.sink).arm(LOG_MAX);
    }
}

fn lock(sink: &Mutex<Sink>) -> std::sync::MutexGuard<'_, Sink> {
    sink.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(unix)]
#[allow(
    clippy::needless_pass_by_value,
    reason = "dropping the writer closes its own fd once fd 2 holds the pipe"
)]
fn redirect(writer: io::PipeWriter) -> io::Result<()> {
    use std::os::fd::AsRawFd as _;
    #[allow(unsafe_code, reason = "FFI: dup2 the pipe write end onto fd 2")]
    // SAFETY: both fds are valid; dup2 atomically replaces fd 2.
    let rc = unsafe { libc::dup2(writer.as_raw_fd(), 2) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    // fd 2 now holds the write end; `writer`'s own fd closes here.
    Ok(())
}

#[cfg(windows)]
fn redirect(writer: io::PipeWriter) -> io::Result<()> {
    use std::os::windows::io::IntoRawHandle as _;
    use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
    // Leaked on purpose: the handle is stderr for the process life.
    let h = writer.into_raw_handle();
    #[allow(unsafe_code, reason = "FFI: SetStdHandle to the pipe write end")]
    // SAFETY: `h` is a valid pipe handle owned by nobody else from here on.
    let ok = unsafe { SetStdHandle(STD_ERROR_HANDLE, h) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn open_append(path: &Path) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    o.open(path)
}

fn rotated(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".1");
    PathBuf::from(s)
}

/// Where the drain thread writes.
struct Sink {
    path: PathBuf,
    out: Box<dyn Write + Send>,
    size: u64,
    max: u64,
    dropped: u64,
}

impl Sink {
    fn open(path: &Path, max: u64) -> io::Result<Sink> {
        let f = open_append(path)?;
        let size = f.metadata()?.len();
        Ok(Sink {
            path: path.to_path_buf(),
            out: Box::new(f),
            size,
            max,
            dropped: 0,
        })
    }

    /// `path` → `path.1` (replacing) when larger than `max`, then rotate past `max`.
    fn arm(&mut self, max: u64) {
        self.max = max;
        if self.size > max {
            self.rotate();
        }
    }

    fn rotate(&mut self) {
        if std::fs::rename(&self.path, rotated(&self.path)).is_ok()
            && let Ok(f) = open_append(&self.path)
        {
            self.out = Box::new(f);
            self.size = 0;
        }
    }

    fn write_line(&mut self, now: SystemTime, line: &[u8]) -> io::Result<()> {
        let mut ts = [0u8; 24];
        utc(now, &mut ts);
        self.out.write_all(&ts)?;
        self.out.write_all(b" ")?;
        self.out.write_all(line)?;
        self.out.write_all(b"\n")?;
        self.size += 26 + line.len() as u64;
        Ok(())
    }

    fn line(&mut self, now: SystemTime, line: &[u8]) {
        if self.size >= self.max {
            self.rotate();
        }
        if self.dropped > 0 {
            let mut msg = [0u8; 48];
            let mut w = &mut msg[..];
            let _ = write!(w, "pernixd: dropped {} log lines", self.dropped);
            let n = 48 - w.len();
            if self.write_line(now, &msg[..n]).is_err() {
                self.dropped += 1;
                return;
            }
            self.dropped = 0;
        }
        if self.write_line(now, line).is_err() {
            self.dropped += 1;
        }
    }
}

/// Reads until EOF, one [`Sink::line`] per `\n`-terminated line (longer lines split at 8 KiB).
fn drain(mut r: impl Read, sink: &Mutex<Sink>) {
    let mut buf = [0u8; BUF];
    let mut len = 0;
    loop {
        let n = match r.read(&mut buf[len..]) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        len += n;
        let mut start = 0;
        while let Some(i) = buf[start..len].iter().position(|&b| b == b'\n') {
            lock(sink).line(SystemTime::now(), &buf[start..start + i]);
            start += i + 1;
        }
        if start == 0 && len == BUF {
            lock(sink).line(SystemTime::now(), &buf[..len]);
            len = 0;
        } else {
            buf.copy_within(start..len, 0);
            len -= start;
        }
    }
    if len > 0 {
        lock(sink).line(SystemTime::now(), &buf[..len]);
    }
}

/// Panic hook: appends a timestamped `panic: <info>` straight to `file` (with `panic = "abort"`
/// the pipe contents would be lost), then runs the default hook.
pub fn panic_hook(file: PathBuf) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(mut f) = open_append(&file) {
            let mut ts = [0u8; 24];
            utc(SystemTime::now(), &mut ts);
            let _ = f.write_all(&ts);
            let _ = writeln!(f, " panic: {info}");
        }
        default(info);
    }));
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ`. Times before the epoch print as the epoch.
pub fn utc(t: SystemTime, out: &mut [u8; 24]) {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let ms = d.subsec_millis();
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX / 2);
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let mut w = &mut out[..];
    let _ = write!(
        w,
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year.clamp(0, 9999),
        month,
        day,
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    fn at(secs: u64, ms: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs) + Duration::from_millis(ms)
    }

    fn fmt(t: SystemTime) -> String {
        let mut b = [0u8; 24];
        utc(t, &mut b);
        String::from_utf8(b.to_vec()).unwrap()
    }

    #[test]
    fn utc_fixed_instants() {
        assert_eq!(fmt(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        // 2024-02-29T23:59:59.999Z
        assert_eq!(fmt(at(1_709_251_199, 999)), "2024-02-29T23:59:59.999Z");
        // 2026-11-23T08:25:01.042Z
        assert_eq!(fmt(at(1_795_422_301, 42)), "2026-11-23T08:25:01.042Z");
        assert_eq!(fmt(at(951_782_400, 0)), "2000-02-29T00:00:00.000Z");
        assert_eq!(fmt(at(4_107_542_400, 1)), "2100-03-01T00:00:00.001Z");
        assert_eq!(
            fmt(UNIX_EPOCH - Duration::from_secs(5)),
            "1970-01-01T00:00:00.000Z"
        );
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pernix-svc-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn drain_prefixes_each_line() {
        let d = scratch("drain");
        let f = d.join("pernixd.log");
        let sink = Mutex::new(Sink::open(&f, LOG_MAX).unwrap());
        drain(&b"one\ntwo\npartial"[..], &sink);
        let text = std::fs::read_to_string(&f).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        for (l, want) in lines.iter().zip(["one", "two", "partial"]) {
            assert_eq!(l.as_bytes()[23], b'Z');
            assert_eq!(&l[24..], format!(" {want}"));
        }
        let long = vec![b'x'; BUF + 10];
        drain(&long[..], &sink);
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text.lines().count(), 5, "long line split at 8 KiB");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rotation() {
        let d = scratch("rotate");
        let f = d.join("pernixd.log");
        std::fs::write(&f, vec![b'a'; 101]).unwrap();
        let mut held = Sink::open(&f, u64::MAX).unwrap();
        held.line(UNIX_EPOCH, b"held");
        assert!(!rotated(&f).exists(), "no rotation before arm");
        held.arm(100);
        assert_eq!(std::fs::read(rotated(&f)).unwrap().len(), 101 + 30);
        assert_eq!(std::fs::metadata(&f).unwrap().len(), 0);
        drop(held);
        std::fs::remove_file(&f).unwrap();

        let mut sink = Sink::open(&f, 100).unwrap();
        for _ in 0..4 {
            sink.line(UNIX_EPOCH, b"0123456789012345678901234567890123456789");
        }
        // 66 bytes per line: the 3rd line finds 132 >= 100 and rotates first.
        let cur = std::fs::read_to_string(&f).unwrap();
        let old = std::fs::read_to_string(rotated(&f)).unwrap();
        assert_eq!(cur.lines().count(), 2);
        assert_eq!(old.lines().count(), 2);
        assert!(sink.size <= 2 * 66);
        let _ = std::fs::remove_dir_all(&d);
    }

    struct Flaky {
        fail: Arc<AtomicBool>,
        out: Arc<std::sync::Mutex<Vec<u8>>>,
    }

    impl Write for Flaky {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.fail.load(Ordering::SeqCst) {
                return Err(io::Error::other("disk full"));
            }
            self.out.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn drop_counting() {
        let fail = Arc::new(AtomicBool::new(true));
        let out = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Mutex::new(Sink {
            path: PathBuf::from("unused"),
            out: Box::new(Flaky {
                fail: Arc::clone(&fail),
                out: Arc::clone(&out),
            }),
            size: 0,
            max: LOG_MAX,
            dropped: 0,
        });
        drain(&b"a\nb\nc\n"[..], &sink);
        assert_eq!(lock(&sink).dropped, 3);
        fail.store(false, Ordering::SeqCst);
        drain(&b"d\n"[..], &sink);
        assert_eq!(lock(&sink).dropped, 0);
        let text = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        let lines: Vec<&str> = text.lines().map(|l| &l[25..]).collect();
        assert_eq!(lines, ["pernixd: dropped 3 log lines", "d"]);
    }
}
