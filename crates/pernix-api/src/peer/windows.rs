//! `ProcInfo` over Toolhelp snapshots and `QueryFullProcessImageNameW`.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 7"
)]

use std::io;

use super::{Image, ProcInfo};

#[derive(Clone, Copy, Debug, Default)]
pub struct Os;

impl ProcInfo for Os {
    fn uid(&self, pid: u32) -> io::Result<u32> {
        todo!()
    }
    fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
        todo!()
    }
    fn orca_env(&self, pid: u32) -> io::Result<Option<Box<str>>> {
        todo!()
    }
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>> {
        todo!()
    }
    fn image(&self, pid: u32) -> io::Result<Image> {
        todo!()
    }
}
