//! Agent claim verification (R4.3-R4.6): rules a/b over the terminals section, foreman roots.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 6"
)]

use std::collections::HashMap;
use std::sync::Arc;

use pernix_model::wire::VerifyReason;
use pernix_model::{AgentActor, AgentName, Handle, ModelName};
use pernix_orca::{Run, Terminal, Worker};

use crate::orca::Published;

/// `X-Pernix-Terminal: <handle> <paneKey> <worktreeId>` (+ `X-Pernix-Agent: <agent> <model>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub handle: Handle,
    pub pane: Box<str>,
    pub worktree: Box<str>,
    pub agent: Option<AgentName>,
    pub model: Option<ModelName>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotVerified {
    pub reason: VerifyReason,
    pub data_age_ms: Option<u64>,
}

/// A key held by one row or by several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Row(u32),
    Dup,
}

/// Built once per terminals-section `Arc` change.
#[derive(Debug, Default)]
pub struct TermIndex {
    rows: Option<Arc<[Terminal]>>,
    by_handle: HashMap<Box<str>, u32>,
    by_pane: HashMap<Box<str>, Hit>,
    by_recorded: HashMap<Box<str>, Hit>,
    /// Sorted `fnv64` of run `coordinator_handle`s minus worker terminal handles.
    roots: Box<[u64]>,
}

impl TermIndex {
    pub fn build(rows: &Arc<[Terminal]>, runs: &[Run], workers: &[Worker]) -> TermIndex {
        todo!()
    }

    pub fn row(&self, handle: &str) -> Option<&Terminal> {
        todo!()
    }

    /// R4.6: claim bits ignored.
    pub fn is_foreman(&self, handle: &str) -> bool {
        todo!()
    }
}

/// Sorted hashes of run coordinators that are not dispatched workers.
pub fn roots(runs: &[Run], workers: &[Worker]) -> Box<[u64]> {
    todo!()
}

/// Rules a/b, worktree match, agent and model resolution (R4.5).
pub fn verify_claim(claim: &Claim, published: &Published) -> Result<AgentActor, NotVerified> {
    todo!()
}
