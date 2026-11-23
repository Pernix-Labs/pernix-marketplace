//! C2 ownership checks for uninstall and purge.

/// Effective uid of this process.
#[cfg(unix)]
pub fn euid() -> u32 {
    #[allow(unsafe_code, reason = "FFI: geteuid(2), no arguments, cannot fail")]
    // SAFETY: geteuid takes nothing and always succeeds.
    unsafe {
        libc::geteuid()
    }
}

/// No uid on Windows: `purge::resolve` ignores it and compares the owner SID
/// with the token user SID (`owned_by_me`).
#[cfg(windows)]
pub const fn euid() -> u32 {
    0
}

/// `true` when `path` (not followed) is owned by `uid`.
#[cfg(unix)]
pub fn owned_by(path: &std::path::Path, uid: u32) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt as _;
    Ok(std::fs::symlink_metadata(path)?.uid() == uid)
}

/// `true` when the owner SID of `path` equals this process's token user SID.
#[cfg(windows)]
pub fn owned_by_me(path: &std::path::Path) -> std::io::Result<bool> {
    win::owned_by_me(path)
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "FFI: GetNamedSecurityInfoW, OpenProcessToken, GetTokenInformation, EqualSid"
)]
mod win {
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::Path;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: from a successful `OpenProcessToken`, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    struct SecDesc(PSECURITY_DESCRIPTOR);

    impl Drop for SecDesc {
        fn drop(&mut self) {
            // SAFETY: LocalAlloc'ed by `GetNamedSecurityInfoW`, freed once.
            unsafe { LocalFree(self.0) };
        }
    }

    pub(super) fn owned_by_me(path: &Path) -> io::Result<bool> {
        let w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut owner: PSID = null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: `w` is NUL-terminated; `owner` points into `sd`, which we free once.
        let rc = unsafe {
            GetNamedSecurityInfoW(
                w.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &raw mut owner,
                null_mut(),
                null_mut(),
                null_mut(),
                &raw mut sd,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(rc.cast_signed()));
        }
        let _sd = SecDesc(sd);
        let mut tok: HANDLE = null_mut();
        // SAFETY: pseudo handle of the current process; `tok` receives an owned handle.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut tok) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let tok = Handle(tok);
        // `TOKEN_USER` + SID (≤ 68 B): u64 buffer for alignment.
        let mut buf = [0u64; 32];
        let mut len = 0u32;
        // SAFETY: `buf` is writable for the length given and aligned for `TOKEN_USER`.
        let ok = unsafe {
            GetTokenInformation(
                tok.0,
                TokenUser,
                buf.as_mut_ptr().cast(),
                u32::try_from(size_of_val(&buf)).unwrap_or(0),
                &raw mut len,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: on success `buf` starts with a `TOKEN_USER` whose SID points inside `buf`.
        let me = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        // SAFETY: both SIDs are valid while `buf` and `_sd` live.
        Ok(unsafe { EqualSid(owner, me) } != 0)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn own_files_are_owned() {
        let me = euid();
        let tmp = std::env::temp_dir().join(format!("pernix-svc-owner-{}", std::process::id()));
        std::fs::write(&tmp, b"x").unwrap();
        assert!(owned_by(&tmp, me).unwrap());
        assert!(!owned_by(&tmp, me.wrapping_add(1)).unwrap());
        let _ = std::fs::remove_file(&tmp);
    }
}
