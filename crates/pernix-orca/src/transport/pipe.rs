//! Windows named-pipe transport: overlapped I/O with a deadline (DD6). Task 5 fills the bodies.
// Win32 pipe calls need FFI; every `unsafe` block states its invariant in a `// SAFETY:` comment.
#![allow(unsafe_code)]
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 5 implements

use std::ops::Range;
use std::time::Instant;

use super::TransportError;

/// `name` is the NUL-terminated UTF-16 pipe name cached at discovery.
pub(super) fn exchange(
    name: &[u16],
    request: &[u8],
    buf: &mut Vec<u8>,
    deadline: Instant,
    is_keepalive: &dyn Fn(&[u8]) -> bool,
) -> Result<Range<usize>, TransportError> {
    todo!()
}
