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
