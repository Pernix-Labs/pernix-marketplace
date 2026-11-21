//! Pure scheduling over slots: commit, push, fetch per `Repo::due`, staging sweep hourly.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 6"
)]

use pernix_model::Millis;

use crate::core::Slot;

/// Position in `Core.repos`.
pub type SlotIx = u16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Commit,
    Push,
    Fetch,
    Sweep,
}

/// Staging sweep period.
pub const SWEEP_EVERY_MS: i64 = 3_600_000;
/// Staged uploads older than this are swept (`older_than = now - 24 h`).
pub const STAGING_TTL_MS: i64 = 86_400_000;

/// Single-flight flags of one slot: a net job is queued or running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flight {
    pub fetch: bool,
    pub push: bool,
}

/// Earliest due operation over every slot.
pub fn next(slots: &[Slot], now: Millis) -> Option<(Millis, SlotIx, Op)> {
    todo!()
}
