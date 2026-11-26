//! Production `GitHub` port: the `gh` round runs in the store (spawning stays there, R12.8).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use pernix_store::GitEnv;
use pernix_store::gh::{self, Gh};

use super::port::{Fail, GitHub};

pub struct GhCli(Gh);

impl GhCli {
    /// `Some(p)` runs exactly `p` and never reads `PATH` (R11.2); `None` finds `gh` on `PATH` per round.
    pub fn new(program: Option<PathBuf>, env: &GitEnv) -> Self {
        Self(Gh::new(program, env))
    }
}

impl GitHub for GhCli {
    fn round(&self, login: &str, body: &[u8], cancel: &AtomicBool) -> Result<Vec<u8>, Fail> {
        self.0.round(login, body, cancel).map_err(|f| match f {
            gh::Fail::GhMissing => Fail::GhMissing,
            gh::Fail::Auth => Fail::Auth,
            gh::Fail::TokenStall => Fail::TokenStall,
            gh::Fail::Offline => Fail::Offline,
            gh::Fail::RateLimited { until } => Fail::RateLimited { until },
            gh::Fail::BadOutput => Fail::BadOutput,
            gh::Fail::Cancelled => Fail::Cancelled,
        })
    }
}
