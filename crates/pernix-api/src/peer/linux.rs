//! `ProcInfo` over `/proc`.

use std::fs;
use std::io;

use super::{Image, ORCA_ENV, ProcInfo};

#[derive(Clone, Copy, Debug, Default)]
pub struct Os;

/// `/proc/<pid>/stat` fields after `comm`: 0 state, 1 ppid, 2 pgrp, 3 session.
fn stat_field(pid: u32, ix: usize) -> io::Result<u32> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let rest = stat.rfind(')').map(|i| &stat[i + 1..]).ok_or_else(bad)?;
    rest.split_whitespace()
        .nth(ix)
        .and_then(|f| f.parse().ok())
        .ok_or_else(bad)
}

/// Real uid from a `/proc/<pid>/status` text. Not `metadata(/proc/<pid>)`: that is root for
/// a non-dumpable process, which an unprivileged process can make itself.
fn status_uid(status: &str) -> io::Result<u32> {
    status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|v| v.split_whitespace().next()?.parse().ok())
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

fn env_value(environ: &[u8]) -> Option<Box<str>> {
    environ
        .split(|&b| b == 0)
        .find_map(|s| s.strip_prefix(ORCA_ENV.as_bytes())?.strip_prefix(b"="))
        .map(|v| String::from_utf8_lossy(v).into())
}

impl ProcInfo for Os {
    fn uid(&self, pid: u32) -> io::Result<u32> {
        status_uid(&fs::read_to_string(format!("/proc/{pid}/status"))?)
    }
    fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
        Ok(Some(stat_field(pid, 1)?).filter(|&p| p != 0))
    }
    fn orca_env(&self, pid: u32) -> io::Result<Option<Box<str>>> {
        Ok(env_value(&fs::read(format!("/proc/{pid}/environ"))?))
    }
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>> {
        Ok(Some(stat_field(pid, 3)?).filter(|&s| s != 0))
    }
    fn image(&self, pid: u32) -> io::Result<Image> {
        let exe = fs::read_link(format!("/proc/{pid}/exe"))?;
        let basename = exe.file_name().unwrap_or_default().to_string_lossy().into();
        Ok(Image {
            basename,
            path: Some(exe.to_string_lossy().into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environ_parse() {
        let e = b"A=1\0ORCA_TERMINAL_HANDLEX=2\0ORCA_TERMINAL_HANDLE=term_ab\0";
        assert_eq!(env_value(e).as_deref(), Some("term_ab"));
        assert_eq!(env_value(b"A=1\0"), None);
    }

    #[test]
    fn status_uid_is_real() {
        let s = "Name:\tx\nUmask:\t0022\nUid:\t1000\t0\t0\t0\nGid:\t1000\t1000\t1000\t1000\n";
        assert_eq!(status_uid(s).unwrap(), 1000);
        assert!(status_uid("Name:\tx\n").is_err());
    }

    #[test]
    fn own_process_reads() {
        let me = std::process::id();
        // This process is dumpable, so the `/proc/self` owner is its uid.
        let owner = std::os::unix::fs::MetadataExt::uid(&fs::metadata("/proc/self").unwrap());
        assert_eq!(Os.uid(me).unwrap(), owner);
        assert!(Os.parent(me).unwrap().is_some());
        assert!(Os.session_leader(me).unwrap().is_some());
        Os.orca_env(me).unwrap();
        assert!(!Os.image(me).unwrap().basename.is_empty());
    }
}
