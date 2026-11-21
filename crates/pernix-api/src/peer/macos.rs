//! `ProcInfo` over macOS `sysctl` (`KERN_PROC_PID`, `KERN_PROCARGS2`), `proc_pidpath`, `getsid`.
#![allow(unsafe_code, reason = "libc FFI: sysctl, proc_pidpath, getsid")]

use std::ffi::{CStr, c_int, c_void};
use std::io;
use std::ptr;

use super::{Image, ORCA_ENV, ProcInfo};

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

struct Kinfo {
    uid: u32,
    ppid: u32,
    comm: Box<str>,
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
    Ok(Kinfo {
        uid: u32_at(KP_UID),
        ppid: u32_at(KP_PPID),
        comm: comm.to_string_lossy().into(),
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

/// The `ORCA_TERMINAL_HANDLE` value from a `KERN_PROCARGS2` buffer.
fn env_value(buf: &[u8]) -> io::Result<Option<Box<str>>> {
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
    let mut parts = argv.split(|&b| b == 0);
    for _ in 0..argc {
        parts.next().ok_or_else(bad)?;
    }
    let key = ORCA_ENV.as_bytes();
    Ok(parts
        .take_while(|s| !s.is_empty())
        .find_map(|s| s.strip_prefix(key)?.strip_prefix(b"="))
        .map(|v| String::from_utf8_lossy(v).into()))
}

impl ProcInfo for Os {
    fn uid(&self, pid: u32) -> io::Result<u32> {
        Ok(kinfo(pid)?.uid)
    }
    fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
        Ok(Some(kinfo(pid)?.ppid).filter(|&p| p != 0))
    }
    fn orca_env(&self, pid: u32) -> io::Result<Option<Box<str>>> {
        env_value(&procargs(pid)?)
    }
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>> {
        // SAFETY: plain syscall on a pid value, no memory passed.
        let s = unsafe { libc::getsid(pid_t(pid)?) };
        if s < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(u32::try_from(s).ok().filter(|&s| s != 0))
    }
    /// `basename` = `p_comm`; `path` = `proc_pidpath`, `None` when unreadable.
    fn image(&self, pid: u32) -> io::Result<Image> {
        let basename = kinfo(pid)?.comm;
        let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: `buf` is writable for its full length, passed as the size.
        let n = unsafe {
            libc::proc_pidpath(
                pid_t(pid)?,
                buf.as_mut_ptr().cast::<c_void>(),
                buf.len() as u32,
            )
        };
        let path = (n > 0)
            .then(|| CStr::from_bytes_until_nul(&buf).ok())
            .flatten()
            .map(|p| p.to_string_lossy().into());
        Ok(Image { basename, path })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(argc: i32, tail: &[u8]) -> Vec<u8> {
        let mut buf = argc.to_ne_bytes().to_vec();
        buf.extend_from_slice(tail);
        buf
    }

    #[test]
    fn procargs_env_parse() {
        // "/bin/zsh" + NUL + 7 padding = 16.
        let buf = args(
            2,
            b"/bin/zsh\0\0\0\0\0\0\0\0zsh\0-l\0HOME=/h\0ORCA_TERMINAL_HANDLE=term_ab\0\0junk=1\0",
        );
        assert_eq!(env_value(&buf).unwrap().as_deref(), Some("term_ab"));
        let none = args(1, b"/x\0\0\0\0\0\0x\0ORCA_TERMINAL_HANDLEX=1\0\0");
        assert_eq!(env_value(&none).unwrap(), None);
        assert!(env_value(&[1]).is_err());
    }

    #[test]
    fn procargs_empty_argv0_keeps_first_env() {
        let buf = args(1, b"/bin/sleep\0\0\0\0\0\0\0ORCA_TERMINAL_HANDLE=t\0\0");
        assert_eq!(env_value(&buf).unwrap().as_deref(), Some("t"));
    }

    /// Child for `procargs_live_alignment`.
    #[test]
    #[ignore = "spawned by procargs_live_alignment"]
    fn procargs_child() {
        std::thread::sleep(std::time::Duration::from_secs(5));
    }

    /// Real `KERN_PROCARGS2` layout: exec paths of every length mod 8, empty `argv[0]`, the
    /// handle as the first env var. The child is this test binary: Apple platform binaries
    /// (`/bin/sleep`) do not expose their env to `KERN_PROCARGS2`.
    #[test]
    fn procargs_live_alignment() {
        use std::os::unix::process::CommandExt;
        let exe = std::env::current_exe().unwrap();
        let dir = std::env::temp_dir().join(format!("pernix-procargs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in 1..=8 {
            let link = dir.join("s".repeat(n));
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&exe, &link).unwrap();
            let mut child = std::process::Command::new(&link)
                .arg0("")
                .args(["--ignored", "--exact", "peer::macos::tests::procargs_child"])
                .env_clear()
                .env(ORCA_ENV, "term_live")
                .env("Z", "1") // sorts after the handle: the handle is env[0]
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            // Until exec, the child still shows this process's args.
            let got = (0..200).find_map(|_| {
                let v = procargs(child.id()).ok().and_then(|b| env_value(&b).ok()?);
                if v.as_deref() == Some("term_live") {
                    return Some(());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            });
            let _ = child.kill();
            let _ = child.wait();
            assert!(got.is_some(), "path len {n}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn own_process_reads() {
        let me = std::process::id();
        // SAFETY: getuid has no preconditions.
        let uid = unsafe { libc::getuid() };
        assert_eq!(Os.uid(me).unwrap(), uid);
        assert!(Os.parent(me).unwrap().is_some());
        assert!(Os.session_leader(me).unwrap().is_some());
        Os.orca_env(me).unwrap();
        let img = Os.image(me).unwrap();
        assert!(!img.basename.is_empty());
        assert!(img.path.unwrap().ends_with(&*img.basename) || img.basename.len() == 16);
        assert_eq!(Os.uid(1).unwrap(), 0, "launchd is readable");
        // SAFETY: getppid has no preconditions.
        let ppid = unsafe { libc::getppid() };
        assert_eq!(Os.parent(me).unwrap(), u32::try_from(ppid).ok());
        assert!(Os.uid(u32::MAX >> 1).is_err());
    }
}
