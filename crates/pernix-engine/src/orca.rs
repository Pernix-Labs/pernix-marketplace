//! Orca thread state: the reader's snapshot published on change only (R14).
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 6"
)]

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};
use std::thread::Thread;

use pernix_orca::{OrcaState, Path, Reader, Sections, Snapshot};

use crate::verify::TermIndex;

/// What the runtime side reads; replaced as a whole on change.
#[derive(Clone, Debug)]
pub struct Published {
    pub snap: Arc<Snapshot>,
    pub state: OrcaState,
    pub ages: [(Sections, Path, Option<u64>); 9],
    /// Rebuilt when the terminals, runs or workers section changes.
    pub terms: Arc<TermIndex>,
    /// Monotonic ms of the publish.
    pub at: u64,
}

/// Shared between the Orca thread and the runtime.
#[derive(Debug)]
pub struct Shared {
    pub cur: RwLock<Arc<Published>>,
    /// SSE subscriber count > 0 (R14.2).
    pub watched: AtomicBool,
    pub read_now: AtomicBool,
    /// The Orca thread, unparked on `read_now` or `watched` changes.
    pub thread: Thread,
}

/// One loop turn: apply `watched` / `read_now`, tick, publish on change; returns the next wake (ms).
pub fn step(reader: &mut Reader, shared: &Shared, now: u64) -> u64 {
    todo!()
}
