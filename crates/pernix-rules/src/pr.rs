//! PR sub-states and merge facts (R11).
//!
//! Commands: RecordCi, RecordConflict, RecordMerged, RecordVerdict, GrantMerge, RevokeMerge, RecordCleanup.

use pernix_model::{
    Action, CommandKind, Item, Op, Role, RuleError, Status, WorktreeFate, text::check_reason,
};

use crate::board::{Board, Ctx, Stamp};
use crate::review::wrong;
use crate::roles::{By, primary};

pub struct Plan;

pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    let _ = ctx;
    let (action, needs, human_only) = match kind {
        C::RecordCi { .. } => (Action::RecordCi, Role::SYS, false),
        C::RecordConflict { .. } => (Action::RecordConflict, Role::SYS, false),
        C::RecordMerged { .. } => (Action::RecordMerged, Role::SYS, false),
        C::RecordVerdict { .. } => (Action::RecordVerdict, Role::FM, false),
        C::GrantMerge => (Action::GrantMerge, Role::H, true),
        C::RevokeMerge => (Action::RevokeMerge, Role::H, true),
        C::RecordCleanup { .. } => (Action::RecordCleanup, Role::SYS, false),
        _ => return Err(wrong(Action::RecordCi, item)),
    };
    let cleanup = action == Action::RecordCleanup;
    let allowed = by.roles.contains(needs) || (cleanup && by.roles.contains(Role::FM));
    if !allowed {
        return Err(if human_only {
            RuleError::HumanOnly { action }
        } else {
            RuleError::ActorNotAllowed {
                role: primary(by.roles),
                action,
            }
        });
    }
    if let C::RecordCleanup { fates } = kind {
        // Report-only items reach Done without a PR, so cleanup needs no PR state (T15).
        // R12.5: fates are append-only, so a second cleanup is rejected.
        let done = item.pr.as_ref().is_some_and(|p| p.cleanup_done)
            || item.assignments.iter().any(|r| r.worktree_fate.is_some());
        if done {
            return Err(RuleError::CleanupRecorded);
        }
        if fates.len() != item.assignments.len() {
            let n = |l: usize| u32::try_from(l).unwrap_or(u32::MAX);
            return Err(RuleError::FatesMismatch {
                expected: n(item.assignments.len()),
                got: n(fates.len()),
            });
        }
        for f in fates {
            if let WorktreeFate::Kept(reason) = f {
                check_reason(reason)?;
            }
        }
        return Ok(Plan);
    }
    let pr = item
        .pr
        .as_ref()
        .filter(|_| item.status == Status::Pr)
        .ok_or_else(|| wrong(action, item))?;
    // R11.2: CI is recorded per head, so a result for any other head than the item's is stale.
    if let C::RecordCi { head, .. } = kind
        && item.head != Some(*head)
    {
        return Err(RuleError::StaleHead { head: *head });
    }
    if human_only && pr.merged.is_some() {
        return Err(RuleError::AlreadyMerged { action });
    }
    Ok(Plan)
}

pub fn commit(item: &mut Item, _plan: Plan, kind: CommandKind, st: &Stamp) {
    if let CommandKind::RecordCleanup { fates } = kind {
        for (rec, fate) in item.assignments.iter_mut().zip(fates) {
            rec.worktree_fate = Some(fate);
        }
        if let Some(pr) = item.pr.as_mut() {
            pr.cleanup_done = true;
        }
        st.push(item, Op::Cleanup);
        return;
    }
    let Some(pr) = item.pr.as_mut() else {
        return;
    };
    let op = match kind {
        CommandKind::RecordCi { head, ci } => {
            pr.head = head;
            pr.ci = ci;
            pr.ci_at = st.at;
            Op::PrCi { head, ci }
        }
        CommandKind::RecordConflict { conflict } => {
            pr.conflict = conflict;
            Op::PrConflict(conflict)
        }
        CommandKind::RecordMerged { sha } => {
            pr.merged = Some(sha);
            Op::Merged(sha)
        }
        CommandKind::RecordVerdict { verdict } => {
            pr.verdict = verdict;
            pr.verdict_at = Some(st.at);
            Op::PrVerdict(verdict)
        }
        CommandKind::GrantMerge => {
            pr.permission = Some(st.at);
            Op::MergeGranted
        }
        CommandKind::RevokeMerge => {
            pr.permission = None;
            Op::MergeRevoked
        }
        _ => return,
    };
    st.push(item, op);
}
