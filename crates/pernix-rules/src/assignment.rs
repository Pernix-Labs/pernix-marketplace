//! Assignment records (R12). Records are append-only: only `end` (once), `last_pushed`
//! and `pause` change here (R12.5).
//!
//! Commands: RecordBranch, RecordPush, EndAssignment, Pause, Resume.

use pernix_model::{
    Action, AssignmentEnd, Ci, CommandKind, EndReason, Item, Op, Pause, Role, RuleError,
    text::{check_body, check_branch, check_reason},
};

use crate::board::{Board, Ctx, Stamp};
use crate::body_error;
use crate::roles::{By, primary};
use crate::table::{live_pr_mut, open_assignment};

/// Index of the open record.
#[derive(Clone, Copy)]
pub struct Plan(usize);

pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    let _ = ctx;
    let (action, roles) = match kind {
        C::RecordBranch { .. } => (Action::RecordBranch, &[Role::AS, Role::FM][..]),
        C::RecordPush { .. } => (Action::RecordPush, &[Role::AS, Role::FM][..]),
        C::EndAssignment { .. } => (Action::EndAssignment, &[Role::FM, Role::SYS][..]),
        C::Pause { .. } => (Action::Pause, &[Role::FM][..]),
        _ => (Action::Resume, &[Role::FM][..]),
    };
    if !roles.iter().any(|r| by.roles.contains(*r)) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        });
    }
    let i = open_assignment(item).ok_or(RuleError::NoOpenAssignment { action })?;
    let paused = item.assignments.get(i).is_some_and(|r| r.pause.is_some());
    match kind {
        C::RecordBranch { branch } => {
            check_branch(branch)?;
        }
        C::EndAssignment { reason, cause } => {
            if *reason == EndReason::Failed {
                check_reason(cause.as_deref().unwrap_or(""))?;
            }
        }
        C::Pause { note, .. } => {
            if paused {
                return Err(RuleError::AlreadyPaused);
            }
            if let Some(n) = note {
                check_body(n).map_err(body_error)?;
            }
        }
        C::Resume if !paused => return Err(RuleError::NotPaused),
        _ => {}
    }
    Ok(Plan(i))
}

pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let index = u16::try_from(plan.0).unwrap_or(u16::MAX);
    let Some(rec) = item.assignments.get_mut(plan.0) else {
        return;
    };
    let op = match kind {
        CommandKind::RecordBranch { branch } => Op::Branch {
            from: item.branch.replace(branch.clone()),
            to: branch,
        },
        CommandKind::RecordPush { sha } => {
            rec.last_pushed = Some(sha);
            item.head = Some(sha);
            // R11.2: a new head resets CI to pending.
            if let Some(pr) = live_pr_mut(item).filter(|p| p.head != sha && p.merged.is_none()) {
                pr.head = sha;
                pr.ci = Ci::Pending;
                pr.ci_at = st.at;
                pr.checks = None;
                pr.run_url = None;
                st.push(item, Op::Push(sha));
                Op::PrCi {
                    head: sha,
                    ci: Ci::Pending,
                    checks: None,
                    run_url: None,
                }
            } else {
                Op::Push(sha)
            }
        }
        CommandKind::EndAssignment { reason, cause } => {
            rec.end = Some(AssignmentEnd {
                at: st.at,
                reason,
                cause: cause.filter(|_| reason == EndReason::Failed),
            });
            Op::AssignmentEnded { index, reason }
        }
        CommandKind::Pause { sha, note } => {
            rec.pause = Some(Pause {
                at: st.at,
                sha,
                note: note.clone(),
            });
            Op::Paused { index, sha, note }
        }
        CommandKind::Resume => {
            rec.pause = None;
            Op::Resumed { index }
        }
        _ => return,
    };
    st.push(item, op);
}
