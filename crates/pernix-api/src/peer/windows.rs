//! `ProcInfo` over Toolhelp snapshots and `QueryFullProcessImageNameW`.
//!
//! No uid walk, no env read (PEB read rejected as invasive): the pipe's owner-only DACL
//! limits clients to the user, and `classify` applies the basename / install-dir rules.
#![allow(
    unsafe_code,
    reason = "Win32 FFI: Toolhelp snapshot, OpenProcess, QueryFullProcessImageNameW"
)]

use std::cell::OnceCell;
use std::io;
use std::mem::size_of;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use super::{ExecEnv, Image, ProcInfo};

/// Build one per `classify` walk: the first read takes the one Toolhelp snapshot it uses.
#[derive(Debug, Default)]
pub struct Os {
    snap: OnceCell<Box<[Row]>>,
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a valid handle this wrapper owns and closes once.
        unsafe { CloseHandle(self.0) };
    }
}

#[derive(Debug)]
struct Row {
    pid: u32,
    ppid: u32,
    name: Box<str>,
}

fn snapshot() -> io::Result<Box<[Row]>> {
    // SAFETY: no pointers passed; the result is checked against INVALID_HANDLE_VALUE.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snap = Owned(snap);
    let mut e = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut rows = Vec::new();
    // SAFETY: `snap` is a live snapshot handle; `e` is a writable entry with `dwSize` set.
    let mut ok = unsafe { Process32FirstW(snap.0, &raw mut e) } != 0;
    while ok {
        let len = e
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(e.szExeFile.len());
        rows.push(Row {
            pid: e.th32ProcessID,
            ppid: e.th32ParentProcessID,
            name: String::from_utf16_lossy(&e.szExeFile[..len]).into(),
        });
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap.0, &raw mut e) } != 0;
    }
    Ok(rows.into())
}

impl Os {
    fn rows(&self) -> io::Result<&[Row]> {
        if let Some(r) = self.snap.get() {
            return Ok(r);
        }
        let rows = snapshot()?;
        Ok(self.snap.get_or_init(|| rows))
    }

    fn entry(&self, pid: u32) -> io::Result<&Row> {
        self.rows()?
            .iter()
            .find(|r| r.pid == pid)
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

/// Full image path; `None` when the process cannot be opened (basename rule still applies).
fn full_path(pid: u32) -> Option<Box<str>> {
    // SAFETY: no pointers passed; a null result is checked.
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let h = Owned(h);
    let mut buf = vec![0u16; 32_768];
    let mut len = buf.len() as u32;
    // SAFETY: `h` is a live process handle; `buf` is writable for `len` u16s and `len` is updated.
    let ok = unsafe {
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &raw mut len)
    };
    (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]).into())
}

impl ProcInfo for Os {
    /// Windows has no uid walk; `classify` never reads it.
    fn uid(&self, pid: u32) -> io::Result<u32> {
        self.entry(pid).map(|_| 0)
    }
    /// `None` when the parent exited: the chain ends there instead of failing closed.
    fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
        let e = self.entry(pid)?;
        let alive = e.ppid != pid && self.rows()?.iter().any(|r| r.pid == e.ppid);
        Ok(alive.then_some(e.ppid))
    }
    /// No env read (NG3); `classify` never calls it on Windows.
    fn exec_env(&self, _pid: u32) -> io::Result<Option<ExecEnv>> {
        Ok(None)
    }
    fn session_leader(&self, _pid: u32) -> io::Result<Option<u32>> {
        Ok(None)
    }
    fn image(&self, pid: u32) -> io::Result<Image> {
        Ok(Image {
            basename: self.entry(pid)?.name.clone(),
            path: full_path(pid),
        })
    }
    fn arg1(&self, _pid: u32) -> io::Result<Option<Box<str>>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_process_reads() {
        let me = std::process::id();
        let os = Os::default();
        assert!(os.parent(me).unwrap().is_some());
        let img = os.image(me).unwrap();
        assert!(
            img.path
                .unwrap()
                .to_ascii_lowercase()
                .ends_with(&img.basename.to_ascii_lowercase()[..])
        );
    }
}
