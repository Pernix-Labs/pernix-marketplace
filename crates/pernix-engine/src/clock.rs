//! Injected time and entropy: real impls over `SystemTime`/`Instant` and `getrandom`.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use pernix_model::Millis;

pub trait Clock: Send + Sync {
    /// Wall clock, epoch ms.
    fn now(&self) -> Millis;
    /// Monotonic ms since an arbitrary start.
    fn mono_ms(&self) -> u64;
}

pub trait Entropy: Send + Sync {
    fn fill(&self, buf: &mut [u8]);
    /// `fill` that reports a failed source instead of stopping; `false` = `buf` unusable.
    fn try_fill(&self, buf: &mut [u8]) -> bool {
        self.fill(buf);
        true
    }
}

/// `SystemTime` wall clock and `Instant` monotonic clock.
#[derive(Debug)]
pub struct SystemClock {
    pub start: Instant,
}

impl SystemClock {
    pub fn new() -> SystemClock {
        SystemClock {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> SystemClock {
        SystemClock::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Millis {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        Millis(i64::try_from(ms).unwrap_or(i64::MAX))
    }
    fn mono_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// `getrandom`.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsEntropy;

impl Entropy for OsEntropy {
    fn fill(&self, buf: &mut [u8]) {
        // An OS without a working entropy source cannot mint ids safely: stop.
        #[allow(
            clippy::expect_used,
            reason = "no safe fallback for missing OS entropy"
        )]
        getrandom::fill(buf).expect("OS entropy source");
    }
    fn try_fill(&self, buf: &mut [u8]) -> bool {
        getrandom::fill(buf).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_clock_and_entropy() {
        let c = SystemClock::new();
        assert!(c.now().0 > 1_600_000_000_000);
        assert!(c.mono_ms() < 60_000);
        let (mut a, mut b) = ([0u8; 16], [0u8; 16]);
        OsEntropy.fill(&mut a);
        OsEntropy.fill(&mut b);
        assert_ne!(a, b);
    }
}
