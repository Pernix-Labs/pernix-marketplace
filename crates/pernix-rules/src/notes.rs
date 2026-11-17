//! Annotation notes and request changes (R16) (task 5). Stub: `apply` dispatches here; task 5 replaces the bodies.
//!
//! Commands: AddNote, EditNote, DeleteNote, RequestChanges.

use pernix_model::{CommandKind, Item, RuleError};

use crate::board::{Board, Ctx, Stamp};
use crate::roles::By;

/// Checked plan for this module's commands. Task 5 gives it variants.
pub enum Plan {}

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    let _ = (item, kind, by, ctx);
    todo!("task 5")
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let _ = (item, plan, kind, st);
}
