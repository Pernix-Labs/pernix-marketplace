//! Discovery, token, connect, watchdog (DC6).

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::Env;

/// Equals `pernix_api::PROTOCOL` (test).
pub const PROTOCOL: u32 = 1;

/// `--data-dir`, else `HOME` (`USERPROFILE` on Windows) + `.pernix`.
pub fn data_dir(flag: Option<&Path>, env: &Env) -> Option<PathBuf> {
    let _ = (flag, env);
    todo!("task 5")
}

/// CLI listener: `<data>/run/pernixd.sock`, Windows pipe name from `<data>/run/pipe`.
pub fn listener(data: &Path) -> io::Result<PathBuf> {
    let _ = data;
    todo!("task 5")
}

/// `<data>/cli.token`: 64 hex chars, trimmed.
pub fn token(data: &Path) -> io::Result<[u8; 64]> {
    let _ = data;
    todo!("task 5")
}

/// One keep-alive connection to the CLI listener.
#[derive(Debug)]
pub struct Conn {
    #[cfg(unix)]
    io: std::os::unix::net::UnixStream,
    #[cfg(windows)]
    io: std::fs::File,
}

pub fn connect(listener: &Path, timeout: Duration) -> io::Result<Conn> {
    let _ = (listener, timeout);
    todo!("task 5")
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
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

/// Request timeout thread: exactly one of `disarm` and the deadline wins (DC6).
#[derive(Debug)]
pub struct Watchdog {
    _private: (),
}

impl Watchdog {
    /// Prints `line` to stderr and exits 3 at the deadline unless disarmed first.
    pub fn arm(timeout: Duration, line: Box<str>) -> Watchdog {
        let _ = (timeout, line);
        todo!("task 5")
    }

    /// Called after the last body byte, before any output byte; parks if the watchdog won.
    pub fn disarm(&self) {
        todo!("task 5")
    }
}
