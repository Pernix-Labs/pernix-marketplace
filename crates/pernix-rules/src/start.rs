//! Start request, cancel, the start dry run and the spawn-caller check (assignee-start R3,
//! design C2). Who may do each lives only here.

use pernix_model::{
    Action, Actor, Item, ItemType, ModelName, OnceAgent, Op, Role, RoleAgent, RoleSet, RuleError,
    StartRequest, Status, text::check_reason,
};

use crate::board::{Board, Ctx, Stamp};
use crate::roles::{By, primary};
use crate::table::{AssigneeKind, MoveInput, evaluate, find_row, open_assignment};
use crate::{restart, transition};

pub const REQUEST_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);
pub const CANCEL_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);

/// The caller may run `worker-start` itself (R4.2).
pub fn may_spawn(roles: RoleSet) -> bool {
    // H also holds FM (R4.3); ruling R-3 keeps the human from spawning.
    roles.contains(Role::FM) && !roles.contains(Role::H)
}

/// `Start` with an agent assignee (or, with `restart_cause`, `Restart`) minus the receipt
/// checks: what the start flow asks before it spawns. Returns the status after the start.
pub fn check_ready<B: Board>(
    item: &Item,
    actor: &Actor,
    ctx: &Ctx<'_, B>,
    capacity_override: Option<&str>,
    restart_cause: Option<&str>,
    once: Option<&OnceAgent>,
) -> Result<Status, RuleError> {
    if item.status.is_terminal() {
        return Err(RuleError::ItemTerminal);
    }
    let by = By::new(item, actor);
    if let Some(cause) = restart_cause {
        restart::check(item, cause, None, once, &by, ctx.board)?;
        crate::role_agent::check_once(item, once, &by, ctx.board.matrix())?;
        return Ok(item.status);
    }
    let p = transition::start_checks(
        item,
        AssigneeKind::Agent,
        None,
        once,
        capacity_override,
        &by,
        ctx,
    )?;
    crate::role_agent::check_once(item, once, &by, ctx.board.matrix())?;
    Ok(p.to)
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
/// (R3.1-R3.3); or Specifying / In Progress with an open record, a restart request (Q7 b1).
/// Returns true for a restart request.
pub fn check_request<B: Board>(
    item: &Item,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<bool, RuleError> {
    allowed(REQUEST_BY, by)?;
    if matches!(item.status, Status::Specifying | Status::InProgress) {
        if item.start_request.is_some() {
            return Err(RuleError::AssignmentOpen);
        }
        return restart::check_target(item, None, ctx.board).map(|_| true);
    }
    let to = match item.ty {
        ItemType::Spec => Status::Specifying,
        ItemType::Task | ItemType::Spike => Status::InProgress,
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
    evaluate(row, item, to, by.roles, &input, ctx.board, ctx.cap)
        .map(|()| false)
        .map_err(RuleError::Preconditions)
}

/// `entry`: the Coordinator's chosen entry; no model = the agent's own (`default`).
pub fn commit_request(item: &mut Item, restart: bool, entry: RoleAgent, st: &Stamp) {
    if let Some(model) = entry.model.or_else(|| ModelName::new("default")) {
        st.push(
            item,
            Op::StartRequested {
                agent: entry.agent,
                model,
                restart,
            },
        );
    }
    item.start_request = Some(StartRequest {
        by: st.actor,
        at: st.at,
        restart,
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
