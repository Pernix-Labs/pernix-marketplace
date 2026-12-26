//! Experts of an item (it_6ecb454421 D2-D5, D8, D11, D12): the view that UI, CLI and start
//! prompts read, and the writes of `POST /api/items/{id}/experts`. The view joins the item's
//! `experts.jsonl`, the project's experts and this computer's global ones (the shared lookup of
//! it_987ccdc321), its consultation lines and its title and description.
//! No answer carries an expert's instructions.

use pernix_model::text::MachineName;
use pernix_model::{
    Actor, AgentRole, AssignedExpert, Assignee, Channel, ConsultLine, ExpertAsked,
    ExpertAssignLine, ExpertAssignPost, ExpertChoice, ExpertRef, ExpertRowState, Handle, IdemKey,
    Item, ItemExperts, ItemId, ItemPart, ProjectEventId, ProjectOp, RuleError,
};
use pernix_rules::expert::{self, Found};
use pernix_rules::expert_assign::{Candidate, Row, check, fold, parts_of, suggest};
use pernix_rules::project::{ExpertState, Fold};

use crate::core::{Core, CoreError, open_repo_mut, save_error};
use crate::project::global_fold;
use crate::prompt::expert_lines;

/// The state of an assigned expert's row (D5, D6), by id: the project's history first, then this
/// computer's global history, else the expert lives only on the computer its line stored. The
/// one place that decides it. A computer name never decides: an id in a history does.
pub fn row_state(
    project: &[ExpertState<'_>],
    global: &[ExpertState<'_>],
    expert: ProjectEventId,
) -> ExpertRowState {
    if let Some(x) = project.iter().find(|x| x.id() == expert) {
        return if x.live() {
            ExpertRowState::Here
        } else {
            ExpertRowState::RemovedProject
        };
    }
    match global.iter().find(|x| x.id() == expert) {
        Some(x) if x.live() => ExpertRowState::Here,
        Some(_) => ExpertRowState::RemovedComputer,
        None => ExpertRowState::OnlyOn,
    }
}

/// The experts an item may be given (R1.11): live project experts, then live global experts
/// here, each name once, as the shared lookup lists them. An expert elsewhere is not one.
fn assignable<'a>(project: &Fold<'a>, global: &Fold<'a>) -> Vec<ExpertState<'a>> {
    expert::all(project, global, &[], None)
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

/// The global expert a global line's `rev` names: its add event, or the expert an edit changed.
/// A rev this computer doesn't know is taken as the expert's own id.
fn global_expert(global: &Fold<'_>, rev: ProjectEventId) -> ProjectEventId {
    match global.history.iter().find(|e| e.id == rev).map(|e| &e.op) {
        Some(ProjectOp::Expert {
            expert: Some(x), ..
        }) => *x,
        _ => rev,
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

/// How often `expert` was asked on this item, and by whom last (R3.3). A turn two computers both
/// wrote counts once. `coordinator`: the assignee's handle, the only asker whose role the board
/// knows.
fn asked(
    lines: &[ConsultLine],
    global: &Fold<'_>,
    expert: ProjectEventId,
    coordinator: Option<&Handle>,
) -> ExpertAsked {
    let mut turns: Vec<(pernix_model::ConsultId, u32)> = Vec::new();
    let mut a = ExpertAsked {
        count: 0,
        last_by: None,
        last_role: None,
        last_at: None,
    };
    for l in lines {
        let ConsultLine::Started {
            id,
            turn,
            at,
            by,
            expert: e,
            rev,
            ..
        } = l
        else {
            continue;
        };
        let e = match e {
            ExpertRef::Project(e) => Some(*e),
            ExpertRef::Global => rev.map(|r| global_expert(global, r)),
        };
        if e != Some(expert) || turns.contains(&(*id, *turn)) {
            continue;
        }
        turns.push((*id, *turn));
        a.count = a.count.saturating_add(1);
        if a.last_at.is_none_or(|t| t <= *at) {
            a.last_at = Some(*at);
            a.last_by = Some(*by);
            a.last_role = matches!(by, Actor::Agent(x) if Some(&x.handle) == coordinator)
                .then_some(AgentRole::Coordinator);
        }
    }
    a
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
) -> ItemExperts {
    let rows = fold(lines);
    let coordinator = match item.assignee {
        Assignee::Agent(i) => item.actors.get(usize::from(i)).map(|a| &a.handle),
        _ => None,
    };
    let pool = assignable(project, global);
    let live = || pool.iter().filter_map(|x| Some((x.id(), x.def()?)));
    let assigned = rows
        .iter()
        .map(|r| {
            let state = row_state(&project.experts, &global.experts, r.expert);
            let def = live_def(project, global, r.expert);
            AssignedExpert {
                expert: r.expert,
                name: def.map_or_else(|| r.name.clone(), |d| d.name.as_str().into()),
                description: def.map_or_else(Box::default, |d| d.description.clone()),
                agent: def.map_or_else(|| r.agent.clone(), |d| d.agent.agent.as_str().into()),
                model: def.and_then(|d| d.agent.model),
                part: r.part,
                by: r.by,
                at: r.at,
                state,
                computer: (state == ExpertRowState::OnlyOn)
                    .then(|| r.computer.map(|c| c.as_str().into()))
                    .flatten(),
                asked: asked(consults, global, r.expert, coordinator),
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
fn same(line: &ExpertAssignLine, post: &ExpertAssignPost) -> bool {
    match (line, post) {
        (
            ExpertAssignLine::Assigned { expert, part, .. },
            ExpertAssignPost::Assign { expert: e, part: p },
        ) => expert == e && part == p,
        (
            ExpertAssignLine::Changed {
                from, expert, part, ..
            },
            ExpertAssignPost::Change {
                from: f,
                to,
                part: p,
            },
        ) => from == f && expert == to && part == p,
        (ExpertAssignLine::Unassigned { expert, .. }, ExpertAssignPost::Unassign { expert: e }) => {
            expert == e
        }
        _ => false,
    }
}

fn key_of(line: &ExpertAssignLine) -> &IdemKey {
    match line {
        ExpertAssignLine::Assigned { key, .. }
        | ExpertAssignLine::Changed { key, .. }
        | ExpertAssignLine::Unassigned { key, .. } => key,
    }
}

/// The line a checked post writes: names and agent unit of the live expert, or as the row stored
/// them (D4).
#[allow(clippy::too_many_arguments)]
fn line_of(
    post: &ExpertAssignPost,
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
            let computer = global
                .experts
                .iter()
                .any(|x| x.id() == id)
                .then_some(here)
                .flatten();
            return Ok((Box::<str>::from(d.name.as_str()), d.agent.agent, computer));
        }
        row(id)
            .filter(|_| row_state(&project.experts, &global.experts, id) == ExpertRowState::OnlyOn)
            .and_then(|r| {
                let agent = pernix_model::text::parse_agent_name(&r.agent).ok()?;
                Some((r.name.clone(), agent, r.computer))
            })
            .ok_or(CoreError::Rule(RuleError::ExpertRemoved))
    };
    let stored = |id: ProjectEventId| row(id).map_or_else(Box::default, |r| r.name.clone());
    Ok(match *post {
        ExpertAssignPost::Assign { expert, part } => {
            let (name, agent, computer) = unit(expert)?;
            ExpertAssignLine::Assigned {
                key,
                at,
                by,
                channel,
                expert,
                name,
                agent,
                part,
                computer,
            }
        }
        ExpertAssignPost::Change { from, to, part } => {
            let (name, agent, computer) = unit(to)?;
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
                part,
                computer,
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

impl Core {
    /// Assignment lines of `id` as the last read or write left them; read from disk on the first
    /// use. A warm item read adds no allocation for an item without assignments (task 2 step 4).
    pub(crate) fn expert_lines(&mut self, slot: usize, id: ItemId) -> Vec<ExpertAssignLine> {
        if let Some(l) = self.expert_lines.get(&id) {
            return l.clone();
        }
        let Some(repo) = self.repos[slot].repo.as_mut() else {
            return Vec::new();
        };
        // An unreadable file shows no rows and is read again next time; the route reports the error.
        let Ok(lines) = repo.expert_assigns(id) else {
            return Vec::new();
        };
        self.expert_lines.insert(id, lines.clone());
        lines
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
        item: &Item,
        lines: &[ExpertAssignLine],
        consults: &[ConsultLine],
    ) -> ItemExperts {
        let events = self.projects.iter().flat_map(|p| &p.events);
        let f = pernix_rules::project::fold(events, &item.project);
        let global = global_fold(&self.settings.experts);
        view(item, lines, consults, &f, &global)
    }

    /// `GET /api/items/{id}/experts`.
    pub fn item_experts(&mut self, id: ItemId) -> Result<ItemExperts, CoreError> {
        let (_, item, lines, consults) = self.experts_of(id)?;
        Ok(self.experts_view(&item, &lines, &consults))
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
        let view = self.experts_view(&item, &lines, &[]);
        Ok((expert_lines(id, &view.assigned, part), unread))
    }

    /// `POST /api/items/{id}/experts`: rights, item state and the write's own checks (D11,
    /// R1.6-R1.8), then one line. A key already on file with the same body writes nothing and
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
        if let Some(l) = lines.iter().find(|l| *key_of(l) == key) {
            if !same(l, post) {
                return Err(CoreError::Rule(RuleError::IdempotencyConflict));
            }
            return Ok(self.experts_view(&item, &lines, &consults));
        }
        let rows = fold(&lines);
        let events = self.projects.iter().flat_map(|p| &p.events);
        let f = pernix_rules::project::fold(events, &item.project);
        let global = global_fold(&self.settings.experts);
        // Assignable experts, plus rows only on another computer: their Change keeps them (D5).
        let mut live: Vec<(ProjectEventId, &str)> = assignable(&f, &global)
            .iter()
            .filter_map(|x| Some((x.id(), x.def()?.name.as_str())))
            .collect();
        live.extend(
            rows.iter()
                .filter(|r| {
                    row_state(&f.experts, &global.experts, r.expert) == ExpertRowState::OnlyOn
                })
                .map(|r| (r.expert, &*r.name)),
        );
        check(&item, &rows, &live, *actor, post).map_err(CoreError::Rule)?;
        let now = self.cfg.clock.now();
        let here = self.repos[slot].machine();
        let line = line_of(post, &rows, &f, &global, here, key, now, *actor, channel)?;
        let repo = open_repo_mut(&mut self.repos[slot])?;
        repo.append_expert_assign(id, &line, now)
            .map_err(save_error)?;
        lines.push(line);
        self.expert_lines.insert(id, lines.clone());
        self.log.item_experts(id, now);
        Ok(self.experts_view(&item, &lines, &consults))
    }
}
