//! Derived flags (R13, design "Flags"). Pure, no heap allocation (design D7).

use pernix_model::{
    ActorRef, CaseOutcome, Ci, DispatchHealth, DocGate, DocKind, FailClass, Flag, FlagKind,
    FlagReason, FlagSet, Item, ItemType, Liveness, Millis, Observations, Op, PrVerdict, SealCheck,
    Stage, Status, ThreadState, Until,
};

use crate::board::Board;
use crate::deps::{EdgeState, edge_state};
use crate::table::{ever_go, linked_pr, live_pr, open_assignment};
use crate::threads::{Turn, turn};

/// R7-1: time of the first conflict record since the last clear or PR link; entering PR if none.
fn conflict_since(item: &Item) -> Millis {
    item.history
        .as_slice()
        .iter()
        .rev()
        .take_while(|e| !matches!(e.op, Op::PrConflict(false) | Op::PrOpened { .. }))
        .filter(|e| e.op == Op::PrConflict(true))
        .last()
        .map_or(item.status_since, |e| e.at)
}

/// When the last conflict cleared; `Millis(0)` if none did.
fn cleared_at(item: &Item) -> Millis {
    item.history
        .as_slice()
        .iter()
        .rev()
        .find(|e| e.op == Op::PrConflict(false))
        .map_or(Millis(0), |e| e.at)
}

/// No heartbeat this long after the open assignment started raises Attention (R13.5).
pub const HEARTBEAT_GRACE: i64 = 300_000;

/// Flags of `item` from the board, observations, running cap and `now` (R13.1).
/// One flag per kind; when several reasons hold, the oldest `raised_at` wins.
pub fn flags<B: Board>(
    item: &Item,
    board: &B,
    obs: &Observations,
    cap: u16,
    now: Millis,
) -> FlagSet {
    let mut set = FlagSet::EMPTY;
    let mut raise = |kind, reason, raised_at| {
        set.insert(Flag {
            kind,
            reason,
            raised_at,
        });
    };
    use FlagKind as K;
    use FlagReason as R;

    if item.status.is_terminal() {
        if let Some((SealCheck::Mismatch, at)) = obs.seal {
            raise(K::Tampered, R::SealMismatch, at);
        }
        return set;
    }

    // Blocked: unresolved edges gating the next gated move (R13.2, D8).
    for d in item.deps.iter().filter(|d| gates_next(item, d.until)) {
        let state = edge_state(board, d.target);
        if state != EdgeState::Resolved {
            let reason = R::Dependency {
                target: d.target,
                until: d.until,
                abandoned: state == EdgeState::Abandoned,
            };
            raise(K::Blocked, reason, item.status_since.max(d.added_at));
        }
    }
    if item.status == Status::Planned && board.in_progress() >= cap {
        raise(K::Blocked, R::Capacity, item.status_since);
    }

    // Doc approvals: Auto Approve routes to the foreman (R13.3, R13.4).
    let approve = item.auto_approve_resolved(board.auto_approve_default());
    for (doc, state) in DocKind::ALL
        .iter()
        .zip(item.docs.iter().flat_map(|d| d.iter()))
    {
        if state.gate == DocGate::PendingReview {
            let kind = if approve.contains(*doc) {
                K::WaitingForeman
            } else {
                K::WaitingHuman
            };
            raise(
                kind,
                R::DocApproval(*doc),
                state.submitted_at.unwrap_or(item.status_since),
            );
        }
    }

    for t in item.threads.iter().filter(|t| t.state == ThreadState::Open) {
        if turn(t) == Turn::Human
            && let Some(last) = t.posts.last()
        {
            raise(K::WaitingHuman, R::ThreadTurn(t.id), last.at);
        }
    }

    // R2-4: GitHub runs no CI on a conflicting PR; the conflict needs an agent, not a wait.
    // R4-4: at any stage with a linked PR, not only in PR.
    if let Some(pr) = linked_pr(item)
        && pr.conflict
        && pr.merged.is_none()
    {
        raise(K::Attention, R::PrConflict, conflict_since(item));
    }

    if let Some(r) = live_pr(item).and_then(|p| p.merge_refused.as_deref()) {
        raise(K::Attention, R::MergeRefused, r.at);
    }
    if let Some(at) = obs.ci_auth {
        raise(K::Attention, R::CiAuth, at);
    } else if let Some(at) = obs.ci_stalled {
        raise(K::Attention, R::CiStalled, at);
    }
    if let Some(pr) = live_pr(item)
        && pr.ci == Ci::Green
    {
        // Review F3: an approval on another head counts as pending, as for `VerdictOnHead`.
        let on_head = pr.verdict_head == Some(pr.head) && item.head == Some(pr.head);
        // R8-3: no verdict on a head that cannot merge; asked once the conflict clears.
        let ask = (!pr.conflict).then(|| pr.ci_at.max(cleared_at(item)));
        match pr.verdict {
            PrVerdict::Approved if !on_head => {
                if let Some(at) = ask {
                    raise(K::WaitingForeman, R::PrVerdict, at);
                }
            }
            PrVerdict::Approved
                if !item.auto_merge_resolved(board.auto_merge_default())
                    && pr.permission.is_none()
                    && qa_ok(item) =>
            {
                let at = pr.verdict_at.map_or(pr.ci_at, |v| v.max(pr.ci_at));
                raise(K::WaitingHuman, R::MergePermission, at);
            }
            PrVerdict::Pending => {
                if let Some(at) = ask {
                    raise(K::WaitingForeman, R::PrVerdict, at);
                }
            }
            _ => {}
        }
    }

    // The human's own new Draft needs no go; one approved before was moved back (T17), so it does.
    // `status_since` = creation or the last T17.
    if item.status == Status::Draft && (item.created_by != ActorRef::Human || ever_go(item)) {
        raise(K::WaitingHuman, R::Proposal, item.status_since);
    }

    match obs.liveness {
        Some((Liveness::BlockedOnInput, at)) => raise(K::WaitingHuman, R::AgentBlocked, at),
        Some((Liveness::TerminalGone, at)) => raise(K::Attention, R::TerminalGone, at),
        _ => {}
    }
    if let Some((id, at)) = obs.expert_waiting {
        raise(K::WaitingHuman, R::ExpertWaiting(id), at);
    }

    if let Some(at) = item.review.held_since {
        raise(K::WaitingForeman, R::RoundCap(Stage::CodeReview), at);
    }
    if let Some(at) = item.qa.held_since {
        raise(K::WaitingForeman, R::RoundCap(Stage::Qa), at);
    }
    if let Some(at) = crate::dag::escalated_since(item) {
        raise(K::WaitingForeman, R::DagCap, at);
    }
    if item.status == Status::Qa
        && let Some(run) = item.qa.runs.last()
        && run
            .cases
            .iter()
            .any(|c| c.outcome == CaseOutcome::Fail(FailClass::Env) && c.waiver.is_none())
    {
        raise(K::WaitingForeman, R::QaEnv, run.at);
    }

    match obs.dispatch {
        Some((DispatchHealth::Failed, at)) => {
            raise(K::Attention, R::DispatchFailed, at);
        }
        Some((DispatchHealth::Lost, at)) => raise(K::Attention, R::DispatchLost, at),
        _ => {}
    }

    // A Spike report awaits FM or H acceptance (R2.2).
    if let Some(s) = &item.spike
        && let Some(report) = s.report
        && s.accepted.is_none()
    {
        let at = item
            .attachments
            .iter()
            .find(|a| a.id == report)
            .map_or(item.status_since, |a| a.at);
        raise(K::WaitingForeman, R::SpikeReview, at);
    }

    if let Some((kind, reason, at)) = start_request_flag(item) {
        raise(kind, reason, at);
    }

    if let Some(rec) = open_assignment(item).and_then(|i| item.assignments.get(i)) {
        let due = Millis(rec.started.0.saturating_add(HEARTBEAT_GRACE));
        if now >= due && obs.last_heartbeat.is_none_or(|h| h < rec.started) {
            raise(K::Attention, R::NoHeartbeat, due);
        }
        if let Some(p) = &rec.pause {
            raise(K::Paused, R::Paused, p.at);
        }
    }

    set
}

/// Flag a pending start request raises (R3.8).
fn start_request_flag(item: &Item) -> Option<(FlagKind, FlagReason, Millis)> {
    let req = item.start_request?;
    Some((FlagKind::WaitingForeman, FlagReason::StartRequested, req.at))
}

/// `until` gates the item's next gated move: start (incl. T5's implement
/// edges) before work starts, implement while Specifying, merge after.
fn gates_next(item: &Item, until: Until) -> bool {
    use Status::{CodeReview, Draft, InProgress, Planned, Pr, Qa, Specifying};
    match item.status {
        Draft | Planned => {
            until == Until::Start || (until == Until::Implement && item.ty != ItemType::Spec)
        }
        Specifying => until == Until::Implement,
        InProgress | CodeReview | Qa | Pr => until == Until::Merge,
        _ => false,
    }
}

/// QA passed (last run all PASS or waived) or skipped.
fn qa_ok(item: &Item) -> bool {
    item.skips.contains(Stage::Qa)
        || item.qa.runs.last().is_some_and(|r| {
            r.cases
                .iter()
                .all(|c| c.outcome == CaseOutcome::Pass || c.waiver.is_some())
        })
}
