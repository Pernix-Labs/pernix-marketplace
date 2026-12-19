//! `ProcInfo` over macOS `sysctl` (`KERN_PROC_PID`, `KERN_PROCARGS2`), `proc_pidpath`, `getsid`.
#![allow(unsafe_code, reason = "libc FFI: sysctl, proc_pidpath, getsid")]

use std::ffi::{CStr, c_int, c_void};
use std::io;
use std::ptr;

use super::{ExecEnv, Image, ProcInfo, env_strings};

#[derive(Clone, Copy, Debug, Default)]
pub struct Os;

fn pid_t(pid: u32) -> io::Result<c_int> {
    c_int::try_from(pid).map_err(|_| io::ErrorKind::InvalidInput.into())
}

/// `struct kinfo_proc` (`<sys/sysctl.h>`), 64-bit; libc has no Apple binding.
const KINFO_SIZE: usize = 648;
const KP_COMM: usize = 243; // kp_proc.p_comm[MAXCOMLEN + 1]
const KP_UID: usize = 420; // kp_eproc.e_ucred.cr_uid (effective)
const KP_PPID: usize = 560; // kp_eproc.e_ppid
const KP_START: usize = 0; // kp_proc.p_starttime: struct timeval, tv_sec i64, tv_usec i32 at 8

struct Kinfo {
    uid: u32,
    ppid: u32,
    comm: Box<str>,
    /// Microseconds, `tv_sec * 1_000_000 + tv_usec`.
    start: u64,
}

/// `sysctl {CTL_KERN, KERN_PROC, KERN_PROC_PID, pid}`: readable for every process, any uid.
fn kinfo(pid: u32) -> io::Result<Kinfo> {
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
        return Err(io::Error::from_raw_os_error(libc::ESRCH)); // no such pid
    }
    if len != KINFO_SIZE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let u32_at = |o: usize| u32::from_ne_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
    let comm = CStr::from_bytes_until_nul(&buf[KP_COMM..KP_COMM + 17])
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let sec = buf.get(KP_START..KP_START + 8).ok_or_else(bad)?;
    let usec = buf.get(KP_START + 8..KP_START + 12).ok_or_else(bad)?;
    let sec = i64::from_ne_bytes(sec.try_into().map_err(|_| bad())?);
    let usec = i32::from_ne_bytes(usec.try_into().map_err(|_| bad())?);
    Ok(Kinfo {
        uid: u32_at(KP_UID),
        ppid: u32_at(KP_PPID),
        comm: comm.to_string_lossy().into(),
        start: u64::try_from(sec * 1_000_000 + i64::from(usec)).map_err(|_| bad())?,
    })
}

/// `KERN_PROCARGS2`: `argc`, exec path, padding, `argv`, then `envp`. Same-uid only.
fn procargs(pid: u32) -> io::Result<Vec<u8>> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid_t(pid)?];
    let mut len = 0usize;
    // SAFETY: size query: null output buffer, `len` receives the size.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            ptr::null_mut(),
            &raw mut len,
            ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buf = vec![0u8; len];
    // SAFETY: `buf` is writable for `len` bytes; the kernel updates `len` to the bytes written.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buf.as_mut_ptr().cast::<c_void>(),
            &raw mut len,
            ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    buf.truncate(len);
    Ok(buf)
}

/// `argc` and the bytes from `argv[0]` on, of a `KERN_PROCARGS2` buffer.
fn args(buf: &[u8]) -> io::Result<(i32, &[u8])> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let argc = buf.get(..4).ok_or_else(bad)?;
    let argc = i32::from_ne_bytes(argc.try_into().map_err(|_| bad())?);
    // Exec path, NUL, then NULs up to 8-byte alignment (xnu `exec_extract_strings`), so an
    // empty `argv[0]` is not mistaken for padding.
    let rest = buf.get(4..).ok_or_else(bad)?;
    let path_len = rest.iter().position(|&b| b == 0).ok_or_else(bad)?;
    let argv = rest
        .get((path_len + 1).next_multiple_of(8)..)
        .ok_or_else(bad)?;
    Ok((argc, argv))
}

/// Exec-time env facts from a `KERN_PROCARGS2` buffer; `None` when no env string follows argv.
fn exec_env_of(buf: &[u8]) -> io::Result<Option<ExecEnv>> {
    let (argc, argv) = args(buf)?;
    let mut parts = argv.split(|&b| b == 0);
    for _ in 0..argc {
        parts
            .next()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    }
    Ok(env_strings(parts.take_while(|s| !s.is_empty())))
}

/// `argv[1]` from a `KERN_PROCARGS2` buffer.
fn arg1_of(buf: &[u8]) -> io::Result<Option<Box<str>>> {
    let (argc, argv) = args(buf)?;
    if argc < 2 {
        return Ok(None);
    }
    Ok(argv
        .split(|&b| b == 0)
        .nth(1)
        .map(|s| String::from_utf8_lossy(s).into()))
}

impl ProcInfo for Os {
    fn uid(&self, pid: u32) -> io::Result<u32> {
        Ok(kinfo(pid)?.uid)
    }
    fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
        Ok(Some(kinfo(pid)?.ppid).filter(|&p| p != 0))
    }
    fn exec_env(&self, pid: u32) -> io::Result<Option<ExecEnv>> {
        exec_env_of(&procargs(pid)?)
    }
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>> {
        // SAFETY: plain syscall on a pid value, no memory passed.
        let s = unsafe { libc::getsid(pid_t(pid)?) };
        if s < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(u32::try_from(s).ok().filter(|&s| s != 0))
    }
    /// `path` = `proc_pidpath`, `None` when unreadable; `basename` = its file name, else `p_comm`
    /// (truncated to 16 bytes).
    fn image(&self, pid: u32) -> io::Result<Image> {
        let comm = kinfo(pid)?.comm;
        let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: `buf` is writable for its full length, passed as the size.
        let n = unsafe {
            libc::proc_pidpath(
                pid_t(pid)?,
                buf.as_mut_ptr().cast::<c_void>(),
                buf.len() as u32,
            )
        };
        let path: Option<Box<str>> = (n > 0)
            .then(|| CStr::from_bytes_until_nul(&buf).ok())
            .flatten()
            .map(|p| p.to_string_lossy().into());
        let basename = path
            .as_deref()
            .and_then(|p| p.rsplit('/').next())
            .filter(|b| !b.is_empty())
            .map_or(comm, Into::into);
        Ok(Image { basename, path })
    }
    fn arg1(&self, pid: u32) -> io::Result<Option<Box<str>>> {
        arg1_of(&procargs(pid)?)
    }
    fn start(&self, pid: u32) -> io::Result<u64> {
        Ok(kinfo(pid)?.start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buf(argc: i32, tail: &[u8]) -> Vec<u8> {
        let mut buf = argc.to_ne_bytes().to_vec();
        buf.extend_from_slice(tail);
        buf
    }

    fn handle(b: &[u8]) -> Option<Box<str>> {
        exec_env_of(b).unwrap().unwrap().handle
    }

    #[test]
    fn procargs_env_parse() {
        // "/bin/zsh" + NUL + 7 padding = 16.
        let b = buf(
            2,
            b"/bin/zsh\0\0\0\0\0\0\0\0zsh\0-l\0HOME=/h\0ORCA_TERMINAL_HANDLE=term_ab\0ORCA_PANE_KEY=pane_ab\0ORCA_AGENT_LAUNCH_TOKEN=x\0\0junk=1\0",
        );
        assert_eq!(
            exec_env_of(&b).unwrap(),
            Some(ExecEnv {
                handle: Some("term_ab".into()),
                pane: Some("pane_ab".into()),
                launch: true
            })
        );
        let none = buf(
            1,
            b"/x\0\0\0\0\0\0x\0ORCA_TERMINAL_HANDLEX=1\0ORCA_AGENT_LAUNCHX=1\0\0",
        );
        assert_eq!(exec_env_of(&none).unwrap(), Some(ExecEnv::default()));
        let launch = buf(1, b"/x\0\0\0\0\0\0x\0ORCA_AGENT_LAUNCH=1\0\0");
        assert!(exec_env_of(&launch).unwrap().unwrap().launch);
        assert!(exec_env_of(&[1]).is_err());
    }

    #[test]
    fn procargs_argv_only_is_hidden() {
        // Measured macOS 27 shape for a platform binary: argv, nothing after.
        let b = buf(2, b"/bin/sleep\0\0\0\0\0\0sleep\x0020\0");
        assert_eq!(exec_env_of(&b).unwrap(), None);
        assert_eq!(arg1_of(&b).unwrap().as_deref(), Some("20"));
        let padded = buf(2, b"/bin/sleep\0\0\0\0\0\0sleep\x0020\0\0\0\0");
        assert_eq!(exec_env_of(&padded).unwrap(), None);
    }

    #[test]
    fn procargs_empty_argv0_keeps_first_env() {
        let b = buf(1, b"/bin/sleep\0\0\0\0\0\0\0ORCA_TERMINAL_HANDLE=t\0\0");
        assert_eq!(handle(&b).as_deref(), Some("t"));
        assert_eq!(arg1_of(&b).unwrap(), None, "argc 1");
        // "/bin/node" + NUL + 6 padding = 16, then an empty `argv[0]`.
        let b = buf(2, b"/bin/node\0\0\0\0\0\0\0\0/h/bin/claude\0A=1\0");
        assert_eq!(arg1_of(&b).unwrap().as_deref(), Some("/h/bin/claude"));
    }

    #[test]
    fn own_process_reads() {
        let me = std::process::id();
        // SAFETY: getuid has no preconditions.
        let uid = unsafe { libc::getuid() };
        assert_eq!(Os.uid(me).unwrap(), uid);
        assert!(Os.parent(me).unwrap().is_some());
        assert!(Os.session_leader(me).unwrap().is_some());
        assert!(Os.exec_env(me).unwrap().is_some(), "own env is readable");
        Os.arg1(me).unwrap();
        let img = Os.image(me).unwrap();
        assert!(!img.basename.is_empty());
        assert!(img.path.unwrap().ends_with(&*img.basename));
        assert_eq!(Os.uid(1).unwrap(), 0, "launchd is readable");
        // SAFETY: getppid has no preconditions.
        let ppid = unsafe { libc::getppid() };
        assert_eq!(Os.parent(me).unwrap(), u32::try_from(ppid).ok());
        assert!(Os.uid(u32::MAX >> 1).is_err());
        let start = Os.start(me).unwrap();
        assert_eq!(Os.start(me).unwrap(), start, "equal on every read");
    }
}
