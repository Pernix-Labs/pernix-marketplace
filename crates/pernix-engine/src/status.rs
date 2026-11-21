//! System status (R15) from `Core`, the published Orca state and daemon info.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 6"
)]

use pernix_model::wire::{DaemonInfo, SystemStatus};

use crate::core::Core;
use crate::orca::Published;

/// `buf` holds reason texts the view borrows.
pub fn build<'a>(
    core: &'a Core,
    orca: &'a Published,
    daemon: DaemonInfo<'a>,
    buf: &'a mut String,
) -> SystemStatus<'a> {
    todo!()
}
