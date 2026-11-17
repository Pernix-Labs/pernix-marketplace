//! Caller-supplied UTC timestamps (R1.3). Rules never read a clock.

/// UTC milliseconds since the Unix epoch. 8 B.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Millis(pub i64);

impl Millis {
    /// `self - earlier`, clamped at the `i64` bounds.
    #[must_use]
    pub const fn saturating_sub(self, earlier: Self) -> Self {
        Self(self.0.saturating_sub(earlier.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_and_sub() {
        assert!(Millis(1) < Millis(2));
        assert_eq!(Millis(5).saturating_sub(Millis(2)), Millis(3));
        assert_eq!(Millis(i64::MIN).saturating_sub(Millis(1)), Millis(i64::MIN));
    }
}
