//! Scripted replies of the fake runtime (R10.2).

use std::path::PathBuf;

/// One scripted reply for one call of a method.
#[derive(Clone, Debug)]
pub enum Script {
    /// Fixture file's `result` wrapped in a success envelope. Relative paths resolve against
    /// the fixtures dir.
    Fixture(PathBuf),
    /// Raw line sent as is (`\n` appended).
    Bytes(Vec<u8>),
    Error {
        code: String,
        message: String,
    },
    /// Waits before answering with the default fixture (past the timeout in tests).
    Delay(u64),
    /// Keepalive lines before the default fixture's reply.
    Keepalives(u32),
    /// First half of the default reply, no `\n`, then close.
    CloseMid,
    /// Default reply under another `id`.
    WrongId,
    /// Default reply under another `_meta.runtimeId` (a restart seen mid read).
    Runtime(String),
    NotJson,
}
