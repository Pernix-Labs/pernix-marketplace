//! Agent per built-in role (it_59e90fcbf6): the built-in default, the levels that override it
//! and the order they win in. One start > item > project > global > built-in.

use serde::{Deserialize, Serialize};

use crate::actor::{Actor, ActorRef};
use crate::history::Op;
use crate::item::{Effort, Item};
use crate::text::{AgentName, ModelName};
use crate::time::Millis;

/// Writes are on from the release after v0.0.19, which reads role agents (it_0c94d99892). A
/// pernixd older than v0.0.19 fails a whole item on a `role-agent` history line and a whole
/// project file on a `role-agent` project line. Also switches the human-set check of
/// agent, model and effort in `item edit`; the one of priority is always on.
pub const ROLE_AGENT_WRITES: bool = true;

/// Agents Pernix's own AI help may run on (assist-agent R2.1). Apart from `EXPERT_AGENTS`.
pub const AI_HELP_AGENTS: [&str; 2] = ["claude", "codex"];

/// Agents Help chats know (Help chats 1, R3.3). Which may run is `codex_gate()` and the sign-in
/// check, not this list.
pub const HELP_CHAT_AGENTS: [&str; 4] = ["claude", "opencode", "antigravity", "codex"];

/// The five built-in roles. Fixed: their definitions ship in the `pernix` plugin.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentRole {
    Coordinator,
    Product,
    Architect,
    Teamlead,
    Qa,
}

impl AgentRole {
    pub const ALL: [Self; 5] = [
        Self::Coordinator,
        Self::Product,
        Self::Architect,
        Self::Teamlead,
        Self::Qa,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Coordinator => "coordinator",
            Self::Product => "product",
            Self::Architect => "architect",
            Self::Teamlead => "teamlead",
            Self::Qa => "qa",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == s)
    }
}

/// Agent, model and effort of a role, taken as one unit: a level never borrows a model or an
/// effort from the level below.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgent {
    pub agent: AgentName,
    /// None = the agent's own default.
    #[serde(default)]
    pub model: Option<ModelName>,
    #[serde(default)]
    pub effort: Option<Effort>,
}

impl RoleAgent {
    /// The human's default of 2026-12-17 for all five roles. `opus` is claude's alias for the
    /// latest Opus, so a new Opus needs no change here.
    pub fn builtin() -> Self {
        Self {
            agent: AgentName::new("claude").unwrap_or_else(|| unreachable!()),
            model: ModelName::new("opus"),
            effort: Some(Effort::Medium),
        }
    }

    /// The AI help's built-in default: `claude`, `haiku`, `low` (assist-agent R1.2).
    pub fn ai_help_builtin() -> Self {
        Self {
            agent: AgentName::new("claude").unwrap_or_else(|| unreachable!()),
            model: ModelName::new("haiku"),
            effort: Some(Effort::Low),
        }
    }
}

/// Where the chosen entry came from.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoleAgentLevel {
    Start,
    Item,
    Project,
    Global,
    BuiltIn,
}

/// One role's chosen entry and its level (`GET /api/items/{id}`).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentView {
    pub role: AgentRole,
    pub entry: RoleAgent,
    pub level: RoleAgentLevel,
}

/// A stored project or global entry: the last change of one role. `entry` None = unset, the
/// level below applies.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentSet {
    pub role: AgentRole,
    pub entry: Option<RoleAgent>,
    pub at: Millis,
    pub by: Actor,
    #[serde(default)]
    pub quote: Option<Box<str>>,
}

/// The AI help setting's last change: `entry` None = default. `RoleAgentSet` without a role
/// (assist-agent D5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiHelpSet {
    pub entry: Option<RoleAgent>,
    pub at: Millis,
    pub by: Actor,
    #[serde(default)]
    pub quote: Option<Box<str>>,
}

/// History of an item-level change, or of a one-start choice (`once`).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentChange {
    pub role: AgentRole,
    pub from: Option<RoleAgent>,
    pub to: Option<RoleAgent>,
    pub quote: Option<Box<str>>,
    /// For one start only: the item's value is unchanged.
    pub once: bool,
}

/// A one-start choice in a start receipt: replaces the chosen entry for this start only.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnceAgent {
    pub entry: RoleAgent,
    /// The human's words: needed when the human set the item's own entry.
    #[serde(default)]
    pub quote: Option<Box<str>>,
}

/// The item's own entry for `role`. The Coordinator's is the item's `agent`, `model`, `effort`;
/// the others' is the last item-level change in history.
pub fn item_entry(item: &Item, role: AgentRole) -> Option<RoleAgent> {
    if role == AgentRole::Coordinator {
        return item.agent.map(|agent| RoleAgent {
            agent,
            model: item.model,
            effort: item.effort,
        });
    }
    last_change(item, role).and_then(|(c, _)| c)
}

/// The last item-level change of `role` and its actor. Coordinator: also agent, model and
/// effort edits, but only those that set the current value: `item.md` merges by whole-file
/// last-write-wins, so a losing clone's edit stays in history without being current. Newest is
/// by event time, then later position: a merge appends the other clone's lines.
fn last_change(item: &Item, role: AgentRole) -> Option<(Option<RoleAgent>, ActorRef)> {
    let now = item.agent.map(|agent| RoleAgent {
        agent,
        model: item.model,
        effort: item.effort,
    });
    item.history
        .as_slice()
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match &e.op {
            Op::RoleAgent(c)
                if c.role == role && !c.once && (role != AgentRole::Coordinator || c.to == now) =>
            {
                Some(((e.at, i), (c.to, e.actor)))
            }
            Op::AgentModel(c)
                if role == AgentRole::Coordinator && c.to == (item.agent, item.model) =>
            {
                Some(((e.at, i), (now, e.actor)))
            }
            Op::Effort { to, .. } if role == AgentRole::Coordinator && *to == item.effort => {
                Some(((e.at, i), (now, e.actor)))
            }
            _ => None,
        })
        .max_by_key(|(newest, _)| *newest)
        .map(|(_, change)| change)
}

/// The item's Coordinator entry as it stood just after history event `position`: today's fields,
/// undone backwards over every later change. `None` when no agent was set then.
pub fn own_at(item: &Item, position: usize) -> Option<RoleAgent> {
    let (mut agent, mut model, mut effort) = (item.agent, item.model, item.effort);
    for ev in item.history.as_slice().iter().skip(position + 1).rev() {
        match &ev.op {
            Op::AgentModel(c) => (agent, model) = c.from,
            Op::Effort { from, .. } => effort = *from,
            Op::RoleAgent(c) if c.role == AgentRole::Coordinator && !c.once => match c.from {
                Some(f) => (agent, model, effort) = (Some(f.agent), f.model, f.effort),
                None => (agent, model, effort) = (None, None, None),
            },
            _ => {}
        }
    }
    agent.map(|agent| RoleAgent {
        agent,
        model,
        effort,
    })
}

/// The human set the item's own entry for `role`: an agent other than the human changes it,
/// or replaces it for one start, only with the human's quote.
pub fn human_set(item: &Item, role: AgentRole) -> bool {
    match last_change(item, role) {
        Some((to, by)) => to.is_some() && by == ActorRef::Human,
        // Set at create: the creator set it.
        None => {
            role == AgentRole::Coordinator
                && item.agent.is_some()
                && item.created_by == ActorRef::Human
        }
    }
}

/// The first level that has an entry, in order: one start, item, project, global, built-in.
pub fn resolve(
    role: AgentRole,
    start: Option<RoleAgent>,
    item: Option<RoleAgent>,
    project: Option<RoleAgent>,
    global: Option<RoleAgent>,
) -> RoleAgentView {
    let (entry, level) = [
        (start, RoleAgentLevel::Start),
        (item, RoleAgentLevel::Item),
        (project, RoleAgentLevel::Project),
        (global, RoleAgentLevel::Global),
    ]
    .into_iter()
    .find_map(|(e, l)| e.map(|e| (e, l)))
    .unwrap_or_else(|| (RoleAgent::builtin(), RoleAgentLevel::BuiltIn));
    RoleAgentView { role, entry, level }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(agent: &str, model: Option<&str>) -> RoleAgent {
        RoleAgent {
            agent: AgentName::new(agent).unwrap(),
            model: model.and_then(ModelName::new),
            effort: None,
        }
    }

    #[test]
    fn order_and_unit() {
        let r = AgentRole::Product;
        let b = resolve(r, None, None, None, None);
        assert_eq!(b.level, RoleAgentLevel::BuiltIn);
        assert_eq!(b.entry, RoleAgent::builtin());
        assert_eq!(b.entry.model.unwrap().as_str(), "opus");
        let g = e("agy", Some("g"));
        let p = e("opencode", None);
        let i = e("claude", Some("sonnet"));
        let s = e("claude", None);
        assert_eq!(
            resolve(r, None, None, None, Some(g)).level,
            RoleAgentLevel::Global
        );
        // The project entry has no model and does not borrow the global one.
        let v = resolve(r, None, None, Some(p), Some(g));
        assert_eq!((v.entry, v.level), (p, RoleAgentLevel::Project));
        let v = resolve(r, None, Some(i), Some(p), Some(g));
        assert_eq!(v.level, RoleAgentLevel::Item);
        let v = resolve(r, Some(s), Some(i), Some(p), Some(g));
        assert_eq!((v.entry, v.level), (s, RoleAgentLevel::Start));
    }

    #[test]
    fn names() {
        for r in AgentRole::ALL {
            assert_eq!(AgentRole::parse(r.as_str()), Some(r));
            assert_eq!(
                serde_json::to_string(&r).unwrap(),
                format!("\"{}\"", r.as_str())
            );
        }
        assert_eq!(AgentRole::parse("foreman"), None);
    }
}
