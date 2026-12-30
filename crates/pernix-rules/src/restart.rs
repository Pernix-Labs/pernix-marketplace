//! `Restart` (assignee-start Q7 b1, design C3): ends the open record `failed` with a cause and
//! records a new one. The status does not change. H and FM.

use pernix_model::{
    Action, AssignmentEnd, AssignmentRecord, AssignmentStart, EndReason, Item, OnceAgent, Op,
    RestartArgs, Role, RoleSet, RuleError, Status,
    text::{check_reason, check_worktree_path},
};

use crate::assignment::assign;
use crate::board::{Board, Stamp};
use crate::matrix;
use crate::roles::{By, intern_agent, primary};
use crate::table::open_assignment;

pub const RESTART_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);

/// Index of the open record.
#[derive(Clone, Copy, Debug)]
pub struct Plan(usize);

/// Specifying / In Progress with an open record, and the item's agent and model pass the matrix.
/// Shared by the restart request and the start dry run.
pub(crate) fn check_target<B: Board>(
    item: &Item,
    once: Option<&OnceAgent>,
    board: &B,
) -> Result<usize, RuleError> {
    if !matches!(item.status, Status::Specifying | Status::InProgress) {
        return Err(RuleError::WrongStage {
            action: Action::Start,
            status: item.status,
        });
    }
    let open = open_assignment(item).ok_or(RuleError::NoOpenAssignment {
        action: Action::Start,
    })?;
    crate::role_agent::coordinator_pre(&crate::role_agent::for_start(item, once), board)
        .map_err(|f| matrix::refusal(matrix::start_row(item.ty), f))?;
    Ok(open)
}

/// `Restart` checks; `receipt` None skips the receipt checks (start dry run).
pub(crate) fn check<B: Board>(
    item: &Item,
    cause: &str,
    receipt: Option<&AssignmentStart>,
    once: Option<&OnceAgent>,
    by: &By<'_>,
    board: &B,
) -> Result<Plan, RuleError> {
    if !RESTART_BY.intersects(by.roles) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action: Action::Start,
        });
    }
    let open = check_target(item, once, board)?;
    check_reason(cause)?;
    if let Some(s) = receipt {
        crate::role_agent::check_once(item, s.once.as_deref(), by, board.matrix())?;
        check_worktree_path(&s.worktree)?;
        if item.assignments.iter().any(|r| r.dispatch == s.dispatch) {
            return Err(RuleError::DuplicateDispatch {
                dispatch: s.dispatch,
            });
        }
    }
    Ok(Plan(open))
}

pub(crate) fn commit(item: &mut Item, plan: Plan, a: RestartArgs, st: &Stamp) {
    let RestartArgs {
        cause,
        start: mut s,
    } = a;
    let once = s.once.take();
    let old = u16::try_from(plan.0).unwrap_or(u16::MAX);
    if let Some(rec) = item.assignments.get_mut(plan.0) {
        rec.end = Some(AssignmentEnd {
            at: st.at,
            reason: EndReason::Failed,
            cause: Some(cause),
        });
        st.push(
            item,
            Op::AssignmentEnded {
                index: old,
                reason: EndReason::Failed,
            },
        );
    }
    let actor = intern_agent(item, &s.actor);
    let index = u16::try_from(item.assignments.len()).unwrap_or(u16::MAX);
    item.assignments.push(AssignmentRecord {
        dispatch: s.dispatch,
        task: s.task,
        worktree: s.worktree,
        actor,
        started: st.at,
        end: None,
        last_pushed: None,
        pause: None,
        worktree_fate: None,
        machine: None,
    });
    st.push(item, Op::AssignmentStarted { index });
    crate::role_agent::push_once(item, once, st);
    assign(item, actor, st);
    // The status stays, so `enter` does not clear the pending (restart) request.
    item.start_request = None;
}
