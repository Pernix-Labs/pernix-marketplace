//! PR sub-states (R11).

use crate::text::GitSha;
use crate::time::Millis;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrState {
    pub number: u32,
    pub head: GitSha,
    pub ci: Ci,
    pub ci_at: Millis,
    pub conflict: bool,
    pub verdict: PrVerdict,
    pub verdict_at: Option<Millis>,
    /// Time H granted merge permission. None = not granted or revoked.
    pub permission: Option<Millis>,
    pub merged: Option<GitSha>,
    pub cleanup_done: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ci {
    Pending,
    Green,
    Red(RedCause),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RedCause {
    Own,
    Infra,
    Flake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrVerdict {
    Pending,
    Changes,
    Approved,
}
