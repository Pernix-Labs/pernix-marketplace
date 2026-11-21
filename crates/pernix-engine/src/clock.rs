//! Injected time and entropy: real impls over `SystemTime`/`Instant` and `getrandom`.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use std::time::Instant;

use getrandom as _; // `OsEntropy` (task 4)

use pernix_model::Millis;

pub trait Clock: Send + Sync {
    /// Wall clock, epoch ms.
    fn now(&self) -> Millis;
    /// Monotonic ms since an arbitrary start.
    fn mono_ms(&self) -> u64;
}

pub trait Entropy: Send + Sync {
    fn fill(&self, buf: &mut [u8]);
}

/// `SystemTime` wall clock and `Instant` monotonic clock.
#[derive(Debug)]
pub struct SystemClock {
    pub start: Instant,
}

impl SystemClock {
    pub fn new() -> SystemClock {
        todo!()
    }
}

impl Default for SystemClock {
    fn default() -> SystemClock {
        SystemClock::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Millis {
        todo!()
    }
    fn mono_ms(&self) -> u64 {
        todo!()
    }
}

/// `getrandom`.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsEntropy;

impl Entropy for OsEntropy {
    fn fill(&self, buf: &mut [u8]) {
        todo!()
    }
}
