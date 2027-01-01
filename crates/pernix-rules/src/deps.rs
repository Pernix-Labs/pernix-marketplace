//! Dependency gates, `AddDependency` / `RemoveDependency`, cycle check and merge
//! readiness (R7, R11.5, requirements D1, D8, design D10).

use pernix_model::{
    Action, Ci, Dependency, DocGate, DocKind, Field, Item, ItemId, Op, PrState, PrVerdict, Pre,
    PreFailure, PreSet, PreconditionReport, Role, RowId, RuleError, Status, Until,
};

use crate::board::{Board, Ctx, Stamp};
use crate::roles::{By, primary};
use crate::table::{pass, report};

/// State of one edge's target on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeState {
    /// Target is Done (D1).
    Resolved,
    Open,
    /// Unresolved until a human removes or replaces the edge (D8).
    Abandoned,
    /// Target is not on the board.
    Missing,
}

pub fn edge_state<B: Board>(board: &B, target: ItemId) -> EdgeState {
    match board.index(target).map(|ix| board.summary(ix).status) {
        None => EdgeState::Missing,
        Some(Status::Done) => EdgeState::Resolved,
        Some(Status::Abandoned) => EdgeState::Abandoned,
        Some(_) => EdgeState::Open,
    }
}

/// First unresolved edge of `item` gating `until`.
pub fn first_unresolved<B: Board>(item: &Item, board: &B, until: Until) -> Option<ItemId> {
    item.deps
        .iter()
        .filter(|d| d.until == until)
        .find(|d| edge_state(board, d.target) != EdgeState::Resolved)
        .map(|d| d.target)
}

/// Some edge of `item` gating `until` has a target in a state that `is` accepts.
pub(crate) fn any_edge<B: Board>(
    item: &Item,
    board: &B,
    until: Until,
    is: impl Fn(EdgeState) -> bool,
) -> bool {
    item.deps
        .iter()
        .any(|d| d.until == until && is(edge_state(board, d.target)))
}

/// The target can still get Done. A missing one may only not be synced yet.
pub(crate) const fn still_open(state: EdgeState) -> bool {
    matches!(state, EdgeState::Open | EdgeState::Missing)
}

/// The item has passed the gate point `until` (R7.6).
pub fn gate_passed(item: &Item, until: Until) -> bool {
    use Status::{CodeReview, Done, InProgress, Pr, Qa};
    match until {
        Until::Start => !matches!(item.status, Status::Draft | Status::Planned),
        Until::Implement => matches!(item.status, InProgress | CodeReview | Qa | Pr | Done),
        Until::Merge => item.status == Done || item.pr.as_ref().is_some_and(|p| p.merged.is_some()),
    }
}

fn lock_check(item: &Item, until: Until) -> Result<(), RuleError> {
    if gate_passed(item, until) {
        return Err(RuleError::FieldLocked {
            field: Field::Dependency,
            status: item.status,
        });
    }
    Ok(())
}

fn actor_check(by: &By<'_>, action: Action) -> Result<(), RuleError> {
    if by.roles.contains(Role::FM) {
        Ok(())
    } else {
        Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AddPlan {
    edge: Dependency,
    /// Index of an existing edge to the same target, replaced by this one.
    replaces: Option<usize>,
}

/// `AddDependency` (R7.1, R7.2). H and FM; locks before actors (DD1).
pub fn check_add<B: Board>(
    item: &Item,
    target: ItemId,
    until: Until,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<AddPlan, RuleError> {
    check_edge(item, target, until, by, ctx, true)
}

/// A dependency of an item being created (R13.2): same checks as `check_add` without the
/// self and cycle checks, since the provisional id (all zeros) may be a real item's id and
/// nothing on the board can point at an id not minted yet.
pub fn check_new<B: Board>(
    item: &Item,
    target: ItemId,
    until: Until,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<AddPlan, RuleError> {
    check_edge(item, target, until, by, ctx, false)
}

fn check_edge<B: Board>(
    item: &Item,
    target: ItemId,
    until: Until,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
    existing: bool,
) -> Result<AddPlan, RuleError> {
    lock_check(item, until)?;
    let replaces = item.deps.iter().position(|d| d.target == target);
    if let Some(old) = replaces.and_then(|i| item.deps.get(i)) {
        lock_check(item, old.until)?;
    }
    actor_check(by, Action::AddDependency)?;
    if existing && target == item.id {
        return Err(RuleError::DependencyCycle {
            path: Box::new([item.id, item.id]),
        });
    }
    if ctx.board.index(target).is_none() {
        return Err(RuleError::UnknownItem(target));
    }
    if let Some(path) = existing
        .then(|| find_cycle(item, target, ctx.board))
        .flatten()
    {
        return Err(RuleError::DependencyCycle { path });
    }
    Ok(AddPlan {
        edge: Dependency {
            target,
            until,
            added_at: ctx.now,
        },
        replaces,
    })
}

pub fn commit_add(item: &mut Item, plan: AddPlan, st: &Stamp) {
    if let Some(i) = plan.replaces.filter(|i| *i < item.deps.len()) {
        let old = item.deps.remove(i);
        st.push(item, Op::DependencyRemoved(old));
    }
    item.deps.push(plan.edge);
    st.push(item, Op::DependencyAdded(plan.edge));
}

#[derive(Clone, Copy, Debug)]
pub struct RemovePlan {
    index: usize,
}

/// `RemoveDependency` (R7.6): the edge must exist and its gate must not have passed.
pub fn check_remove(item: &Item, target: ItemId, by: &By<'_>) -> Result<RemovePlan, RuleError> {
    let (index, edge) = item
        .deps
        .iter()
        .enumerate()
        .find(|(_, d)| d.target == target)
        .ok_or(RuleError::UnknownDependency(target))?;
    lock_check(item, edge.until)?;
    actor_check(by, Action::RemoveDependency)?;
    Ok(RemovePlan { index })
}

pub fn commit_remove(item: &mut Item, plan: RemovePlan, st: &Stamp) {
    if plan.index < item.deps.len() {
        let old = item.deps.remove(plan.index);
        st.push(item, Op::DependencyRemoved(old));
    }
}

/// Path `[item, target, .., item]` if `item -> target` closes a cycle. BFS from
/// `target` over `isBlockedBy` edges with one scratch of 2V (`parent`, then queue).
/// The item's own edges come from `item`, not the board's copy (D10).
fn find_cycle<B: Board>(item: &Item, target: ItemId, board: &B) -> Option<Box<[ItemId]>> {
    const NONE: u32 = u32::MAX;
    let n = board.len() as usize;
    let start = board.index(target)?;
    let self_ix = board.index(item.id);
    let mut scratch = vec![NONE; 2 * n];
    let (parent, queue) = scratch.split_at_mut(n);
    *parent.get_mut(start as usize)? = start;
    *queue.first_mut()? = start;
    let (mut head, mut tail) = (0usize, 1usize);
    while head < tail {
        let v = *queue.get(head)?;
        head += 1;
        let edges = if Some(v) == self_ix {
            item.deps.as_slice()
        } else {
            board.deps(v)
        };
        for d in edges {
            if d.target == item.id {
                return Some(path(item.id, v, parent, board));
            }
            let Some(w) = board.index(d.target) else {
                continue;
            };
            if let Some(p) = parent.get_mut(w as usize)
                && *p == NONE
            {
                *p = v;
                if let Some(q) = queue.get_mut(tail) {
                    *q = w;
                    tail += 1;
                }
            }
        }
    }
    None
}

fn path<B: Board>(item: ItemId, v: u32, parent: &[u32], board: &B) -> Box<[ItemId]> {
    // Walks `v` back to the BFS start (the node whose parent is itself).
    let walk = |mut v: u32| {
        core::iter::from_fn(move || {
            let cur = v;
            let next = *parent
                .get(cur as usize)
                .filter(|&&p| p != cur && p != u32::MAX)?;
            v = next;
            Some(next)
        })
    };
    // Exact capacity: one allocation, and `into_boxed_slice` does not shrink.
    let mut chain = Vec::with_capacity(walk(v).count() + 3);
    chain.push(item);
    chain.push(board.summary(v).id);
    chain.extend(walk(v).map(|p| board.summary(p).id));
    chain.get_mut(1..).into_iter().for_each(<[ItemId]>::reverse);
    chain.push(item);
    chain.into_boxed_slice()
}

/// The green that approve, grant-merge, merge and the verdict flags accept: checks passed, or
/// no checks in a repo known to have no CI (it_80e0f27af1).
pub fn ci_counts_green<B: Board>(item: &Item, pr: &PrState, board: &B) -> bool {
    pr.ci == Ci::Green && (pr.checks.is_some() || board.known_no_ci(item.id))
}

/// Merge readiness (R11.5, R8.4): ci green, no conflict, verdict approved on the
/// current head, permission (Auto Merge or H grant), merge requested, no unresolved
/// `merge` edge. Reported against T14. Green as [`ci_counts_green`].
pub fn merge_ready<B: Board>(item: &Item, board: &B) -> Result<(), PreconditionReport> {
    use PreFailure as F;
    let pr = item.pr.as_ref();
    let edge = first_unresolved(item, board, Until::Merge);
    let checks = [
        (
            Pre::CiGreen,
            pass(
                pr.is_some_and(|p| ci_counts_green(item, p, board)),
                F::CiNotGreen,
            ),
        ),
        (
            Pre::NoConflict,
            pass(pr.is_some_and(|p| !p.conflict), F::Conflict),
        ),
        (
            Pre::VerdictApproved,
            pass(
                pr.is_some_and(|p| p.verdict == PrVerdict::Approved),
                F::VerdictNotApproved,
            ),
        ),
        (
            Pre::MergePermission,
            pass(
                item.auto_merge_resolved(board.auto_merge_default())
                    || pr.is_some_and(|p| p.permission.is_some()),
                F::MergePermissionMissing,
            ),
        ),
        (
            Pre::VerdictOnHead,
            pass(
                pr.is_some_and(|p| p.verdict_head == Some(p.head) && Some(p.head) == item.head),
                F::VerdictStale,
            ),
        ),
        (
            Pre::MergeRequested,
            pass(
                pr.is_some_and(|p| p.merge_request.is_some()),
                F::MergeNotRequested,
            ),
        ),
        (
            Pre::MergeEdges,
            Some(edge.map_or(Ok(()), |target| {
                Err(F::DependencyUnresolved {
                    target,
                    until: Until::Merge,
                })
            })),
        ),
    ];
    report(RowId::T14, checks.into_iter())
}

/// The first required doc that is not approved, with its gate.
pub fn first_open_doc(item: &Item) -> Option<(DocKind, DocGate)> {
    crate::docs::required_docs(item)
        .map(|d| {
            let s = item.docs.as_deref().and_then(|s| s.get(d as usize));
            (d, s.map_or(DocGate::Missing, |s| s.gate))
        })
        .find(|(_, gate)| *gate != DocGate::Approved)
}

/// An open dependency stops the next step itself (quiet-items R3.8): nothing is left to do until
/// it is Done. The Blocked flag alone does not mean this. An abandoned one never gets Done, so it
/// does not count (2027-01-01-waiting-coordinators Q1).
pub fn stopped_by_dependency<B: Board>(item: &Item, board: &B) -> bool {
    match item.status {
        Status::Specifying => {
            any_edge(item, board, Until::Implement, still_open)
                && first_open_doc(item).is_none()
                && crate::docs::check_decisions(item, None).is_ok()
        }
        Status::Pr => {
            any_edge(item, board, Until::Merge, still_open)
                && merge_ready(item, board).is_err_and(|r| r.failed == PreSet::of(Pre::MergeEdges))
        }
        _ => false,
    }
}
