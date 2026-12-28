//! Field edits under the lock table (R2, R6, R17.4).
//!
//! Commands: EditTitle, EditDescription, EditAgentModel, EditEffort, EditType, SetSkips, SetAutoApprove, SetAutoMerge, RecordRuling, DeclareQa, SetRoleAgent, EditPriority, EditSize, EditCategory.
//! Locks are checked before actors and win (DD1). Old values move into the event (D3).

use pernix_model::role_agent::{ROLE_AGENT_WRITES, human_set, item_entry};
use pernix_model::{
    Action, AgentModelChange, AgentName, AgentRole, CommandKind, DocGate, DocKind, DocSet, Effort,
    EffortEdit, Field, Item, ItemType, ModelName, Op, PreFailure, Role, RoleAgentChange, RoleSet,
    RuleError, Size, Skips, Stage, Status,
    text::{check_body, check_quote, check_reason, check_title},
};

use crate::board::{Board, Ctx, Stamp};
use crate::body_error;
use crate::matrix;
use crate::role_agent;
use crate::roles::{By, primary};

/// Checks carry everything commit needs; the command supplies the new values.
#[derive(Clone, Copy, Debug)]
pub enum Plan {
    Edit,
}

const H_FM: RoleSet = RoleSet::of(Role::H).with(Role::FM);
const H_FM_AS: RoleSet = H_FM.with(Role::AS);

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    let human = by.roles.contains(Role::H);
    match kind {
        C::EditTitle { title } => {
            allow(by, H_FM_AS, Action::EditTitle)?;
            check_title(title)?;
        }
        C::EditDescription { description } => {
            allow(by, H_FM_AS, Action::EditDescription)?;
            check_body(description).map_err(body_error)?;
        }
        C::EditAgentModel {
            agent,
            model,
            effort,
        } => {
            let field = if *agent == item.agent {
                Field::Model
            } else {
                Field::Agent
            };
            planning_only(item, field)?;
            allow(by, H_FM, Action::EditAgentModel)?;
            not_human_set(item, human)?;
            // The new effort, when this change sets one, is the one the new model must list.
            let effort = EffortEdit::resolve(*effort, item.effort);
            in_matrix(item, agent.as_ref(), model.as_ref(), effort, ctx)?;
        }
        C::EditEffort { effort } => {
            planning_only(item, Field::Effort)?;
            allow(by, H_FM, Action::EditEffort)?;
            not_human_set(item, human)?;
            in_matrix(item, item.agent.as_ref(), item.model.as_ref(), *effort, ctx)?;
        }
        C::SetRoleAgent {
            role,
            entry,
            quote,
            once,
        } => {
            if *once {
                role_agent::check_starter(item, *role, by)?;
                if entry.is_none() {
                    return Err(matrix::refusal(
                        matrix::start_row(item.ty),
                        PreFailure::AgentMissing,
                    ));
                }
            }
            // The Coordinator's entry is the item's agent, model and effort (R2.3 lock).
            if *role == AgentRole::Coordinator {
                planning_only(item, Field::Agent)?;
            }
            role_agent::check_rights(item, *role, quote.as_deref(), by)?;
            role_agent::check_item_entry(item, *role, entry.as_ref(), ctx.board.matrix())?;
        }
        C::EditType { ty, size } => {
            planning_only(item, Field::Type)?;
            allow(by, H_FM, Action::EditType)?;
            // Only H may drop an own (human-set) Auto Approve value (review F3); Auto Merge is carried.
            if !human
                && item.ty == ItemType::Spec
                && *ty != ItemType::Spec
                && item.auto_approve.is_some()
            {
                return Err(RuleError::HumanOnly {
                    action: Action::SetAutoApprove,
                });
            }
            if retype_size(item, *ty, *size).is_some_and(|s| !ty.sizes().contains(&s)) {
                return Err(RuleError::SizeNotAllowed { ty: *ty });
            }
        }
        C::EditPriority { quote, .. } => {
            allow(by, H_FM, Action::EditPriority)?;
            if let Some(quote) = quote {
                check_quote(quote)?;
            }
            // The human's word stands until the human or a quote changes it (R2.3).
            if !human && quote.is_none() && item.priority_human_set() {
                return Err(RuleError::HumanWordRequired);
            }
        }
        C::EditSize { size } => {
            allow(by, H_FM, Action::EditSize)?;
            if !item.ty.sizes().contains(size) {
                return Err(RuleError::SizeNotAllowed { ty: item.ty });
            }
        }
        C::EditCategory { .. } => allow(by, H_FM, Action::EditCategory)?,
        C::SetSkips { skips, reason } => {
            let changed = |s: &Stage| skips.contains(*s) != item.skips.contains(*s);
            let lock = Stage::ALL
                .iter()
                .filter(|&&s| skip_locked(item, s))
                .find(|s| changed(s))
                // A Spike's stages are fixed even when the set is unchanged (R1.6).
                .or_else(|| (item.ty == ItemType::Spike).then_some(&Stage::CodeReview));
            if let Some(&s) = lock {
                return Err(locked(item, Field::Skip(s)));
            }
            allow(by, H_FM, Action::SetSkips)?;
            human_only(human, Action::SetSkips)?;
            if (item.ty == ItemType::Task && changed(&Stage::Qa)) || skips.is_all() {
                return Err(RuleError::QaByDeclaration);
            }
            check_reason(reason)?;
        }
        C::DeclareQa { needs } => {
            if item.ty != ItemType::Task {
                return Err(RuleError::TaskOnly {
                    action: Action::DeclareQa,
                });
            }
            if started(item, Stage::Qa) {
                return Err(locked(item, Field::NeedsQa));
            }
            allow(by, H_FM, Action::DeclareQa)?;
            // R4.4: QA is the last unskipped stage, so "no" would leave nothing (use a Spike).
            if !needs && with_qa(item.skips, true).is_all() {
                return Err(RuleError::QaByDeclaration);
            }
        }
        C::SetAutoApprove { set } => {
            // R3.6: a Spike has no docs, a Task only its test cases.
            if item.ty == ItemType::Spike {
                return Err(RuleError::SpecOnly {
                    action: Action::SetAutoApprove,
                });
            }
            let foreign = DocKind::ALL.into_iter().find(|&d| {
                item.ty == ItemType::Task
                    && d != DocKind::TestCases
                    && set.is_some_and(|s| s.contains(d))
            });
            if let Some(doc) = foreign {
                return Err(RuleError::DocNotAllowed { doc });
            }
            // D13: lock compares resolved entries, before and after.
            let default = ctx.board.auto_approve_default();
            let before = item.auto_approve_resolved(default);
            let after = set.unwrap_or(if default { DocSet::ALL } else { DocSet::NONE });
            let changed = |d: &&DocKind| after.contains(**d) != before.contains(**d);
            let lock = DocKind::ALL
                .iter()
                .filter(changed)
                .find(|&&d| approved(item, d));
            if let Some(&d) = lock {
                return Err(locked(item, Field::AutoApprove(d)));
            }
            human_only(human, Action::SetAutoApprove)?;
        }
        C::SetAutoMerge { .. } => {
            // R2.5: a Spike has no Auto Merge.
            if item.ty == ItemType::Spike {
                return Err(RuleError::SpecOnly {
                    action: Action::SetAutoMerge,
                });
            }
            human_only(human, Action::SetAutoMerge)?
        }
        C::RecordRuling { quote } => {
            allow(by, H_FM, Action::RecordRuling)?;
            check_quote(quote)?;
        }
        _ => return Err(RuleError::NothingHeld),
    }
    Ok(Plan::Edit)
}

/// Matrix check of the new values, refused as the item's start row (design C1).
fn in_matrix<B: Board>(
    item: &Item,
    agent: Option<&AgentName>,
    model: Option<&ModelName>,
    effort: Option<Effort>,
    ctx: &Ctx<'_, B>,
) -> Result<(), RuleError> {
    let m = model.map(|m| m.as_str());
    ctx.board
        .matrix()
        .check(agent.map(|a| a.as_str()), m, effort, false)
        .map_err(|f| matrix::refusal(matrix::start_row(item.ty), f))
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let Plan::Edit = plan;
    use CommandKind as C;
    let op = match kind {
        C::EditTitle { title } => {
            let to = if title.trim().len() == title.len() {
                title
            } else {
                Box::from(title.trim())
            };
            let from = core::mem::replace(&mut item.title, to.clone());
            Op::Title { from, to }
        }
        C::EditDescription { description } => {
            let from = core::mem::replace(&mut item.description, description.clone());
            Op::Description {
                from,
                to: description,
            }
        }
        C::EditAgentModel {
            agent,
            model,
            effort,
        } => {
            let to_effort = EffortEdit::resolve(effort, item.effort);
            let from = (
                core::mem::replace(&mut item.agent, agent),
                core::mem::replace(&mut item.model, model),
            );
            st.push(
                item,
                Op::AgentModel(Box::new(AgentModelChange {
                    from,
                    to: (agent, model),
                })),
            );
            // One history entry per field, in the order the edit names them.
            if effort.is_some() {
                let from = core::mem::replace(&mut item.effort, to_effort);
                st.push(
                    item,
                    Op::Effort {
                        from,
                        to: to_effort,
                    },
                );
            }
            return;
        }
        C::EditEffort { effort } => Op::Effort {
            from: core::mem::replace(&mut item.effort, effort),
            to: effort,
        },
        C::EditType { ty, size } => {
            let size = retype_size(item, ty, size);
            let from = core::mem::replace(&mut item.ty, ty);
            let changed = from != ty;
            // Docs take their create defaults (R1.7, R3.1); old values go to history.
            let spike = ty == ItemType::Spike;
            let docs = changed
                .then(|| core::mem::replace(&mut item.docs, (!spike).then(Box::default)))
                .flatten();
            // A type that does not change writes no type line (only the size line below).
            if changed {
                st.push(item, Op::Type { from, to: ty, docs });
            }
            if let Some(to) = size.filter(|_| size != item.size) {
                let from = item.size.replace(to);
                st.push(item, Op::Size { from, to });
            }
            // Spec and Task: unset (R3.6); Spike: own none (auto-approve-default D14).
            let set = spike.then_some(DocSet::NONE);
            if changed {
                let from_set = core::mem::replace(&mut item.auto_approve, set);
                if from_set != set {
                    st.push(
                        item,
                        Op::AutoApprove {
                            from: from_set,
                            to: set,
                        },
                    );
                }
                // Type-only fields take their create defaults (R1.7): QA undeclared, Spike state fresh.
                item.needs_qa = None;
                item.spike = (ty == ItemType::Spike).then(Box::default);
                // A Spike never merges (R2.5), and SetAutoMerge refuses it, so clear the value here.
                if ty == ItemType::Spike
                    && let Some(from) = item.auto_merge.take()
                {
                    st.push(
                        item,
                        Op::AutoMerge {
                            from: Some(from),
                            to: None,
                        },
                    );
                }
                let skips = match (from, ty) {
                    (_, ItemType::Spike) => Skips::ALL,
                    (ItemType::Spike, _) => Skips::NONE,
                    (_, ItemType::Task) => with_qa(item.skips, false),
                    _ => item.skips,
                };
                replace_skips(item, skips, "type change", st);
            }
            return;
        }
        C::DeclareQa { needs } => {
            let from = item.needs_qa.replace(needs);
            st.push(item, Op::QaDeclared { from, to: needs });
            replace_skips(item, with_qa(item.skips, !needs), "QA declaration", st);
            return;
        }
        C::SetSkips { skips, reason } => Op::Skips {
            from: core::mem::replace(&mut item.skips, skips),
            to: skips,
            reason,
        },
        C::SetAutoApprove { set } => Op::AutoApprove {
            from: core::mem::replace(&mut item.auto_approve, set),
            to: set,
        },
        C::SetAutoMerge { on } => Op::AutoMerge {
            from: core::mem::replace(&mut item.auto_merge, on),
            to: on,
        },
        C::RecordRuling { quote } => Op::Ruling { quote },
        C::EditPriority { priority, quote } => Op::Priority {
            from: item.priority.replace(priority),
            to: priority,
            quote,
        },
        C::EditSize { size } => Op::Size {
            from: item.size.replace(size),
            to: size,
        },
        C::EditCategory { category } => Op::Category {
            from: item.category.replace(category),
            to: category,
        },
        C::SetRoleAgent {
            role,
            entry,
            quote,
            once,
        } => {
            let from = item_entry(item, role);
            if role == AgentRole::Coordinator {
                item.agent = entry.map(|e| e.agent);
                item.model = entry.and_then(|e| e.model);
                item.effort = entry.and_then(|e| e.effort);
            }
            Op::RoleAgent(Box::new(RoleAgentChange {
                role,
                from,
                to: entry,
                quote,
                once,
            }))
        }
        // `check` accepts only the kinds above.
        _ => return,
    };
    st.push(item, op);
}

/// Size of the item after a type change to `ty` with `given` (R4.1 to R4.3). A Task is Tiny
/// unless given; others keep the given or resolved size. `check` refuses one `ty` does not allow.
fn retype_size(item: &Item, ty: ItemType, given: Option<Size>) -> Option<Size> {
    match ty {
        ItemType::Task => Some(given.unwrap_or(Size::Tiny)),
        _ => given.or_else(|| item.size_resolved()),
    }
}

/// Sets `skips` with an `Op::Skips` event when they change.
fn replace_skips(item: &mut Item, skips: Skips, reason: &str, st: &Stamp) {
    let from = core::mem::replace(&mut item.skips, skips);
    if from != skips {
        let reason = reason.into();
        st.push(
            item,
            Op::Skips {
                from,
                to: skips,
                reason,
            },
        );
    }
}

fn allow(by: &By<'_>, roles: RoleSet, action: Action) -> Result<(), RuleError> {
    if by.roles.intersects(roles) {
        Ok(())
    } else {
        Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        })
    }
}

/// The foreman changes the Coordinator's entry the human set only through `SetRoleAgent` with
/// the human's quote (it_59e90fcbf6).
fn not_human_set(item: &Item, human: bool) -> Result<(), RuleError> {
    if ROLE_AGENT_WRITES && !human && human_set(item, AgentRole::Coordinator) {
        Err(RuleError::HumanWordRequired)
    } else {
        Ok(())
    }
}

fn human_only(human: bool, action: Action) -> Result<(), RuleError> {
    if human {
        Ok(())
    } else {
        Err(RuleError::HumanOnly { action })
    }
}

fn locked(item: &Item, field: Field) -> RuleError {
    RuleError::FieldLocked {
        field,
        status: item.status,
    }
}

/// Fields `check` would refuse with `FieldLocked` for this item (R8.1, R8.3). Uses the
/// same predicates as `check`, so the two cannot diverge.
pub fn locks(item: &Item) -> Vec<Field> {
    if item.status.is_terminal() {
        return Field::ALL.to_vec();
    }
    let planned = [Field::Agent, Field::Model, Field::Effort, Field::Type]
        .into_iter()
        .filter(|_| !planning(item));
    let skips = Stage::ALL
        .into_iter()
        .filter(|&s| skip_locked(item, s))
        .map(Field::Skip);
    let docs = DocKind::ALL
        .into_iter()
        .filter(|&d| approved(item, d))
        .map(Field::AutoApprove);
    let qa = (item.ty == ItemType::Task && started(item, Stage::Qa)).then_some(Field::NeedsQa);
    planned.chain(skips).chain(docs).chain(qa).collect()
}

/// Type, agent, model, effort are editable in Draft and Planned only (R2.3).
fn planning(item: &Item) -> bool {
    matches!(item.status, Status::Draft | Status::Planned)
}

fn planning_only(item: &Item, field: Field) -> Result<(), RuleError> {
    if planning(item) {
        Ok(())
    } else {
        Err(locked(item, field))
    }
}

/// `skips` with the QA bit set to `skip`.
pub(crate) fn with_qa(skips: Skips, skip: bool) -> Skips {
    Stage::ALL
        .into_iter()
        .filter(|&s| {
            if s == Stage::Qa {
                skip
            } else {
                skips.contains(s)
            }
        })
        .fold(Skips::NONE, Skips::with)
}

/// A skip is fixed once its stage started, and always on a Spike (R1.6).
fn skip_locked(item: &Item, s: Stage) -> bool {
    item.ty == ItemType::Spike || started(item, s)
}

/// The stage has started or passed (R6.4). Statuses are in stage order. QA stays started
/// once it has cases or a run, even after a fail returns the item to In Progress.
fn started(item: &Item, s: Stage) -> bool {
    let at = match s {
        Stage::CodeReview => Status::CodeReview,
        Stage::Qa => Status::Qa,
        Stage::Pr => Status::Pr,
    };
    item.status >= at || s == Stage::Qa && (item.qa.cases.is_some() || !item.qa.runs.is_empty())
}

/// Approved and a doc the type holds (a Task: test cases only, R3.1).
fn approved(item: &Item, d: DocKind) -> bool {
    (item.ty == ItemType::Spec || d == DocKind::TestCases)
        && item
            .docs
            .as_ref()
            .and_then(|docs| docs.get(d as usize))
            .is_some_and(|s| s.gate == DocGate::Approved)
}
