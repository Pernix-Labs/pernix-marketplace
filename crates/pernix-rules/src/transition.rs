//! `create` (T1/T2), `Move`, `Start` (T4/T5) and round-cap `Override` with their
//! effects (R3, R5, R12.1, R12.4, design D11, D12).

use pernix_model::{
    Action, Actor, ActorRef, Assignee, AssignmentEnd, AssignmentRecord, AssignmentStart, Ci,
    CommandKind, CreateItem, DocKind, DocSet, EndReason, History, IdemKey, Item, ItemId, ItemType,
    MoveArgs, OnceAgent, Op, Outcome, OverrideOf, PrState, PrVerdict, Pre, PreFailure, QaPhase,
    ReviewRound, Role, RoleSet, RowId, RuleError, Size, Skips, Stage, StartArgs, StartAssignee,
    Status, Verdict,
    text::{check_body, check_quote, check_reason, check_title, check_worktree_path},
};

use crate::board::{Board, Ctx, Stamp, mint_item};
use crate::body_error;
use crate::idem::fingerprint;
use crate::roles::{By, creation_roles, intern_agent, primary};
use crate::table::{
    AssigneeKind, MoveInput, actor_allowed, evaluate, find_row, move_row, open_assignment, pass,
    report, row_by_id,
};
use crate::{deps, fields, matrix, role_agent};

/// T1/T2: a new item in Draft or Planned.
pub fn create<B: Board>(
    cmd: CreateItem,
    key: IdemKey,
    actor: &Actor,
    ctx: &Ctx<'_, B>,
) -> Result<Item, RuleError> {
    let invalid = RuleError::InvalidTransition {
        ty: cmd.ty,
        from: cmd.status,
        to: cmd.status,
    };
    let row = match cmd.status {
        Status::Draft => row_by_id(RowId::T1),
        Status::Planned => row_by_id(RowId::T2),
        _ => None,
    }
    .ok_or(invalid)?;
    let roles = creation_roles(actor);
    if !row.actors.intersects(roles) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(roles),
            action: Action::Create,
        });
    }
    check_body(&cmd.description).map_err(body_error)?;
    if let Some(q) = &cmd.quote {
        check_quote(q)?;
    }
    if let Some(id) = cmd
        .relates_to
        .iter()
        .find(|id| ctx.board.index(**id).is_none())
    {
        return Err(RuleError::UnknownItem(*id));
    }
    let human = roles.contains(Role::H);
    let spec = cmd.ty == ItemType::Spec;
    let task = cmd.ty == ItemType::Task;
    if cmd.needs_qa.is_some() && !task {
        return Err(RuleError::TaskOnly {
            action: Action::DeclareQa,
        });
    }
    // R4.2: declaring QA at create follows the DeclareQa actors (H, FM).
    if cmd.needs_qa.is_some() && !roles.intersects(RoleSet::of(Role::H).with(Role::FM)) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(roles),
            action: Action::DeclareQa,
        });
    }
    // R2.5: a Spike has no Auto Merge.
    if cmd.ty == ItemType::Spike && cmd.auto_merge.is_some() {
        return Err(RuleError::SpecOnly {
            action: Action::SetAutoMerge,
        });
    }
    // R3.6: a Task's own Auto Approve holds test cases only.
    if let Some(doc) = cmd.auto_approve.filter(|_| task).and_then(|s| {
        DocKind::ALL
            .into_iter()
            .find(|&d| d != DocKind::TestCases && s.contains(d))
    }) {
        return Err(RuleError::DocNotAllowed { doc });
    }
    // D12: only H gives a new item its own Auto Approve (Spec, Task) or Auto Merge value (R1.3, R13.1, R9.4).
    if !human {
        if (spec || task) && cmd.auto_approve.is_some() {
            return Err(RuleError::HumanOnly {
                action: Action::SetAutoApprove,
            });
        }
        if cmd.auto_merge.is_some() {
            return Err(RuleError::HumanOnly {
                action: Action::SetAutoMerge,
            });
        }
    }
    // R2.1, R3.1 to R3.6: priority, size and category come from H or the foreman.
    let foreman = roles.contains(Role::FM) && !human;
    if let Some(action) = [
        cmd.priority.map(|_| Action::EditPriority),
        cmd.size.map(|_| Action::EditSize),
        cmd.category.map(|_| Action::EditCategory),
    ]
    .into_iter()
    .flatten()
    .next()
    .filter(|_| !roles.intersects(RoleSet::of(Role::H).with(Role::FM)))
    {
        return Err(RuleError::ActorNotAllowed {
            role: primary(roles),
            action,
        });
    }
    if cmd.size.is_some_and(|s| !cmd.ty.sizes().contains(&s)) {
        return Err(RuleError::SizeNotAllowed { ty: cmd.ty });
    }
    if foreman && !task && cmd.size.is_none() {
        return Err(RuleError::SizeNotAllowed { ty: cmd.ty });
    }
    if foreman && cmd.category.is_none() {
        return Err(RuleError::CategoryRequired);
    }
    report(
        row.id,
        row.pres.iter().map(|&p| {
            use PreFailure as F;
            let r = match p {
                Pre::TitleValid => pass(check_title(&cmd.title).is_ok(), F::TitleInvalid),
                Pre::DescriptionSet => {
                    pass(!cmd.description.trim().is_empty(), F::DescriptionMissing)
                }
                Pre::AgentSet => pass(
                    cmd.agent.is_some()
                        || role_agent::default_pre(&cmd.project, cmd.model, cmd.effort, ctx.board)
                            .is_ok(),
                    F::AgentMissing,
                ),
                Pre::ModelSet => pass(
                    cmd.model.is_some()
                        || !cmd
                            .agent
                            .is_some_and(|a| ctx.board.matrix().model_required(a.as_str())),
                    F::ModelMissing,
                ),
                Pre::HumanQuote => pass(human || cmd.quote.is_some(), F::QuoteRequired),
                _ => None,
            };
            (p, r)
        }),
    )
    .map_err(RuleError::Preconditions)?;
    ctx.board
        .matrix()
        .check(
            cmd.agent.as_ref().map(|a| a.as_str()),
            cmd.model.as_ref().map(|m| m.as_str()),
            cmd.effort,
            false,
        )
        .map_err(|f| matrix::refusal(row.id, f))?;
    // Commit builds a provisional item, then deps and skips run through the same checks
    // as `add-dependency` / `set-skips` on it (R13.2); any error drops it before minting.
    let fp = fingerprint(&cmd);
    let (created_by, actors) = match actor {
        Actor::Human => (ActorRef::Human, Vec::new()),
        Actor::System => (ActorRef::System, Vec::new()),
        Actor::Agent(a) => (ActorRef::Agent(0), vec![*a]),
    };
    let title = if cmd.title.trim().len() == cmd.title.len() {
        cmd.title
    } else {
        Box::from(cmd.title.trim())
    };
    let mut history = History::new();
    history.append(
        ctx.now,
        created_by,
        ctx.channel,
        key,
        fp,
        Op::Created {
            status: cmd.status,
            quote: cmd.quote,
        },
    );
    let auto_merge = cmd.auto_merge;
    if auto_merge.is_some() {
        // D4: every explicit value carries an event, so the store's legacy rule (D3) stays sound.
        history.append(
            ctx.now,
            created_by,
            ctx.channel,
            key,
            fp,
            Op::AutoMerge {
                from: None,
                to: auto_merge,
            },
        );
    }
    if let Some(to) = cmd.needs_qa {
        history.append(
            ctx.now,
            created_by,
            ctx.channel,
            key,
            fp,
            Op::QaDeclared { from: None, to },
        );
    }
    // Only a given priority has an event; a create without one stores none (R3.1).
    if let Some(to) = cmd.priority {
        history.append(
            ctx.now,
            created_by,
            ctx.channel,
            key,
            fp,
            Op::Priority {
                from: None,
                to,
                quote: None,
            },
        );
    }
    // Spec and Task store own only when set (R3.6); a Spike stays stored `[]` (R1.6).
    let auto_approve = if spec || task {
        cmd.auto_approve
    } else {
        Some(DocSet::NONE)
    };
    if (spec || task) && auto_approve.is_some() {
        // D4: after the Auto Merge event, same key, so the store's legacy rule (D3) stays sound.
        history.append(
            ctx.now,
            created_by,
            ctx.channel,
            key,
            fp,
            Op::AutoApprove {
                from: None,
                to: auto_approve,
            },
        );
    }
    let mut item = Item {
        // Placeholder until minted: not on the board, so no edge can reach it.
        id: ItemId::from_raw([0; 5]),
        ty: cmd.ty,
        status: cmd.status,
        status_since: ctx.now,
        title,
        description: cmd.description,
        project: cmd.project,
        repo: cmd.repo,
        agent: cmd.agent,
        model: cmd.model,
        effort: cmd.effort,
        priority: cmd.priority,
        size: if task { Some(Size::Tiny) } else { cmd.size },
        category: cmd.category,
        assignee: Assignee::None,
        deps: Vec::new(),
        // Spike stages are fixed; a Task's QA skip follows its declaration (R1.4, R4.4).
        skips: match cmd.ty {
            ItemType::Spike => Skips::ALL,
            _ => fields::with_qa(Skips::NONE, cmd.needs_qa == Some(false)),
        },
        auto_approve,
        auto_merge,
        needs_qa: cmd.needs_qa,
        spike: (cmd.ty == ItemType::Spike).then(Box::default),
        // R3.1: a Task holds its test-cases slot from create.
        docs: (spec || task).then(Box::default),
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
        actors,
        created_by,
        human_go: cmd.status == Status::Planned,
        relates_to: cmd.relates_to,
        outcome: None,
        history,
        start_request: None,
        dag: None,
    };
    let st = Stamp {
        at: ctx.now,
        actor: created_by,
        channel: ctx.channel,
        key,
        fp,
    };
    for d in cmd.deps.iter().flatten() {
        let by = By::new(&item, actor);
        let plan = deps::check_new(&item, d.target, d.until, &by, ctx)?;
        deps::commit_add(&mut item, plan, &st);
    }
    if let Some(skips) = cmd.skips.filter(|s| *s != Skips::NONE) {
        // The declaration owns a Task's QA bit: carry it so only a contrary request is refused.
        let skips = if task && !skips.contains(Stage::Qa) {
            fields::with_qa(skips, item.skips.contains(Stage::Qa))
        } else {
            skips
        };
        let kind = CommandKind::SetSkips {
            skips,
            reason: cmd.skips_reason.unwrap_or_default(),
        };
        let plan = fields::check(&item, &kind, &By::new(&item, actor), ctx)?;
        fields::commit(&mut item, plan, kind, &st);
    }
    item.id = mint_item(ctx)?;
    Ok(item)
}

#[derive(Clone, Copy, Debug)]
pub struct MovePlan {
    row: RowId,
}

/// `Move`: row lookup, actors, input shapes, then every precondition of the row.
pub fn check_move<B: Board>(
    item: &Item,
    a: &MoveArgs,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<MovePlan, RuleError> {
    let input = MoveInput {
        reason: a.reason.as_deref(),
        quote: a.quote.as_deref(),
        superseded_by: a.superseded_by,
        pr: a.pr.or_else(|| recorded_pr(item)),
        assignee: None,
        capacity_override: false,
    };
    let row = move_row(item, a.to, by.roles, &input, ctx.board, ctx.cap).ok_or(
        RuleError::InvalidTransition {
            ty: item.ty,
            from: item.status,
            to: a.to,
        },
    )?;
    actor_allowed(row, item, by.roles, Action::Move(a.to), a.quote.is_some())?;
    // R7.6: an open doc decision holds the item back from its next working status; the human and
    // a move with his quote are never held.
    if crate::docs::starts_work(item.status, a.to)
        && !by.roles.contains(Role::H)
        && a.quote.is_none()
    {
        crate::docs::check_decisions(item, None)?;
    }
    if let Some(r) = &a.reason {
        check_reason(r)?;
    }
    if let Some(q) = &a.quote {
        check_quote(q)?;
    }
    // T19 is the human's word: the foreman sends its quote (it_a420aa4cb8).
    if row.id == RowId::T19 && !by.roles.contains(Role::H) && a.quote.is_none() {
        return Err(RuleError::HumanWordRequired);
    }
    // The foreman takes a human-held item back to Planned or Draft only on the human's word.
    if matches!(row.id, RowId::T16 | RowId::T17)
        && item.assignee == Assignee::Human
        && !by.roles.contains(Role::H)
        && a.quote.is_none()
    {
        return Err(RuleError::HumanWordRequired);
    }
    evaluate(row, item, a.to, by.roles, &input, ctx.board, ctx.cap)
        .map_err(RuleError::Preconditions)?;
    Ok(MovePlan { row: row.id })
}

pub fn commit_move(item: &mut Item, plan: MovePlan, a: MoveArgs, st: &Stamp) {
    let MoveArgs {
        to,
        reason,
        quote,
        superseded_by,
        pr,
    } = a;
    let outcome = match plan.row {
        RowId::T14 => Some(Outcome::Merged),
        RowId::T15 => Some(Outcome::Report),
        RowId::T9 | RowId::T12 if to == Status::Done => Some(Outcome::Report),
        RowId::T18 => Some(superseded_by.map_or(Outcome::Dropped, Outcome::Superseded)),
        RowId::T19 => Some(Outcome::ClosedWithoutPr),
        _ => None,
    };
    let pr = pr.or_else(|| recorded_pr(item));
    enter(item, plan.row, to, reason, quote, pr, outcome, st);
}

/// A PR recorded before the move (`RecordPr`, E8) stands in for the move's `--pr`.
fn recorded_pr(item: &Item) -> Option<u32> {
    item.pr
        .as_ref()
        .filter(|p| p.merged.is_none())
        .map(|p| p.number)
}

/// A fresh PR record at `head` (R11.1).
pub(crate) fn open_pr(
    number: u32,
    head: pernix_model::GitSha,
    at: pernix_model::Millis,
) -> PrState {
    PrState {
        number,
        head,
        ci: Ci::Pending,
        ci_at: at,
        conflict: false,
        verdict: PrVerdict::Pending,
        verdict_at: None,
        permission: None,
        merged: None,
        closed_at: None,
        cleanup_done: false,
        checks: None,
        run_url: None,
        verdict_head: None,
        merge_request: None,
        merge_refused: None,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StartPlan {
    row: RowId,
    pub(crate) to: Status,
    overridden: bool,
}

/// `Start` (T4/T5): assignee, open-record rule (R12.4), capacity with override (R5.8, R5.9).
pub fn check_start<B: Board>(
    item: &Item,
    a: &StartArgs,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<StartPlan, RuleError> {
    let (kind, receipt) = match &a.assignee {
        StartAssignee::Human => (AssigneeKind::Human, None),
        StartAssignee::Agent(s) => (AssigneeKind::Agent, Some(s)),
    };
    let once = receipt.and_then(|s| s.once.as_deref());
    if let Some(q) = &a.quote {
        check_quote(q)?;
        // The quote is the human's words for the human's start only (it_d947492da5).
        if kind == AssigneeKind::Agent {
            return Err(RuleError::QuoteOnAgentStart);
        }
    }
    let plan = start_checks(
        item,
        kind,
        receipt,
        once,
        a.capacity_override.as_deref(),
        by,
        ctx,
    )?;
    // R7.6: a start is a move to a working status, held like any other (see check_move).
    if !by.roles.contains(Role::H) && a.quote.is_none() {
        crate::docs::check_decisions(item, None)?;
    }
    // T4 "H only for human assignee", R12.2: the foreman assigns the human on the human's word.
    if kind == AssigneeKind::Human && !by.roles.contains(Role::H) && a.quote.is_none() {
        return Err(RuleError::HumanWordRequired);
    }
    Ok(plan)
}

/// `Start` checks; `receipt` None skips the receipt checks (start dry run, C2).
pub(crate) fn start_checks<B: Board>(
    item: &Item,
    kind: AssigneeKind,
    receipt: Option<&AssignmentStart>,
    once: Option<&OnceAgent>,
    capacity_override: Option<&str>,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<StartPlan, RuleError> {
    let to = match item.ty {
        ItemType::Spec => Status::Specifying,
        ItemType::Task | ItemType::Spike => Status::InProgress,
    };
    let row =
        find_row(item.ty, item.status, to, item.skips).ok_or(RuleError::InvalidTransition {
            ty: item.ty,
            from: item.status,
            to,
        })?;
    actor_allowed(row, item, by.roles, Action::Start, false)?;
    if open_assignment(item).is_some() {
        return Err(RuleError::AssignmentOpen);
    }
    if let Some(s) = receipt {
        check_worktree_path(&s.worktree)?;
        crate::role_agent::check_once(item, s.once.as_deref(), by, ctx.board.matrix())?;
        // Store keys assignment snapshots by dispatch id (P3 store D7).
        if item.assignments.iter().any(|r| r.dispatch == s.dispatch) {
            return Err(RuleError::DuplicateDispatch {
                dispatch: s.dispatch,
            });
        }
    }
    if let Some(r) = capacity_override {
        check_reason(r)?;
    }
    let input = MoveInput {
        assignee: Some(kind),
        capacity_override: capacity_override.is_some(),
        ..MoveInput::default()
    };
    let chosen = role_agent::for_start(item, once);
    evaluate(row, &chosen, to, by.roles, &input, ctx.board, ctx.cap)
        .map_err(RuleError::Preconditions)?;
    let overridden = kind == AssigneeKind::Agent
        && capacity_override.is_some()
        && ctx.board.in_progress() >= ctx.cap;
    Ok(StartPlan {
        row: row.id,
        to,
        overridden,
    })
}

pub fn commit_start(item: &mut Item, plan: StartPlan, a: StartArgs, st: &Stamp) {
    let StartArgs {
        assignee,
        capacity_override,
        quote,
    } = a;
    let to = match assignee {
        StartAssignee::Human => Assignee::Human,
        StartAssignee::Agent(s) => {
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
            crate::role_agent::push_once(item, s.once, st);
            Assignee::Agent(actor)
        }
    };
    st.push(
        item,
        Op::Assignee {
            from: item.assignee,
            to,
        },
    );
    item.assignee = to;
    if let Some(reason) = capacity_override.filter(|_| plan.overridden) {
        st.push(
            item,
            Op::Override {
                of: OverrideOf::Capacity,
                reason,
            },
        );
    }
    enter(item, plan.row, plan.to, None, quote, None, None, st);
}

#[derive(Clone, Copy, Debug)]
pub struct OverridePlan {
    stage: Stage,
}

/// `Override` on a held round cap (R5.5, design D11). H and FM.
pub fn check_override(item: &Item, reason: &str, by: &By<'_>) -> Result<OverridePlan, RuleError> {
    if !by.roles.contains(Role::FM) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action: Action::Override,
        });
    }
    // A hold survives T16/T17, so any status may carry one; prefer the current stage's.
    let review = item.review.held_since.is_some();
    let qa = item.qa.held_since.is_some();
    let stage = match item.status {
        Status::Qa if qa => Stage::Qa,
        _ if review => Stage::CodeReview,
        _ if qa => Stage::Qa,
        _ => return Err(RuleError::NothingHeld),
    };
    check_reason(reason)?;
    Ok(OverridePlan { stage })
}

/// Records the override and allows one more round. In the held stage it also applies the
/// held backward move.
pub fn commit_override(item: &mut Item, plan: OverridePlan, reason: Box<str>, st: &Stamp) {
    st.push(
        item,
        Op::Override {
            of: OverrideOf::RoundCap(plan.stage),
            reason,
        },
    );
    let (row, in_stage) = if plan.stage == Stage::Qa {
        item.qa.overrides = item.qa.overrides.saturating_add(1);
        item.qa.held_since = None;
        (RowId::T10, item.status == Status::Qa)
    } else {
        item.review.overrides = item.review.overrides.saturating_add(1);
        item.review.held_since = None;
        (RowId::T8, item.status == Status::CodeReview)
    };
    if in_stage {
        enter(item, row, Status::InProgress, None, None, None, None, st);
    }
}

/// Status change and its effects (R3.4, R12.3, R9.1, R10.1, R11.1, R18.2).
#[allow(clippy::too_many_arguments)] // one call per move kind; a struct would only rename these
fn enter(
    item: &mut Item,
    row: RowId,
    to: Status,
    reason: Option<Box<str>>,
    quote: Option<Box<str>>,
    pr: Option<u32>,
    outcome: Option<Outcome>,
    st: &Stamp,
) {
    let from = item.status;
    item.status = to;
    // Any status change ends a pending start request (R3.5, R3.6).
    item.start_request = None;
    item.status_since = st.at;
    st.push(
        item,
        Op::Status {
            from,
            to,
            reason,
            quote,
        },
    );
    match row {
        RowId::T3 => item.human_go = true,
        RowId::T17 => item.human_go = false,
        _ => {}
    }
    if matches!(row, RowId::T16 | RowId::T17 | RowId::T18)
        && let Some(i) = open_assignment(item)
        && let Some(rec) = item.assignments.get_mut(i)
    {
        rec.end = Some(AssignmentEnd {
            at: st.at,
            reason: EndReason::Dropped,
            cause: None,
        });
        let index = u16::try_from(i).unwrap_or(u16::MAX);
        st.push(
            item,
            Op::AssignmentEnded {
                index,
                reason: EndReason::Dropped,
            },
        );
    }
    // A move back to Planned, or of a human-held item to Draft, takes the assignee away.
    if (row == RowId::T16 || (row == RowId::T17 && item.assignee == Assignee::Human))
        && item.assignee != Assignee::None
    {
        st.push(
            item,
            Op::Assignee {
                from: item.assignee,
                to: Assignee::None,
            },
        );
        item.assignee = Assignee::None;
    }
    // A restarted Spike needs a fresh acceptance; the report stays in history.
    if row == RowId::T16
        && let Some(spike) = item.spike.as_deref_mut()
    {
        spike.accepted = None;
    }
    match (to, item.head) {
        (Status::CodeReview, Some(head)) => {
            let n = u16::try_from(item.review.rounds.len() + 1).unwrap_or(u16::MAX);
            item.review.rounds.push(ReviewRound {
                n,
                from: item.review.last_reviewed,
                to: head,
                report: None,
                reviewer: None,
                verdict: None,
                findings: None,
            });
            st.push(item, Op::ReviewOpened { round: n });
        }
        (Status::Qa, _) => {
            // Q4: a legacy item can no longer record or review cases; its reviewed ones carry over.
            let reviewed = matches!(item.qa.case_review, Some((_, Verdict::Pass)));
            item.qa.phase = if reviewed && crate::qa::legacy_qa(item) {
                QaPhase::Execution
            } else {
                QaPhase::Cases
            };
        }
        (Status::Pr, Some(head)) => {
            if let Some(number) = pr {
                let mut new = open_pr(number, head, st.at);
                // R7-7: the PR already linked was announced then; the status line is the move.
                let linked = item
                    .pr
                    .as_ref()
                    .is_some_and(|p| p.number == number && p.merged.is_none());
                // Review F2: a new head drops a standing conflict; record it so a later conflict dates from its own record.
                let cleared = linked
                    && item
                        .pr
                        .as_ref()
                        .is_some_and(|p| p.head != head && p.conflict);
                // R4-11: CI belongs to a head; entering PR on the same PR and head keeps it.
                if let Some(old) = item
                    .pr
                    .take()
                    .filter(|p| p.number == number && p.head == head && p.merged.is_none())
                {
                    (new.ci, new.ci_at, new.checks, new.run_url) =
                        (old.ci, old.ci_at, old.checks, old.run_url);
                    new.conflict = old.conflict;
                }
                item.pr = Some(new);
                if !linked {
                    st.push(item, Op::PrOpened { number, head });
                }
                if cleared {
                    st.push(item, Op::PrConflict(false));
                }
            }
        }
        _ => {}
    }
    if let Some(o) = outcome {
        item.outcome = Some(o);
        st.push(item, Op::Outcome(o));
    }
}
