//! Project store in the engine (project-store D1, D5, D6, D10, D13, D16): per-slot event lines
//! in memory, fold per request, fan-out writes, repair of missing copies, views.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use pernix_model::text::{check_body, check_quote, parse_idem_key};
use pernix_model::wire::{
    ActorView, CharterView, ContextKind, ContextView, ExpertAdded, ExpertLookup, ExpertReason,
    ExpertSaveCode, ExpertView, HISTORY_PAGE_BYTES, MigrateStatus, ProjectCommand,
    ProjectEventKind, ProjectEventView, ProjectMigratePart, ProjectMigrateRequest,
    ProjectMigrateResult, ProjectView, ProjectWriteResult, RulingView,
};
use pernix_model::{
    Actor, Channel, ContextTarget, ExpertMark, IdemKey, ItemId, Millis, ProjectEvent,
    ProjectEventId, ProjectKey, ProjectOp, RuleError, RulingSource, mark_of,
};
use pernix_orca::Snapshot;
use pernix_rules::Fnv;
use pernix_rules::expert::{self, Found};
use pernix_rules::project::{self as rules, Fold, Refusal, RulingState};
use pernix_store::{Repo, StoreError};

use crate::core::{Core, CoreError, RepoState, Slot};
use crate::events::store_code;
use crate::{expert_sync, settings};

/// `IdCollision` retries with fresh entropy, as for items.
const TRIES: usize = 4;

/// Identity of a stored line in one repo: a line with the same id is another line when its key,
/// idempotency key or time differs (expert-projects D12, L2).
type LineKey = (ProjectKey, ProjectEventId, IdemKey, Millis);

pub(crate) fn line_key(e: &ProjectEvent) -> LineKey {
    (e.project, e.id, e.k, e.at)
}

/// Project lines of one repo slot, loaded at open and after each fetch merge (R5.6).
#[derive(Debug, Default)]
pub struct SlotProject {
    pub events: Vec<ProjectEvent>,
    pub ids: HashSet<LineKey>,
    /// Store error text of a parse failure: the slot is out of the read set and members (D16).
    pub unreadable: Option<Box<str>>,
}

/// Stored project key of an Orca repo: the name of the first project listing it (D1).
pub fn project_of<'a>(snap: &'a Snapshot, orca_repo_id: &str) -> Option<&'a str> {
    snap.projects
        .rows
        .iter()
        .find(|p| p.repo_ids.iter().any(|r| **r == *orca_repo_id))
        .map(|p| &*p.name)
}

fn load(s: &Slot) -> SlotProject {
    let Some(repo) = s.repo.as_ref() else {
        return SlotProject::default();
    };
    match Repo::project_events(repo) {
        Ok(events) => SlotProject {
            ids: events.iter().map(line_key).collect(),
            events,
            unreadable: None,
        },
        Err(e) => {
            let code = store_code(&e);
            eprintln!("pernixd: project data of {} unreadable: {code}", s.orca_id);
            SlotProject {
                unreadable: Some(e.to_string().into()),
                ..SlotProject::default()
            }
        }
    }
}

pub(crate) fn actor_view(a: &Actor) -> ActorView<'_> {
    match a {
        Actor::Human => ActorView::Human,
        Actor::System => ActorView::System,
        Actor::Agent(x) => ActorView::Agent {
            handle: x.handle.as_str(),
            agent: x.agent.as_str(),
            model: x.model.as_ref().map(|m| m.as_str()),
            foreman: x.foreman,
        },
    }
}

fn charter_text(e: &ProjectEvent) -> Option<&str> {
    match &e.op {
        ProjectOp::Charter { text, .. } => Some(text),
        _ => None,
    }
}

fn charter_view<'a>(
    e: &'a ProjectEvent,
    html: &'a HashMap<ProjectEventId, Arc<str>>,
) -> Option<CharterView<'a>> {
    let ProjectOp::Charter { v, text, .. } = &e.op else {
        return None;
    };
    Some(CharterView {
        rev: e.id,
        version: *v,
        text,
        html: Cow::Borrowed(html.get(&e.id).map_or("", |h| &**h)),
        by: actor_view(&e.by),
        at: e.at,
    })
}

fn ruling_view<'a>(r: &RulingState<'a>) -> Option<RulingView<'a>> {
    let ProjectOp::Ruling {
        quote,
        given,
        source,
        item,
    } = &r.ev.op
    else {
        return None;
    };
    Some(RulingView {
        id: r.ev.id,
        quote,
        given: *given,
        source: *source,
        item: *item,
        by: actor_view(&r.ev.by),
        at: r.ev.at,
        retired_by: r.retired.map(|x| actor_view(&x.by)),
        retired_at: r.retired.map(|x| x.at),
    })
}

fn context_view(e: &ProjectEvent) -> Option<ContextView<'_>> {
    let ProjectOp::Context { target, why } = &e.op else {
        return None;
    };
    let (mut path, mut link, mut text, mut machine, mut replaces) = (None, None, None, None, None);
    let kind = match target {
        ContextTarget::Path(p) => {
            path = Some(&**p);
            ContextKind::Path
        }
        ContextTarget::Link(l) => {
            link = Some(&**l);
            ContextKind::Link
        }
        ContextTarget::Note {
            text: t,
            machine: m,
            replaces: r,
        } => {
            text = Some(&**t);
            machine = m.as_deref();
            replaces = *r;
            ContextKind::Note
        }
    };
    Some(ContextView {
        id: e.id,
        kind,
        path,
        link,
        text,
        machine,
        replaces,
        why,
        by: actor_view(&e.by),
        at: e.at,
    })
}

/// An expert as event `e` defines it, of expert `id`; `added` is its add event (expert-settings
/// D10). `rev` is the version of the text `e` carries. `reveal` = the reader gets the instructions
/// (expert-settings D7a).
pub fn expert_view_of<'a>(
    id: ProjectEventId,
    added: &'a ProjectEvent,
    e: &'a ProjectEvent,
    rev: ProjectEventId,
    reveal: bool,
) -> Option<ExpertView<'a>> {
    let d = rules::expert_def(e)?;
    Some(ExpertView {
        id,
        rev,
        name: d.name.as_str(),
        description: Cow::Borrowed(&d.description),
        instructions: reveal.then_some(Cow::Borrowed(&*d.persona)),
        instructions_hidden: !reveal,
        agent: d.agent.agent.as_str(),
        model: d.agent.model.as_ref().map(|m| m.as_str()),
        effort: d.agent.effort,
        by: actor_view(&e.by),
        at: e.at,
        reason: d.reason.as_deref().map(Cow::Borrowed),
        added: ExpertAdded {
            by: actor_view(&added.by),
            at: added.at,
            reason: rules::expert_def(added)
                .and_then(|a| a.reason.as_deref())
                .map(Cow::Borrowed),
        },
    })
}

/// [`expert_view_of`] for a line that is its own text: the expert is `added`'s.
pub fn expert_view<'a>(
    added: &'a ProjectEvent,
    e: &'a ProjectEvent,
    reveal: bool,
) -> Option<ExpertView<'a>> {
    expert_view_of(added.id, added, e, e.id, reveal)
}

/// Plain-words fan-out result (D5 step 6).
pub(crate) fn summary(held: u32, repos: u32) -> Box<str> {
    match (held, repos) {
        (1, 1) => "Saved.".into(),
        (2, 2) => "Saved in both repos of the project.".into(),
        (h, n) if h == n => format!("Saved in all {n} repos of the project.").into(),
        (h, n) => format!("Saved in {h} of {n} repos; the rest get it at the next sync.").into(),
    }
}

/// D6: `cmd` asks for what `op` already stores (a retry of the same write).
fn same(cmd: &ProjectCommand, op: &ProjectOp) -> bool {
    use ProjectCommand as C;
    use ProjectOp as O;
    match (cmd, op) {
        (
            C::SaveCharter {
                base,
                text,
                resolves,
            },
            O::Charter {
                base: b,
                text: t,
                resolves: r,
                ..
            },
        ) => base == b && text == t && resolves.as_deref().unwrap_or_default() == &**r,
        (
            C::AddRuling {
                quote,
                given,
                source,
                item,
            },
            O::Ruling {
                quote: q,
                given: g,
                source: s,
                item: i,
            },
        ) => {
            quote == q
                && given.is_none_or(|x| x == *g)
                && source.is_none_or(|x| x == *s)
                && item.as_deref().map(ItemId::parse).transpose().ok() == Some(*i)
        }
        (C::RetireRuling { id }, O::Retire { ruling }) => id == ruling,
        (C::AddContext { path, link, why }, O::Context { target, why: w }) => {
            why == w
                && match target {
                    ContextTarget::Path(p) => path.as_ref() == Some(p) && link.is_none(),
                    ContextTarget::Link(l) => link.as_ref() == Some(l) && path.is_none(),
                    ContextTarget::Note { .. } => false,
                }
        }
        (
            C::AddNote {
                title,
                text,
                machine,
                replaces,
            },
            O::Context {
                target:
                    ContextTarget::Note {
                        text: t,
                        machine: m,
                        replaces: r,
                    },
                why,
            },
        ) => title == why && text == t && machine == m && replaces == r,
        (C::RemoveContext { id }, O::Remove { context }) => id == context,
        (
            C::SetRoleAgent { role, entry, quote },
            O::RoleAgent {
                role: r,
                entry: e,
                quote: q,
            },
        ) => role == r && entry == e && quote == q,
        (
            C::AddExpert {
                name,
                description,
                instructions,
                agent,
                reason,
                ..
            },
            O::Expert {
                expert: None,
                def: Some(d),
                ..
            },
        ) => {
            **name == *d.name.as_str()
                && *description == d.description
                && *instructions == d.persona
                && agent.unwrap_or_else(pernix_model::RoleAgent::builtin) == d.agent
                && *reason == d.reason
        }
        (
            C::EditExpert {
                expert,
                name,
                description,
                instructions,
                agent,
                reason,
            },
            O::Expert {
                expert: Some(x),
                def: Some(d),
                ..
            },
        ) => {
            expert == x
                && name.as_deref().is_none_or(|n| n == d.name.as_str())
                && description.as_ref().is_none_or(|v| *v == d.description)
                && instructions.as_ref().is_none_or(|v| *v == d.persona)
                && agent.is_none_or(|a| a == d.agent)
                && *reason == d.reason
        }
        (
            C::RmExpert { expert, reason },
            O::Expert {
                expert: Some(x),
                def: None,
                reason: r,
            },
        ) => expert == x && reason == r,
        _ => false,
    }
}

/// Says `NOTES_MAX`; the test `notes_view_kind_and_cap` keeps the number in step.
pub const NOTES_FULL: &str = "the project holds 30 notes: merge or remove one first";

/// What [`Core::checked_event`] found.
pub(crate) enum Checked {
    /// The same write again: its event id.
    Repeat(ProjectEventId),
    New(Box<ProjectEvent>),
}

pub(crate) fn refused(r: Refusal) -> CoreError {
    match r {
        Refusal::Rule(e) => CoreError::Rule(e),
        Refusal::BadRequest(f) => CoreError::BadRequest(f),
        Refusal::StaleCharter { current } => CoreError::Store(StoreError::StaleCharter { current }),
        Refusal::NoEntry(what) => CoreError::NoEntry(what),
        Refusal::NotesFull => CoreError::BadValue {
            field: "replaces",
            reason: NOTES_FULL,
        },
        Refusal::BadValue { field, reason } => CoreError::BadValue { field, reason },
    }
}

/// D6: `mig-` + Fnv64 hex of origin and content, so a rerun asks with the same key.
pub fn migrate_key(part: &ProjectMigratePart) -> IdemKey {
    let mut h = Fnv::new();
    h.bytes(b"pernix-project-migrate/1\0");
    match part {
        ProjectMigratePart::Charter { text, origin } => {
            h.bytes(origin.as_bytes())
                .bytes(b"\0c\0")
                .bytes(text.as_bytes());
        }
        ProjectMigratePart::Ruling { quote, origin, .. } => {
            h.bytes(origin.as_bytes())
                .bytes(b"\0r\0")
                .bytes(quote.as_bytes());
        }
    }
    let mut k = String::with_capacity(20);
    let _ = write!(k, "mig-{:016x}", h.finish());
    // 20 chars of `[a-z0-9-]` always fit the idem key shape.
    parse_idem_key(&k).unwrap_or_else(|_| unreachable!())
}

/// A project role-agent event as the views show it.
fn role_agent_set(e: &ProjectEvent) -> Option<pernix_model::RoleAgentSet> {
    match &e.op {
        ProjectOp::RoleAgent { role, entry, quote } => Some(pernix_model::RoleAgentSet {
            role: *role,
            entry: *entry,
            at: e.at,
            by: e.by,
            quote: quote.clone(),
        }),
        _ => None,
    }
}

/// The project's entry of `role` as set at or before `until` (it_59e90fcbf6).
pub(crate) fn role_agent(
    projects: &[SlotProject],
    key: &ProjectKey,
    role: pernix_model::AgentRole,
    until: Millis,
) -> Option<pernix_model::RoleAgent> {
    // The last event of `role` by `(at, id)`, as the fold orders them, without its allocations.
    // shortcut: linear scan, memo per project if boards get slow
    all(projects)
        .filter(|e| &e.project == key && e.at <= until)
        .filter_map(|e| match &e.op {
            ProjectOp::RoleAgent { role: r, entry, .. } if *r == role => Some((e.at, e.id, *entry)),
            _ => None,
        })
        .max_by_key(|&(at, id, _)| (at, id))
        .and_then(|(_, _, entry)| entry)
}

/// Every loaded event of every slot (unreadable slots hold none).
pub(crate) fn all(projects: &[SlotProject]) -> impl Iterator<Item = &ProjectEvent> {
    projects.iter().flat_map(|p| &p.events)
}

/// Event id and key of the read set, to find the keys a reload changed.
fn read_keys(projects: &[SlotProject]) -> HashSet<(ProjectEventId, ProjectKey)> {
    all(projects).map(|e| (e.id, e.project)).collect()
}

impl Core {
    /// Orca projects or repos changed: keep the mapping; members may differ, so repair (D5).
    pub fn observe_projects(&mut self, snap: &Arc<Snapshot>) {
        let moved = !Arc::ptr_eq(&self.orca_projects.projects.rows, &snap.projects.rows);
        self.orca_projects = Arc::clone(snap);
        if moved {
            self.repair_all();
        }
    }

    /// Reloads every slot's project lines (open, slot set change), then frames and repair.
    pub(crate) fn load_projects(&mut self) {
        let before = read_keys(&self.projects);
        self.projects = self.repos.iter().map(load).collect();
        self.projects_changed(&before);
    }

    /// Reloads one slot after its fetch merge.
    pub(crate) fn reload_project(&mut self, slot: usize) {
        let before = read_keys(&self.projects);
        if let (Some(p), Some(s)) = (self.projects.get_mut(slot), self.repos.get(slot)) {
            *p = load(s);
        }
        self.projects_changed(&before);
    }

    /// `event: project` for each key whose read set changed (D13), then repair every key.
    fn projects_changed(&mut self, before: &HashSet<(ProjectEventId, ProjectKey)>) {
        let after = read_keys(&self.projects);
        let mut keys: Vec<ProjectKey> = after
            .symmetric_difference(before)
            .map(|(_, k)| *k)
            .collect();
        keys.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
        keys.dedup();
        for k in &keys {
            self.log.project(k);
        }
        self.repair_all();
    }

    fn repair_all(&mut self) {
        let mut keys: Vec<ProjectKey> = Vec::new();
        for s in &self.repos {
            let Some(k) = project_of(&self.orca_projects, &s.orca_id) else {
                continue;
            };
            if let Ok(k) = pernix_model::text::parse_project_key(k)
                && !keys.contains(&k)
            {
                keys.push(k);
            }
        }
        for k in keys {
            let members = self.members(&k);
            self.repair(&k, &members);
        }
        self.sync_experts();
    }

    /// Open, writable, readable repos Orca maps to `key` (D1, D16).
    pub(crate) fn members(&self, key: &ProjectKey) -> Vec<usize> {
        (0..self.repos.len())
            .filter(|&i| {
                let s = &self.repos[i];
                s.repo.as_ref().is_some_and(pernix_store::Repo::is_writable)
                    && self.projects.get(i).is_some_and(|p| p.unreadable.is_none())
                    && project_of(&self.orca_projects, &s.orca_id) == Some(key.as_str())
            })
            .collect()
    }

    /// Orca lists `key`, or a stored event carries it (D1, DV1).
    pub(crate) fn project_known(&self, key: &ProjectKey) -> bool {
        self.orca_projects
            .projects
            .rows
            .iter()
            .any(|p| *p.name == *key.as_str())
            || all(&self.projects).any(|e| e.project == *key)
    }

    /// Write members of `key`: `NoEntry("project")` when unknown, `Unavailable` when none (R4.1,
    /// R4.2), `Pending` when none because one is still opening. Each error comes with its reason
    /// code (expert-projects D6).
    pub(crate) fn write_members(
        &self,
        key: &ProjectKey,
    ) -> Result<Vec<usize>, (CoreError, ExpertReason)> {
        if !self.project_known(key) {
            return Err((CoreError::NoEntry("project"), ExpertReason::ProjectNotHere));
        }
        let m = self.members(key);
        if m.is_empty() {
            // A repo still opening wins over closed ones: its retry is the answer that helps. A
            // folder that is not git has no next step, so a closed repo that has one wins over it.
            let mut closed: Option<(bool, CoreError, ExpertReason)> = None;
            for (i, s) in self.repos.iter().enumerate() {
                if project_of(&self.orca_projects, &s.orca_id) == Some(key.as_str()) {
                    self.pending(i)
                        .map_err(|e| (e, ExpertReason::RepoOpening))?;
                    if let Some((e, r)) = self.write_refusal(i) {
                        let no_step = s.state == RepoState::SkippedNotGit;
                        if closed.as_ref().is_none_or(|(c, ..)| *c && !no_step) {
                            closed = Some((no_step, e, r));
                        }
                    }
                }
            }
            return Err(closed.map_or(
                (CoreError::Unavailable("project repo"), ExpertReason::NoRepo),
                |(_, e, r)| (e, r),
            ));
        }
        Ok(m)
    }

    /// Why slot `i` cannot take project writes (not open, not writable, unreadable project data),
    /// with the reason and next step; `None` when it can (it_dd45ee26dc).
    pub(crate) fn write_refusal(&self, i: usize) -> Option<(CoreError, ExpertReason)> {
        let s = &self.repos[i];
        let Some(repo) = s.repo.as_ref() else {
            let e = s.refusal();
            let r = if matches!(e, CoreError::Pending(_)) {
                ExpertReason::RepoOpening
            } else if matches!(s.state, RepoState::NeedsLogin | RepoState::SkippedNotGit) {
                ExpertReason::RepoNotSetUp
            } else {
                ExpertReason::RepoClosed
            };
            return Some((e, r));
        };
        if let Err(e) = repo.writable() {
            let reason = if matches!(e, StoreError::SchemaTooNew { .. }) {
                ExpertReason::RepoReadOnly
            } else {
                ExpertReason::DataUnreadable
            };
            return Some((
                CoreError::Closed(format!("repo {}: {e}", s.orca_id).into()),
                reason,
            ));
        }
        self.projects[i].unreadable.as_ref().map(|t| {
            (
                CoreError::Closed(
                    format!("repo {}: project data cannot be read: {t}", s.orca_id).into(),
                ),
                ExpertReason::DataUnreadable,
            )
        })
    }

    /// Appends each repo event of `key` a member lacks, unchanged, in one append per member
    /// (presence by line key, D5). An expert whose place here is local, off or removed, or
    /// who is held (expert-projects D4), keeps its text out of the repos (R2.5); its lines without
    /// text still go to each member.
    pub(crate) fn repair(&mut self, key: &ProjectKey, members: &[usize]) {
        let now = self.cfg.clock.now();
        let core = &*self;
        let fold = rules::fold(all(&core.projects), core.settings.local_experts.iter(), key);
        let kept_here: HashSet<ProjectEventId> = fold
            .experts
            .iter()
            .filter(|x| {
                !matches!(x.place, rules::Place::Git) || expert_sync::held(core, key, x.id())
            })
            .map(|x| x.id())
            .collect();
        let hidden = |e: &ProjectEvent| match &e.op {
            ProjectOp::Expert {
                expert,
                def: Some(_),
                ..
            } => kept_here.contains(&expert.unwrap_or(e.id)),
            _ => false,
        };
        for &m in members {
            let mut seen = HashSet::new();
            let missing: Vec<ProjectEvent> = all(&self.projects)
                .filter(|e| e.project == *key && !hidden(e))
                .filter(|e| !self.projects[m].ids.contains(&line_key(e)))
                .filter(|e| seen.insert(line_key(e)))
                .cloned()
                .collect();
            if !missing.is_empty() {
                let _ = self.append_to(m, missing, now);
            }
        }
    }

    /// One store append; the events join the slot's memory on success. A failure is logged
    /// and reported on the slot like a failed item write (D5 step 4, R5.7).
    pub(crate) fn append_to(
        &mut self,
        m: usize,
        evs: Vec<ProjectEvent>,
        now: pernix_model::Millis,
    ) -> Result<(), StoreError> {
        let s = &mut self.repos[m];
        // Members hold an open repo; a closed slot reads as one without a login.
        let r = s.repo.as_mut().map_or(Err(StoreError::UserUnset), |repo| {
            repo.append_project(&evs, now)
        });
        match r {
            Ok(()) => {
                let p = &mut self.projects[m];
                p.ids.extend(evs.iter().map(line_key));
                p.events.extend(evs);
                Ok(())
            }
            Err(err) => {
                if let Some(e) = evs.first() {
                    eprintln!(
                        "pernixd: project {} write to {} failed: {}",
                        e.project,
                        s.orca_id,
                        store_code(&err)
                    );
                }
                s.reports.push(err.clone());
                Err(err)
            }
        }
    }

    /// Members holding event `id` of `key`.
    pub(crate) fn held(&self, members: &[usize], key: ProjectKey, id: ProjectEventId) -> u32 {
        let n = members
            .iter()
            .filter(|&&m| self.projects[m].ids.iter().any(|t| t.0 == key && t.1 == id))
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    pub(crate) fn fresh_project_id(&self) -> Result<ProjectEventId, CoreError> {
        for _ in 0..TRIES {
            let mut raw = [0u8; 5];
            self.cfg.entropy.fill(&mut raw);
            let id = ProjectEventId::from_raw(raw);
            // Global expert events share the id space (global experts D1), and so do local ones.
            let global = self.settings.experts.iter().any(|e| e.id == id);
            let local = self.settings.local_experts.iter().any(|e| e.id == id);
            if !global
                && !local
                && !self
                    .projects
                    .iter()
                    .any(|p| p.ids.iter().any(|t| t.1 == id))
            {
                return Ok(id);
            }
        }
        Err(CoreError::Rule(RuleError::IdCollision))
    }

    /// Fan-out of a new event (D5 steps 4-5): first store error when no member holds it.
    fn fan_out(&mut self, members: &[usize], ev: &ProjectEvent) -> Result<(), CoreError> {
        let now = self.cfg.clock.now();
        let mut first = None;
        for &m in members {
            if let Err(e) = self.append_to(m, vec![ev.clone()], now) {
                first.get_or_insert(e);
            }
        }
        if self.held(members, ev.project, ev.id) == 0 {
            return Err(CoreError::Store(first.unwrap_or(StoreError::UserUnset)));
        }
        self.log.project(&ev.project);
        Ok(())
    }

    fn write_result(
        &self,
        members: &[usize],
        key: ProjectKey,
        id: ProjectEventId,
    ) -> ProjectWriteResult {
        let held = self.held(members, key, id);
        let repos = u32::try_from(members.len()).unwrap_or(u32::MAX);
        ProjectWriteResult {
            id,
            held,
            repos,
            summary: summary(held, repos),
            partial: None,
        }
    }

    /// `POST /api/project/commands` (D5, D6, D7). `k` = the `Idempotency-Key`.
    pub fn project_command(
        &mut self,
        key: &ProjectKey,
        cmd: &ProjectCommand,
        k: IdemKey,
        actor: &Actor,
        channel: Channel,
    ) -> Result<ProjectWriteResult, CoreError> {
        // Role, then state: a refused actor writes nothing, repair included, and gets no
        // retry answer (D7).
        rules::authorize(cmd, actor).map_err(refused)?;
        // Experts of a project are one save (expert-projects D5, D11).
        if let Some(save) = crate::expert_save::expert_save_of(key, cmd) {
            // Edit or rm of an expert this project does not list: today's answer (not found).
            let fold = rules::fold(all(&self.projects), self.settings.local_experts.iter(), key);
            let target = match cmd {
                ProjectCommand::EditExpert { expert, .. }
                | ProjectCommand::RmExpert { expert, .. } => Some(*expert),
                _ => None,
            };
            if let Some(x) = target
                && !fold.keys.contains_key(&k)
                && !fold.live_experts().any(|e| e.id() == x)
            {
                return Err(self.old_error(key, CoreError::NoEntry("expert")));
            }
            let saved = self
                .expert_save(&save, k, actor)
                .map_err(|e| self.old_error(key, e))?;
            // The id of the line that has the key here: the add, the edit or the removal (R12.8).
            let id = self.line_of_key(key, k).unwrap_or(saved.expert);
            return Ok(crate::expert_save::write_of(&saved, key, id));
        }
        let members = self.write_members(key).map_err(|(e, _)| e)?;
        self.repair(key, &members);
        let fold = rules::fold(all(&self.projects), self.settings.local_experts.iter(), key);
        let ev = match self.checked_event(&fold, *key, cmd, k, actor, channel)? {
            Checked::Repeat(id) => return Ok(self.write_result(&members, *key, id)),
            Checked::New(ev) => *ev,
        };
        self.fan_out(&members, &ev)?;
        Ok(self.write_result(&members, *key, ev.id))
    }

    /// The id of the line with key `k` in `key`, in the repos or the local store.
    fn line_of_key(&self, key: &ProjectKey, k: IdemKey) -> Option<ProjectEventId> {
        all(&self.projects)
            .chain(&self.settings.local_experts)
            .find(|e| e.project == *key && e.k == k)
            .map(|e| e.id)
    }

    /// The answer of the old route (`POST /api/project/commands`) for an expert save refused as
    /// `e`: today's error of the project's repo first, then today's error of the refusal, where
    /// it has one. Any other refusal stays the save's (expert-projects D6, R2.3).
    fn old_error(&self, key: &ProjectKey, e: CoreError) -> CoreError {
        let mapped = match &e {
            CoreError::ExpertSave(r) => matches!(
                r.code,
                ExpertSaveCode::NameTaken
                    | ExpertSaveCode::NotWritable
                    | ExpertSaveCode::NothingSaved
                    | ExpertSaveCode::NotInProject
            ),
            CoreError::NoEntry("expert") => true,
            _ => false,
        };
        if !mapped {
            return e;
        }
        if let Err((today, _)) = self.write_members(key) {
            return today;
        }
        match e {
            CoreError::ExpertSave(r) => match r.code {
                ExpertSaveCode::NameTaken => CoreError::BadValue {
                    field: "name",
                    reason: rules::NAME_TAKEN,
                },
                ExpertSaveCode::NotInProject => CoreError::NoEntry("expert"),
                _ => CoreError::ExpertSave(r),
            },
            other => other,
        }
    }

    /// Check-to-event part of a write to `fold`, project or global (global experts D4): a repeat
    /// of `k`, the rules, the agent of an expert, the new event. The caller authorized `cmd`
    /// first, before any repair.
    pub(crate) fn checked_event(
        &self,
        fold: &rules::Fold<'_>,
        key: ProjectKey,
        cmd: &ProjectCommand,
        k: IdemKey,
        actor: &Actor,
        channel: Channel,
    ) -> Result<Checked, CoreError> {
        let now = self.cfg.clock.now();
        if let Some(&id) = fold.keys.get(&k) {
            let first = fold.history.iter().find(|e| e.id == id);
            if !first.is_some_and(|e| same(cmd, &e.op)) {
                return Err(CoreError::Rule(RuleError::IdempotencyConflict));
            }
            return Ok(Checked::Repeat(id));
        }
        // The global route folds only the global lines: a field the edit does not name keeps the
        // newest text of the expert in any line, a copy in a project too (R12.2, R6.1).
        let kept = match cmd {
            ProjectCommand::EditExpert { expert, .. } if key == settings::global_key() => self
                .newest_text(*expert)
                .and_then(rules::expert_def)
                .cloned(),
            _ => None,
        };
        let filled = kept.as_ref().and_then(|d| match cmd {
            ProjectCommand::EditExpert {
                expert,
                name,
                description,
                instructions,
                agent,
                reason,
            } => Some(ProjectCommand::EditExpert {
                expert: *expert,
                name: Some(name.as_deref().unwrap_or(d.name.as_str()).into()),
                description: Some(description.as_deref().unwrap_or(&*d.description).into()),
                instructions: Some(instructions.as_deref().unwrap_or(&*d.persona).into()),
                agent: Some(agent.unwrap_or(d.agent)),
                reason: reason.clone(),
            }),
            _ => None,
        });
        let cmd = filled.as_ref().unwrap_or(cmd);
        let op = rules::check(fold, cmd, actor, channel, now).map_err(refused)?;
        // The agent name only: model and effort go to the role launch as given (it_59e90fcbf6).
        // An expert's agent must be installed here too (experts R1.3); an edit that keeps the
        // stored agent passes (TC3: Edit of an expert whose agent is no longer installed). The
        // stored agent is the newest text's, which the global fold may not have.
        let changes = |id: ProjectEventId, a: &pernix_model::RoleAgent| {
            let stored = kept.as_ref().map(|d| d.agent).or_else(|| {
                fold.live_experts()
                    .find(|x| x.id() == id)
                    .and_then(|x| x.def())
                    .map(|d| d.agent)
            });
            stored.is_none_or(|s| s.agent != a.agent)
        };
        let agent = match (cmd, &op) {
            (ProjectCommand::SetRoleAgent { entry: Some(e), .. }, _) => Some(e.agent),
            (
                _,
                ProjectOp::Expert {
                    def: Some(d),
                    expert,
                    ..
                },
            ) if expert.is_none()
                || matches!(cmd, ProjectCommand::EditExpert { expert: id, agent: Some(a), .. } if changes(*id, a)) =>
            {
                Some(d.agent.agent)
            }
            _ => None,
        };
        if let Some(a) = agent {
            self.matrix
                .check(Some(a.as_str()), None, None, false)
                .map_err(|_| CoreError::BadRequest("agent"))?;
        }
        let ev = ProjectEvent {
            id: self.fresh_project_id()?,
            k,
            at: now,
            by: *actor,
            project: key,
            op,
            origin: None,
        };
        Ok(Checked::New(Box::new(ev)))
    }

    /// `POST /api/project/migrate` (D10). Members are D1 members plus `req.repo`; actor H.
    pub fn project_migrate(
        &mut self,
        key: &ProjectKey,
        req: &ProjectMigrateRequest,
    ) -> Result<ProjectMigrateResult, CoreError> {
        // The store reader caps `origin` like a body; a longer one would read back `Corrupt`.
        let (ProjectMigratePart::Charter { origin, .. }
        | ProjectMigratePart::Ruling { origin, .. }) = &req.part;
        check_body(origin).map_err(|_| CoreError::BadRequest("origin"))?;
        let slot = self.repo_slot(req.repo.as_str())?;
        // A repo Orca maps to another key is refused; one with no Orca project is the D10 fallback.
        if project_of(&self.orca_projects, &self.repos[slot].orca_id)
            .is_some_and(|k| k != key.as_str())
        {
            return Err(CoreError::BadRequest("project"));
        }
        self.pending(slot)?;
        // The `members` predicate: open, writable, readable (D1, D16).
        if let Some((e, _)) = self.write_refusal(slot) {
            return Err(e);
        }
        let mut members = self.members(key);
        if !members.contains(&slot) {
            members.push(slot);
        }
        // A dry run writes nothing, repair included (D10).
        if !req.dry_run {
            self.repair(key, &members);
        }
        let now = self.cfg.clock.now();
        let fold = rules::fold(all(&self.projects), self.settings.local_experts.iter(), key);
        let done = |id, result| Ok(ProjectMigrateResult { id, result });
        let (op, origin) = match &req.part {
            ProjectMigratePart::Charter { text, origin } => {
                check_body(text).map_err(|_| CoreError::BadRequest("text"))?;
                match fold.charter {
                    Some(e) if charter_text(e) == Some(&**text) => {
                        return done(Some(e.id), MigrateStatus::Existing);
                    }
                    Some(e) => return done(Some(e.id), MigrateStatus::Changed),
                    None => (
                        ProjectOp::Charter {
                            v: 1,
                            base: None,
                            resolves: Box::new([]),
                            text: text.clone(),
                        },
                        origin,
                    ),
                }
            }
            ProjectMigratePart::Ruling {
                quote,
                given,
                origin,
            } => {
                check_quote(quote).map_err(|_| CoreError::BadRequest("quote"))?;
                // Active or retired: a retired migrated ruling is never re-added (R10.8).
                let held = fold
                    .rulings
                    .iter()
                    .find(|r| matches!(&r.ev.op, ProjectOp::Ruling { quote: q, .. } if q == quote));
                if let Some(r) = held {
                    return done(Some(r.ev.id), MigrateStatus::Existing);
                }
                (
                    ProjectOp::Ruling {
                        quote: quote.clone(),
                        given: given.unwrap_or(now),
                        source: RulingSource::Migrated,
                        item: None,
                    },
                    origin,
                )
            }
        };
        if req.dry_run {
            return done(None, MigrateStatus::Created);
        }
        let ev = ProjectEvent {
            id: self.fresh_project_id()?,
            k: migrate_key(&req.part),
            at: now,
            by: Actor::Human,
            project: *key,
            op,
            origin: Some(origin.clone()),
        };
        self.fan_out(&members, &ev)?;
        done(Some(ev.id), MigrateStatus::Created)
    }

    /// `GET /api/project` JSON into `out` (cleared first). `retired` lists retired rulings too (R2.9).
    /// `reveal`: the reader gets expert instructions (experts D7a, decided by the API).
    pub fn project_view(
        &self,
        key: &ProjectKey,
        retired: bool,
        reveal: bool,
        render: &mut dyn FnMut(&str) -> Arc<str>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        if !self.project_known(key) {
            return Err(CoreError::NoEntry("project"));
        }
        let fold = rules::fold(all(&self.projects), self.settings.local_experts.iter(), key);
        // The view shows the current charter and its conflicts only (F6).
        let html = rendered(fold.charter.iter().chain(&fold.conflicts).copied(), render);
        let snap = &self.orca_projects;
        let ix = self.line_index();
        let view = ProjectView {
            project: key.as_str(),
            pause: self.pause_view(key.as_str()),
            charter: fold.charter.and_then(|e| charter_view(e, &html)),
            conflicts: fold
                .conflicts
                .iter()
                .filter_map(|e| charter_view(e, &html))
                .collect(),
            rulings: fold
                .rulings
                .iter()
                .filter(|r| retired || r.retired.is_none())
                .filter_map(ruling_view)
                .collect(),
            context: fold.active_context().filter_map(context_view).collect(),
            role_agents: Some(
                fold.role_agents
                    .iter()
                    .flatten()
                    .filter_map(|e| role_agent_set(e))
                    .collect(),
            ),
            repos: u32::try_from(self.members(key).len()).unwrap_or(u32::MAX),
            unreadable: self
                .repos
                .iter()
                .zip(&self.projects)
                .filter(|(s, p)| {
                    p.unreadable.is_some() && project_of(snap, &s.orca_id) == Some(key.as_str())
                })
                .map(|(s, _)| {
                    snap.repos
                        .rows
                        .iter()
                        .find(|r| r.id == s.orca_id)
                        .map_or(&*s.orca_id, |r| &*r.name)
                })
                .collect(),
            experts: Some(
                fold.live_experts()
                    .filter_map(|x| {
                        self.expert_text_view(&ix, x.id(), x.added, x.def_ev, x.rev(), reveal)
                    })
                    .collect(),
            ),
        };
        out.clear();
        // Wire views hold only serializable data and a `Vec` writer cannot fail.
        let _ = serde_json::to_writer(out, &view);
        Ok(())
    }

    /// `GET /api/project/history` JSON into `out`: up to `limit` events newest first, after
    /// event `before` when given, ending before the row that passes `HISTORY_PAGE_BYTES` (R4.3).
    /// An unknown `before` is `BadRequest("before")`.
    pub fn project_history(
        &self,
        key: &ProjectKey,
        before: Option<ProjectEventId>,
        limit: usize,
        reveal: bool,
        render: &mut dyn FnMut(&str) -> Arc<str>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        if !self.project_known(key) {
            return Err(CoreError::NoEntry("project"));
        }
        let fold = rules::fold(all(&self.projects), self.settings.local_experts.iter(), key);
        let start = match before {
            None => 0,
            Some(b) => {
                let at = fold.history.iter().position(|e| e.id == b);
                at.ok_or(CoreError::BadRequest("before"))? + 1
            }
        };
        // A line id on two rows (one repo line and one local, expert-projects L2): the first wins.
        let mut by_id: HashMap<ProjectEventId, &ProjectEvent> = HashMap::new();
        for e in &fold.history {
            by_id.entry(e.id).or_insert(*e);
        }
        let rulings: HashMap<ProjectEventId, &RulingState<'_>> =
            fold.rulings.iter().map(|r| (r.ev.id, r)).collect();
        let ruling = |id| rulings.get(&id).and_then(|r| ruling_view(r));
        let context = |id| by_id.get(&id).and_then(|e| context_view(e));
        out.clear();
        out.push(b'[');
        let mut row = Vec::new();
        for e in fold.history.iter().skip(start).take(limit) {
            let base = match &e.op {
                ProjectOp::Charter { base: Some(b), .. } => by_id.get(b).copied(),
                _ => None,
            };
            let html = rendered(std::iter::once(*e).chain(base), render);
            let mut v = ProjectEventView {
                id: e.id,
                kind: ProjectEventKind::Migrated,
                by: actor_view(&e.by),
                at: e.at,
                charter: None,
                previous: None,
                ruling: None,
                context: None,
                role_agent: None,
                expert: None,
            };
            let kind = match &e.op {
                ProjectOp::Charter { base, .. } => {
                    v.charter = charter_view(e, &html);
                    v.previous = base
                        .and_then(|b| by_id.get(&b))
                        .and_then(|b| charter_view(b, &html));
                    ProjectEventKind::CharterSaved
                }
                ProjectOp::Ruling { .. } => {
                    v.ruling = ruling(e.id);
                    ProjectEventKind::RulingAdded
                }
                ProjectOp::Retire { ruling: r } => {
                    v.ruling = ruling(*r);
                    ProjectEventKind::RulingRetired
                }
                ProjectOp::Context { .. } => {
                    v.context = context(e.id);
                    ProjectEventKind::ContextAdded
                }
                ProjectOp::Remove { context: c } => {
                    v.context = context(*c);
                    ProjectEventKind::ContextRemoved
                }
                ProjectOp::RoleAgent { .. } => {
                    v.role_agent = role_agent_set(e);
                    ProjectEventKind::RoleAgentSet
                }
                ProjectOp::Expert {
                    expert,
                    def,
                    reason,
                } => {
                    let id = expert.unwrap_or(e.id);
                    let st = fold.experts.iter().find(|x| x.id() == id);
                    // A removal shows the last definition before it, with its own reason.
                    let shown = match def {
                        Some(_) => Some(*e),
                        None => st.map(|x| x.def_ev),
                    };
                    // shortcut: an edit whose add is not in the fold shows itself as `added`,
                    // the case the fold already ignores; upgrade when the fold keeps orphans.
                    let added = st.map_or(*e, |x| x.added);
                    let rev = match (def, st) {
                        (None, Some(x)) => x.rev(),
                        _ => e.id,
                    };
                    v.expert = shown.and_then(|d| expert_view_of(id, added, d, rev, reveal));
                    if let Some(x) = v.expert.as_mut()
                        && def.is_none()
                    {
                        x.reason = reason.as_deref().map(Cow::Borrowed);
                    }
                    // A place line that repeats an older text shows no reason in the history;
                    // the stored line keeps it (rework 13).
                    if let Some(x) = v.expert.as_mut()
                        && def.is_some()
                        && matches!(mark_of(e), Some(ExpertMark::On { at, .. }) if at < e.at)
                    {
                        x.reason = None;
                    }
                    // A local line is this computer's own copy: its `on` mark does not come from git.
                    let local = self
                        .settings
                        .local_experts
                        .iter()
                        .any(|l| std::ptr::eq(l, *e));
                    match (mark_of(e), expert, def) {
                        (Some(ExpertMark::Off { .. }), _, _) => ProjectEventKind::ExpertGitOff,
                        (Some(ExpertMark::On { .. }), Some(_), _) if !local => {
                            ProjectEventKind::ExpertGitOn
                        }
                        (Some(ExpertMark::On { .. }), _, _) | (_, None, _) => {
                            ProjectEventKind::ExpertAdded
                        }
                        (_, Some(_), Some(_)) => ProjectEventKind::ExpertEdited,
                        (_, Some(_), None) => ProjectEventKind::ExpertRemoved,
                    }
                }
            };
            // Expert lines keep their own kind: their `origin` is a place mark, not an import.
            if e.origin.is_none() || matches!(e.op, ProjectOp::Expert { .. }) {
                v.kind = kind;
            }
            row.clear();
            // Wire views hold only serializable data and a `Vec` writer cannot fail.
            let _ = serde_json::to_writer(&mut row, &v);
            // The page ends before the row that passes the byte budget, after one row at least.
            if out.len() > 1 && out.len() + 1 + row.len() + 1 > HISTORY_PAGE_BYTES {
                break;
            }
            if out.len() > 1 {
                out.push(b',');
            }
            out.extend_from_slice(&row);
        }
        out.push(b']');
        Ok(())
    }
}

/// Which experts `GET /api/experts` lists (global experts R3): one item's, one project's, or the
/// global ones only.
pub enum ExpertScope {
    Item(ItemId),
    Project(ProjectKey),
    Global,
}

/// The global experts fold over the raw events of `settings.json` (global experts D1).
pub(crate) fn global_fold(experts: &[ProjectEvent]) -> Fold<'_> {
    rules::fold(experts.iter(), std::iter::empty(), &settings::global_key())
}

impl Core {
    /// `GET /api/experts` JSON into `out` (cleared first): each name once, as
    /// [`expert::all`] finds it. `reveal`: the reader gets instructions (experts D7a).
    pub fn experts_lookup(
        &mut self,
        scope: &ExpertScope,
        reveal: bool,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        // This clone's machine: the item's own, else any clone's. Without lines it is never read.
        let any = self.repos.iter().find_map(|s| s.machine());
        let (key, lines, rows, here) = match scope {
            ExpertScope::Item(id) => {
                let (slot, item, lines) = self.consult_lines(*id)?;
                let rows = pernix_rules::expert_assign::fold(&self.expert_lines(slot, *id));
                (Some(item.project), lines, rows, self.repos[slot].machine())
            }
            ExpertScope::Project(k) => {
                if !self.project_known(k) {
                    return Err(CoreError::NoEntry("project"));
                }
                (Some(*k), Vec::new(), Vec::new(), any)
            }
            ExpertScope::Global => (None, Vec::new(), Vec::new(), any),
        };
        let global = global_fold(&self.settings.experts);
        // No project fold for `scope=global`: the empty one holds no experts.
        let project = match &key {
            Some(k) => rules::fold(all(&self.projects), self.settings.local_experts.iter(), k),
            None => rules::fold(
                std::iter::empty(),
                std::iter::empty(),
                &settings::global_key(),
            ),
        };
        // Project rows carry their copies in every project: each fold once (expert-projects D9).
        let folds = if key.is_some() {
            self.folds()
        } else {
            Vec::new()
        };
        let index = self.line_index();
        let views: Vec<ExpertLookup<'_>> = expert::all(&project, &global, &lines, &rows, here)
            .into_iter()
            .filter_map(|f| {
                Some(match f {
                    Found::Project(x) => ExpertLookup::Project {
                        expert: self.expert_text_view(
                            &index,
                            x.id(),
                            x.added,
                            x.def_ev,
                            x.rev(),
                            reveal,
                        )?,
                        copies: self.expert_copies(&index, x.id(), &folds),
                    },
                    Found::Global(x) => ExpertLookup::Global(self.expert_text_view(
                        &index,
                        x.id(),
                        x.added,
                        x.def_ev,
                        x.rev(),
                        reveal,
                    )?),
                    Found::Elsewhere(e) => ExpertLookup::Elsewhere(e),
                })
            })
            .collect();
        out.clear();
        // Wire views hold only serializable data and a `Vec` writer cannot fail.
        let _ = serde_json::to_writer(out, &views);
        Ok(())
    }
}

/// Charter HTML per charter event of `events`, rendered once each.
fn rendered<'a>(
    events: impl Iterator<Item = &'a ProjectEvent>,
    render: &mut dyn FnMut(&str) -> Arc<str>,
) -> HashMap<ProjectEventId, Arc<str>> {
    events
        .filter_map(|e| Some((e.id, render(charter_text(e)?))))
        .collect()
}
