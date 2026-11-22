//! Stop flag for `pernix watch` (R10.3, design "CLI loop" step 6): SIGTERM, SIGINT, SIGHUP set
//! it; Windows console ctrl events set SIGINT. Installed without `SA_RESTART`, so a blocked
//! `read` returns `EINTR` and the loop sees the flag at once.
#![allow(
    unsafe_code,
    reason = "sigaction / SetConsoleCtrlHandler FFI: no std API catches a signal, and no new dependency (K18)"
)]

use std::io;
use std::sync::atomic::{AtomicI32, Ordering};

/// Signal number caught since [`install`]; 0 = none.
static CAUGHT: AtomicI32 = AtomicI32::new(0);

/// SIGINT on every platform (Windows ctrl events map to it).
pub const SIGINT: i32 = 2;

/// Clears the flag and installs the handlers (idempotent).
pub fn install() -> io::Result<()> {
    CAUGHT.store(0, Ordering::SeqCst);
    imp::install()
}

/// The caught signal number, if any.
pub fn caught() -> Option<i32> {
    match CAUGHT.load(Ordering::SeqCst) {
        0 => None,
        n => Some(n),
    }
}

/// `SIGTERM`, `SIGINT`, `SIGHUP`; anything else `signal`.
pub fn name(signo: i32) -> &'static str {
    match signo {
        15 => "SIGTERM",
        SIGINT => "SIGINT",
        1 => "SIGHUP",
        _ => "signal",
    }
}

#[cfg(unix)]
mod imp {
    use super::{CAUGHT, Ordering};
    use std::io;

    // An atomic store is async-signal-safe.
    extern "C" fn on_signal(signo: libc::c_int) {
        CAUGHT.store(signo, Ordering::SeqCst);
    }

    pub(super) fn install() -> io::Result<()> {
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            // SAFETY: a zeroed `sigaction` is a valid value; the handler only stores an atomic;
            // `sa_flags` = 0 leaves out `SA_RESTART` on purpose.
            let rc = unsafe {
                let mut sa: libc::sigaction = std::mem::zeroed();
                sa.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                sa.sa_flags = 0;
                libc::sigemptyset(&raw mut sa.sa_mask);
                libc::sigaction(sig, &raw const sa, std::ptr::null_mut())
            };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use super::{CAUGHT, Ordering, SIGINT};
    use std::io;

    unsafe extern "system" fn on_ctrl(_event: u32) -> i32 {
        CAUGHT.store(SIGINT, Ordering::SeqCst);
        1 // handled: the loop exits 130 itself
    }

    pub(super) fn install() -> io::Result<()> {
        // SAFETY: registers a handler that only stores an atomic.
        let ok =
            unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(on_ctrl), 1) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(name(15), "SIGTERM");
        assert_eq!(name(2), "SIGINT");
        assert_eq!(name(1), "SIGHUP");
        assert_eq!(name(9), "signal");
    }
}
