//! CLI token, one-use open tokens, sessions (DE12), Host/Origin checks (R5).
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 8"
)]

use std::io;
use std::path::PathBuf;

use pernix_engine::{DataDir, Entropy};
use pernix_model::Millis;

pub const TOKEN_LEN: usize = 32;
/// Live open tokens at most.
pub const OPEN_MAX: usize = 16;
pub const OPEN_TTL_MS: u64 = 60_000;
/// Session idle expiry.
pub const SESSION_IDLE_DAYS: u32 = 30;
pub const COOKIE: &str = "pernix_session";

/// `<data>/cli.token` (0600).
#[derive(Debug)]
pub struct CliToken([u8; TOKEN_LEN]);

impl CliToken {
    pub fn load_or_create(data: &DataDir, entropy: &dyn Entropy) -> io::Result<CliToken> {
        todo!()
    }

    /// Hex form from `X-Pernix-Token`; constant time.
    pub fn check(&self, header: &[u8]) -> bool {
        todo!()
    }
}

/// In memory, ≤ 16 live, 60 s, one use.
#[derive(Debug, Default)]
pub struct OpenTokens {
    live: Vec<([u8; TOKEN_LEN], u64)>,
}

impl OpenTokens {
    /// Hex token; the oldest is dropped past `OPEN_MAX`.
    pub fn issue(&mut self, now_mono: u64, entropy: &dyn Entropy) -> Box<str> {
        todo!()
    }

    /// One use: a hit is removed.
    pub fn redeem(&mut self, token: &str, now_mono: u64) -> bool {
        todo!()
    }
}

/// `<data>/sessions`: `sha256(session_key ‖ session_id)` + last-used day; `<data>/session.key`.
#[derive(Debug)]
pub struct Sessions {
    path: PathBuf,
    key: [u8; TOKEN_LEN],
    rows: Vec<([u8; TOKEN_LEN], u32)>,
}

impl Sessions {
    pub fn load(data: &DataDir, entropy: &dyn Entropy, now: Millis) -> io::Result<Sessions> {
        todo!()
    }

    /// New session id (cookie value, hex).
    pub fn create(&mut self, now: Millis, entropy: &dyn Entropy) -> io::Result<Box<str>> {
        todo!()
    }

    /// Valid and not idle past 30 days; refreshes the last-used day.
    pub fn check(&mut self, cookie: &str, now: Millis) -> bool {
        todo!()
    }

    /// Revokes every session; returns the count.
    pub fn revoke_all(&mut self) -> io::Result<usize> {
        todo!()
    }
}

/// Xor fold over fixed 32 B.
pub fn ct_eq(a: &[u8; TOKEN_LEN], b: &[u8; TOKEN_LEN]) -> bool {
    todo!()
}

/// `Host` must be `127.0.0.1:<port>` or `localhost:<port>`; mismatch = 421.
pub fn host_ok(host: Option<&[u8]>, port: u16) -> bool {
    todo!()
}

/// Mutating UI requests: `Origin` absent or same origin.
pub fn origin_ok(origin: Option<&[u8]>, port: u16) -> bool {
    todo!()
}
