//! Assignment records (R12). Records are append-only: only `end` (once), `last_pushed`
//! and `pause` change here (R12.5).
//!
//! Commands: RecordBranch, RecordPush, EndAssignment, Pause, Resume, RecordDispatch, RecordPr.

use pernix_model::{
    Action, ActorRef, Assignee, AssignmentEnd, AssignmentRecord, AssignmentStart, Ci, CommandKind,
    EndReason, GitSha, Item, ItemType, Op, Pause, PrVerdict, ReviewRound, Role, RuleError, Status,
    text::{check_body, check_branch, check_reason, check_worktree_path},
};

use crate::board::{Board, Ctx, Stamp};
use crate::body_error;
use crate::roles::{By, intern_agent, primary};
use crate::table::{linked_pr, live_pr_mut, open_assignment};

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
        // PF13: RV pushes in Code Review, QA and the case author in QA (below).
        C::RecordPush { .. } => (Action::RecordPush, &[Role::AS, Role::FM][..]),
        C::EndAssignment { .. } => (Action::EndAssignment, &[Role::FM, Role::SYS][..]),
        C::Pause { .. } => (Action::Pause, &[Role::FM][..]),
        _ => (Action::Resume, &[Role::FM][..]),
    };
    // R1.4: a Spike has no branch or PR.
    if item.ty == ItemType::Spike && matches!(action, Action::RecordBranch | Action::RecordPush) {
        return Err(RuleError::SpecOnly { action });
    }
    // The QA case author holds no role of its own (R4); it pushes its case files.
    let stage_pusher = matches!(kind, C::RecordPush { .. })
        && match item.status {
            Status::CodeReview => by.roles.contains(Role::RV),
            Status::Qa => {
                by.roles.contains(Role::QA)
                    || by.aref.is_some_and(|r| item.qa.case_author == Some(r))
            }
            _ => false,
        };
    if !stage_pusher && !roles.iter().any(|r| by.roles.contains(*r)) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        });
    }
    let i = open_assignment(item)
        .or_else(|| system_dropped(item, kind, by))
        .ok_or(RuleError::NoOpenAssignment { action })?;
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

/// R2-7: the last record, when the system ended it `dropped` (terminal gone) and FM now ends
/// it `done`: the foreman's end corrects the reason instead of being refused.
fn system_dropped(item: &Item, kind: &CommandKind, by: &By<'_>) -> Option<usize> {
    let done = matches!(
        kind,
        CommandKind::EndAssignment {
            reason: EndReason::Done,
            ..
        }
    );
    if !done || !by.roles.contains(Role::FM) {
        return None;
    }
    let i = item.assignments.len().checked_sub(1)?;
    let dropped = item
        .assignments
        .get(i)?
        .end
        .as_ref()
        .is_some_and(|e| e.reason == EndReason::Dropped);
    let index = u16::try_from(i).ok()?;
    let by_system = item
        .history
        .as_slice()
        .iter()
        .rev()
        .find_map(|e| match e.op {
            Op::AssignmentEnded { index: n, .. } if n == index => Some(e.actor == ActorRef::System),
            _ => None,
        });
    (dropped && by_system == Some(true)).then_some(i)
}

/// What a `RecordDispatch` changes besides the new record.
#[derive(Clone, Copy)]
pub struct DispatchPlan {
    /// The open record it supersedes, if any.
    open: Option<usize>,
    /// FM links the item's coordinator; AS records a worker of its own and stays the assignee,
    /// also while it still counts as foreman.
    assign: bool,
}

fn allowed(by: &By<'_>, roles: &[Role], action: Action) -> Result<(), RuleError> {
    if roles.iter().any(|r| by.roles.contains(*r)) {
        Ok(())
    } else {
        Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        })
    }
}

fn stage(item: &Item, action: Action, ok: &[Status]) -> Result<(), RuleError> {
    if ok.contains(&item.status) {
        Ok(())
    } else {
        Err(RuleError::WrongStage {
            action,
            status: item.status,
        })
    }
}

/// E5: FM or AS records a later dispatch for the item's open work.
pub fn check_dispatch(
    item: &Item,
    s: &AssignmentStart,
    by: &By<'_>,
) -> Result<DispatchPlan, RuleError> {
    let action = Action::RecordDispatch;
    allowed(by, &[Role::AS, Role::FM], action)?;
    use Status as S;
    stage(
        item,
        action,
        &[S::Specifying, S::InProgress, S::CodeReview, S::Qa, S::Pr],
    )?;
    check_worktree_path(&s.worktree)?;
    if item.assignments.iter().any(|r| r.dispatch == s.dispatch) {
        return Err(RuleError::DuplicateDispatch {
            dispatch: s.dispatch,
        });
    }
    Ok(DispatchPlan {
        open: open_assignment(item),
        assign: by.roles.contains(Role::FM)
            && !by.roles.contains(Role::AS)
            && item.assignee != Assignee::Human,
    })
}

/// Ends the open record `superseded` and opens one for `s`, whose terminal becomes the assignee
/// when the plan says so; the status stays.
pub fn commit_dispatch(item: &mut Item, plan: DispatchPlan, mut s: AssignmentStart, st: &Stamp) {
    let once = s.once.take();
    if let Some(rec) = plan.open.and_then(|i| item.assignments.get_mut(i)) {
        rec.end = Some(AssignmentEnd {
            at: st.at,
            reason: EndReason::Superseded,
            cause: None,
        });
        let index = u16::try_from(plan.open.unwrap_or_default()).unwrap_or(u16::MAX);
        st.push(
            item,
            Op::AssignmentEnded {
                index,
                reason: EndReason::Superseded,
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
    if plan.assign {
        assign(item, actor, st);
    }
}

/// Makes the agent `actor` the assignee; no history entry when it already is.
pub(crate) fn assign(item: &mut Item, actor: u16, st: &Stamp) {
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
}

/// E8: AS, FM or the CI recorder links the open PR of the item's pushed branch.
pub fn check_pr(item: &Item, by: &By<'_>) -> Result<(), RuleError> {
    let action = Action::RecordPr;
    if item.ty == ItemType::Spike {
        return Err(RuleError::SpecOnly { action });
    }
    allowed(by, &[Role::AS, Role::FM, Role::SYS], action)?;
    use Status as S;
    stage(item, action, &[S::InProgress, S::CodeReview, S::Qa, S::Pr])?;
    if item.branch.is_none() || item.head.is_none() || item.pr.is_some() {
        return Err(RuleError::WrongStage {
            action,
            status: item.status,
        });
    }
    Ok(())
}

pub fn commit_pr(item: &mut Item, number: u32, st: &Stamp) {
    let Some(head) = item.head else {
        return;
    };
    item.pr = Some(crate::transition::open_pr(number, head, st.at));
    st.push(item, Op::PrOpened { number, head });
}

/// R4-7: a push in Code Review moves the open round's `to` to the new head, or opens a new
/// round once the last one has a report, so a verdict always names the head it read.
fn retarget(item: &mut Item, sha: GitSha, st: &Stamp) {
    let r = &mut item.review;
    match r.rounds.last_mut() {
        Some(open) if open.report.is_none() => open.to = sha,
        Some(last) if last.to == sha => {}
        _ => {
            let n = u16::try_from(r.rounds.len() + 1).unwrap_or(u16::MAX);
            r.rounds.push(ReviewRound {
                n,
                from: r.last_reviewed,
                to: sha,
                report: None,
                reviewer: None,
                verdict: None,
                findings: None,
            });
            st.push(item, Op::ReviewOpened { round: n });
        }
    }
}

pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let index = u16::try_from(plan.0).unwrap_or(u16::MAX);
    let pushed = match &kind {
        CommandKind::RecordPush { sha } => Some(*sha),
        _ => None,
    };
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
            // R8.7: a push clears a standing merge refusal.
            if let Some(pr) = live_pr_mut(item) {
                pr.merge_refused = None;
            }
            // R11.2: a new head resets CI to pending.
            let linked = linked_pr(item).is_some_and(|p| p.head != sha && p.merged.is_none());
            if let Some(pr) = item.pr.as_mut().filter(|_| linked) {
                pr.head = sha;
                pr.ci = Ci::Pending;
                pr.ci_at = st.at;
                pr.checks = None;
                pr.run_url = None;
                // R7-2 (p119 R8.3): a verdict on the old head no longer counts; the foreman judges the new one.
                let reset = pr.verdict != PrVerdict::Pending;
                pr.verdict = PrVerdict::Pending;
                pr.verdict_at = None;
                st.push(item, Op::Push(sha));
                // R8-2: recorded so the reset reaches the foreman as a watch line.
                if reset {
                    st.push(item, Op::PrVerdict(PrVerdict::Pending));
                }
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
                // The foreman's correction of a system `dropped` end keeps when it ended (R2-7).
                at: rec.end.as_ref().map_or(st.at, |e| e.at),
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
    if let Some(sha) = pushed.filter(|_| item.status == Status::CodeReview) {
        retarget(item, sha, st);
    }
}
