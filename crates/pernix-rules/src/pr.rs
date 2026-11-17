//! PR sub-states and merge facts (R11) (task 6). Stub: `apply` dispatches here; task 6 replaces the bodies.
//!
//! Commands: RecordCi, RecordConflict, RecordMerged, RecordVerdict, GrantMerge, RevokeMerge, RecordCleanup.

use pernix_model::{CommandKind, Item, RuleError};

use crate::board::{Board, Ctx, Stamp};
use crate::roles::By;

/// Checked plan for this module's commands. Task 6 gives it variants.
pub enum Plan {}

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    let _ = (item, kind, by, ctx);
    todo!("task 6")
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let _ = (item, plan, kind, st);
}
