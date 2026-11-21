//! `ProcInfo` over macOS `proc_pidinfo` and `sysctl`.
#![allow(
    unsafe_code,
    reason = "libc FFI: proc_pidinfo, proc_pidpath, sysctl, getsid"
)]

use std::ffi::{CStr, c_int, c_void};
use std::io;
use std::mem::{MaybeUninit, size_of};
use std::ptr;

use super::{Image, ORCA_ENV, ProcInfo};

#[derive(Clone, Copy, Debug, Default)]
pub struct Os;

fn pid_t(pid: u32) -> io::Result<c_int> {
    c_int::try_from(pid).map_err(|_| io::ErrorKind::InvalidInput.into())
}

/// `PROC_PIDTBSDINFO`: readable for every process, any uid.
fn bsdinfo(pid: u32) -> io::Result<libc::proc_bsdinfo> {
    let mut info = MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = size_of::<libc::proc_bsdinfo>() as c_int;
    // SAFETY: `info` is a writable buffer of exactly `size` bytes; the kernel writes at most that.
    let n = unsafe {
        libc::proc_pidinfo(
            pid_t(pid)?,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast::<c_void>(),
            size,
        )
    };
    if n <= 0 {
        return Err(io::Error::last_os_error());
    }
    if n != size {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // SAFETY: the kernel filled all `size` bytes (checked above); the struct is plain data.
    Ok(unsafe { info.assume_init() })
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
    let mut parts = buf[4..].split(|&b| b == 0);
    parts.next().ok_or_else(bad)?; // exec path
    let mut parts = parts.skip_while(|s| s.is_empty());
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
        Ok(bsdinfo(pid)?.pbi_uid)
    }
    fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
        Ok(Some(bsdinfo(pid)?.pbi_ppid).filter(|&p| p != 0))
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
    fn image(&self, pid: u32) -> io::Result<Image> {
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
        let path = CStr::from_bytes_until_nul(&buf)
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
        let path = path.to_string_lossy();
        let basename = path.rsplit('/').next().unwrap_or_default().into();
        Ok(Image {
            basename,
            path: Some(path.into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procargs_env_parse() {
        let mut buf = 2i32.to_ne_bytes().to_vec();
        buf.extend_from_slice(
            b"/bin/zsh\0\0\0\0zsh\0-l\0HOME=/h\0ORCA_TERMINAL_HANDLE=term_ab\0\0junk=1\0",
        );
        assert_eq!(env_value(&buf).unwrap().as_deref(), Some("term_ab"));
        let mut none = 1i32.to_ne_bytes().to_vec();
        none.extend_from_slice(b"/x\0\0x\0ORCA_TERMINAL_HANDLEX=1\0\0");
        assert_eq!(env_value(&none).unwrap(), None);
        assert!(env_value(&[1]).is_err());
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
        assert!(!Os.image(me).unwrap().basename.is_empty());
    }
}
