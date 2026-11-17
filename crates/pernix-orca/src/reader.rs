//! `Reader`: ties schedule, routes, client, CLI and schemas into `tick` (design "Tick flow"). Task 10 fills the bodies.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 10 implements

use std::sync::Arc;

use crate::Config;
use crate::error::ReadError;
use crate::method::Method;
use crate::route::OrcaState;
use crate::snapshot::{Sections, Snapshot};

/// Outcome of one tick (R7.1, R8.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub changed: Sections,
    pub state_changed: bool,
}

/// Counters for the P14 footer. Indexed by `Method::index()`.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub cli_spawns: u64,
    pub cli_wall_ms_total: u64,
    /// Wall ms of the last CLI read per method.
    pub cli_last: [Option<u32>; Method::COUNT],
    /// Rows dropped for row-level drift per method (R4.2).
    pub dropped: [u64; Method::COUNT],
}

pub struct Reader {
    snapshot: Arc<Snapshot>,
    state: OrcaState,
    stats: Stats,
}

impl Reader {
    /// Allocates every reusable buffer (DD4).
    pub fn new(cfg: Config) -> Reader {
        todo!()
    }

    /// R6.4.
    pub fn set_watched(&mut self, watched: bool) {
        todo!()
    }

    /// Marks every tier due at the next tick, at most once per 2 s (R6.8).
    pub fn read_now(&mut self, now_ms: u64) {
        todo!()
    }

    /// Caller-clock ms of the next due read (R6.1).
    pub fn next_due(&self, now_ms: u64) -> u64 {
        todo!()
    }

    pub fn tick(&mut self, now_ms: u64) -> Tick {
        todo!()
    }

    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    pub fn state(&self) -> &OrcaState {
        &self.state
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// Last failed read of `method`, for logs.
    pub fn last_error(&self, method: Method) -> Option<&ReadError> {
        todo!()
    }
}
