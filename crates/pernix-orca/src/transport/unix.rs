//! Unix socket transport (DD6). Task 5 fills the bodies.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 5 implements

use std::ops::Range;
use std::path::Path;
use std::time::Instant;

use super::TransportError;

pub(super) fn exchange(
    socket: &Path,
    request: &[u8],
    buf: &mut Vec<u8>,
    deadline: Instant,
    is_keepalive: &dyn Fn(&[u8]) -> bool,
) -> Result<Range<usize>, TransportError> {
    todo!()
}
