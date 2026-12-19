//! Agent per built-in role (it_59e90fcbf6): the chosen entry, who may set it, and the
//! Coordinator's entry as the start and Planned checks read it.

use std::borrow::Cow;

use pernix_model::role_agent::{human_set, item_entry, resolve};
use pernix_model::{
    Action, Actor, AgentName, AgentRole, DocKind, Effort, Item, ItemType, ModelName, OnceAgent, Op,
    PreFailure, ProjectKey, Role, RoleAgent, RoleAgentChange, RoleAgentView, RuleError,
    text::check_quote,
};

use crate::board::{Board, Stamp};
use crate::matrix::{self, Matrix};
use crate::roles::{By, primary};

/// The entry `role` gets at its next start: one start, item, project, global, built-in.
pub fn chosen<B: Board>(
    item: &Item,
    role: AgentRole,
    board: &B,
    start: Option<RoleAgent>,
) -> RoleAgentView {
    chosen_for(&item.project, role, start, item_entry(item, role), board)
}

/// [`chosen`] for an item's fields: `own` is the item's entry of `role`.
pub fn chosen_for<B: Board>(
    project: &ProjectKey,
    role: AgentRole,
    start: Option<RoleAgent>,
    own: Option<RoleAgent>,
    board: &B,
) -> RoleAgentView {
    let [p, g] = board.role_defaults(project, role);
    resolve(role, start, own, p, g)
}

/// The Coordinator's entry of an item with these fields, as the next start takes it, and whether
/// the start would not refuse its agent (`ModelMissing` and later checks still count as usable).
pub fn next_coordinator<B: Board>(
    project: &ProjectKey,
    agent: Option<AgentName>,
    model: Option<ModelName>,
    effort: Option<Effort>,
    board: &B,
) -> (RoleAgent, bool) {
    let own = agent.map(|agent| RoleAgent {
        agent,
        model,
        effort,
    });
    let entry = chosen_for(project, AgentRole::Coordinator, None, own, board).entry;
    let usable = !matches!(
        pre_for(project, agent, model, effort, board),
        Err(PreFailure::AgentMissing)
    );
    (entry, usable)
}

/// Every role's chosen entry, for the item view.
pub fn all<B: Board>(item: &Item, board: &B) -> Vec<RoleAgentView> {
    AgentRole::ALL
        .into_iter()
        .map(|r| chosen(item, r, board, None))
        .collect()
}

/// Who may set `role` on `item`, at item level or for one start: the human; the foreman; the
/// item's Coordinator for the four roles below it. An entry the human set needs the human's
/// quote from anyone else.
pub fn check_rights(
    item: &Item,
    role: AgentRole,
    quote: Option<&str>,
    by: &By<'_>,
) -> Result<(), RuleError> {
    let human = by.roles.contains(Role::H);
    let below = role != AgentRole::Coordinator && by.roles.contains(Role::AS);
    if !(human || by.roles.contains(Role::FM) || below) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action: Action::SetRoleAgent,
        });
    }
    if let Some(q) = quote {
        check_quote(q)?;
    }
    if !human && quote.is_none() && human_set(item, role) {
        return Err(RuleError::HumanWordRequired);
    }
    Ok(())
}

/// The agent name only: model and effort go to the role launch as given (`opus` is an alias
/// Orca does not list).
pub fn check_agent(item: &Item, entry: Option<&RoleAgent>, m: &Matrix) -> Result<(), RuleError> {
    let Some(e) = entry else { return Ok(()) };
    m.check(Some(e.agent.as_str()), None, None, false)
        .map_err(|f| matrix::refusal(matrix::start_row(item.ty), f))
}

/// An item-level entry when it is set. The Coordinator's is the item's own fields, so a value its
/// start would refuse is refused here (assignee-start R12.8, R12.12); other roles: [`check_agent`].
pub(crate) fn check_item_entry(
    item: &Item,
    role: AgentRole,
    entry: Option<&RoleAgent>,
    m: &Matrix,
) -> Result<(), RuleError> {
    match entry {
        Some(e) if role == AgentRole::Coordinator => {
            own_pre(e, m, false).map_err(|f| matrix::refusal(matrix::start_row(item.ty), f))
        }
        _ => check_agent(item, entry, m),
    }
}

/// Only the item's Coordinator starts a role, and only one of the four below it. A Spike's
/// assignee is no Coordinator.
pub(crate) fn check_starter(item: &Item, role: AgentRole, by: &By<'_>) -> Result<(), RuleError> {
    let coordinated = item.ty != ItemType::Spike;
    if role != AgentRole::Coordinator && by.roles.contains(Role::AS) && coordinated {
        Ok(())
    } else {
        Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action: Action::Start,
        })
    }
}

/// `pernix role start`: an open item, the starter, a role whose doc the item holds, and the rights
/// and agent name of a one-start choice.
pub fn check_role_start(
    item: &Item,
    role: AgentRole,
    once: Option<&OnceAgent>,
    actor: &Actor,
    m: &Matrix,
) -> Result<(), RuleError> {
    if item.status.is_terminal() {
        return Err(RuleError::ItemTerminal);
    }
    let by = By::new(item, actor);
    check_starter(item, role, &by)?;
    if item.ty == ItemType::Task {
        let doc = match role {
            AgentRole::Product => Some(DocKind::Requirements),
            AgentRole::Architect => Some(DocKind::Design),
            AgentRole::Teamlead => Some(DocKind::Tasks),
            AgentRole::Coordinator | AgentRole::Qa => None,
        };
        if let Some(doc) = doc {
            return Err(RuleError::DocNotAllowed { doc });
        }
    }
    let Some(o) = once else { return Ok(()) };
    check_rights(item, role, o.quote.as_deref(), &by)?;
    check_agent(item, Some(&o.entry), m)
}

/// The item with a one-start choice in place of its Coordinator's stored entry: AgentSet and
/// ModelSet of that start check the choice, so it can replace a stored entry that fails them.
pub(crate) fn for_start<'a>(item: &'a Item, once: Option<&OnceAgent>) -> Cow<'a, Item> {
    let Some(o) = once else {
        return Cow::Borrowed(item);
    };
    let mut i = item.clone();
    i.agent = Some(o.entry.agent);
    i.model = o.entry.model;
    i.effort = o.entry.effort;
    Cow::Owned(i)
}

/// A one-start choice for the Coordinator: rights and agent name.
pub(crate) fn check_once(
    item: &Item,
    once: Option<&OnceAgent>,
    by: &By<'_>,
    m: &Matrix,
) -> Result<(), RuleError> {
    let Some(o) = once else { return Ok(()) };
    check_rights(item, AgentRole::Coordinator, o.quote.as_deref(), by)?;
    check_agent(item, Some(&o.entry), m)
}

/// History of a one-start choice; the item's own entry stays.
pub(crate) fn push_once(item: &mut Item, once: Option<Box<OnceAgent>>, st: &Stamp) {
    if let Some(o) = once {
        let change = RoleAgentChange {
            role: AgentRole::Coordinator,
            from: item_entry(item, AgentRole::Coordinator),
            to: Some(o.entry),
            quote: o.quote,
            once: true,
        };
        st.push(item, Op::RoleAgent(Box::new(change)));
    }
}

/// AgentSet without an own agent: the default entry counts when its agent is known and the item
/// holds no model or effort of its own, which it would drop.
pub(crate) fn default_pre<B: Board>(
    project: &ProjectKey,
    model: Option<ModelName>,
    effort: Option<Effort>,
    board: &B,
) -> Result<(), PreFailure> {
    if model.is_some() || effort.is_some() {
        return Err(PreFailure::AgentMissing);
    }
    let role = AgentRole::Coordinator;
    let [p, g] = board.role_defaults(project, role);
    let e = resolve(role, None, None, p, g).entry;
    let m = board.matrix();
    m.check(Some(e.agent.as_str()), None, None, true)
}

/// AgentSet and ModelSet of the start and Planned rows, on the Coordinator's chosen entry. The
/// item's own entry keeps the full matrix check; a default goes through [`default_pre`].
pub(crate) fn coordinator_pre<B: Board>(item: &Item, board: &B) -> Result<(), PreFailure> {
    pre_for(&item.project, item.agent, item.model, item.effort, board)
}

/// [`coordinator_pre`] for an item's fields: an own agent takes the full check, none the default's.
fn pre_for<B: Board>(
    project: &ProjectKey,
    agent: Option<AgentName>,
    model: Option<ModelName>,
    effort: Option<Effort>,
    board: &B,
) -> Result<(), PreFailure> {
    match agent {
        Some(agent) => own_pre(
            &RoleAgent {
                agent,
                model,
                effort,
            },
            board.matrix(),
            true,
        ),
        None => default_pre(project, model, effort, board),
    }
}

/// Full matrix check of the Coordinator's item-level entry: the item's own agent, model and effort.
fn own_pre(e: &RoleAgent, m: &Matrix, at_start: bool) -> Result<(), PreFailure> {
    let agent = e.agent.as_str();
    // No model needed when the agent offers no model choice (R12.7).
    if e.model.is_none() && m.model_required(agent) {
        return Err(PreFailure::ModelMissing);
    }
    let model = e.model.as_ref().map(|x| x.as_str());
    m.check(Some(agent), model, e.effort, at_start)
}
