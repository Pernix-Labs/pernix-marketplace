//! Per-item derived data (DE3, DE4) and the merge event diff (DE5).
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use pernix_model::{DocGate, FlagSet, IdemKey, Item, ItemId, Observations};
use pernix_rules::Board;
use pernix_store::Index;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Derived {
    pub gates: Option<[DocGate; 3]>,
    pub flags: FlagSet,
    /// Sorted `identity` of every history event.
    pub seen: Box<[u64]>,
}

/// `fnv64(item id ‖ key ‖ group index)` (DE5).
pub fn identity(item: ItemId, key: &IdemKey, group: u16) -> u64 {
    todo!()
}

/// Gates, flags and seen ids of one loaded item.
pub fn derive<B: Board>(
    item: &Item,
    board: &B,
    obs: &Observations,
    cap: u16,
    now: pernix_model::Millis,
) -> Derived {
    todo!()
}

/// History positions of `item` whose identity is not in `seen` (sorted), in file order, with their group index.
pub fn unseen(item: &Item, seen: &[u64], out: &mut Vec<(usize, u16)>) {
    todo!()
}

/// Index positions of items whose `deps` name `id` (DE4 reverse scan).
pub fn dependents(index: &Index, id: ItemId, out: &mut Vec<u32>) {
    todo!()
}
