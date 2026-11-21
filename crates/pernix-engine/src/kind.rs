//! `Op -> EventKind` table and the event summary writer (R3.2).
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use pernix_model::wire::EventKind;
use pernix_model::{Item, Op};

/// Summary cap in chars; CR, LF and TAB become spaces.
pub const SUMMARY_MAX: usize = 200;

/// Exhaustive `match` over `Op`: a new variant fails to compile here.
pub const fn kind(op: &Op) -> EventKind {
    todo!()
}

/// Writes the summary of `op` on `item` as a JSON string body (no quotes) into `out`.
pub fn summary(item: &Item, op: &Op, out: &mut Vec<u8>) {
    todo!()
}
