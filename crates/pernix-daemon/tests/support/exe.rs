//! Run a test executable written moments ago (R10). On Linux a fork in a parallel test thread can
//! still hold the write fd, so `exec` fails `ExecutableFileBusy` (ETXTBSY) until that child execs.

use std::io;
use std::process::{Command, ExitStatus};
use std::time::Duration;

/// `cmd.status()`, retrying `ExecutableFileBusy` up to 50 times, 20 ms apart; other errors return at once.
pub fn run_fresh(cmd: &mut Command) -> io::Result<ExitStatus> {
    let mut tries = 0;
    loop {
        match cmd.status() {
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            r => return r,
        }
    }
}

/// Places the built test program `from` at `to`, as `crates/pernix-cli/src/orca_write.rs` does.
/// Hard link, not copy: a parallel test's fork inheriting the copy's write fd makes exec fail with
/// ETXTBSY. Not on macOS: it SIGKILLs some execs of a file that other threads link and unlink, and
/// its copy is a clone without a write fd.
pub fn link_exe(from: &std::path::Path, to: &std::path::Path) -> io::Result<()> {
    let _ = std::fs::remove_file(to); // a stale link must not become a copy onto itself
    let copy = || std::fs::copy(from, to).map(drop);
    if cfg!(target_os = "macos") {
        copy()
    } else {
        std::fs::hard_link(from, to).or_else(|_| copy())
    }
}
