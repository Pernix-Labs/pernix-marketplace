//! Pure tier timing: bands, gates, backoff, CLI-mode floors (R6, design "Tick flow"). Task 3 fills the bodies.
#![allow(dead_code, unused_variables)] // stub: task 3 implements, task 10 uses

use crate::method::Tier;

/// Cadence rungs in seconds (R6.4); the backoff walks the same steps (R6.6).
pub const RUNGS_S: [u64; 6] = [2, 5, 10, 20, 60, 120];

/// Tiers due at one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Due(u8);

impl Due {
    pub fn contains(self, tier: Tier) -> bool {
        todo!()
    }
}

/// Due times per tier from the caller's clock. No allocation, no clock reads.
#[derive(Clone, Debug)]
pub struct Schedule {
    watched: bool,
    t0_count: u64,
    next_at: [u64; 6],
    backoff_step: u8,
    last_read_now: Option<u64>,
}

impl Schedule {
    pub fn new(now_ms: u64) -> Schedule {
        todo!()
    }

    pub fn next_due(&self, now_ms: u64) -> u64 {
        todo!()
    }

    pub fn due(&mut self, now_ms: u64) -> Due {
        todo!()
    }
}
