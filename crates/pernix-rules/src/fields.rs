//! Field edits under the lock table (R2, R6, R17.4) (task 4). Stub: `apply` dispatches here; task 4 replaces the bodies.
//!
//! Commands: EditTitle, EditDescription, EditAgentModel, EditEffort, EditType, SetSkips, SetAutoApprove, SetAutoMerge, RecordRuling.

use pernix_model::{CommandKind, Item, RuleError};

use crate::board::{Board, Ctx, Stamp};
use crate::roles::By;

/// Checked plan for this module's commands. Task 4 gives it variants.
pub enum Plan {}

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    let _ = (item, kind, by, ctx);
    todo!("task 4")
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let _ = (item, plan, kind, st);
}
