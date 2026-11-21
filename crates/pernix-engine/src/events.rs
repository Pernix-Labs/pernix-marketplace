//! Event log: ring of encoded frames plus broadcast (R3, arch §9.5).
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use std::collections::VecDeque;
use std::collections::vec_deque;

use bytes::Bytes;
use pernix_model::{Actor, Event, Handle, Item, ItemId};
use pernix_store::StoreError;
use tokio::sync::broadcast;

/// Ring and broadcast capacity.
pub const RING_CAP: usize = 2048;

/// Who an event is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActorKey {
    Human,
    System,
    Agent(Handle),
}

/// Draft-note events go to their author only (R3.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    All,
    Author(ActorKey),
}

/// One encoded SSE frame.
#[derive(Clone, Debug)]
pub struct Ev {
    pub pos: u64,
    pub frame: Bytes,
    pub audience: Audience,
}

pub struct EventLog {
    boot: u64,
    next: u64,
    ring: VecDeque<Ev>,
    tx: broadcast::Sender<Ev>,
}

/// Result of a resume request (R3.5, R3.6).
pub enum Since<'a> {
    Replay(vec_deque::Iter<'a, Ev>),
    Resync,
}

impl EventLog {
    pub fn new(boot: u64) -> EventLog {
        todo!()
    }

    pub fn boot(&self) -> u64 {
        todo!()
    }

    /// Encodes `ev` of `item` once, pushes it to the ring and broadcasts it; returns its `pos`.
    pub fn append(&mut self, item: &Item, ev: &Event, actor: &Actor) -> u64 {
        todo!()
    }

    /// Item-scoped store report (`report` kind, R12.5); not history.
    pub fn report(&mut self, item: ItemId, err: &StoreError) -> u64 {
        todo!()
    }

    pub fn since(&self, boot: u64, pos: u64) -> Since<'_> {
        todo!()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Ev> {
        todo!()
    }
}
