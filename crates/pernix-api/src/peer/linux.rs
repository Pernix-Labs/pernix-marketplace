//! `ProcInfo` over `/proc`.

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;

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

fn env_value(environ: &[u8]) -> Option<Box<str>> {
    environ
        .split(|&b| b == 0)
        .find_map(|s| s.strip_prefix(ORCA_ENV.as_bytes())?.strip_prefix(b"="))
        .map(|v| String::from_utf8_lossy(v).into())
}

impl ProcInfo for Os {
    fn uid(&self, pid: u32) -> io::Result<u32> {
        Ok(fs::metadata(format!("/proc/{pid}"))?.uid())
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
    fn own_process_reads() {
        let me = std::process::id();
        assert_eq!(
            Os.uid(me).unwrap(),
            fs::metadata("/proc/self").unwrap().uid()
        );
        assert!(Os.parent(me).unwrap().is_some());
        assert!(Os.session_leader(me).unwrap().is_some());
        Os.orca_env(me).unwrap();
        assert!(!Os.image(me).unwrap().basename.is_empty());
    }
}
