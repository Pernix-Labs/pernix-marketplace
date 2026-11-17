//! Synchronous named-pipe server primitive for the fake and transport tests. Task 5 fills the bodies.
// Win32 pipe calls need FFI; every `unsafe` block states its invariant in a `// SAFETY:` comment.
#![allow(unsafe_code)]
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 5 implements

use std::io;

/// One `CreateNamedPipeW` instance (byte mode, default DACL).
pub struct PipeServer {
    name: Box<[u16]>,
}

impl PipeServer {
    /// `name` is NUL-terminated UTF-16.
    pub fn new(name: &[u16]) -> io::Result<PipeServer> {
        todo!()
    }

    /// Blocks until a client connects.
    pub fn accept(&mut self) -> io::Result<()> {
        todo!()
    }

    /// Reads one line (without `\n`) into `buf`.
    pub fn read_line(&mut self, buf: &mut Vec<u8>) -> io::Result<()> {
        todo!()
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        todo!()
    }

    pub fn disconnect(&mut self) -> io::Result<()> {
        todo!()
    }
}
