//! Pernix workflow rules: one check-then-commit `apply` per command, the transition
//! table T1-T18, dependency gates, idempotent replay and the move query.
//!
//! Pure: no I/O, no clock, no RNG. Callers pass `now`, entropy and the board in [`Ctx`].
//! Every handler is `check` on `&Item` (may fail, never mutates) then `commit` on
//! `&mut Item` (cannot fail), so a rejected command leaves the item untouched (design D1).

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

mod assignment;
mod attachments;
mod board;
pub mod cases;
pub mod consult;
pub mod dag;
mod deps;
mod docs;
pub mod expert;
pub mod expert_assign;
mod fields;
mod flags;
pub mod help;
mod idem;
pub mod matrix;
mod notes;
mod pr;
pub mod project;
mod qa;
pub mod quiet;
pub mod render;
mod restart;
mod review;
pub mod role_agent;
mod roles;
mod spike;
pub mod start;
pub mod start_values;
mod table;
pub mod tasks;
mod threads;
mod transition;
pub mod wait;

pub use board::{Board, Ctx, Summary};
pub use deps::{EdgeState, ci_counts_green, edge_state, merge_ready, stopped_by_dependency};
pub use fields::locks;
pub use flags::{HEARTBEAT_GRACE, each_flag, flags};
pub use idem::{Fingerprint, Fnv, fingerprint};
pub use pr::{MAX_CHECKS, check_url};
pub use review::ROUND_CAP;
pub use roles::roles;
pub use table::{
    Inputs, MoveOption, MoveVerdict, Row, TRANSITIONS, Target, linked_pr, moves, next_stage,
};
pub use threads::{Turn, turn};

use pernix_model::{
    Actor, Command, CommandKind, CreateItem, IdemKey, Item, RuleError, Status, TextError,
};

use board::Stamp;
use roles::By;

/// Result of an accepted (or replayed) command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    pub first_seq: u32,
    pub count: u16,
    /// True when the key was already applied with the same command (R19.2).
    pub replayed: bool,
}

/// Creates an item in Draft (T1) or Planned (T2).
pub fn create<B: Board>(
    cmd: CreateItem,
    key: IdemKey,
    actor: &Actor,
    ctx: &Ctx<'_, B>,
) -> Result<Item, RuleError> {
    transition::create(cmd, key, actor, ctx)
}

/// Applies `cmd` by `actor` to `item` (R19.1). Order: terminal guard (R18.1),
/// idempotency (R19.2), roles, check, commit.
pub fn apply<B: Board>(
    item: &mut Item,
    cmd: Command,
    actor: &Actor,
    ctx: &Ctx<'_, B>,
) -> Result<Applied, RuleError> {
    let Command { key, kind } = cmd;
    let fp = idem::fingerprint(&kind);
    // Replay first: a retry of the move that made the item terminal still reports success (AM11).
    if let Some(done) = idem::replay(&item.history, &key, fp)? {
        return Ok(done);
    }
    if item.status.is_terminal() {
        return Err(RuleError::ItemTerminal);
    }
    let by = By::new(item, actor);
    let plan = check(item, &kind, &by, ctx)?;

    // Commit phase: nothing below can fail.
    let before = item.history.len();
    let first_seq = item.history.as_slice().last().map_or(1, |e| e.seq + 1);
    let stamp = Stamp {
        at: ctx.now,
        actor: roles::intern(item, actor),
        channel: ctx.channel,
        key,
        fp,
    };
    commit(item, plan, kind, &stamp);
    Ok(Applied {
        first_seq,
        count: u16::try_from(item.history.len() - before).unwrap_or(u16::MAX),
        replayed: false,
    })
}

/// Specifying or In Progress with an open agent assignment (R13.3, FD7 O2).
pub fn counts_toward_cap(item: &Item) -> bool {
    matches!(item.status, Status::Specifying | Status::InProgress)
        && table::open_assignment(item).is_some()
}

/// Maps a body length failure to `BodyTooLarge` (R15.1).
pub(crate) fn body_error(e: TextError) -> RuleError {
    match e {
        TextError::TooLong { max, .. } => RuleError::BodyTooLarge {
            limit: u32::try_from(max).unwrap_or(u32::MAX),
        },
        e => RuleError::Text(e),
    }
}

enum Plan {
    Move(transition::MovePlan),
    Start(transition::StartPlan),
    Override(transition::OverridePlan),
    AddDep(deps::AddPlan),
    RemoveDep(deps::RemovePlan),
    Fields(fields::Plan),
    Attachments(attachments::Plan),
    Threads(threads::Plan),
    Docs(docs::Plan),
    Notes(notes::Plan),
    Review(review::Plan),
    Qa(qa::Plan),
    Spike(spike::Plan),
    Pr(pr::Plan),
    Assignment(assignment::Plan),
    RequestStart(bool, pernix_model::RoleAgent),
    CancelStartRequest,
    Restart(restart::Plan),
    Dispatch(assignment::DispatchPlan),
    RecordPr,
    Dag(dag::Plan),
    Wait,
}

fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    Ok(match kind {
        C::Move(a) => Plan::Move(transition::check_move(item, a, by, ctx)?),
        C::Start(a) => Plan::Start(transition::check_start(item, a, by, ctx)?),
        C::Override { reason } => Plan::Override(transition::check_override(item, reason, by)?),
        C::AddDependency { target, until } => {
            Plan::AddDep(deps::check_add(item, *target, *until, by, ctx)?)
        }
        C::RemoveDependency { target } => Plan::RemoveDep(deps::check_remove(item, *target, by)?),
        C::EditTitle { .. }
        | C::EditDescription { .. }
        | C::EditAgentModel { .. }
        | C::EditEffort { .. }
        | C::EditType { .. }
        | C::SetSkips { .. }
        | C::SetAutoApprove { .. }
        | C::SetAutoMerge { .. }
        | C::RecordRuling { .. }
        | C::SetRoleAgent { .. }
        | C::DeclareQa { .. }
        | C::EditPriority { .. }
        | C::EditSize { .. }
        | C::EditCategory { .. } => Plan::Fields(fields::check(item, kind, by, ctx)?),
        C::AddAttachment(_) => Plan::Attachments(attachments::check(item, kind, by, ctx)?),
        C::OpenThread(_) | C::Reply { .. } | C::ResolveThread { .. } | C::ReopenThread { .. } => {
            Plan::Threads(threads::check(item, kind, by, ctx)?)
        }
        C::UploadDoc { .. } | C::SubmitDoc { .. } | C::ApproveDoc { .. } | C::DecideDoc { .. } => {
            Plan::Docs(docs::check(item, kind, by, ctx)?)
        }
        C::AddNote { .. }
        | C::EditNote { .. }
        | C::DeleteNote { .. }
        | C::RequestChanges { .. } => Plan::Notes(notes::check(item, kind, by, ctx)?),
        C::RecordReview { .. } => Plan::Review(review::check(item, kind, by, ctx)?),
        C::RecordRun { .. } | C::WaiveCase { .. } => Plan::Qa(qa::check(item, kind, by, ctx)?),
        C::RecordSpikeReport { .. } | C::AcceptSpike { .. } => {
            Plan::Spike(spike::check(item, kind, by, ctx)?)
        }
        C::RecordCi { .. }
        | C::RecordConflict { .. }
        | C::RecordClosed { .. }
        | C::RecordMerged { .. }
        | C::RecordVerdict { .. }
        | C::GrantMerge
        | C::RevokeMerge
        | C::RequestMerge
        | C::RecordMergeRefused { .. }
        | C::RecordCleanup { .. } => Plan::Pr(pr::check(item, kind, by, ctx)?),
        C::RecordBranch { .. }
        | C::RecordPush { .. }
        | C::EndAssignment { .. }
        | C::Pause { .. }
        | C::Resume => Plan::Assignment(assignment::check(item, kind, by, ctx)?),
        C::RequestStart => {
            let restart = start::check_request(item, by, ctx)?;
            let e = role_agent::chosen(item, pernix_model::AgentRole::Coordinator, ctx.board, None);
            Plan::RequestStart(restart, e.entry)
        }
        C::CancelStartRequest { reason } => {
            start::check_cancel(item, reason.as_deref(), by)?;
            Plan::CancelStartRequest
        }
        C::Restart(a) => Plan::Restart(restart::check(
            item,
            &a.cause,
            Some(&a.start),
            a.start.once.as_deref(),
            by,
            ctx.board,
        )?),
        C::RecordDispatch(s) => {
            let p = assignment::check_dispatch(item, s, by)?;
            role_agent::check_once(item, s.once.as_deref(), by, ctx.board.matrix())?;
            Plan::Dispatch(p)
        }
        C::RecordPr { .. } => {
            assignment::check_pr(item, by)?;
            Plan::RecordPr
        }
        C::Dag(d) => Plan::Dag(dag::check(item, d, by)?),
        C::Wait { .. } | C::RecordNudge(_) | C::RecordWaitEnd { .. } => {
            wait::check(item, kind, by, ctx.now)?;
            Plan::Wait
        }
    })
}

fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    match (plan, kind) {
        (Plan::Move(p), CommandKind::Move(a)) => transition::commit_move(item, p, a, st),
        (Plan::Start(p), CommandKind::Start(a)) => transition::commit_start(item, p, a, st),
        (Plan::Override(p), CommandKind::Override { reason }) => {
            transition::commit_override(item, p, reason, st);
        }
        (Plan::AddDep(p), _) => deps::commit_add(item, p, st),
        (Plan::RemoveDep(p), _) => deps::commit_remove(item, p, st),
        (Plan::Fields(p), k) => fields::commit(item, p, k, st),
        (Plan::Attachments(p), k) => attachments::commit(item, p, k, st),
        (Plan::Threads(p), k) => threads::commit(item, p, k, st),
        (Plan::Docs(p), k) => docs::commit(item, p, k, st),
        (Plan::Notes(p), k) => notes::commit(item, p, k, st),
        (Plan::Review(p), k) => review::commit(item, p, k, st),
        (Plan::Qa(p), k) => qa::commit(item, p, k, st),
        (Plan::Spike(p), k) => spike::commit(item, p, k, st),
        (Plan::Pr(p), k) => pr::commit(item, p, k, st),
        (Plan::Assignment(p), k) => assignment::commit(item, p, k, st),
        (Plan::RequestStart(restart, e), _) => start::commit_request(item, restart, e, st),
        (Plan::CancelStartRequest, CommandKind::CancelStartRequest { reason }) => {
            start::commit_cancel(item, reason, st);
        }
        (Plan::Restart(p), CommandKind::Restart(a)) => restart::commit(item, p, a, st),
        (Plan::Dag(p), CommandKind::Dag(d)) => dag::commit(item, p, *d, st),
        (Plan::Wait, k) => wait::commit(item, k, st),
        (Plan::Dispatch(p), CommandKind::RecordDispatch(s)) => {
            assignment::commit_dispatch(item, p, s, st);
        }
        (Plan::RecordPr, CommandKind::RecordPr { number }) => {
            assignment::commit_pr(item, number, st);
        }
        // `check` pairs each plan with its own command kind.
        (
            Plan::Move(_)
            | Plan::Start(_)
            | Plan::Override(_)
            | Plan::CancelStartRequest
            | Plan::Restart(_)
            | Plan::Dispatch(_)
            | Plan::RecordPr
            | Plan::Dag(_),
            _,
        ) => {}
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-rules");
    }
}
