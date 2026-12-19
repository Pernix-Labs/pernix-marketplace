//! `ProcInfo` over `/proc`.

use std::fs;
use std::io;
use std::str::FromStr;

use super::{ExecEnv, Image, ProcInfo, env_strings};

#[derive(Clone, Copy, Debug, Default)]
pub struct Os;

/// `/proc/<pid>/stat` fields after `comm`: 0 state, 1 ppid, 2 pgrp, 3 session, 19 starttime.
fn stat_field<T: FromStr>(pid: u32, ix: usize) -> io::Result<T> {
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

/// `None` when `environ` is empty.
fn exec_env_of(environ: &[u8]) -> Option<ExecEnv> {
    env_strings(environ.split(|&b| b == 0).filter(|s| !s.is_empty()))
}

/// Second NUL-terminated field of `/proc/<pid>/cmdline`.
fn arg1_of(cmdline: &[u8]) -> Option<Box<str>> {
    let argv = cmdline.strip_suffix(b"\0").unwrap_or(cmdline);
    (!cmdline.is_empty())
        .then(|| argv.split(|&b| b == 0).nth(1))
        .flatten()
        .map(|s| String::from_utf8_lossy(s).into())
}

impl ProcInfo for Os {
    fn uid(&self, pid: u32) -> io::Result<u32> {
        status_uid(&fs::read_to_string(format!("/proc/{pid}/status"))?)
    }
    fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
        Ok(Some(stat_field::<u32>(pid, 1)?).filter(|&p| p != 0))
    }
    fn exec_env(&self, pid: u32) -> io::Result<Option<ExecEnv>> {
        Ok(exec_env_of(&fs::read(format!("/proc/{pid}/environ"))?))
    }
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>> {
        Ok(Some(stat_field::<u32>(pid, 3)?).filter(|&s| s != 0))
    }
    fn image(&self, pid: u32) -> io::Result<Image> {
        let exe = fs::read_link(format!("/proc/{pid}/exe"))?;
        let basename = exe.file_name().unwrap_or_default().to_string_lossy().into();
        Ok(Image {
            basename,
            path: Some(exe.to_string_lossy().into()),
        })
    }
    fn arg1(&self, pid: u32) -> io::Result<Option<Box<str>>> {
        Ok(arg1_of(&fs::read(format!("/proc/{pid}/cmdline"))?))
    }
    fn start(&self, pid: u32) -> io::Result<u64> {
        stat_field::<u64>(pid, 19)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environ_parse() {
        let e = b"A=1\0ORCA_TERMINAL_HANDLEX=2\0ORCA_TERMINAL_HANDLE=term_ab\0ORCA_PANE_KEY=pane_ab\0ORCA_AGENT_LAUNCH=1\0";
        assert_eq!(
            exec_env_of(e),
            Some(ExecEnv {
                handle: Some("term_ab".into()),
                pane: Some("pane_ab".into()),
                launch: true
            })
        );
        assert_eq!(exec_env_of(b"A=1\0"), Some(ExecEnv::default()));
        assert_eq!(exec_env_of(b""), None, "empty environ is hidden");
    }

    #[test]
    fn cmdline_arg1() {
        assert_eq!(
            arg1_of(b"node\0/h/bin/claude\0").as_deref(),
            Some("/h/bin/claude")
        );
        assert_eq!(arg1_of(b"\0x\0").as_deref(), Some("x"), "empty argv0");
        assert_eq!(arg1_of(b"sleep\0"), None);
        assert_eq!(arg1_of(b""), None);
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
        assert!(Os.exec_env(me).unwrap().is_some(), "own env is readable");
        Os.arg1(me).unwrap();
        assert!(!Os.image(me).unwrap().basename.is_empty());
        let start = Os.start(me).unwrap();
        assert_eq!(Os.start(me).unwrap(), start, "equal on every read");
    }
}
