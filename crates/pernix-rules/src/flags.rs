//! Derived flags (R13, task 7). Stub until task 7 lands.

use pernix_model::{FlagSet, Item, Millis, Observations};

use crate::board::Board;

/// Flags of `item` from the board, observations, running cap and `now` (R13.1).
pub fn flags<B: Board>(
    item: &Item,
    board: &B,
    obs: &Observations,
    cap: u16,
    now: Millis,
) -> FlagSet {
    let _ = (item, board, obs, cap, now);
    todo!("task 7")
}
