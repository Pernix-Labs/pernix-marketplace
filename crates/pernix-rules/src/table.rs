//! The transition table T1-T19 (requirements R3, design D2), precondition evaluation
//! (R5.7) and the move query (R19.4).

use pernix_model::{
    Action, Actor, ActorRef, CaseOutcome, DocGate, DocKind, FailClass, Item, ItemId, ItemType, Op,
    PrState, Pre, PreFailure, PreSet, PreconditionReport, Role, RoleSet, RowId, RuleError, Skips,
    Stage, Status, StatusSet, Until, Verdict, text::check_title,
};

use crate::board::Board;
use crate::deps;
use crate::roles::{self, primary};

/// Where a row moves the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Fixed(Status),
    /// First stage after `from` not in the item's skips (R6.3).
    NextStage,
}

/// Inputs the caller must supply for a move (design 01, 09). `u8` bitset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Inputs(u8);

impl Inputs {
    pub const NONE: Self = Self(0);
    pub const REASON: Self = Self(1);
    pub const QUOTE: Self = Self(1 << 1);
    pub const OVERRIDE: Self = Self(1 << 2);
    pub const CONFIRM_DROP: Self = Self(1 << 3);
    pub const SUPERSEDED_BY: Self = Self(1 << 4);
    pub const PR_REF: Self = Self(1 << 5);
    /// `start` rows T4/T5: the caller names an agent or human assignee (R7.1).
    pub const ASSIGNEE: Self = Self(1 << 6);

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

const SPEC: u8 = 1 << ItemType::Spec as u8;
const TASK: u8 = 1 << ItemType::Task as u8;
const SPIKE: u8 = 1 << ItemType::Spike as u8;
const SPEC_TASK: u8 = SPEC | TASK;
const ALL: u8 = SPEC | TASK | SPIKE;

/// One row of requirements R3.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub id: RowId,
    /// Empty for creation rows T1/T2.
    pub from: StatusSet,
    pub to: Target,
    types: u8,
    /// Listed actors. T18's FM is conditional (see `actor_allowed`).
    pub actors: RoleSet,
    pub pres: &'static [Pre],
    pub needs: Inputs,
}

impl Row {
    pub const fn applies(&self, ty: ItemType) -> bool {
        self.types & (1 << ty as u8) != 0
    }

    /// Target status from `from` under `skips`.
    pub fn target(&self, from: Status, skips: Skips) -> Option<Status> {
        match self.to {
            Target::Fixed(s) => Some(s),
            Target::NextStage => next_stage(from, skips),
        }
    }
}

const fn set(list: &[Status]) -> StatusSet {
    let (mut s, mut rest) = (StatusSet::EMPTY, list);
    while let [x, tail @ ..] = rest {
        s = s.with(*x);
        rest = tail;
    }
    s
}

const fn roles_of(list: &[Role]) -> RoleSet {
    let (mut s, mut rest) = (RoleSet::EMPTY, list);
    while let [x, tail @ ..] = rest {
        s = s.with(*x);
        rest = tail;
    }
    s
}

use Pre as P;
use Role::{AG, AS, FM, H, QA, RV, SYS};
use Status::{Abandoned, CodeReview, Done, Draft, InProgress, Planned, Pr, Qa, Specifying};

const ACTIVE: &[Status] = &[Specifying, InProgress, CodeReview, Qa, Pr];
const fn active() -> StatusSet {
    set(ACTIVE)
}

const PLANNED_PRES: &[Pre] = &[
    P::TitleValid,
    P::DescriptionSet,
    P::AgentSet,
    P::ModelSet,
    P::HumanQuote,
];

const fn row(
    id: RowId,
    from: StatusSet,
    to: Target,
    types: u8,
    actors: &[Role],
    pres: &'static [Pre],
    needs: Inputs,
) -> Row {
    Row {
        id,
        from,
        to,
        types,
        actors: roles_of(actors),
        pres,
        needs,
    }
}

/// Requirements R3, rows T1-T19 in order.
pub const TRANSITIONS: [Row; 19] = [
    row(
        RowId::T1,
        StatusSet::EMPTY,
        Target::Fixed(Draft),
        ALL,
        &[H, FM, AG],
        &[P::TitleValid],
        Inputs::NONE,
    ),
    row(
        RowId::T2,
        StatusSet::EMPTY,
        Target::Fixed(Planned),
        ALL,
        &[H, FM],
        PLANNED_PRES,
        Inputs::NONE,
    ),
    row(
        RowId::T3,
        set(&[Draft]),
        Target::Fixed(Planned),
        ALL,
        &[H, FM],
        PLANNED_PRES,
        Inputs::NONE,
    ),
    row(
        RowId::T4,
        set(&[Planned]),
        Target::Fixed(Specifying),
        SPEC,
        &[H, FM],
        &[
            P::AssigneeResolved,
            P::AgentSet,
            P::ModelSet,
            P::StartEdges,
            P::Capacity,
        ],
        Inputs::NONE,
    ),
    row(
        RowId::T5,
        set(&[Planned]),
        Target::Fixed(InProgress),
        TASK | SPIKE,
        &[H, FM],
        &[
            P::AssigneeResolved,
            P::AgentSet,
            P::ModelSet,
            P::StartEdges,
            P::ImplementEdges,
            P::Capacity,
            P::QaDeclared,
        ],
        Inputs::NONE,
    ),
    row(
        RowId::T6,
        set(&[Specifying]),
        Target::Fixed(InProgress),
        SPEC,
        &[AS, FM, H],
        &[P::DocsApproved, P::ImplementEdges],
        Inputs::NONE,
    ),
    row(
        RowId::T7,
        set(&[InProgress]),
        Target::NextStage,
        SPEC_TASK,
        &[AS, FM, H],
        &[
            P::BranchRecorded,
            P::HeadRecorded,
            P::DocsApproved,
            P::DagComplete,
            P::RoundCap,
        ],
        Inputs::NONE,
    ),
    row(
        RowId::T8,
        set(&[CodeReview]),
        Target::Fixed(InProgress),
        SPEC_TASK,
        &[RV, FM, H],
        &[P::ReportPresent, P::VerdictChangesRequested, P::RoundCap],
        Inputs::NONE,
    ),
    // R4-9: the coordinator (AS) owns the move on after a passed round; the reviewer only records.
    row(
        RowId::T9,
        set(&[CodeReview]),
        Target::NextStage,
        SPEC_TASK,
        &[AS, FM, H],
        &[
            P::ReportPresent,
            P::VerdictPass,
            P::ReviewOnHead,
            P::DocsApproved,
            P::RoundCap,
        ],
        Inputs::NONE,
    ),
    row(
        RowId::T10,
        set(&[Qa]),
        Target::Fixed(InProgress),
        SPEC_TASK,
        &[QA, FM, H],
        &[P::CodeFail, P::RoundCap],
        Inputs::NONE,
    ),
    row(
        RowId::T11,
        set(&[Qa]),
        Target::Fixed(CodeReview),
        SPEC_TASK,
        &[AS, FM],
        &[P::CodeReviewNotSkipped, P::HeadChanged],
        Inputs::NONE,
    ),
    // R2-11: the coordinator (AS) moves on once QA passed; the QA runner is often disposed.
    row(
        RowId::T12,
        set(&[Qa]),
        Target::NextStage,
        SPEC_TASK,
        &[QA, AS, FM, H],
        &[
            P::CasesReviewedPass,
            P::RunOnHead,
            P::CasesPassOrWaived,
            P::DocsApproved,
        ],
        Inputs::NONE,
    ),
    row(
        RowId::T13,
        set(&[Pr]),
        Target::Fixed(InProgress),
        SPEC_TASK,
        &[FM, H],
        &[P::Reason],
        Inputs::REASON,
    ),
    row(
        RowId::T14,
        set(&[Pr]),
        Target::Fixed(Done),
        SPEC_TASK,
        &[SYS, FM],
        &[
            P::MergedRecorded,
            P::CleanupDone,
            P::AssignmentEnded,
            P::DocsApproved,
        ],
        Inputs::NONE,
    ),
    row(
        RowId::T15,
        set(&[InProgress]),
        Target::Fixed(Done),
        SPIKE,
        &[AS, FM, H],
        &[
            P::SpikeReport,
            P::SpikeAccepted,
            P::FollowUp,
            P::CleanupDone,
            P::AssignmentEndedDone,
        ],
        Inputs::NONE,
    ),
    row(
        RowId::T16,
        active(),
        Target::Fixed(Planned),
        ALL,
        &[FM, H],
        &[],
        Inputs::NONE,
    ),
    row(
        RowId::T17,
        active().with(Planned),
        Target::Fixed(Draft),
        ALL,
        &[FM, H],
        &[P::Reason],
        Inputs::REASON,
    ),
    row(
        RowId::T18,
        active().with(Draft).with(Planned),
        Target::Fixed(Abandoned),
        ALL,
        &[H, FM],
        &[P::Reason, P::SupersededBy],
        Inputs::REASON.union(Inputs::SUPERSEDED_BY),
    ),
    // Done without a pull request, with a reason. The foreman needs the human's word (`quote`).
    // Taken by `move_row` only when the normal Done row refuses (Spec and Task).
    row(
        RowId::T19,
        active().with(Draft).with(Planned),
        Target::Fixed(Done),
        SPEC_TASK,
        &[H, FM],
        &[
            P::Reason,
            P::PrNotLinked,
            P::AssignmentEnded,
            P::CleanupDone,
        ],
        Inputs::REASON,
    ),
];

/// First stage after `from` in stage order not in `skips` (R6.3). `InProgress` never
/// yields Done (T15 is that move); Code Review and QA may (design D12, DD3).
pub fn next_stage(from: Status, skips: Skips) -> Option<Status> {
    let after: &[(Status, Option<Stage>)] = match from {
        InProgress => &[
            (CodeReview, Some(Stage::CodeReview)),
            (Qa, Some(Stage::Qa)),
            (Pr, Some(Stage::Pr)),
        ],
        CodeReview => &[(Qa, Some(Stage::Qa)), (Pr, Some(Stage::Pr)), (Done, None)],
        Qa => &[(Pr, Some(Stage::Pr)), (Done, None)],
        _ => &[],
    };
    after
        .iter()
        .find(|(_, st)| st.is_none_or(|s| !skips.contains(s)))
        .map(|(s, _)| *s)
}

pub fn row_by_id(id: RowId) -> Option<&'static Row> {
    TRANSITIONS.iter().find(|r| r.id == id)
}

/// The row moving an item of `ty` from `from` to `to`, if any (R3.3).
pub fn find_row(ty: ItemType, from: Status, to: Status, skips: Skips) -> Option<&'static Row> {
    TRANSITIONS
        .iter()
        .find(|r| r.applies(ty) && r.from.contains(from) && r.target(from, skips) == Some(to))
}

/// The row a move to `to` takes (R3.3). A move to Done takes T19 when the row the table names
/// refuses and T19 accepts the same move: T19 is the only way over a Spec or Task without a PR.
pub fn move_row<B: Board>(
    item: &Item,
    to: Status,
    roles: RoleSet,
    input: &MoveInput<'_>,
    board: &B,
    cap: u16,
) -> Option<&'static Row> {
    let t19 = row_by_id(RowId::T19)?;
    let by_word = to == Status::Done && t19.applies(item.ty) && t19.from.contains(item.status);
    let Some(row) = find_row(item.ty, item.status, to, item.skips) else {
        return by_word.then_some(t19);
    };
    if !by_word || row.id == RowId::T19 {
        return Some(row);
    }
    let accepts = |r: &Row| {
        // T19 needs the human's word: the foreman sends its quote.
        let word = r.id != RowId::T19 || roles.contains(Role::H) || input.quote.is_some();
        word && actor_allowed(r, item, roles, Action::Move(to), input.quote.is_some()).is_ok()
            && evaluate(r, item, to, roles, input, board, cap).is_ok()
    };
    // A PR closed unmerged leaves only T19: its refusal names what is left (it_a420aa4cb8).
    let closed = item.pr.as_ref().is_some_and(|p| p.closed_at.is_some());
    Some(if !accepts(row) && (closed || accepts(t19)) {
        t19
    } else {
        row
    })
}

/// Row actor rule. H holds FM (R4.3). T18: FM with the human's quote (`quoted`), or without one
/// on an FM-created item never given a human go.
pub fn actor_allowed(
    row: &Row,
    item: &Item,
    roles: RoleSet,
    action: Action,
    quoted: bool,
) -> Result<(), RuleError> {
    let ok = if row.id == RowId::T18 {
        roles.contains(H) || (roles.contains(FM) && (quoted || fm_may_drop(item)))
    } else {
        row.actors.intersects(roles)
    };
    if ok {
        Ok(())
    } else {
        Err(RuleError::ActorNotAllowed {
            role: primary(roles),
            action,
        })
    }
}

/// The human approved the item at some time: T17 clears `human_go`, history keeps the approval.
pub(crate) fn ever_go(item: &Item) -> bool {
    item.human_go
        || item.history.as_slice().iter().any(|e| {
            matches!(
                e.op,
                Op::Created {
                    status: Planned,
                    ..
                } | Op::Status { to: Planned, .. }
            )
        })
}

/// T18 without a quote: the FM created the item and no human ever approved it.
fn fm_may_drop(item: &Item) -> bool {
    fm_created(item) && !ever_go(item)
}

fn fm_created(item: &Item) -> bool {
    match item.created_by {
        ActorRef::Agent(i) => item.actors.get(usize::from(i)).is_some_and(|a| a.foreman),
        ActorRef::Human | ActorRef::System => false,
    }
}

/// Who a start assigns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssigneeKind {
    Human,
    Agent,
}

/// Command inputs a row's preconditions read.
#[derive(Clone, Copy, Debug, Default)]
pub struct MoveInput<'a> {
    pub reason: Option<&'a str>,
    pub quote: Option<&'a str>,
    pub superseded_by: Option<ItemId>,
    pub pr: Option<u32>,
    /// Set only by `Start` (R5.1).
    pub assignee: Option<AssigneeKind>,
    pub capacity_override: bool,
}

/// Collects `(pre, result)` pairs into a report. `None` results are not applicable and
/// are left out of `checked`. The first failure is the primary (design D8).
pub fn report(
    row: RowId,
    results: impl Iterator<Item = (Pre, Option<Result<(), PreFailure>>)>,
) -> Result<(), PreconditionReport> {
    let (mut checked, mut failed, mut first) = (PreSet::EMPTY, PreSet::EMPTY, None);
    for (p, r) in results {
        match r {
            None => {}
            Some(Ok(())) => checked = checked.with(p),
            Some(Err(f)) => {
                checked = checked.with(p);
                failed = failed.with(p);
                first.get_or_insert(f);
            }
        }
    }
    match first {
        None => Ok(()),
        Some(primary) => Err(PreconditionReport {
            row,
            checked,
            failed,
            primary,
        }),
    }
}

pub const fn pass(ok: bool, f: PreFailure) -> Option<Result<(), PreFailure>> {
    Some(if ok { Ok(()) } else { Err(f) })
}

/// Evaluates every precondition of `row` for moving `item` to `to` (R5.7).
pub fn evaluate<B: Board>(
    row: &Row,
    item: &Item,
    to: Status,
    roles: RoleSet,
    input: &MoveInput<'_>,
    board: &B,
    cap: u16,
) -> Result<(), PreconditionReport> {
    let done_extra: &[Pre] = if matches!(row.id, RowId::T9 | RowId::T12) && to == Done {
        &[P::CleanupDone, P::AssignmentEndedDone] // DD3
    } else if to == Pr {
        &[P::PrRef]
    } else {
        &[]
    };
    let pres = row.pres.iter().chain(done_extra).copied();
    report(
        row.id,
        pres.map(|p| (p, check_pre(p, row.id, to, item, roles, input, board, cap))),
    )
}

#[allow(clippy::too_many_arguments)] // `evaluate`'s inputs, unpacked per precondition
fn check_pre<B: Board>(
    p: Pre,
    row: RowId,
    to: Status,
    item: &Item,
    roles: RoleSet,
    input: &MoveInput<'_>,
    board: &B,
    cap: u16,
) -> Option<Result<(), PreFailure>> {
    use PreFailure as F;
    let last_round = item.review.rounds.last();
    let last_run = item.qa.runs.last();
    let edges = |until| match deps::first_unresolved(item, board, until) {
        None => Some(Ok(())),
        Some(target) => Some(Err(F::DependencyUnresolved { target, until })),
    };
    match p {
        P::TitleValid => pass(check_title(&item.title).is_ok(), F::TitleInvalid),
        P::DescriptionSet => pass(!item.description.trim().is_empty(), F::DescriptionMissing),
        // Matrix membership (C1) of the Coordinator's chosen entry (it_59e90fcbf6).
        P::AgentSet => pass(
            crate::role_agent::coordinator_pre(item, board) != Err(F::AgentMissing),
            F::AgentMissing,
        ),
        // An unknown agent fails AgentSet only.
        P::ModelSet => pass(
            crate::role_agent::coordinator_pre(item, board) != Err(F::ModelMissing),
            F::ModelMissing,
        ),
        P::HumanQuote => pass(roles.contains(H) || input.quote.is_some(), F::QuoteRequired),
        P::AssigneeResolved => pass(input.assignee.is_some(), F::AssigneeRequired),
        P::StartEdges => edges(Until::Start),
        P::ImplementEdges => edges(Until::Implement),
        P::Capacity => {
            let running = board.in_progress();
            let ok = input.assignee == Some(AssigneeKind::Human)
                || running < cap
                || input.capacity_override;
            pass(ok, F::CapacityFull { running, cap })
        }
        P::DocsApproved => {
            let gate = |d: DocKind| item.docs.as_deref().and_then(|s| s.get(d as usize));
            // Not applicable when the item needs no doc (Spike, Task without QA).
            let mut required = crate::docs::required_docs(item).peekable();
            required.peek()?;
            let missing = required.find(|&d| gate(d).is_none_or(|s| s.gate != DocGate::Approved));
            Some(missing.map_or(Ok(()), |doc| Err(F::DocNotApproved { doc })))
        }
        P::BranchRecorded => pass(item.branch.is_some(), F::BranchMissing),
        P::HeadRecorded => pass(item.head.is_some(), F::HeadMissing),
        P::RoundCap => {
            // T8/T10 leave the held stage, T7/T9 check the stage they enter.
            let stage = match (row, to) {
                (RowId::T8, _) | (_, CodeReview) => Stage::CodeReview,
                (RowId::T10, _) | (_, Qa) => Stage::Qa,
                _ => return None,
            };
            let held = match stage {
                Stage::Qa => item.qa.held_since,
                _ => item.review.held_since,
            };
            pass(held.is_none(), F::RoundCapReached { stage })
        }
        P::ReportPresent => pass(
            last_round.is_some_and(|r| r.report.is_some()),
            F::ReportMissing,
        ),
        P::VerdictChangesRequested => pass(
            last_round.is_some_and(|r| r.verdict == Some(Verdict::ChangesRequested)),
            F::VerdictNotChangesRequested,
        ),
        P::VerdictPass => pass(
            last_round.is_some_and(|r| r.verdict == Some(Verdict::Pass)),
            F::VerdictNotPass,
        ),
        // R4-7: the passed round covers the head the item moves on with.
        P::ReviewOnHead => pass(
            last_round.is_some_and(|r| Some(r.to) == item.head),
            F::ReviewNotOnHead,
        ),
        P::CodeFail => pass(
            last_run.is_some_and(|r| {
                r.cases
                    .iter()
                    .any(|c| c.outcome == CaseOutcome::Fail(FailClass::Code))
            }),
            F::NoCodeFail,
        ),
        P::CodeReviewNotSkipped => pass(
            !item.skips.contains(Stage::CodeReview),
            F::CodeReviewSkipped,
        ),
        P::HeadChanged => pass(
            item.head.is_some() && item.head != item.review.last_reviewed,
            F::HeadUnchanged,
        ),
        // Q4: legacy items only; new items are checked by `DocsApproved` (R5.5).
        P::CasesReviewedPass if !crate::qa::legacy_qa(item) => None,
        P::CasesReviewedPass => pass(
            matches!(item.qa.case_review, Some((_, Verdict::Pass))),
            F::CasesNotReviewed,
        ),
        P::RunOnHead => pass(
            last_run.is_some_and(|r| Some(r.head) == item.head),
            F::RunNotOnHead,
        ),
        P::CasesPassOrWaived => pass(
            last_run.is_some_and(|r| {
                r.cases
                    .iter()
                    .all(|c| c.outcome == CaseOutcome::Pass || c.waiver.is_some())
            }),
            F::CaseNotPassed,
        ),
        P::Reason => pass(input.reason.is_some(), F::ReasonRequired),
        P::MergedRecorded => pass(
            item.pr.as_ref().is_some_and(|p| p.merged.is_some()),
            F::NotMerged,
        ),
        P::CleanupDone => pass(cleanup_done(item), F::CleanupPending),
        P::AssignmentEnded => pass(open_assignment(item).is_none(), F::AssignmentNotEnded),
        P::AssignmentEndedDone => pass(
            open_assignment(item).is_none()
                && item.assignments.last().is_none_or(|r| {
                    r.end
                        .as_ref()
                        .is_some_and(|e| e.reason == pernix_model::EndReason::Done)
                }),
            F::AssignmentNotDone,
        ),
        P::SupersededBy => pass(
            input
                .superseded_by
                .is_none_or(|id| id != item.id && board.index(id).is_some()),
            F::SupersededByInvalid,
        ),
        P::PrRef => pass(input.pr.is_some(), F::PrRefMissing),
        // Only a linked PR that is still open blocks the move (foreman ruling, it_a420aa4cb8).
        P::PrNotLinked => pass(
            item.pr.as_ref().is_none_or(|p| p.closed_at.is_some()),
            F::PrLinked,
        ),
        P::CiGreen
        | P::NoConflict
        | P::VerdictApproved
        | P::MergePermission
        | P::MergeEdges
        | P::VerdictOnHead
        | P::MergeRequested => {
            None // merge readiness only, see `deps::merge_ready`
        }
        // Task and Spike have no DAG: not checked (as DocsApproved).
        P::DagComplete => match item.ty {
            ItemType::Task | ItemType::Spike => None,
            ItemType::Spec => Some(crate::dag::dag_complete(item)),
        },
        // Task only (R4.3).
        P::QaDeclared => (item.ty == ItemType::Task)
            .then(|| pass(item.needs_qa.is_some(), F::QaUndeclared))
            .flatten(),
        P::SpikeReport => pass(
            item.spike.as_ref().is_some_and(|s| s.report.is_some()),
            F::SpikeReportMissing,
        ),
        P::SpikeAccepted => pass(spike_accept(item).is_some(), F::SpikeNotAccepted),
        // Q1: a follow-up relates to the Spike, or acceptance said why there is none.
        P::FollowUp => pass(
            spike_accept(item).is_some_and(|a| a.no_follow_up.is_some())
                || board.related_to(item.id),
            F::FollowUpMissing,
        ),
    }
}

fn spike_accept(item: &Item) -> Option<&pernix_model::SpikeAccept> {
    item.spike.as_ref()?.accepted.as_ref()
}

/// Index of the open assignment record, if any.
pub fn open_assignment(item: &Item) -> Option<usize> {
    item.assignments.iter().position(|r| r.end.is_none())
}

/// The PR state while the item is in PR. After the item leaves PR it is history only.
pub fn live_pr(item: &Item) -> Option<&PrState> {
    item.pr.as_ref().filter(|_| item.status == Status::Pr)
}

/// The PR linked to an item In Progress through PR, unmerged or not: CI and conflict are read
/// for it at any of these stages (R3-7).
pub fn linked_pr(item: &Item) -> Option<&PrState> {
    item.pr.as_ref().filter(|_| {
        matches!(
            item.status,
            Status::InProgress | Status::CodeReview | Status::Qa | Status::Pr
        )
    })
}

/// Mutable `live_pr`.
pub fn live_pr_mut(item: &mut Item) -> Option<&mut PrState> {
    if item.status == Status::Pr {
        item.pr.as_mut()
    } else {
        None
    }
}

/// PR cleanup flag while in PR, else every worktree has a recorded fate (R11.7).
pub fn cleanup_done(item: &Item) -> bool {
    live_pr(item).map_or_else(
        || item.assignments.iter().all(|r| r.worktree_fate.is_some()),
        |p| p.cleanup_done,
    )
}

/// A move option for one target status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveVerdict {
    /// No row for this (type, from, to), or the item is terminal.
    Unreachable,
    Allowed {
        needs: Inputs,
    },
    Rejected {
        error: RuleError,
        needs: Inputs,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveOption {
    pub to: Status,
    pub verdict: MoveVerdict,
}

/// One option per status (R19.4). Inputs the caller supplies (reason, quote, assignee,
/// PR number, override) are assumed given, so only item facts can reject.
pub fn moves<B: Board>(item: &Item, actor: &Actor, board: &B, cap: u16) -> [MoveOption; 9] {
    let roles = roles::roles(item, actor);
    Status::ALL.map(|to| MoveOption {
        to,
        verdict: verdict(item, to, roles, board, cap),
    })
}

fn verdict<B: Board>(item: &Item, to: Status, roles: RoleSet, board: &B, cap: u16) -> MoveVerdict {
    if item.status.is_terminal() {
        return MoveVerdict::Unreachable;
    }
    let probe = MoveInput {
        reason: Some(""),
        quote: Some(""),
        superseded_by: None,
        pr: Some(0),
        assignee: None,
        capacity_override: false,
    };
    let Some(row) = move_row(item, to, roles, &probe, board, cap) else {
        return MoveVerdict::Unreachable;
    };
    let mut needs = row.needs;
    let human_word = match row.id {
        RowId::T3 => true,
        RowId::T16 | RowId::T17 => item.assignee == pernix_model::Assignee::Human,
        RowId::T18 => !fm_may_drop(item),
        RowId::T19 => true,
        _ => false,
    };
    if !roles.contains(H) && human_word {
        needs = needs.union(Inputs::QUOTE);
    }
    if to == Pr {
        needs = needs.union(Inputs::PR_REF);
    }
    if matches!(row.id, RowId::T16 | RowId::T17 | RowId::T18) && open_assignment(item).is_some() {
        needs = needs.union(Inputs::CONFIRM_DROP);
    }
    let start = matches!(row.id, RowId::T4 | RowId::T5);
    if start {
        needs = needs.union(Inputs::ASSIGNEE);
    }
    let action = if start {
        Action::Start
    } else {
        Action::Move(to)
    };
    if let Err(error) = actor_allowed(row, item, roles, action, true) {
        return MoveVerdict::Rejected { error, needs };
    }
    // R7.6: an open doc decision holds the move, as `check_move` and `check_start` do.
    if crate::docs::starts_work(item.status, to)
        && !roles.contains(pernix_model::Role::H)
        && let Err(error) = crate::docs::check_decisions(item, None)
    {
        return MoveVerdict::Rejected { error, needs };
    }
    let input = MoveInput {
        reason: Some(""),
        quote: Some(""),
        superseded_by: None,
        pr: Some(0),
        assignee: start.then_some(AssigneeKind::Agent),
        capacity_override: false,
    };
    match evaluate(row, item, to, roles, &input, board, cap) {
        Ok(()) => MoveVerdict::Allowed { needs },
        Err(r) => {
            if matches!(
                r.primary,
                PreFailure::CapacityFull { .. } | PreFailure::RoundCapReached { .. }
            ) {
                needs = needs.union(Inputs::OVERRIDE);
            }
            MoveVerdict::Rejected {
                error: RuleError::Preconditions(r),
                needs,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Empty(crate::matrix::Matrix);

    impl Board for Empty {
        fn len(&self) -> u32 {
            0
        }
        fn index(&self, _: ItemId) -> Option<u32> {
            None
        }
        fn summary(&self, _: u32) -> crate::Summary {
            unreachable!()
        }
        fn deps(&self, _: u32) -> &[pernix_model::Dependency] {
            &[]
        }
        fn in_progress(&self) -> u16 {
            0
        }
        fn matrix(&self) -> &crate::matrix::Matrix {
            &self.0
        }
        fn auto_approve_default(&self) -> bool {
            true
        }
    }

    fn planned(ty: ItemType) -> Item {
        use pernix_model::text::{parse_project_key, parse_repo_key};
        Item {
            priority: None,
            size: None,
            category: None,
            id: ItemId::from_raw([0, 0, 0, 0, 1]),
            ty,
            status: Planned,
            status_since: pernix_model::Millis(1),
            title: "Item".into(),
            description: "Body".into(),
            project: parse_project_key("demo").unwrap(),
            repo: parse_repo_key("demo").unwrap(),
            agent: None,
            model: None,
            effort: None,
            assignee: pernix_model::Assignee::None,
            deps: Vec::new(),
            skips: Skips::NONE,
            auto_approve: Some(pernix_model::DocSet::NONE),
            auto_merge: None,
            needs_qa: None,
            spike: None,
            docs: None,
            branch: None,
            head: None,
            review: Default::default(),
            qa: Default::default(),
            pr: None,
            assignments: Vec::new(),
            attachments: Vec::new(),
            threads: Vec::new(),
            notes: Vec::new(),
            submissions: Vec::new(),
            actors: Vec::new(),
            created_by: ActorRef::Human,
            human_go: true,
            relates_to: Box::new([]),
            outcome: None,
            history: pernix_model::History::new(),
            start_request: None,
            dag: None,
        }
    }

    /// Start rows T4/T5 carry `ASSIGNEE` whether allowed or rejected (R7.1); no other row does.
    #[test]
    fn start_rows_need_assignee() {
        for r in &TRANSITIONS {
            assert!(!r.needs.contains(Inputs::ASSIGNEE), "{:?}", r.id);
        }
        let mut seen = 0;
        for ty in [ItemType::Task, ItemType::Spec, ItemType::Spike] {
            let item = planned(ty);
            for roles in [RoleSet::of(H), RoleSet::of(AG)] {
                for to in Status::ALL {
                    let Some(row) = find_row(ty, Planned, to, item.skips) else {
                        continue;
                    };
                    let start = matches!(row.id, RowId::T4 | RowId::T5);
                    let needs = match verdict(
                        &item,
                        to,
                        roles,
                        &Empty(crate::matrix::Matrix::placeholder()),
                        2,
                    ) {
                        MoveVerdict::Allowed { needs } | MoveVerdict::Rejected { needs, .. } => {
                            needs
                        }
                        MoveVerdict::Unreachable => unreachable!(),
                    };
                    assert_eq!(needs.contains(Inputs::ASSIGNEE), start, "{ty:?} {to:?}");
                    seen += usize::from(start);
                }
            }
        }
        // T4 (Spec), T5 (Task, Spike), each for both roles.
        assert_eq!(seen, 6);
    }

    #[test]
    fn rows_in_order() {
        for (i, r) in TRANSITIONS.iter().enumerate() {
            assert_eq!(r.id as usize, i + 1);
        }
    }

    #[test]
    fn next_stage_all_skip_sets() {
        let skips = |cr, qa, pr| {
            let mut s = Skips::NONE;
            for (on, st) in [(cr, Stage::CodeReview), (qa, Stage::Qa), (pr, Stage::Pr)] {
                if on {
                    s = s.with(st);
                }
            }
            s
        };
        for bits in 0u8..8 {
            let (cr, qa, pr) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let s = skips(cr, qa, pr);
            let from_ip = [(cr, CodeReview), (qa, Qa), (pr, Pr)]
                .into_iter()
                .find(|(skip, _)| !skip)
                .map(|(_, st)| st);
            assert_eq!(next_stage(InProgress, s), from_ip, "bits {bits}");
            let from_cr = if !qa {
                Qa
            } else if !pr {
                Pr
            } else {
                Done
            };
            assert_eq!(next_stage(CodeReview, s), Some(from_cr), "bits {bits}");
            assert_eq!(next_stage(Qa, s), Some(if pr { Done } else { Pr }));
            assert_eq!(next_stage(Planned, s), None);
        }
    }
}
