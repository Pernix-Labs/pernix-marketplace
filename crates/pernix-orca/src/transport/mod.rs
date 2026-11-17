//! One request line out, one response line in, with a deadline (DD4, DD6). Task 5 fills the bodies.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 5 implements, task 6 uses

use std::io;
use std::ops::Range;
use std::time::Instant;

use crate::discovery::Endpoint;

#[cfg(windows)]
mod pipe;
#[cfg(unix)]
mod unix;

/// Response line cap (R2.6).
pub const MAX_LINE: usize = 16 << 20;
/// Response buffer capacity at start and after `TooLarge` (DD4).
pub const INITIAL_BUF: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportError {
    Connect(io::ErrorKind),
    Timeout,
    TooLarge,
    /// Stream ended before a full line.
    Eof,
}

/// Connects to `endpoint`, writes `request` (one line, `\n` included), reads lines into `buf`
/// until one is not a keepalive, by `deadline`. Returns that line's range in `buf`.
pub fn exchange(
    endpoint: &Endpoint,
    request: &[u8],
    buf: &mut Vec<u8>,
    deadline: Instant,
    is_keepalive: &dyn Fn(&[u8]) -> bool,
) -> Result<Range<usize>, TransportError> {
    todo!()
}
