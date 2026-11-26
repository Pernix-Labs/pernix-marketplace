//! Start request, cancel, the start dry run and the spawn-caller check (assignee-start R3,
//! design C2). Who may do each lives only here.

use pernix_model::{
    Action, Actor, Item, ItemType, Op, Role, RoleSet, RuleError, StartRequest, Status,
    text::check_reason,
};

use crate::board::{Board, Ctx, Stamp};
use crate::roles::{By, primary};
use crate::table::{AssigneeKind, MoveInput, evaluate, find_row, open_assignment};
use crate::transition;

// PROVISIONAL Q5: task 13
pub const REQUEST_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);
// PROVISIONAL Q5: task 13
pub const CANCEL_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);

/// The caller may run `worker-start` itself (R4.2).
// PROVISIONAL Q4: task 12
pub fn may_spawn(roles: RoleSet) -> bool {
    roles.intersects(RoleSet::of(Role::H).with(Role::FM))
}

/// `Start` with an agent assignee minus the receipt checks: what the start flow asks
/// before it spawns. Returns the status the start moves to.
pub fn check_ready<B: Board>(
    item: &Item,
    actor: &Actor,
    ctx: &Ctx<'_, B>,
    capacity_override: Option<&str>,
) -> Result<Status, RuleError> {
    if item.status.is_terminal() {
        return Err(RuleError::ItemTerminal);
    }
    let by = By::new(item, actor);
    transition::start_checks(item, AssigneeKind::Agent, None, capacity_override, &by, ctx)
        .map(|p| p.to)
}

fn allowed(set: RoleSet, by: &By<'_>) -> Result<(), RuleError> {
    if set.intersects(by.roles) {
        Ok(())
    } else {
        Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action: Action::Start,
        })
    }
}

/// `RequestStart`: Planned, nothing pending or open, and T4/T5 would pass but for capacity
/// (R3.1-R3.3).
pub fn check_request<B: Board>(
    item: &Item,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<(), RuleError> {
    allowed(REQUEST_BY, by)?;
    let to = match item.ty {
        ItemType::Spec => Status::Specifying,
        ItemType::OneOff => Status::InProgress,
    };
    let row = find_row(item.ty, item.status, to, item.skips)
        .filter(|_| item.status == Status::Planned)
        .ok_or(RuleError::InvalidTransition {
            ty: item.ty,
            from: item.status,
            to,
        })?;
    if item.start_request.is_some() || open_assignment(item).is_some() {
        return Err(RuleError::AssignmentOpen);
    }
    let input = MoveInput {
        assignee: Some(AssigneeKind::Agent),
        capacity_override: true,
        ..MoveInput::default()
    };
    evaluate(row, item, to, by.roles, &input, ctx.board, ctx.cap).map_err(RuleError::Preconditions)
}

pub fn commit_request(item: &mut Item, st: &Stamp) {
    // `check_request` passed AgentSet and ModelSet, so both are set.
    if let (Some(agent), Some(model)) = (item.agent, item.model) {
        st.push(item, Op::StartRequested { agent, model });
    }
    item.start_request = Some(StartRequest {
        by: st.actor,
        at: st.at,
    });
}

/// `CancelStartRequest` (R3.4).
pub fn check_cancel(item: &Item, reason: Option<&str>, by: &By<'_>) -> Result<(), RuleError> {
    allowed(CANCEL_BY, by)?;
    if item.start_request.is_none() {
        return Err(RuleError::NothingHeld);
    }
    if let Some(r) = reason {
        check_reason(r)?;
    }
    Ok(())
}

pub fn commit_cancel(item: &mut Item, reason: Option<Box<str>>, st: &Stamp) {
    item.start_request = None;
    st.push(item, Op::StartRequestCancelled { reason });
}
