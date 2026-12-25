//! Project store fold and write checks (project-store D3, D4, D7). Pure.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use pernix_model::text::{
    check_body, check_context_link, check_context_path, check_context_why, check_note_machine,
    check_note_text, check_note_title, check_quote,
};
use pernix_model::wire::ProjectCommand;
use pernix_model::{
    Action, Actor, AgentRole, Channel, ContextTarget, IdemKey, ItemId, Millis, NOTES_MAX,
    ProjectEvent, ProjectEventId, ProjectKey, ProjectOp, Role, RoleAgent, RuleError, RulingSource,
};

use crate::roles::{creation_roles, primary};

/// A ruling and the earliest retire naming it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RulingState<'a> {
    pub ev: &'a ProjectEvent,
    pub retired: Option<&'a ProjectEvent>,
}

/// A context entry and the earliest remove naming it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextState<'a> {
    pub ev: &'a ProjectEvent,
    pub removed: Option<&'a ProjectEvent>,
}

/// One project's state from its events, the same for any input order (R4.4, R5.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fold<'a> {
    /// Current charter: max `(v, id)` (D4).
    pub charter: Option<&'a ProjectEvent>,
    /// Charter saves off the current chain and not settled by a chain member's `resolves`, `(v, id)` order.
    pub conflicts: Vec<&'a ProjectEvent>,
    /// Every ruling, retired too, by `(given, id)`.
    pub rulings: Vec<RulingState<'a>>,
    /// Every context entry, removed too, by `(at, id)`.
    pub context: Vec<ContextState<'a>>,
    /// Idempotency key -> event id (smallest id on a clash).
    pub keys: HashMap<IdemKey, ProjectEventId>,
    /// Every event, `(at, id)` newest first.
    pub history: Vec<&'a ProjectEvent>,
    /// Last role-agent change of each role, `AgentRole::ALL` order (it_59e90fcbf6).
    pub role_agents: [Option<&'a ProjectEvent>; 5],
}

impl<'a> Fold<'a> {
    /// The project's entry of `role`; None when unset.
    pub fn role_agent(&self, role: AgentRole) -> Option<RoleAgent> {
        let i = AgentRole::ALL.iter().position(|r| *r == role)?;
        match self.role_agents.get(i).copied().flatten().map(|e| &e.op) {
            Some(ProjectOp::RoleAgent { entry, .. }) => *entry,
            _ => None,
        }
    }

    /// Active rulings, oldest first (R2.1).
    pub fn active_rulings(&self) -> impl Iterator<Item = &'a ProjectEvent> + '_ {
        self.rulings
            .iter()
            .filter(|r| r.retired.is_none())
            .map(|r| r.ev)
    }

    /// Active context entries, add order (R3.1).
    pub fn active_context(&self) -> impl Iterator<Item = &'a ProjectEvent> + '_ {
        self.context
            .iter()
            .filter(|c| c.removed.is_none())
            .map(|c| c.ev)
    }
}

fn charter_v(e: &ProjectEvent) -> Option<u32> {
    match e.op {
        ProjectOp::Charter { v, .. } => Some(v),
        _ => None,
    }
}

fn is_note(e: &ProjectEvent) -> bool {
    matches!(
        e.op,
        ProjectOp::Context {
            target: ContextTarget::Note { .. },
            ..
        }
    )
}

/// Folds the events of `key`, deduplicated by id (D3, D4).
pub fn fold<'a>(events: impl Iterator<Item = &'a ProjectEvent>, key: &ProjectKey) -> Fold<'a> {
    let mut by_id: HashMap<ProjectEventId, &'a ProjectEvent> = HashMap::new();
    for e in events.filter(|e| &e.project == key) {
        by_id.entry(e.id).or_insert(e);
    }
    let mut all: Vec<&'a ProjectEvent> = by_id.values().copied().collect();
    all.sort_by_key(|e| (e.at, e.id));

    let mut f = Fold::default();
    let mut retired: HashMap<ProjectEventId, &'a ProjectEvent> = HashMap::new();
    let mut removed: HashMap<ProjectEventId, &'a ProjectEvent> = HashMap::new();
    // A note's `replaces` removes only a note: a synced line cannot hide a path or link.
    let notes: HashSet<ProjectEventId> = all.iter().filter(|e| is_note(e)).map(|e| e.id).collect();
    for &e in &all {
        match f.keys.entry(e.k) {
            Entry::Occupied(mut o) if e.id < *o.get() => {
                o.insert(e.id);
            }
            Entry::Occupied(_) => {}
            Entry::Vacant(v) => {
                v.insert(e.id);
            }
        }
        // `all` is `(at, id)` ascending, so the first retire or remove kept is the earliest.
        match e.op {
            ProjectOp::Retire { ruling } => {
                retired.entry(ruling).or_insert(e);
            }
            ProjectOp::Remove { context } => {
                removed.entry(context).or_insert(e);
            }
            ProjectOp::Context { ref target, .. } => {
                if let ContextTarget::Note {
                    replaces: Some(r), ..
                } = *target
                    && notes.contains(&r)
                {
                    removed.entry(r).or_insert(e);
                }
                f.context.push(ContextState {
                    ev: e,
                    removed: None,
                });
            }
            ProjectOp::RoleAgent { role, .. } => {
                if let Some(slot) = AgentRole::ALL
                    .iter()
                    .position(|r| *r == role)
                    .and_then(|i| f.role_agents.get_mut(i))
                {
                    *slot = Some(e);
                }
            }
            ProjectOp::Ruling { .. } | ProjectOp::Charter { .. } => {}
        }
    }
    for c in &mut f.context {
        c.removed = removed.get(&c.ev.id).copied();
    }

    let mut rulings: Vec<(Millis, &'a ProjectEvent)> = all
        .iter()
        .filter_map(|&e| match e.op {
            ProjectOp::Ruling { given, .. } => Some((given, e)),
            _ => None,
        })
        .collect();
    rulings.sort_by_key(|&(given, e)| (given, e.id));
    f.rulings = rulings
        .into_iter()
        .map(|(_, e)| RulingState {
            ev: e,
            retired: retired.get(&e.id).copied(),
        })
        .collect();

    let mut charters: Vec<&'a ProjectEvent> = all
        .iter()
        .copied()
        .filter(|e| charter_v(e).is_some())
        .collect();
    charters.sort_by_key(|e| (charter_v(e), e.id));
    f.charter = charters.last().copied();
    if let Some(cur) = f.charter {
        let mut chain: Vec<ProjectEventId> = Vec::new();
        let mut settled: Vec<ProjectEventId> = Vec::new();
        let mut at = Some(cur);
        // Bounded by the charter count, so a `base` cycle in bad data cannot loop.
        while let Some(e) = at.filter(|e| !chain.contains(&e.id) && chain.len() < charters.len()) {
            chain.push(e.id);
            at = match &e.op {
                ProjectOp::Charter { base, resolves, .. } => {
                    settled.extend(resolves.iter().copied());
                    base.and_then(|b| by_id.get(&b).copied())
                        .filter(|b| charter_v(b).is_some())
                }
                _ => None,
            };
        }
        f.conflicts = charters
            .iter()
            .copied()
            .filter(|e| !chain.contains(&e.id) && !settled.contains(&e.id))
            .collect();
    }

    all.reverse();
    f.history = all;
    f
}

/// Why a project write was refused. The engine maps each to its `CoreError` or store code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `HumanOnly` or `ActorNotAllowed` (D7).
    Rule(RuleError),
    /// Bad body field (400).
    BadRequest(&'static str),
    /// `save-charter.base` is not the current rev: `stale-charter` (D4). `(version, rev)` of the current charter.
    StaleCharter {
        current: Option<(u32, ProjectEventId)>,
    },
    /// Unknown, retired or removed `ruling` / `context` (DV5).
    NoEntry(&'static str),
    /// `NOTES_MAX` active notes: a new note must replace one (it_3402bde059 D3).
    NotesFull,
    /// Bad body field with its reason (400): the reason names the field and its limit.
    BadValue {
        field: &'static str,
        reason: &'static str,
    },
}

/// Refusals of a note's fields, each naming the field and its limit (`check_note_*`).
const NOTE_TITLE_LIMIT: Refusal = Refusal::BadValue {
    field: "title",
    reason: "title: one line of at most 120 bytes",
};
const NOTE_TEXT_LIMIT: Refusal = Refusal::BadValue {
    field: "text",
    reason: "text: 1 to 2048 bytes, not blank",
};
const NOTE_MACHINE_LIMIT: Refusal = Refusal::BadValue {
    field: "machine",
    reason: "machine: one line of at most 64 bytes",
};

/// Role check of `cmd` by `actor` alone (D7): the engine runs it before any write, repair
/// and idempotent retry included.
pub fn authorize(cmd: &ProjectCommand, actor: &Actor) -> Result<(), Refusal> {
    use ProjectCommand as C;
    let roles = creation_roles(actor);
    let (human_only, action) = match cmd {
        C::SaveCharter { .. } => (true, Action::EditCharter),
        C::RetireRuling { .. } => (true, Action::RetireRuling),
        C::AddRuling { .. } => (false, Action::AddRuling),
        C::AddContext { .. } | C::RemoveContext { .. } => (false, Action::EditContext),
        C::AddNote { .. } => (false, Action::EditContext),
        C::SetRoleAgent { .. } => (false, Action::SetRoleAgent),
    };
    if human_only && !roles.contains(Role::H) {
        return Err(Refusal::Rule(RuleError::HumanOnly { action }));
    }
    if !roles.contains(Role::FM) {
        return Err(Refusal::Rule(RuleError::ActorNotAllowed {
            role: primary(roles),
            action,
        }));
    }
    // The foreman sets a role's agent only on the human's word (it_59e90fcbf6).
    if matches!(cmd, C::SetRoleAgent { quote: None, .. }) && !roles.contains(Role::H) {
        return Err(Refusal::Rule(RuleError::HumanWordRequired));
    }
    Ok(())
}

/// Checks `cmd` by `actor` on `channel` against `fold`: role, then shape, then state (D7).
/// Returns the op to store; the engine adds id, key, time, actor and project.
pub fn check(
    fold: &Fold<'_>,
    cmd: &ProjectCommand,
    actor: &Actor,
    channel: Channel,
    now: Millis,
) -> Result<ProjectOp, Refusal> {
    use ProjectCommand as C;
    authorize(cmd, actor)?;
    match cmd {
        C::SaveCharter {
            base,
            text,
            resolves,
        } => {
            check_body(text).map_err(|_| Refusal::BadRequest("text"))?;
            let current = fold.charter.and_then(|e| Some((charter_v(e)?, e.id)));
            if *base != current.map(|(_, id)| id) {
                return Err(Refusal::StaleCharter { current });
            }
            let resolves = resolves.clone().unwrap_or_default();
            if !resolves
                .iter()
                .all(|r| fold.conflicts.iter().any(|c| c.id == *r))
            {
                return Err(Refusal::BadRequest("resolves"));
            }
            Ok(ProjectOp::Charter {
                v: current.map_or(1, |(v, _)| v.saturating_add(1)),
                base: *base,
                resolves,
                text: text.clone(),
            })
        }
        C::AddRuling {
            quote,
            given,
            source,
            item,
        } => {
            check_quote(quote).map_err(|_| Refusal::BadRequest("quote"))?;
            let item = item
                .as_deref()
                .map(ItemId::parse)
                .transpose()
                .map_err(|_| Refusal::BadRequest("item"))?;
            let source = match (channel, source) {
                (Channel::Ui, None) => RulingSource::Ui,
                (Channel::Ui, Some(_)) => return Err(Refusal::BadRequest("source")),
                (_, Some(s @ (RulingSource::Thread | RulingSource::Verbal))) => *s,
                (_, Some(RulingSource::Ui | RulingSource::Migrated)) => {
                    return Err(Refusal::BadRequest("source"));
                }
                (_, None) if item.is_some() => RulingSource::Thread,
                (_, None) => RulingSource::Verbal,
            };
            Ok(ProjectOp::Ruling {
                quote: quote.clone(),
                given: given.unwrap_or(now),
                source,
                item,
            })
        }
        C::RetireRuling { id } => {
            if !fold
                .rulings
                .iter()
                .any(|r| r.ev.id == *id && r.retired.is_none())
            {
                return Err(Refusal::NoEntry("ruling"));
            }
            Ok(ProjectOp::Retire { ruling: *id })
        }
        C::AddContext { path, link, why } => {
            let target = match (path, link) {
                (Some(p), None) if check_context_path(p).is_ok() => ContextTarget::Path(p.clone()),
                (Some(_), None) => return Err(Refusal::BadRequest("path")),
                (None, Some(l)) if check_context_link(l).is_ok() => ContextTarget::Link(l.clone()),
                (None, Some(_)) => return Err(Refusal::BadRequest("link")),
                (None, None) | (Some(_), Some(_)) => return Err(Refusal::BadRequest("target")),
            };
            if check_context_why(why).is_err() {
                return Err(Refusal::BadRequest("why"));
            }
            Ok(ProjectOp::Context {
                target,
                why: why.clone(),
            })
        }
        C::RemoveContext { id } => {
            if !fold
                .context
                .iter()
                .any(|c| c.ev.id == *id && c.removed.is_none())
            {
                return Err(Refusal::NoEntry("context"));
            }
            Ok(ProjectOp::Remove { context: *id })
        }
        C::AddNote {
            title,
            text,
            machine,
            replaces,
        } => {
            check_note_title(title).map_err(|_| NOTE_TITLE_LIMIT)?;
            check_note_text(text).map_err(|_| NOTE_TEXT_LIMIT)?;
            if machine
                .as_deref()
                .is_some_and(|m| check_note_machine(m).is_err())
            {
                return Err(NOTE_MACHINE_LIMIT);
            }
            let notes: Vec<ProjectEventId> = fold
                .active_context()
                .filter(|e| is_note(e))
                .map(|e| e.id)
                .collect();
            if replaces.is_some_and(|r| !notes.contains(&r)) {
                return Err(Refusal::NoEntry("note"));
            }
            // A change keeps the count; a new note past the cap is refused.
            if replaces.is_none() && notes.len() >= NOTES_MAX {
                return Err(Refusal::NotesFull);
            }
            Ok(ProjectOp::Context {
                target: ContextTarget::Note {
                    text: text.clone(),
                    machine: machine.clone(),
                    replaces: *replaces,
                },
                why: title.clone(),
            })
        }
        C::SetRoleAgent { role, entry, quote } => {
            if let Some(q) = quote {
                check_quote(q).map_err(|_| Refusal::BadRequest("quote"))?;
            }
            Ok(ProjectOp::RoleAgent {
                role: *role,
                entry: *entry,
                quote: quote.clone(),
            })
        }
    }
}
