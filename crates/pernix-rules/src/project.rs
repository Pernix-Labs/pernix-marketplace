//! Project store fold and write checks (project-store D3, D4, D7). Pure.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use pernix_model::expert::{check_description, check_persona};
use pernix_model::text::{TextError, check_reason};
use pernix_model::text::{
    check_body, check_context_link, check_context_path, check_context_why, check_note_machine,
    check_note_text, check_note_title, check_quote,
};
use pernix_model::wire::ProjectCommand;
use pernix_model::{
    Action, Actor, AgentRole, Channel, ContextTarget, EXPERT_AGENTS, ExpertDef, ExpertMark,
    ExpertName, IdemKey, ItemId, MachineName, Millis, NOTES_MAX, ProjectEvent, ProjectEventId,
    ProjectKey, ProjectOp, Role, RoleAgent, RuleError, RulingSource, mark_of, own_model,
};

use crate::matrix::wide_without_row;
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

/// Where one project has an expert (expert-projects D2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Here, in the project's repos.
    Git,
    /// Here, on this computer only.
    Local,
    /// Git was switched off. `computers` have a copy of their own, newest first; this computer
    /// can be one of them.
    Off {
        computers: Vec<MachineName>,
    },
    Removed,
}

/// One expert in one project. Lines are ordered by `(at, id, k)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpertState<'a> {
    /// First add line; first place line when its add line is in no store here.
    pub added: &'a ProjectEvent,
    /// Newest line of any kind.
    pub last: &'a ProjectEvent,
    /// Newest text among the lines of `place`, of both stores when it is not live. `last` when no
    /// line has text.
    pub def_ev: &'a ProjectEvent,
    pub place: Place,
    text_in_repo: bool,
}

impl<'a> ExpertState<'a> {
    pub fn id(&self) -> ProjectEventId {
        expert_id(self.added).unwrap_or(self.added.id)
    }

    /// The definition of `def_ev`.
    pub fn def(&self) -> Option<&'a ExpertDef> {
        expert_def(self.def_ev)
    }

    pub fn live(&self) -> bool {
        matches!(self.place, Place::Git | Place::Local)
    }

    /// The edit whose text `def_ev` has.
    pub fn rev(&self) -> ProjectEventId {
        text_version(self.def_ev).1
    }

    /// Author and time of the text.
    pub fn changed(&self) -> (Actor, Millis) {
        match mark_of(self.def_ev) {
            Some(ExpertMark::On { at, by, .. }) => (by, at),
            _ => (self.def_ev.by, self.def_ev.at),
        }
    }

    /// Any line in the project's repos has text of this expert, also after git off or a removal.
    pub fn text_in_repo(&self) -> bool {
        self.text_in_repo
    }
}

/// Why a name finds no single live expert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpertMiss {
    Missing,
    /// Two live experts share the name (two machines added it at once).
    Ambiguous,
}

/// The definition an expert event carries.
pub fn expert_def(e: &ProjectEvent) -> Option<&ExpertDef> {
    match &e.op {
        ProjectOp::Expert { def, .. } => def.as_ref(),
        _ => None,
    }
}

/// The expert an expert line is about.
pub fn expert_id(e: &ProjectEvent) -> Option<ProjectEventId> {
    match e.op {
        ProjectOp::Expert { expert, .. } => Some(expert.unwrap_or(e.id)),
        _ => None,
    }
}

/// `(at, id)` of the edit whose text `e` has: a marked line repeats the text of another one.
pub fn text_version(e: &ProjectEvent) -> (Millis, ProjectEventId) {
    match mark_of(e) {
        Some(ExpertMark::On { rev, at, .. }) => (at, rev),
        _ => (e.at, e.id),
    }
}

/// Order of expert lines. `k` parts two add lines of one expert (expert-projects L2).
pub fn line_order(e: &ProjectEvent) -> (Millis, ProjectEventId, &str) {
    (e.at, e.id, e.k.as_str())
}

/// Lines are the same when this is the same. Two computers can add one expert to a project
/// without knowing of each other: two add lines with one id (expert-projects L2).
fn identity(e: &ProjectEvent) -> (ProjectEventId, Option<(IdemKey, Millis)>) {
    let add = matches!(e.op, ProjectOp::Expert { expert: None, .. });
    (e.id, add.then_some((e.k, e.at)))
}

/// What an expert line says about the place; None for a plain edit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Here,
    Off(MachineName),
    Removed,
}

fn choice(e: &ProjectEvent) -> Option<Choice> {
    let ProjectOp::Expert { expert, def, .. } = &e.op else {
        return None;
    };
    match (mark_of(e), def) {
        (Some(ExpertMark::Off { machine }), _) => Some(Choice::Off(machine)),
        (Some(ExpertMark::On { .. }), _) => Some(Choice::Here),
        (None, Some(_)) => expert.is_none().then_some(Choice::Here),
        (None, None) => Some(Choice::Removed),
    }
}

/// Place and text of one expert from its lines, each list in `line_order`. None when no line
/// chooses a place: the expert is not in this project.
fn expert_state<'a>(
    repo: &[&'a ProjectEvent],
    local: &[&'a ProjectEvent],
) -> Option<ExpertState<'a>> {
    let choices = |lines: &[&'a ProjectEvent]| -> Vec<(&'a ProjectEvent, Choice)> {
        lines
            .iter()
            .filter_map(|&e| Some((e, choice(e)?)))
            .collect()
    };
    let (in_repo, here) = (choices(repo), choices(local));
    // An `off` line ends only the copy in git, so it never competes with a local copy.
    let firm = in_repo
        .iter()
        .rev()
        .find(|(_, c)| !matches!(c, Choice::Off(_)))
        .map(|(e, _)| line_order(e));
    let own = here.last().copied();
    let place = match (in_repo.last().copied(), own) {
        (Some((_, Choice::Here)), _) => Place::Git,
        (_, Some((l, Choice::Here))) if Some(line_order(l)) > firm => Place::Local,
        (Some((r, Choice::Off(_))), own)
            if !own.is_some_and(|(l, c)| c != Choice::Here && line_order(l) > line_order(r)) =>
        {
            let mut computers = Vec::new();
            for (e, c) in in_repo.iter().rev() {
                if let Choice::Off(m) = c
                    && Some(line_order(e)) > firm
                    && !computers.contains(m)
                {
                    computers.push(*m);
                }
            }
            Place::Off { computers }
        }
        (None, None) => return None,
        _ => Place::Removed,
    };
    let (from_repo, from_local) = match place {
        Place::Git => (repo, &[][..]),
        Place::Local => (&[][..], local),
        Place::Off { .. } | Place::Removed => (repo, local),
    };
    let every = || repo.iter().chain(local).copied();
    let last = every().max_by_key(|e| line_order(e))?;
    let added = every()
        .filter(|e| matches!(e.op, ProjectOp::Expert { expert: None, .. }))
        .min_by_key(|e| line_order(e))
        .or_else(|| {
            let places = in_repo.iter().chain(&here).map(|(e, _)| *e);
            places.min_by_key(|e| line_order(e))
        })?;
    Some(ExpertState {
        added,
        last,
        def_ev: newest_text(from_repo.iter().chain(from_local).copied()).unwrap_or(last),
        place,
        text_in_repo: repo.iter().any(|e| expert_def(e).is_some()),
    })
}

fn newest_text<'a>(lines: impl Iterator<Item = &'a ProjectEvent>) -> Option<&'a ProjectEvent> {
    lines
        .filter(|e| expert_def(e).is_some())
        .max_by_key(|e| (text_version(e), line_order(e)))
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
    /// Every event, repo and local, `(at, id)` newest first.
    pub history: Vec<&'a ProjectEvent>,
    /// Last role-agent change of each role, `AgentRole::ALL` order (it_59e90fcbf6).
    pub role_agents: [Option<&'a ProjectEvent>; 5],
    /// Every expert, removed too, add order `(at, id)` (experts D4).
    pub experts: Vec<ExpertState<'a>>,
    /// Every expert line of both stores. `history` has one line per identity, but a git off
    /// writes two with one id: `off` in the repo, the text in the local store.
    expert_lines: Vec<&'a ProjectEvent>,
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

    /// The definition of expert `id` that the edit `rev` made, from any line that has it.
    pub fn expert_rev(&self, id: ProjectEventId, rev: ProjectEventId) -> Option<&'a ExpertDef> {
        let lines = self.expert_lines.iter().copied();
        newest_text(lines.filter(|e| expert_id(e) == Some(id) && text_version(e).1 == rev))
            .and_then(expert_def)
    }

    /// Live experts, add order.
    pub fn live_experts(&self) -> impl Iterator<Item = &ExpertState<'a>> + '_ {
        self.experts.iter().filter(|x| x.live())
    }

    /// The one live expert named `name`, case-insensitive.
    pub fn expert(&self, name: &str) -> Result<&ExpertState<'a>, ExpertMiss> {
        let mut hits = self
            .live_experts()
            .filter(|x| x.def().is_some_and(|d| d.name.same(name)));
        match (hits.next(), hits.next()) {
            (Some(x), None) => Ok(x),
            (Some(_), Some(_)) => Err(ExpertMiss::Ambiguous),
            (None, _) => Err(ExpertMiss::Missing),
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

/// Folds the events of `key` in its repos, each line once (D3, D4), and the expert lines of
/// this computer's local store (expert-projects D2). Other local events are ignored.
pub fn fold<'a>(
    repo_events: impl Iterator<Item = &'a ProjectEvent>,
    local_events: impl Iterator<Item = &'a ProjectEvent>,
    key: &ProjectKey,
) -> Fold<'a> {
    let mut lines = HashMap::new();
    for e in repo_events.filter(|e| &e.project == key) {
        lines.entry(identity(e)).or_insert(e);
    }
    let mut own = HashMap::new();
    for e in local_events.filter(|e| &e.project == key && expert_id(e).is_some()) {
        own.entry(identity(e)).or_insert(e);
    }
    let mut f = Fold::default();
    let mut by_expert: HashMap<ProjectEventId, (Vec<&'a ProjectEvent>, Vec<&'a ProjectEvent>)> =
        HashMap::new();
    for &e in lines.values() {
        if let Some(x) = expert_id(e) {
            by_expert.entry(x).or_default().0.push(e);
        }
    }
    for &e in own.values() {
        if let Some(x) = expert_id(e) {
            by_expert.entry(x).or_default().1.push(e);
        }
    }
    for (repo, local) in by_expert.values_mut() {
        repo.sort_by_key(|e| line_order(e));
        local.sort_by_key(|e| line_order(e));
        f.experts.extend(expert_state(repo, local));
        f.expert_lines.extend(repo.iter().chain(&*local));
    }
    f.experts.sort_by_key(|x| line_order(x.added));
    f.expert_lines.sort_by_key(|e| line_order(e));
    for (i, e) in own {
        lines.entry(i).or_insert(e);
    }
    let mut all: Vec<&'a ProjectEvent> = lines.into_values().collect();
    all.sort_by_key(|e| line_order(e));
    // Bases of charters: their ids are unique.
    let by_id: HashMap<ProjectEventId, &'a ProjectEvent> = all.iter().map(|e| (e.id, *e)).collect();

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
            ProjectOp::Expert { .. } | ProjectOp::Ruling { .. } | ProjectOp::Charter { .. } => {}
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
    /// Bad body field with its plain-words reason (400): a note field and its limit, or an expert
    /// field (experts Appendix B).
    BadValue {
        field: &'static str,
        reason: &'static str,
    },
}

/// Experts Appendix B texts of refused expert writes; `RuleError::ExpertsWho` prints its own.
pub const NAME_TAKEN: &str = "Another expert already has this name.";
pub const DESCRIPTION_LONG: &str = "Keep it under 200 characters.";
pub const DESCRIPTION_LINE: &str = "Keep it on one line.";
pub const PERSONA_BIG: &str = "The instructions are over 100 KB. Shorten them.";
/// expert-agents D2, the CLI's role text.
pub const EFFORT_WITHOUT_MODEL: &str = "opencode takes an effort only with a model";
pub const MODEL_SHAPE: &str = "Use up to 32 characters: a-z, 0-9, . and -.";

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
    // Experts are project context: human or foreman, `ExpertsWho` (experts D7).
    if matches!(
        cmd,
        C::AddExpert { .. } | C::EditExpert { .. } | C::RmExpert { .. }
    ) && !roles.contains(Role::FM)
    {
        return Err(Refusal::Rule(RuleError::ExpertsWho));
    }
    let (human_only, action) = match cmd {
        C::SaveCharter { .. } => (true, Action::EditCharter),
        C::RetireRuling { .. } => (true, Action::RetireRuling),
        C::AddRuling { .. } => (false, Action::AddRuling),
        C::AddContext { .. } | C::RemoveContext { .. } => (false, Action::EditContext),
        C::AddNote { .. } => (false, Action::EditContext),
        C::SetRoleAgent { .. } => (false, Action::SetRoleAgent),
        C::AddExpert { .. } | C::EditExpert { .. } | C::RmExpert { .. } => {
            (false, Action::EditContext)
        }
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
        C::AddExpert {
            name,
            description,
            instructions,
            agent,
            reason,
            ..
        } => {
            let def = expert_shape(
                name,
                description,
                instructions,
                agent.unwrap_or_else(RoleAgent::builtin),
                reason.as_deref(),
            )?;
            own_model_set(def.agent, None)?;
            name_free(fold, &def.name, None)?;
            Ok(ProjectOp::Expert {
                expert: None,
                def: Some(def),
                reason: None,
            })
        }
        C::EditExpert {
            expert,
            name,
            description,
            instructions,
            agent,
            reason,
        } => {
            let cur = live_expert(fold, *expert)?;
            let def = expert_shape(
                name.as_deref().unwrap_or(cur.name.as_str()),
                description.as_deref().unwrap_or(&cur.description),
                instructions.as_deref().unwrap_or(&cur.persona),
                agent.unwrap_or(cur.agent),
                reason.as_deref(),
            )?;
            own_model_set(def.agent, Some(cur.agent))?;
            name_free(fold, &def.name, Some(*expert))?;
            Ok(ProjectOp::Expert {
                expert: Some(*expert),
                def: Some(def),
                reason: None,
            })
        }
        C::RmExpert { expert, reason } => {
            live_expert(fold, *expert)?;
            if reason.as_deref().is_some_and(|r| check_reason(r).is_err()) {
                return Err(Refusal::BadRequest("reason"));
            }
            Ok(ProjectOp::Expert {
                expert: Some(*expert),
                def: None,
                reason: reason.clone(),
            })
        }
    }
}

/// The definition of live expert `id`, else `NoEntry("expert")`.
fn live_expert<'a>(fold: &Fold<'a>, id: ProjectEventId) -> Result<&'a ExpertDef, Refusal> {
    fold.experts
        .iter()
        .find(|x| x.id() == id && x.live())
        .and_then(ExpertState::def)
        .ok_or(Refusal::NoEntry("expert"))
}

/// Own-model check of an expert's agent when it is set or changed (custom-models D14). A stored
/// entry left as it is passes (K1).
pub fn own_model_set(agent: RoleAgent, stored: Option<RoleAgent>) -> Result<(), Refusal> {
    if stored == Some(agent) {
        return Ok(());
    }
    if wide_without_row(
        agent.agent.as_str(),
        agent.model.as_ref().map(|m| m.as_str()),
    ) {
        return Err(Refusal::BadValue {
            field: "model",
            reason: MODEL_SHAPE,
        });
    }
    own_model::check(agent.agent.as_str(), agent.model.as_ref(), agent.effort)
        .map_err(|r| Refusal::Rule(RuleError::OwnModel(r)))
}

/// Field checks of an expert definition (experts D6, D12, R1.3).
pub fn expert_shape(
    name: &str,
    description: &str,
    persona: &str,
    agent: RoleAgent,
    reason: Option<&str>,
) -> Result<ExpertDef, Refusal> {
    let name = ExpertName::parse(name).map_err(|_| Refusal::BadRequest("name"))?;
    match check_description(description) {
        Ok(_) => {}
        Err(_) if description.trim().is_empty() => return Err(Refusal::BadRequest("description")),
        Err(TextError::TooLong { .. }) => {
            return Err(Refusal::BadValue {
                field: "description",
                reason: DESCRIPTION_LONG,
            });
        }
        Err(_) => {
            return Err(Refusal::BadValue {
                field: "description",
                reason: DESCRIPTION_LINE,
            });
        }
    }
    if check_persona(persona).is_err() {
        return Err(if persona.trim().is_empty() {
            Refusal::BadRequest("instructions")
        } else {
            Refusal::BadValue {
                field: "instructions",
                reason: PERSONA_BIG,
            }
        });
    }
    if !EXPERT_AGENTS.contains(&agent.agent.as_str()) {
        return Err(Refusal::BadRequest("agent"));
    }
    if pernix_model::expert::effort_without_model(
        agent.agent.as_str(),
        agent.model.is_some(),
        agent.effort.is_some(),
    ) {
        return Err(Refusal::BadValue {
            field: "effort",
            reason: EFFORT_WITHOUT_MODEL,
        });
    }
    if reason.is_some_and(|r| check_reason(r).is_err()) {
        return Err(Refusal::BadRequest("reason"));
    }
    Ok(ExpertDef {
        name,
        description: description.into(),
        persona: persona.into(),
        agent,
        reason: reason.map(Into::into),
    })
}

/// `name` is free among live experts, `own` aside (case-insensitive, R1.4).
pub fn name_free(
    fold: &Fold<'_>,
    name: &ExpertName,
    own: Option<ProjectEventId>,
) -> Result<(), Refusal> {
    let taken = fold
        .live_experts()
        .any(|x| Some(x.id()) != own && x.def().is_some_and(|d| d.name.same(name.as_str())));
    if taken {
        return Err(Refusal::BadValue {
            field: "name",
            reason: NAME_TAKEN,
        });
    }
    Ok(())
}
