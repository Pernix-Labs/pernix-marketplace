//! DS13 process identity: start time and executable path of a pid, read the same way for the
//! instance record (`lock::Instance::publish`) and the kill proof (`kill::kill_proven`), so
//! values compare exactly.

use std::io;
use std::path::PathBuf;

/// Start time of `pid`: macOS µs since the epoch, Linux clock ticks since boot, Windows
/// creation `FILETIME` (100 ns since 1601). Only equality across reads matters.
pub fn start(pid: u32) -> io::Result<u64> {
    imp::start(pid)
}

/// Executable path of `pid`.
pub fn exe(pid: u32) -> io::Result<PathBuf> {
    imp::exe(pid)
}

#[cfg(target_os = "macos")]
mod imp {
    #![allow(unsafe_code, reason = "FFI: sysctl, proc_pidpath")]

    use std::ffi::{CStr, c_int, c_void};
    use std::io;
    use std::path::PathBuf;
    use std::ptr;

    /// `struct kinfo_proc`, 64-bit; `kp_proc.p_starttime` (`struct timeval`) is at offset 0.
    const KINFO_SIZE: usize = 648;

    fn pid_t(pid: u32) -> io::Result<c_int> {
        c_int::try_from(pid).map_err(|_| io::ErrorKind::InvalidInput.into())
    }

    pub(super) fn start(pid: u32) -> io::Result<u64> {
        let mut mib = [
            libc::CTL_KERN,
            libc::KERN_PROC,
            libc::KERN_PROC_PID,
            pid_t(pid)?,
        ];
        let mut buf = [0u8; KINFO_SIZE];
        let mut len = KINFO_SIZE;
        // SAFETY: `buf` is writable for `len` bytes; the kernel updates `len` to the bytes written.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                4,
                buf.as_mut_ptr().cast::<c_void>(),
                &raw mut len,
                ptr::null_mut(),
                0,
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        if len == 0 {
            return Err(io::Error::from_raw_os_error(libc::ESRCH));
        }
        if len != KINFO_SIZE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let sec = i64::from_ne_bytes(buf[0..8].try_into().map_err(|_| bad())?);
        let usec = i32::from_ne_bytes(buf[8..12].try_into().map_err(|_| bad())?);
        let sec = u64::try_from(sec).map_err(|_| bad())?;
        let usec = u64::try_from(usec).map_err(|_| bad())?;
        Ok(sec * 1_000_000 + usec)
    }

    fn bad() -> io::Error {
        io::ErrorKind::InvalidData.into()
    }

    pub(super) fn exe(pid: u32) -> io::Result<PathBuf> {
        let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: `buf` is writable for its full length, passed as the size.
        let n = unsafe {
            libc::proc_pidpath(
                pid_t(pid)?,
                buf.as_mut_ptr().cast::<c_void>(),
                buf.len() as u32,
            )
        };
        if n <= 0 {
            return Err(io::Error::last_os_error());
        }
        let p = CStr::from_bytes_until_nul(&buf).map_err(|_| bad())?;
        use std::os::unix::ffi::OsStrExt as _;
        Ok(PathBuf::from(std::ffi::OsStr::from_bytes(p.to_bytes())))
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io;
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    use std::path::PathBuf;

    pub(super) fn start(pid: u32) -> io::Result<u64> {
        let stat = std::fs::read(format!("/proc/{pid}/stat"))?;
        parse_start(&stat).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    /// Field 22 (`starttime`), counted after the last `)` so a `comm` with spaces cannot shift it.
    pub(super) fn parse_start(stat: &[u8]) -> Option<u64> {
        let close = stat.iter().rposition(|&b| b == b')')?;
        let rest = std::str::from_utf8(&stat[close + 1..]).ok()?;
        rest.split_ascii_whitespace().nth(19)?.parse().ok()
    }

    pub(super) fn exe(pid: u32) -> io::Result<PathBuf> {
        let p = std::fs::read_link(format!("/proc/{pid}/exe"))?;
        let b = p.as_os_str().as_bytes();
        Ok(match b.strip_suffix(b" (deleted)") {
            Some(s) => PathBuf::from(std::ffi::OsString::from_vec(s.to_vec())),
            None => p,
        })
    }
}

#[cfg(windows)]
pub(crate) mod imp {
    #![allow(
        unsafe_code,
        reason = "FFI: OpenProcess, GetProcessTimes, QueryFullProcessImageNameW"
    )]

    use std::ffi::OsString;
    use std::io;
    use std::os::windows::ffi::OsStringExt as _;
    use std::path::PathBuf;

    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_TERMINATE, QueryFullProcessImageNameW,
    };

    /// An open process handle; start time and image are read on it, and `kill` terminates
    /// the same handle (no pid reuse window, DS13).
    pub(crate) struct Proc(pub(crate) HANDLE);

    impl Drop for Proc {
        fn drop(&mut self) {
            // SAFETY: from a successful `OpenProcess`, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub(crate) fn open(pid: u32, terminate: bool) -> io::Result<Proc> {
        let access =
            PROCESS_QUERY_LIMITED_INFORMATION | if terminate { PROCESS_TERMINATE } else { 0 };
        // SAFETY: plain call on a pid value; a null handle means failure.
        let h = unsafe { OpenProcess(access, 0, pid) };
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Proc(h))
    }

    impl Proc {
        pub(crate) fn start(&self) -> io::Result<u64> {
            let zero = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let (mut c, mut e, mut k, mut u) = (zero, zero, zero, zero);
            // SAFETY: valid handle; four writable FILETIMEs.
            let ok =
                unsafe { GetProcessTimes(self.0, &raw mut c, &raw mut e, &raw mut k, &raw mut u) };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok((u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
        }

        pub(crate) fn exe(&self) -> io::Result<PathBuf> {
            let mut buf = vec![0u16; 32768];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` is writable for `len` u16s; `len` receives the length written.
            let ok = unsafe {
                QueryFullProcessImageNameW(
                    self.0,
                    PROCESS_NAME_WIN32,
                    buf.as_mut_ptr(),
                    &raw mut len,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(PathBuf::from(OsString::from_wide(&buf[..len as usize])))
        }
    }

    pub(super) fn start(pid: u32) -> io::Result<u64> {
        open(pid, false)?.start()
    }

    pub(super) fn exe(pid: u32) -> io::Result<PathBuf> {
        open(pid, false)?.exe()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    use std::io;
    use std::path::PathBuf;

    pub(super) fn start(_pid: u32) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn exe(_pid: u32) -> io::Result<PathBuf> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(windows)]
pub(crate) use imp::open;

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn own_start_and_exe_stable() {
        let me = std::process::id();
        assert_eq!(start(me).unwrap(), start(me).unwrap());
        assert_eq!(exe(me).unwrap(), exe(me).unwrap());
        assert_eq!(
            exe(me).unwrap().canonicalize().unwrap(),
            std::env::current_exe().unwrap().canonicalize().unwrap()
        );

        // Linux start times are clock ticks (10 ms): make the child's differ from ours.
        std::thread::sleep(std::time::Duration::from_millis(30));
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        let own = start(me).unwrap();
        let theirs = start(pid).unwrap();
        assert_ne!(own, theirs);
        assert_eq!(theirs, start(pid).unwrap());
        assert_eq!(
            exe(pid).unwrap().canonicalize().unwrap(),
            std::path::Path::new("/bin/sleep").canonicalize().unwrap()
        );
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(start(pid).is_err(), "reaped pid");
        assert!(exe(pid).is_err(), "reaped pid");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stat_field_22_after_last_paren() {
        let line = b"42 (a) b) c) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 777 19 20\n";
        assert_eq!(imp::parse_start(line), Some(777));
        assert_eq!(imp::parse_start(b"42 (x"), None);
    }
}
