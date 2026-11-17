//! Scripted replies of the fake runtime (R10.2). Task 7 fills the behavior.

use std::path::PathBuf;

/// One scripted reply for one call of a method.
#[derive(Clone, Debug)]
pub enum Script {
    /// Fixture file's `result` wrapped in a success envelope.
    Fixture(PathBuf),
    /// Raw line sent as is (`\n` appended).
    Bytes(Vec<u8>),
    Error {
        code: String,
        message: String,
    },
    /// Waits before answering (past the timeout in tests).
    Delay(u64),
    /// Keepalive lines before the reply.
    Keepalives(u32),
    CloseMid,
    WrongId,
    NotJson,
}
