//! Agent per built-in role (it_59e90fcbf6): the chosen entry, who may set it, and the
//! Coordinator's entry as the start and Planned checks read it.

use pernix_model::role_agent::{human_set, item_entry, resolve};
use pernix_model::{
    Action, AgentRole, Item, OnceAgent, Op, PreFailure, ProjectKey, Role, RoleAgent,
    RoleAgentChange, RoleAgentLevel, RoleAgentView, RuleError, text::check_quote,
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
    let [project, global] = board.role_defaults(&item.project, role);
    resolve(role, start, item_entry(item, role), project, global)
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

/// AgentSet of a create as Planned without an own agent: the default's agent is known.
pub(crate) fn default_known<B: Board>(project: &ProjectKey, board: &B) -> bool {
    let role = AgentRole::Coordinator;
    let [p, g] = board.role_defaults(project, role);
    let e = resolve(role, None, None, p, g).entry;
    let m = board.matrix();
    m.check(Some(e.agent.as_str()), None, None, true).is_ok()
}

/// AgentSet and ModelSet of the start and Planned rows, on the Coordinator's chosen entry. The
/// item's own entry keeps the full matrix check; a default needs a known agent only.
pub(crate) fn coordinator_pre<B: Board>(item: &Item, board: &B) -> Result<(), PreFailure> {
    let m = board.matrix();
    let v = chosen(item, AgentRole::Coordinator, board, None);
    let agent = v.entry.agent.as_str();
    m.check(Some(agent), None, None, true)?;
    if v.level != RoleAgentLevel::Item {
        return Ok(());
    }
    // No model needed when the agent offers no model choice (R12.7).
    if item.model.is_none() && m.model_required(agent) {
        return Err(PreFailure::ModelMissing);
    }
    let model = item.model.as_ref().map(|x| x.as_str());
    m.check(Some(agent), model, item.effort, true)
}
