//! Experts of an item (it_6ecb454421 D2-D5, D8, D11, D12): the view that UI, CLI and start
//! prompts read, and the writes of `POST /api/items/{id}/experts`. The view joins the item's
//! `experts.jsonl`, the project's experts and this computer's global ones (the shared lookup of
//! it_987ccdc321), its consultation lines and its title and description.
//! No answer carries an expert's instructions.

use pernix_model::text::MachineName;
use std::collections::HashMap;

use pernix_model::{
    Actor, AgentRole, AssignedExpert, Assignee, Channel, ConsultId, ConsultLine, DocGate,
    ExpertAsked, ExpertAssignLine, ExpertAssignPost, ExpertChoice, ExpertRef, ExpertRowState,
    Handle, IdemKey, Item, ItemExperts, ItemId, ItemPart, Millis, MissingExperts, ProjectEvent,
    ProjectEventId, ProjectOp, RuleError, TurnOutcome,
};
use pernix_rules::expert::{self, Found, row_state};
use pernix_rules::expert_assign::{Candidate, Row, check, fold, missing, parts_of, suggest};
use pernix_rules::project::{ExpertState, Fold, Place};

use crate::core::{Core, CoreError, Slot, open_repo_mut, save_error};
use crate::project::{SlotProject, global_fold};
use crate::prompt::expert_lines;

/// The experts an item may be given (R1.11): live project experts, then live global experts
/// here, each name once, as the shared lookup lists them. An expert elsewhere is not one.
fn assignable<'a>(project: &Fold<'a>, global: &Fold<'a>) -> Vec<ExpertState<'a>> {
    expert::all(project, global, &[], &[], None)
        .into_iter()
        .filter_map(|f| match f {
            Found::Project(x) | Found::Global(x) => Some(x),
            Found::Elsewhere(_) => None,
        })
        .collect()
}

/// The live expert of `id`, project or global here.
fn live_def<'a>(
    project: &Fold<'a>,
    global: &Fold<'a>,
    id: ProjectEventId,
) -> Option<&'a pernix_model::ExpertDef> {
    project
        .experts
        .iter()
        .chain(&global.experts)
        .find(|x| x.id() == id && x.live())
        .and_then(ExpertState::def)
}

/// Global id -> project id: an assigned global expert, here or only on another computer, whose
/// name one live project expert holds (foreman ruling msg_fd33553624ce, F3-F5). The name decides,
/// as `pernix expert ask "<name>"` finds the project expert first. A global row removed from this
/// computer keeps its id (D3).
type StandIn = Vec<(ProjectEventId, ProjectEventId)>;

/// `ids`: each id with the name its line stored.
fn stand_ins<'n>(
    ids: impl Iterator<Item = (ProjectEventId, &'n str)>,
    project: &Fold<'_>,
    global: &Fold<'_>,
    here: Option<&MachineName>,
) -> StandIn {
    let mut out = StandIn::new();
    for (id, stored) in ids {
        let (state, _) = row_state(&project.experts, &global.experts, id, here, None);
        if !matches!(state, ExpertRowState::Here | ExpertRowState::OnlyOn)
            || project.experts.iter().any(|x| x.id() == id)
            || out.iter().any(|(g, _)| *g == id)
        {
            continue;
        }
        let name = live_def(project, global, id).map_or(stored, |d| d.name.as_str());
        if let Ok(p) = project.expert(name) {
            out.push((id, p.id()));
        }
    }
    out
}

fn row_ids(rows: &[Row]) -> impl Iterator<Item = (ProjectEventId, &str)> {
    rows.iter().map(|r| (r.expert, &*r.name))
}

/// Every id a line names, with its stored name: a retry is checked against ids that are no
/// longer rows.
fn line_ids(lines: &[ExpertAssignLine]) -> impl Iterator<Item = (ProjectEventId, &str)> {
    lines.iter().flat_map(|l| match l {
        ExpertAssignLine::Assigned { expert, name, .. }
        | ExpertAssignLine::Unassigned { expert, name, .. } => vec![(*expert, &**name)],
        ExpertAssignLine::ApprovedWithout { .. } => Vec::new(),
        ExpertAssignLine::Changed {
            from,
            from_name,
            expert,
            name,
            ..
        } => vec![(*from, &**from_name), (*expert, &**name)],
    })
}

fn mapped(stand: &StandIn, id: ProjectEventId) -> ProjectEventId {
    stand.iter().find(|(g, _)| *g == id).map_or(id, |&(_, p)| p)
}

/// The rows as the view shows them: a stood-in global row takes the project expert's id, and two
/// rows that meet keep the one a later line set (fold order).
fn shown(rows: &[Row], stand: &StandIn) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for r in rows {
        let r = Row {
            expert: mapped(stand, r.expert),
            ..r.clone()
        };
        match out.iter_mut().find(|o| o.expert == r.expert) {
            Some(o) => *o = r,
            None => out.push(r),
        }
    }
    out
}

/// The global expert a global line's `rev` names: its add event, or the expert an edit changed.
/// None when this computer doesn't know the rev.
fn global_expert(global: &Fold<'_>, rev: ProjectEventId) -> Option<ProjectEventId> {
    match &global.history.iter().find(|e| e.id == rev)?.op {
        ProjectOp::Expert {
            expert: Some(x), ..
        } => Some(*x),
        _ => Some(rev),
    }
}

/// The part a role's start lines name (design "Texts"): the coordinator has none, only the
/// whole-item lines.
pub fn role_part(role: AgentRole) -> Option<ItemPart> {
    match role {
        AgentRole::Product => Some(ItemPart::Requirements),
        AgentRole::Architect => Some(ItemPart::Design),
        AgentRole::Qa => Some(ItemPart::TestCases),
        AgentRole::Teamlead => Some(ItemPart::Tasks),
        AgentRole::Coordinator => None,
    }
}

/// The turn a `started` line opened when it asked `row`'s expert: the one match `asked` and
/// `answered` share (required-consult D4).
fn turn_of<'l>(
    l: &'l ConsultLine,
    global: &Fold<'_>,
    row: &Row,
) -> Option<(ConsultId, u32, Millis, &'l Actor)> {
    let ConsultLine::Started {
        id,
        turn,
        at,
        by,
        expert: e,
        rev,
        name,
        machine,
        ..
    } = l
    else {
        return None;
    };
    let hit = match e {
        ExpertRef::Project(e) => *e == row.expert,
        // A rev unknown here: the line's name and computer decide (F12).
        ExpertRef::Global => match rev.and_then(|r| global_expert(global, r)) {
            Some(g) => g == row.expert,
            None => {
                row.computer.as_ref() == Some(machine) && pernix_model::same_name(name, &row.name)
            }
        },
    };
    hit.then_some((*id, *turn, *at, by))
}

/// How often `expert` was asked on this item, and by whom last (R3.3). A turn two computers both
/// wrote counts once. `coordinator`: the assignee's handle, the only asker whose role the board
/// knows.
fn asked(
    lines: &[ConsultLine],
    global: &Fold<'_>,
    row: &Row,
    coordinator: Option<&Handle>,
) -> ExpertAsked {
    let mut turns: Vec<(ConsultId, u32)> = Vec::new();
    let mut a = ExpertAsked {
        count: 0,
        last_by: None,
        last_role: None,
        last_at: None,
    };
    for (id, turn, at, by) in lines.iter().filter_map(|l| turn_of(l, global, row)) {
        if turns.contains(&(id, turn)) {
            continue;
        }
        turns.push((id, turn));
        a.count = a.count.saturating_add(1);
        if a.last_at.is_none_or(|t| t <= at) {
            a.last_at = Some(at);
            a.last_by = Some(*by);
            a.last_role = matches!(by, Actor::Agent(x) if Some(&x.handle) == coordinator)
                .then_some(AgentRole::Coordinator);
        }
    }
    a
}

/// Whether a turn to `row`'s expert ended `answered`: any part, any asker (required-consult Q1).
fn answered(lines: &[ConsultLine], global: &Fold<'_>, row: &Row) -> bool {
    lines
        .iter()
        .filter_map(|l| turn_of(l, global, row))
        .any(|(id, turn, ..)| {
            lines.iter().any(|e| {
                matches!(e, ConsultLine::Ended { id: i, turn: t, outcome: TurnOutcome::Answered { .. }, .. }
                    if *i == id && *t == turn)
            })
        })
}

/// The item view (design "Data and wire changes"). A live expert shows its current name and
/// "Ask it about" (R2.1), a removed one its stored name. A Done or Abandoned item suggests
/// nothing (R1.8).
pub fn view(
    item: &Item,
    lines: &[ExpertAssignLine],
    consults: &[ConsultLine],
    project: &Fold<'_>,
    global: &Fold<'_>,
    here: Option<MachineName>,
) -> ItemExperts {
    let raw = fold(lines);
    let rows = shown(
        &raw,
        &stand_ins(row_ids(&raw), project, global, here.as_ref()),
    );
    let coordinator = match item.assignee {
        Assignee::Agent(i) => item.actors.get(usize::from(i)).map(|a| &a.handle),
        _ => None,
    };
    let pool = assignable(project, global);
    let live = || pool.iter().filter_map(|x| Some((x.id(), x.def()?)));
    let assigned = rows
        .iter()
        .map(|r| {
            let (state, computer) = row_state(
                &project.experts,
                &global.experts,
                r.expert,
                here.as_ref(),
                r.computer.as_ref(),
            );
            let def = live_def(project, global, r.expert);
            AssignedExpert {
                expert: r.expert,
                name: def.map_or_else(|| r.name.clone(), |d| d.name.as_str().into()),
                description: def.map_or_else(Box::default, |d| d.description.clone()),
                agent: def.map_or_else(|| r.agent.clone(), |d| d.agent.agent.as_str().into()),
                model: def.map_or(r.model, |d| d.agent.model),
                part: r.part,
                by: r.by,
                at: r.at,
                state,
                computer: computer.map(|c| c.as_str().into()),
                asked: asked(consults, global, r, coordinator),
                required: r.required,
                answered: answered(consults, global, r),
            }
        })
        .collect();
    let ids: Vec<ProjectEventId> = rows.iter().map(|r| r.expert).collect();
    let suggested = if item.status.is_terminal() {
        Vec::new()
    } else {
        let cands: Vec<Candidate<'_>> = live()
            .map(|(id, d)| Candidate {
                expert: id,
                name: d.name.as_str(),
                about: &d.description,
                agent: d.agent.agent.as_str(),
            })
            .collect();
        suggest(&item.title, &item.description, &cands, &ids)
    };
    let choices = live()
        .filter(|(id, _)| !ids.contains(id))
        .map(|(id, d)| ExpertChoice {
            expert: id,
            name: d.name.as_str().into(),
            agent: d.agent.agent.as_str().into(),
            model: d.agent.model,
        })
        .collect();
    ItemExperts {
        assigned,
        suggested,
        choices,
        parts: parts_of(item),
    }
}

/// Whether `line` is what `post` asks: the same key with the same body (D2).
fn same(line: &ExpertAssignLine, post: &ExpertAssignPost, stand: &StandIn) -> bool {
    let m = |id: &ProjectEventId| mapped(stand, *id);
    match (line, post) {
        (
            ExpertAssignLine::Assigned {
                expert,
                part,
                required,
                ..
            },
            ExpertAssignPost::Assign {
                expert: e,
                part: p,
                required: r,
            },
        ) => m(expert) == *e && part == p && required == r,
        (
            ExpertAssignLine::Changed {
                from,
                expert,
                part,
                required,
                ..
            },
            ExpertAssignPost::Change {
                from: f,
                to,
                part: p,
                required: r,
            },
        ) => m(from) == *f && m(expert) == *to && part == p && r.is_none_or(|r| r == *required),
        (ExpertAssignLine::Unassigned { expert, .. }, ExpertAssignPost::Unassign { expert: e }) => {
            m(expert) == *e
        }
        _ => false,
    }
}

fn key_of(line: &ExpertAssignLine) -> (&IdemKey, pernix_model::Millis) {
    match line {
        ExpertAssignLine::Assigned { key, at, .. }
        | ExpertAssignLine::Changed { key, at, .. }
        | ExpertAssignLine::Unassigned { key, at, .. }
        | ExpertAssignLine::ApprovedWithout { key, at, .. } => (key, *at),
    }
}

/// The line a checked post writes: names and agent unit of the live expert, or as the row stored
/// them (D4). `was_required`: the mark of the shown row a Change starts from.
#[allow(clippy::too_many_arguments)]
fn line_of(
    post: &ExpertAssignPost,
    was_required: bool,
    rows: &[Row],
    project: &Fold<'_>,
    global: &Fold<'_>,
    here: Option<MachineName>,
    key: IdemKey,
    at: pernix_model::Millis,
    by: Actor,
    channel: Channel,
) -> Result<ExpertAssignLine, CoreError> {
    let row = |id: ProjectEventId| rows.iter().find(|r| r.expert == id);
    // Name, agent and computer of the expert a line names: the live one here, else (a Change of
    // an `only-on` row to itself) as its row stored them (D4).
    let unit = |id: ProjectEventId| {
        if let Some(d) = live_def(project, global, id) {
            // A local expert, or a global one that is not in git, names this computer (R2.6, D8).
            // An expert in git names none, also while a global copy is still live.
            let computer = match project.experts.iter().find(|x| x.id() == id && x.live()) {
                Some(x) => matches!(x.place, Place::Local).then_some(here).flatten(),
                None => global
                    .experts
                    .iter()
                    .any(|x| x.id() == id && x.live())
                    .then_some(here)
                    .flatten(),
            };
            return Ok((
                Box::<str>::from(d.name.as_str()),
                d.agent.agent,
                d.agent.model,
                computer,
            ));
        }
        row(id)
            .filter(|r| {
                row_state(
                    &project.experts,
                    &global.experts,
                    id,
                    here.as_ref(),
                    r.computer.as_ref(),
                )
                .0 == ExpertRowState::OnlyOn
            })
            .and_then(|r| {
                let agent = pernix_model::text::parse_agent_name(&r.agent).ok()?;
                Some((r.name.clone(), agent, r.model, r.computer))
            })
            .ok_or(CoreError::Rule(RuleError::ExpertRemoved))
    };
    let stored = |id: ProjectEventId| row(id).map_or_else(Box::default, |r| r.name.clone());
    Ok(match *post {
        ExpertAssignPost::Assign {
            expert,
            part,
            required,
        } => {
            let (name, agent, model, computer) = unit(expert)?;
            ExpertAssignLine::Assigned {
                key,
                at,
                by,
                channel,
                expert,
                name,
                agent,
                model,
                part,
                computer,
                required,
            }
        }
        ExpertAssignPost::Change {
            from,
            to,
            part,
            required,
        } => {
            let (name, agent, model, computer) = unit(to)?;
            // Absent `required` keeps the mark the shown row had (R1.2).
            ExpertAssignLine::Changed {
                key,
                at,
                by,
                channel,
                from,
                from_name: stored(from),
                expert: to,
                name,
                agent,
                model,
                part,
                computer,
                required: required.unwrap_or(was_required),
                was_required,
            }
        }
        ExpertAssignPost::Unassign { expert } => ExpertAssignLine::Unassigned {
            key,
            at,
            by,
            channel,
            expert,
            name: stored(expert),
        },
    })
}

/// `Core::expert_lines` on borrowed parts, for callers that hold other parts of the core.
pub(crate) fn cached_lines(
    cache: &mut HashMap<ItemId, Vec<ExpertAssignLine>>,
    slot: &mut Slot,
    id: ItemId,
) -> Vec<ExpertAssignLine> {
    if let Some(l) = cache.get(&id) {
        return l.clone();
    }
    let Some(repo) = slot.repo.as_mut() else {
        return Vec::new();
    };
    // An unreadable file shows no rows and is read again next time; the route reports the error.
    let Ok(lines) = repo.expert_assigns(id) else {
        return Vec::new();
    };
    cache.insert(id, lines.clone());
    lines
}

/// Missing experts of `item` (required-consult D4), computed on read. Costs nothing more unless
/// a doc waits and a required row applies to it; only then are consultations read. Unreadable
/// `experts.jsonl` or `consultations.jsonl`: none (design "Error handling").
pub(crate) fn missing_in(
    cache: &mut HashMap<ItemId, Vec<ExpertAssignLine>>,
    slot: &mut Slot,
    projects: &[SlotProject],
    local: &[ProjectEvent],
    global: &[ProjectEvent],
    item: &Item,
) -> Vec<MissingExperts> {
    let waits = item
        .docs
        .as_deref()
        .is_some_and(|d| d.iter().any(|s| s.gate == DocGate::PendingReview));
    if !waits {
        return Vec::new();
    }
    let lines = cached_lines(cache, slot, item.id);
    if lines.is_empty() {
        return Vec::new();
    }
    let f = pernix_rules::project::fold(
        projects.iter().flat_map(|p| &p.events),
        local.iter(),
        &item.project,
    );
    let g = global_fold(global);
    let here = slot.machine();
    // Without consultations every required row reads as not answered: none here, none at all.
    if missing(item, &view(item, &lines, &[], &f, &g, here).assigned).is_empty() {
        return Vec::new();
    }
    let Some(Ok(consults)) = slot.repo.as_mut().map(|r| r.consults(item.id)) else {
        return Vec::new();
    };
    missing(item, &view(item, &lines, &consults, &f, &g, here).assigned)
}

impl Core {
    /// Assignment lines of `id` as the last read or write left them; read from disk on the first
    /// use. A warm item read adds no allocation for an item without assignments (task 2 step 4).
    pub(crate) fn expert_lines(&mut self, slot: usize, id: ItemId) -> Vec<ExpertAssignLine> {
        cached_lines(&mut self.expert_lines, &mut self.repos[slot], id)
    }

    /// Docs of `item` that wait for a required expert without an answer (required-consult D4).
    pub(crate) fn missing_experts(&mut self, slot: usize, item: &Item) -> Vec<MissingExperts> {
        missing_in(
            &mut self.expert_lines,
            &mut self.repos[slot],
            &self.projects,
            &self.settings.local_experts,
            &self.settings.experts,
            item,
        )
    }

    /// Reads `id`'s lines from disk again and keeps them; true when they changed. A merge calls
    /// it for each item it changed (task 2 step 3).
    pub(crate) fn expert_lines_fresh(&mut self, slot: usize, id: ItemId) -> bool {
        let Some(repo) = self.repos[slot].repo.as_mut() else {
            return false;
        };
        // An unreadable file keeps the cached lines and reports no change, as `expert_lines` does.
        let Ok(lines) = repo.expert_assigns(id) else {
            return false;
        };
        let before = self.expert_lines.get(&id).map_or(0, Vec::len);
        let changed = lines.len() != before;
        self.expert_lines.insert(id, lines);
        changed
    }

    /// The item, its lines from disk and its consultation lines.
    fn experts_of(
        &mut self,
        id: ItemId,
    ) -> Result<(usize, Item, Vec<ExpertAssignLine>, Vec<ConsultLine>), CoreError> {
        let (slot, item, consults) = self.consult_lines(id)?;
        let repo = open_repo_mut(&mut self.repos[slot])?;
        let lines = repo.expert_assigns(id).map_err(CoreError::Store)?;
        self.expert_lines.insert(id, lines.clone());
        Ok((slot, item, lines, consults))
    }

    fn experts_view(
        &self,
        slot: usize,
        item: &Item,
        lines: &[ExpertAssignLine],
        consults: &[ConsultLine],
    ) -> ItemExperts {
        let events = self.projects.iter().flat_map(|p| &p.events);
        let f =
            pernix_rules::project::fold(events, self.settings.local_experts.iter(), &item.project);
        let global = global_fold(&self.settings.experts);
        view(
            item,
            lines,
            consults,
            &f,
            &global,
            self.repos[slot].machine(),
        )
    }

    /// `GET /api/items/{id}/experts`.
    pub fn item_experts(&mut self, id: ItemId) -> Result<ItemExperts, CoreError> {
        let (slot, item, lines, consults) = self.experts_of(id)?;
        Ok(self.experts_view(slot, &item, &lines, &consults))
    }

    /// Start lines of `id` (R5.1, R5.2): the `here` experts of the whole item and of `part`. An
    /// unreadable `experts.jsonl` gives no lines and `true`, so the start goes on (design "Error
    /// handling"). Consultation lines are not read: start lines never show asked counts.
    pub fn start_lines(
        &mut self,
        id: ItemId,
        part: Option<ItemPart>,
    ) -> Result<(Vec<Box<str>>, bool), CoreError> {
        let (slot, item) = self.load(id)?;
        let (lines, unread) = match open_repo_mut(&mut self.repos[slot])?.expert_assigns(id) {
            Ok(l) => (l, false),
            Err(_) => (Vec::new(), true),
        };
        let view = self.experts_view(slot, &item, &lines, &[]);
        Ok((expert_lines(id, &view.assigned, part), unread))
    }

    /// `POST /api/items/{id}/experts`: rights, item state and the write's own checks (D11,
    /// R1.6-R1.8), then one line, or one per id a stood-in row holds. A key already on file with the same body writes nothing and
    /// answers the view; with another body it is `idempotency-conflict`.
    pub fn item_experts_post(
        &mut self,
        id: ItemId,
        key: IdemKey,
        post: &ExpertAssignPost,
        actor: &Actor,
        channel: Channel,
    ) -> Result<ItemExperts, CoreError> {
        let (slot, item, mut lines, consults) = self.experts_of(id)?;
        let raw = fold(&lines);
        let events = self.projects.iter().flat_map(|p| &p.events);
        let f =
            pernix_rules::project::fold(events, self.settings.local_experts.iter(), &item.project);
        let global = global_fold(&self.settings.experts);
        let here = self.repos[slot].machine();
        let stand = stand_ins(row_ids(&raw), &f, &global, here.as_ref());
        let rows = shown(&raw, &stand);
        if let Some(l) = lines.iter().find(|l| *key_of(l).0 == key) {
            if !same(
                l,
                post,
                &stand_ins(line_ids(&lines), &f, &global, here.as_ref()),
            ) {
                return Err(CoreError::Rule(RuleError::IdempotencyConflict));
            }
            return Ok(self.experts_view(slot, &item, &lines, &consults));
        }
        // Assignable experts, plus assigned rows that still live here or only on another
        // computer: their Change keeps them (D5, F3).
        let mut live: Vec<(ProjectEventId, &str)> = assignable(&f, &global)
            .iter()
            .filter_map(|x| Some((x.id(), x.def()?.name.as_str())))
            .collect();
        live.extend(rows.iter().filter_map(|r| {
            match row_state(
                &f.experts,
                &global.experts,
                r.expert,
                here.as_ref(),
                r.computer.as_ref(),
            )
            .0
            {
                ExpertRowState::Here => {
                    Some((r.expert, live_def(&f, &global, r.expert)?.name.as_str()))
                }
                ExpertRowState::OnlyOn => Some((r.expert, &*r.name)),
                _ => None,
            }
        }));
        check(&item, &rows, &live, *actor, post).map_err(CoreError::Rule)?;
        // After every line of the item, so a computer whose clock is ahead can't fold it away (F11).
        let now = self.cfg.clock.now();
        let at = lines.iter().map(|l| key_of(l).1).max().map_or(now, |m| {
            now.max(pernix_model::Millis(m.0.saturating_add(1)))
        });
        // A stood-in row's other ids are unassigned too, so none comes back (msg_fd33553624ce).
        let srcs = |shown_id: ProjectEventId| -> Vec<ProjectEventId> {
            raw.iter()
                .map(|r| r.expert)
                .filter(|&e| mapped(&stand, e) == shown_id)
                .collect()
        };
        // Before the remap below: a stood-in row keeps the mark the view shows.
        let was_required = match *post {
            ExpertAssignPost::Change { from, .. } => {
                rows.iter().any(|r| r.expert == from && r.required)
            }
            _ => false,
        };
        let (first, rest) = match *post {
            ExpertAssignPost::Assign { .. } => (post.clone(), Vec::new()),
            ExpertAssignPost::Change {
                from,
                to,
                part,
                required,
            } => {
                let s = srcs(from);
                let from = if s.contains(&from) {
                    from
                } else {
                    s.first().copied().unwrap_or(from)
                };
                let rest = s.into_iter().filter(|&e| e != from && e != to).collect();
                (
                    ExpertAssignPost::Change {
                        from,
                        to,
                        part,
                        required,
                    },
                    rest,
                )
            }
            ExpertAssignPost::Unassign { expert } => {
                let mut s = srcs(expert);
                let first = if s.is_empty() { expert } else { s.remove(0) };
                (ExpertAssignPost::Unassign { expert: first }, s)
            }
        };
        let posts = std::iter::once(first).chain(
            rest.into_iter()
                .map(|expert| ExpertAssignPost::Unassign { expert }),
        );
        let mut new = Vec::new();
        for p in posts {
            new.push(line_of(
                &p,
                was_required,
                &raw,
                &f,
                &global,
                here,
                key,
                at,
                *actor,
                channel,
            )?);
        }
        let repo = open_repo_mut(&mut self.repos[slot])?;
        for line in new {
            repo.append_expert_assign(id, &line, now)
                .map_err(save_error)?;
            lines.push(line);
        }
        self.expert_lines.insert(id, lines.clone());
        self.log.item_experts(id, now);
        Ok(self.experts_view(slot, &item, &lines, &consults))
    }
}
