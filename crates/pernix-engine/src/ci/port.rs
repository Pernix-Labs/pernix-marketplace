//! Process boundary to GitHub (D10a).

use std::sync::atomic::AtomicBool;

use pernix_model::Millis;

pub trait GitHub: Send + Sync {
    /// One round for `login`: token, then the GraphQL body. `cancel` set on daemon stop.
    fn round(&self, login: &str, body: &[u8], cancel: &AtomicBool) -> Result<Vec<u8>, Fail>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    GhMissing,
    Auth,
    TokenStall,
    Offline,
    RateLimited { until: Option<Millis> },
    BadOutput,
    Cancelled,
}

impl Fail {
    /// The round's token read succeeded: only stage-2 failures (DS2, A2).
    /// `Auth` counts as not read: one variant covers both stages, so a stall streak is never reset by it.
    pub fn token_ok(self) -> bool {
        matches!(
            self,
            Self::Offline | Self::RateLimited { .. } | Self::BadOutput
        )
    }
}
