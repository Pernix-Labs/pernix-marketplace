//! `Restart` (assignee-start Q7 b1, design C3): ends the open record `failed` with a cause and
//! records a new one. The status does not change. H and FM.

use pernix_model::{
    Action, Assignee, AssignmentEnd, AssignmentRecord, AssignmentStart, EndReason, Item, Op,
    PreFailure, RestartArgs, Role, RoleSet, RuleError, Status,
    text::{check_reason, check_worktree_path},
};

use crate::board::Stamp;
use crate::matrix::{self, Matrix};
use crate::roles::{By, intern_agent, primary};
use crate::table::open_assignment;

pub const RESTART_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);

/// Index of the open record.
#[derive(Clone, Copy, Debug)]
pub struct Plan(usize);

/// Specifying / In Progress with an open record, and the item's agent and model pass the matrix.
/// Shared by the restart request and the start dry run.
pub(crate) fn check_target(item: &Item, m: &Matrix) -> Result<usize, RuleError> {
    if !matches!(item.status, Status::Specifying | Status::InProgress) {
        return Err(RuleError::WrongStage {
            action: Action::Start,
            status: item.status,
        });
    }
    let open = open_assignment(item).ok_or(RuleError::NoOpenAssignment {
        action: Action::Start,
    })?;
    let row = matrix::start_row(item.ty);
    let agent = item
        .agent
        .ok_or_else(|| matrix::refusal(row, PreFailure::AgentMissing))?;
    // An agent without a model choice starts without one (R12.7).
    if item.model.is_none() && m.model_required(agent.as_str()) {
        return Err(matrix::refusal(row, PreFailure::ModelMissing));
    }
    m.check(
        Some(agent.as_str()),
        item.model.as_ref().map(|x| x.as_str()),
        item.effort,
        true,
    )
    .map_err(|f| matrix::refusal(row, f))?;
    Ok(open)
}

/// `Restart` checks; `receipt` None skips the receipt checks (start dry run).
pub(crate) fn check(
    item: &Item,
    cause: &str,
    receipt: Option<&AssignmentStart>,
    by: &By<'_>,
    m: &Matrix,
) -> Result<Plan, RuleError> {
    if !RESTART_BY.intersects(by.roles) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action: Action::Start,
        });
    }
    let open = check_target(item, m)?;
    check_reason(cause)?;
    if let Some(s) = receipt {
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
    let RestartArgs { cause, start: s } = a;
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
    });
    st.push(item, Op::AssignmentStarted { index });
    let to = Assignee::Agent(actor);
    if item.assignee != to {
        st.push(
            item,
            Op::Assignee {
                from: item.assignee,
                to,
            },
        );
        item.assignee = to;
    }
    // The status stays, so `enter` does not clear the pending (restart) request.
    item.start_request = None;
}
