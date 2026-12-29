//! One save of an expert over several projects (expert-projects D5): every check first, then the
//! writes, then one result per project.

use pernix_model::text::check_reason;
use pernix_model::wire::{
    DEFAULT_GIT, Did, ExpertReason, ExpertSave, ExpertSaveCode, ExpertSaveRefusal, ExpertSaved,
    ProjectChange, ProjectCommand, ProjectRefusal, ProjectSaved, ReasonView, SaveCode,
};
use pernix_model::{
    Actor, Channel, ExpertDef, ExpertMark, IdemKey, Millis, ProjectEvent, ProjectEventId,
    ProjectKey, ProjectOp, RoleAgent, mark_of,
};
use pernix_rules::project::{self as rules, Place, expert_def, expert_shape, own_model_set};

use crate::core::{Core, CoreError, RepoState, Slot};
use crate::expert_sync::{held, version};
use crate::project::{project_of, refused};

/// What a save does in one project.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Keep,
    Edit,
    /// Edit of a held copy (D4): its text waits in the local store.
    EditHeld,
    GitOff,
    /// Removal of a copy in git.
    RemoveGit,
    RemoveLocal,
    AddGit,
    AddLocal,
    GitOn,
}

impl Act {
    fn did(self) -> Did {
        match self {
            Act::Keep => Did::Unchanged,
            Act::Edit | Act::EditHeld => Did::Edited,
            Act::GitOff => Did::GitOff,
            Act::RemoveGit | Act::RemoveLocal => Did::Removed,
            Act::AddGit | Act::AddLocal => Did::Added,
            Act::GitOn => Did::GitOn,
        }
    }

    /// The expert leaves git or the project: goes before an edit of the same save (R3.4).
    fn leaves(self) -> bool {
        matches!(self, Act::GitOff | Act::RemoveGit | Act::RemoveLocal)
    }

    /// A place choice of the save, not an edit alone.
    fn places(self) -> bool {
        !matches!(self, Act::Keep | Act::Edit | Act::EditHeld)
    }
}

/// One live copy before the save.
struct LiveCopy {
    project: ProjectKey,
    git: bool,
    held: bool,
}

impl LiveCopy {
    fn removal(&self) -> Act {
        if self.git {
            Act::RemoveGit
        } else {
            Act::RemoveLocal
        }
    }

    /// What a save without a place choice for this copy does.
    fn unplaced(&self, edit: bool) -> Act {
        match (edit, self.held) {
            (false, _) => Act::Keep,
            (true, true) => Act::EditHeld,
            (true, false) => Act::Edit,
        }
    }
}

#[derive(Clone)]
struct Row {
    project: ProjectKey,
    act: Act,
    /// The copy is in git before the save.
    git: bool,
    code: SaveCode,
    reason: Option<ReasonView>,
    /// Id of the line that tells how many repos hold the change.
    line: Option<ProjectEventId>,
}

/// The text a line gets, and the edit it comes from: the mark of a place line names it.
struct Text {
    def: ExpertDef,
    rev: ProjectEventId,
    at: Millis,
    by: Actor,
}

impl Text {
    fn of(e: &ProjectEvent) -> Option<Self> {
        let (at, rev) = version(e);
        let by = match mark_of(e) {
            Some(ExpertMark::On { by, .. }) => by,
            _ => e.by,
        };
        Some(Self {
            def: expert_def(e)?.clone(),
            rev,
            at,
            by,
        })
    }
}

/// The lines of one project in one part of a save.
struct Job {
    row: usize,
    local: Option<ProjectEvent>,
    /// Written only after `local` is stored (R3.9).
    git: Option<ProjectEvent>,
}

/// What became of a [`Job`].
struct Wrote {
    row: usize,
    /// One repo took the git line; without a git line, the local store took the local one.
    any: bool,
    /// Why a store that should have the line lacks it.
    miss: Option<ReasonView>,
}

/// Id, key, time and author of the lines of one part.
#[derive(Clone, Copy)]
struct Stamp {
    id: ProjectEventId,
    k: IdemKey,
    at: Millis,
    by: Actor,
}

impl Stamp {
    fn line(self, project: ProjectKey, op: ProjectOp, mark: Option<ExpertMark>) -> ProjectEvent {
        ProjectEvent {
            id: self.id,
            k: self.k,
            at: self.at,
            by: self.by,
            project,
            op,
            origin: mark.map(|m| m.to_string().into()),
        }
    }
}

/// Which repos of a project [`Core::repo_block`] asks about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    /// One repo that takes writes.
    Any,
    /// Every git repo takes writes: an edit follows a git off or a removal (D5).
    All,
    /// Every git repo can be read (D4).
    Read,
}

fn reason(code: ExpertReason, repo: Option<&str>, text: String) -> ReasonView {
    ReasonView {
        code,
        repo: repo.map(Into::into),
        text: text.into(),
    }
}

fn local_store() -> ReasonView {
    let text = "Pernix can't save on this computer. Check settings.json in its data folder";
    reason(ExpertReason::LocalStore, None, text.into())
}

fn write_failed(repo: Option<&str>) -> ReasonView {
    let text = match repo {
        Some(r) => format!("repo {r} could not be written. Pernix's log has the details"),
        None => "the repo could not be written. Pernix's log has the details".into(),
    };
    reason(ExpertReason::WriteFailed, repo, text)
}

fn name_reason(code: ExpertReason, name: &str) -> ReasonView {
    let text = match code {
        ExpertReason::NameTaken => format!("another expert there is already named \"{name}\""),
        _ => "the names of the other experts in the project can't be read now".into(),
    };
    reason(code, None, text)
}

fn refusal(code: ExpertSaveCode, projects: Vec<ProjectRefusal>) -> CoreError {
    CoreError::ExpertSave(ExpertSaveRefusal { code, projects })
}

/// Refuses with `code` when a project is concerned.
fn check(code: ExpertSaveCode, projects: Vec<ProjectRefusal>) -> Result<(), CoreError> {
    if projects.is_empty() {
        Ok(())
    } else {
        Err(refusal(code, projects))
    }
}

/// What an edit, an add or a git on waits for: the leaving projects that are not done.
fn place_first(rows: &[Row], open: &[usize]) -> ReasonView {
    let names = |removal: bool| {
        let of = open.iter().map(|&i| &rows[i]);
        of.filter(|r| (r.act != Act::GitOff) == removal)
            .map(|r| r.project.as_str())
            .collect::<Vec<_>>()
            .join(" and ")
    };
    let mut waits = Vec::new();
    let (off, removed) = (names(false), names(true));
    if !off.is_empty() {
        waits.push(format!("until git is off in {off}"));
    }
    if !removed.is_empty() {
        waits.push(format!("until the expert is removed from {removed}"));
    }
    let text = format!("waits {}", waits.join(" and "));
    reason(ExpertReason::PlaceFirst, None, text)
}

/// The rows of a save and the projects its checks still need.
#[derive(Default)]
struct Plan {
    rows: Vec<Row>,
    /// A git choice where the expert is not live.
    not_in: Vec<ProjectKey>,
    /// A removal where nothing readable names the expert: a closed repo may have it.
    unseen: Vec<ProjectKey>,
}

impl Plan {
    fn row(&mut self, project: ProjectKey, act: Act, git: bool) {
        self.rows.push(Row {
            project,
            act,
            git,
            code: SaveCode::Failed,
            reason: None,
            line: None,
        });
    }
}

impl Slot {
    /// The repo's name, its Orca id when it has none.
    fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.orca_id
        } else {
            &self.name
        }
    }
}

impl Core {
    /// `POST /api/experts/save` (expert-projects D5). `k` = the `Idempotency-Key`: every line of
    /// the save has it.
    // shortcut: a repeated key is a new save, task 10 of expert-projects finishes the first one
    pub fn expert_save(
        &mut self,
        save: &ExpertSave,
        k: IdemKey,
        actor: &Actor,
        _channel: Channel,
    ) -> Result<ExpertSaved, CoreError> {
        let expert = match save {
            ExpertSave::Save { expert, .. } => *expert,
            ExpertSave::Remove { expert, .. } => Some(*expert),
        };
        // Every expert command needs the same rights; the id plays no part in them.
        let who = ProjectCommand::RmExpert {
            expert: expert.unwrap_or(ProjectEventId::from_raw([0; 5])),
            reason: None,
        };
        rules::authorize(&who, actor).map_err(refused)?;
        if expert.is_some_and(|x| !self.line_keys().iter().any(|p| self.knows(p, x))) {
            return Err(CoreError::NoEntry("expert"));
        }
        let copies = expert.map_or_else(Vec::new, |x| self.copies(x));
        let base = expert.and_then(|x| self.newest_text(x)).and_then(Text::of);
        // `def`: the text of this save, a new expert's or an edit's.
        let (def, mut plan, why) = match save {
            ExpertSave::Save { projects, .. } => {
                let def = self.new_def(save, base.as_ref().map(|t| &t.def))?;
                let plan = self.save_plan(expert, &copies, projects, def.is_some())?;
                (def, plan, None)
            }
            ExpertSave::Remove {
                project, reason, ..
            } => {
                if reason.as_deref().is_some_and(|r| check_reason(r).is_err()) {
                    return Err(CoreError::BadRequest("reason"));
                }
                let plan = match (project, expert) {
                    (Some(p), Some(_)) => {
                        let change = [ProjectChange::Remove { project: *p }];
                        self.save_plan(expert, &copies, &change, false)?
                    }
                    _ => {
                        let mut plan = Plan::default();
                        for c in &copies {
                            plan.row(c.project, c.removal(), c.git);
                        }
                        plan
                    }
                };
                (None, plan, reason.as_deref())
            }
        };
        let editing = expert.is_some() && def.is_some();
        self.check_names(expert, &plan.rows, def.as_ref(), base.as_ref())?;
        let everywhere = matches!(save, ExpertSave::Remove { project: None, .. });
        self.check_writable(&plan, editing, everywhere)?;
        if matches!(save, ExpertSave::Save { .. }) {
            check_last(expert.is_none(), &copies, &plan.rows)?;
        }
        let not_in = plan.not_in.iter().map(|p| ProjectRefusal {
            project: *p,
            reason: None,
        });
        check(ExpertSaveCode::NotInProject, not_in.collect())?;
        if editing && copies.is_empty() && !plan.rows.iter().any(|r| r.act.places()) {
            return Err(CoreError::NoEntry("expert"));
        }

        let x = expert.map_or_else(|| self.fresh_project_id(), Ok)?;
        let rows = &mut plan.rows;
        let leaves_first = editing && rows.iter().any(|r| r.act.leaves());
        // Part A: git offs and removals with the text as it is now, before any new text (R3.4).
        let mut open = Vec::new();
        if leaves_first {
            let stamp = self.stamp(x, self.fresh_project_id()?, k, actor);
            let mut jobs = Vec::new();
            for (i, r) in rows.iter_mut().enumerate().filter(|(_, r)| r.act.leaves()) {
                match self.job(x, i, r, stamp, base.as_ref(), why) {
                    Ok(job) => jobs.push(job),
                    Err(reason) => {
                        r.reason = Some(reason);
                        open.push(i);
                    }
                }
            }
            for w in self.write_part(jobs, rows) {
                if w.any {
                    rows[w.row].code = SaveCode::Done;
                }
                if w.miss.is_some() {
                    open.push(w.row);
                    rows[w.row].reason = w.miss;
                }
            }
        }
        // Part B: the edit, adds and git on. A save that has no part A writes all here.
        let mut edit = None;
        let mut stored = false;
        if open.is_empty() {
            let id = expert.map_or_else(|| Ok(x), |_| self.fresh_project_id())?;
            let stamp = self.stamp(x, id, k, actor);
            edit = def.is_some().then_some(stamp.id);
            let text = match def {
                Some(def) => Some(Text {
                    def,
                    rev: stamp.id,
                    at: stamp.at,
                    by: stamp.by,
                }),
                None => base,
            };
            let mut jobs = Vec::new();
            let mut late = Vec::new();
            for (i, r) in rows.iter().enumerate() {
                // After part A a project without git gets the edit as any local copy does.
                let after = Row {
                    act: Act::Edit,
                    git: false,
                    ..r.clone()
                };
                let row = match r.act {
                    Act::Keep => continue,
                    Act::RemoveGit | Act::RemoveLocal if leaves_first => continue,
                    Act::GitOff if leaves_first => &after,
                    _ => r,
                };
                match self.job(x, i, row, stamp, text.as_ref(), why) {
                    Ok(job) => jobs.push(job),
                    Err(r) => late.push((i, r)),
                }
            }
            let wrote = self.write_part(jobs, rows);
            stored = editing && wrote.iter().any(|w| w.any);
            let unsaved = if stored {
                SaveCode::Later
            } else {
                SaveCode::Failed
            };
            for w in wrote {
                let row = &mut rows[w.row];
                let edits = matches!(row.act, Act::Edit | Act::EditHeld);
                if w.any && row.act == Act::EditHeld {
                    row.code = SaveCode::Later;
                    row.reason = self.repo_block(&row.project, Need::Read);
                } else if w.any {
                    row.code = SaveCode::Done;
                } else {
                    // A git off of part A stays done while the edit is in no store.
                    if edits || (stored && row.act == Act::GitOff) {
                        row.code = unsaved;
                    }
                    row.reason = w.miss;
                }
            }
            for (i, r) in late {
                if !rows[i].act.leaves() || stored {
                    rows[i].code = unsaved;
                }
                rows[i].reason = Some(r);
            }
            if leaves_first && !stored {
                let why = rows.iter().find_map(|r| r.reason.clone());
                for r in rows.iter_mut().filter(|r| r.act.leaves()) {
                    r.reason = r.reason.take().or_else(|| why.clone());
                }
            }
        } else {
            let wait = place_first(rows, &open);
            for r in rows
                .iter_mut()
                .filter(|r| r.act != Act::Keep && !r.act.leaves())
            {
                r.reason = Some(wait.clone());
            }
        }
        for r in rows.iter_mut().filter(|r| r.act == Act::Keep) {
            r.code = SaveCode::Done;
        }
        self.sync_experts();

        let nothing = !rows.iter().any(|r| r.code == SaveCode::Done) && !stored;
        if nothing && !rows.is_empty() {
            let projects = rows.iter_mut().map(|r| ProjectRefusal {
                project: r.project,
                reason: r.reason.take(),
            });
            return Err(refusal(ExpertSaveCode::NothingSaved, projects.collect()));
        }
        let projects: Vec<ProjectSaved> = plan
            .rows
            .into_iter()
            .map(|r| self.saved(x, r, edit))
            .collect();
        Ok(ExpertSaved {
            expert: x,
            complete: projects.iter().all(|p| p.code == SaveCode::Done) && (stored || !editing),
            edit_saved: editing.then_some(stored),
            projects,
        })
    }

    /// Something readable here places expert `x` in `key`, removed and git off included.
    fn knows(&self, key: &ProjectKey, x: ProjectEventId) -> bool {
        self.fold_of(key).experts.iter().any(|e| e.id() == x)
    }

    /// Every live copy of `x` here.
    fn copies(&self, x: ProjectEventId) -> Vec<LiveCopy> {
        let live = |project: ProjectKey| {
            let fold = self.fold_of(&project);
            let git = fold.live_experts().find(|e| e.id() == x)?.place == Place::Git;
            Some(LiveCopy {
                project,
                git,
                held: git && held(self, &project, x),
            })
        };
        self.line_keys().into_iter().filter_map(live).collect()
    }

    /// The definition this save makes from `base`, the newest text (R12.2). None: no edit.
    fn new_def(
        &self,
        save: &ExpertSave,
        base: Option<&ExpertDef>,
    ) -> Result<Option<ExpertDef>, CoreError> {
        let ExpertSave::Save {
            expert,
            name,
            description,
            instructions,
            agent,
            reason,
            ..
        } = save
        else {
            return Ok(None);
        };
        let named = name.is_some()
            || description.is_some()
            || instructions.is_some()
            || agent.is_some()
            || reason.is_some();
        if expert.is_some() && !named {
            return Ok(None);
        }
        if expert.is_some() && base.is_none() {
            return Err(CoreError::NoEntry("expert"));
        }
        let field = |new: &Option<Box<str>>, old: Option<&str>, what| {
            let text = new.as_deref().or(old).ok_or(CoreError::BadRequest(what))?;
            Ok::<Box<str>, CoreError>(text.into())
        };
        let def = expert_shape(
            &field(name, base.map(|d| d.name.as_str()), "name")?,
            &field(description, base.map(|d| &*d.description), "description")?,
            &field(instructions, base.map(|d| &*d.persona), "instructions")?,
            agent
                .or(base.map(|d| d.agent))
                .unwrap_or_else(RoleAgent::builtin),
            reason
                .as_deref()
                .or_else(|| base.and_then(|d| d.reason.as_deref())),
        )
        .map_err(refused)?;
        own_model_set(def.agent, base.map(|d| d.agent)).map_err(refused)?;
        // An edit that keeps the agent passes, also when it is no longer installed.
        if base.is_none_or(|d| d.agent.agent != def.agent.agent) {
            self.matrix
                .check(Some(def.agent.agent.as_str()), None, None, false)
                .map_err(|_| CoreError::BadRequest("agent"))?;
        }
        Ok(Some(def))
    }

    /// The rows of a save: each project it names, then each other live copy when it has an edit.
    fn save_plan(
        &self,
        expert: Option<ProjectEventId>,
        copies: &[LiveCopy],
        changes: &[ProjectChange],
        edit: bool,
    ) -> Result<Plan, CoreError> {
        let mut plan = Plan::default();
        let mut named: Vec<ProjectKey> = Vec::new();
        for change in changes {
            let (ProjectChange::Add { project, .. }
            | ProjectChange::Remove { project }
            | ProjectChange::Git { project, .. }) = change;
            if named.contains(project) {
                return Err(CoreError::BadRequest("projects"));
            }
            named.push(*project);
            let copy = copies.iter().find(|c| c.project == *project);
            let act = match (change, copy) {
                (ProjectChange::Add { git, .. }, None) => {
                    if git.unwrap_or(DEFAULT_GIT) {
                        Act::AddGit
                    } else {
                        Act::AddLocal
                    }
                }
                // What a held copy looks like may be wrong, so its choice is always written (D5).
                (ProjectChange::Add { git, .. }, Some(c)) if c.held => {
                    if git.unwrap_or(DEFAULT_GIT) {
                        Act::AddGit
                    } else {
                        Act::GitOff
                    }
                }
                (ProjectChange::Git { git: true, .. }, Some(c)) if c.held || !c.git => Act::GitOn,
                (ProjectChange::Git { git: false, .. }, Some(c)) if c.git => Act::GitOff,
                (ProjectChange::Git { .. }, None) => {
                    plan.not_in.push(*project);
                    continue;
                }
                (ProjectChange::Remove { .. }, None) => {
                    if !expert.is_some_and(|x| self.knows(project, x)) {
                        plan.unseen.push(*project);
                    }
                    Act::Keep
                }
                (ProjectChange::Remove { .. }, Some(c)) => c.removal(),
                (_, Some(c)) => c.unplaced(edit),
            };
            plan.row(*project, act, copy.is_some_and(|c| c.git));
        }
        if edit {
            for c in copies.iter().filter(|c| !named.contains(&c.project)) {
                plan.row(c.project, c.unplaced(true), c.git);
            }
        }
        Ok(plan)
    }

    /// `name-taken` (R8.1): the text's name in each project that is added, and in each that gets
    /// a new name.
    fn check_names(
        &self,
        expert: Option<ProjectEventId>,
        rows: &[Row],
        def: Option<&ExpertDef>,
        base: Option<&Text>,
    ) -> Result<(), CoreError> {
        let Some(name) = def.or_else(|| base.map(|t| &t.def)).map(|d| &d.name) else {
            return Ok(());
        };
        let renamed = def.is_some() && base.is_none_or(|b| b.def.name != *name);
        let taken = rows.iter().filter(|r| match r.act {
            Act::AddGit | Act::AddLocal => true,
            Act::GitOn => def.is_some(),
            Act::Edit | Act::EditHeld | Act::GitOff => renamed,
            Act::Keep | Act::RemoveGit | Act::RemoveLocal => false,
        });
        let taken =
            taken.filter(|r| rules::name_free(&self.fold_of(&r.project), name, expert).is_err());
        let hits = taken.map(|r| ProjectRefusal {
            project: r.project,
            reason: Some(name_reason(ExpertReason::NameTaken, name.as_str())),
        });
        check(ExpertSaveCode::NameTaken, hits.collect())
    }

    /// `not-writable` (R5.1, R5.2, R3.11). `everywhere`: a whole removal, whose copies of
    /// projects that are not here need no repo (R5.8).
    fn check_writable(
        &self,
        plan: &Plan,
        editing: bool,
        everywhere: bool,
    ) -> Result<(), CoreError> {
        let listed = |key: &ProjectKey| {
            let rows = &self.orca_projects.projects.rows;
            rows.iter().any(|p| *p.name == *key.as_str())
        };
        let mut hits = Vec::new();
        let mut look = |project: ProjectKey, block: Option<ReasonView>| {
            if block.is_some() {
                hits.push(ProjectRefusal {
                    project,
                    reason: block,
                });
            }
        };
        for r in plan.rows.iter().filter(|r| r.act.places()) {
            if everywhere && r.act == Act::RemoveLocal && !listed(&r.project) {
                continue;
            }
            let all = editing && matches!(r.act, Act::GitOff | Act::RemoveGit);
            let need = if all { Need::All } else { Need::Any };
            let block = self
                .repo_block(&r.project, need)
                .or_else(|| (r.act == Act::GitOff).then(|| self.no_machine(&r.project))?);
            look(r.project, block);
        }
        for p in plan.not_in.iter().chain(&plan.unseen) {
            look(*p, self.repo_block(p, Need::Any));
        }
        check(ExpertSaveCode::NotWritable, hits)
    }

    /// Why git can't be switched off in `key`: the `off` line names this computer, and the
    /// first repo written has no valid name for it (R3.11).
    fn no_machine(&self, key: &ProjectKey) -> Option<ReasonView> {
        let slot = &self.repos[*self.members(key).first()?];
        if slot.machine().is_some() {
            return None;
        }
        let (repo, id) = (slot.label(), &slot.orca_id);
        let text = format!(
            "repo {repo} has no valid name for this computer (git setting pernix.machine). Set one with: pernix repo login {id} --login <login> --machine <name>"
        );
        Some(reason(ExpertReason::ComputerNameMissing, Some(repo), text))
    }

    /// Why the repos of `key` don't meet `need`. A repo still opening goes first, a folder that
    /// is not git last (as `write_members`). [`Need::Any`] asks the repos the project writes to,
    /// the others every listed repo, as `all_readable` does.
    fn repo_block(&self, key: &ProjectKey, need: Need) -> Option<ReasonView> {
        if !self.project_known(key) {
            let text = "the project is not on this computer".into();
            return Some(reason(ExpertReason::ProjectNotHere, None, text));
        }
        let writable = !self.members(key).is_empty();
        if need == Need::Any && writable {
            return None;
        }
        let snap = &self.orca_projects;
        let asked = |id: &str| need != Need::Any || project_of(snap, id) == Some(key.as_str());
        let mut worst: Option<(u8, ReasonView)> = None;
        for (id, slot) in self.repos_of(key).filter(|(id, _)| asked(id)) {
            let found = match slot {
                None => {
                    let text = format!("repo {id}: is not open");
                    Some((1, reason(ExpertReason::RepoClosed, Some(id), text)))
                }
                Some(i) => self.slot_block(i, need),
            };
            if let Some(f) = found
                && worst.as_ref().is_none_or(|w| f.0 < w.0)
            {
                worst = Some(f);
            }
        }
        if let Some((_, r)) = worst {
            return Some(r);
        }
        if need != Need::Any && !(writable && snap.projects.partial.is_none()) {
            let text = "Orca's list of repos is incomplete. Pernix waits for the full list.".into();
            return Some(reason(ExpertReason::RepoListIncomplete, None, text));
        }
        (!writable).then(|| {
            let text = "the project has no repo that Pernix can use here".into();
            reason(ExpertReason::NoRepo, None, text)
        })
    }

    /// Why slot `i` does not meet `need`, with its place in the order of [`Self::repo_block`].
    fn slot_block(&self, i: usize, need: Need) -> Option<(u8, ReasonView)> {
        let slot = &self.repos[i];
        let readable = slot.repo.is_some() && self.projects[i].unreadable.is_none();
        if (need == Need::Read && readable) || (need != Need::Any && slot.folder) {
            return None;
        }
        let (e, code) = self.write_refusal(i)?;
        let repo = slot.label();
        let text = match (code, e) {
            (ExpertReason::RepoOpening, _) => {
                format!("repo {repo} is still opening. Try again in a moment")
            }
            (ExpertReason::RepoReadOnly, _) => {
                format!("repo {repo} was written by a newer Pernix. Update Pernix on this computer")
            }
            (_, CoreError::Closed(text)) if code == ExpertReason::RepoClosed => text.into(),
            _ => format!("the project data in repo {repo} can't be read"),
        };
        let rank = match code {
            ExpertReason::RepoOpening => 0,
            _ if slot.state == RepoState::SkippedNotGit => 2,
            _ => 1,
        };
        Some((rank, reason(code, Some(repo), text)))
    }

    fn stamp(&self, x: ProjectEventId, id: ProjectEventId, k: IdemKey, by: &Actor) -> Stamp {
        Stamp {
            id,
            k,
            at: self.line_time(x),
            by: *by,
        }
    }

    /// The lines of `row` (D1). `text`: the text of the save, else the newest one here. Err: the
    /// copy gets the edit later, with the reason.
    fn job(
        &self,
        x: ProjectEventId,
        i: usize,
        row: &Row,
        stamp: Stamp,
        text: Option<&Text>,
        why: Option<&str>,
    ) -> Result<Job, ReasonView> {
        let key = row.project;
        let fold = self.fold_of(&key);
        let copy = fold.live_experts().find(|e| e.id() == x);
        let block = |t: &Text| {
            let name = t.def.name.as_str();
            Some((self.name_block(&fold, &key, copy?, name)?, name.to_owned()))
        };
        let removal = |mark: Option<ExpertMark>| {
            let op = ProjectOp::Expert {
                expert: Some(x),
                def: None,
                reason: why.map(Into::into),
            };
            stamp.line(key, op, mark)
        };
        let edit = || {
            let op = ProjectOp::Expert {
                expert: Some(x),
                def: text.map(|t| t.def.clone()),
                reason: None,
            };
            stamp.line(key, op, None)
        };
        // A place line. The first line of the project is an add line, so that an older pernixd
        // sees the expert (R11.2).
        let on = |git: bool| {
            // A copy whose name blocks the newest text keeps its own (R8.3).
            let own = copy.and_then(|c| Text::of(c.def_ev));
            let text = match text {
                Some(t) if t.rev != stamp.id && block(t).is_some() => own.as_ref(),
                t => t,
            };
            let adds = |e: &ProjectEvent| {
                e.project == key
                    && e.id == x
                    && matches!(e.op, ProjectOp::Expert { expert: None, .. })
            };
            let known = row.act == Act::GitOff
                || crate::project::all(&self.projects).any(adds)
                || (!git && self.settings.local_experts.iter().any(adds));
            let op = ProjectOp::Expert {
                expert: known.then_some(x),
                def: text.map(|t| t.def.clone()),
                reason: None,
            };
            // The line of a new expert is the edit itself and needs no mark.
            let mark = text.filter(|_| stamp.id != x).map(|t| ExpertMark::On {
                rev: t.rev,
                at: t.at,
                by: t.by,
            });
            let mut line = stamp.line(key, op, mark);
            if !known {
                line.id = x;
            }
            line
        };
        let (local, git) = match row.act {
            Act::Keep => (None, None),
            Act::Edit => {
                if let Some((code, name)) = text.and_then(block)
                    && !(row.git && code == ExpertReason::NamesUnreadable)
                {
                    return Err(name_reason(code, &name));
                }
                if row.git {
                    (None, Some(edit()))
                } else {
                    (Some(edit()), None)
                }
            }
            Act::EditHeld => (Some(edit()), None),
            Act::GitOff => {
                let here = on(false);
                // `check_writable` found a name in the first repo written.
                let slot = self.members(&key).first().map(|&m| &self.repos[m]);
                let machine = slot
                    .and_then(|s| s.machine())
                    .ok_or_else(|| write_failed(None))?;
                let off = removal(Some(ExpertMark::Off { machine }));
                (Some(here), Some(off))
            }
            Act::RemoveGit => (None, Some(removal(None))),
            Act::RemoveLocal => (Some(removal(None)), None),
            Act::AddGit | Act::GitOn => (None, Some(on(true))),
            Act::AddLocal => (Some(on(false)), None),
        };
        Ok(Job { row: i, local, git })
    }

    /// Writes the lines of one part: the local store first, in one write, then each repo, then
    /// the local line of each removal from git (D5).
    fn write_part(&mut self, jobs: Vec<Job>, rows: &mut [Row]) -> Vec<Wrote> {
        let now = self.cfg.clock.now();
        let local: Vec<ProjectEvent> = jobs.iter().filter_map(|j| j.local.clone()).collect();
        let saved = local.is_empty() || self.store_local(local);
        let mut removed = Vec::new();
        let mut out = Vec::new();
        for job in jobs {
            let row = &mut rows[job.row];
            let mut wrote = Wrote {
                row: job.row,
                any: false,
                miss: None,
            };
            if job.local.is_some() && !saved {
                wrote.miss = Some(local_store());
                out.push(wrote);
                continue;
            }
            wrote.any = job.git.is_none();
            if let Some(line) = job.git {
                row.line = Some(line.id);
                let members = self.members(&row.project);
                if members.is_empty() {
                    wrote.miss = self.repo_block(&row.project, Need::Any);
                }
                for m in members {
                    if self.append_to(m, vec![line.clone()], now).is_ok() {
                        wrote.any = true;
                    } else if wrote.miss.is_none() {
                        wrote.miss = Some(write_failed(Some(self.repos[m].label())));
                    }
                }
                if wrote.any && row.act == Act::RemoveGit {
                    removed.push(line);
                }
            }
            if wrote.any || job.local.is_some() {
                self.log.project(&row.project);
            }
            out.push(wrote);
        }
        // For the hold of D4. A failure is logged and the removal stays done (L7).
        if !removed.is_empty() {
            self.store_local(removed);
        }
        out
    }

    /// The answer for one project, as it is after the save. `edit`: id of the save's edit.
    fn saved(&self, x: ProjectEventId, row: Row, edit: Option<ProjectEventId>) -> ProjectSaved {
        let fold = self.fold_of(&row.project);
        let state = fold.experts.iter().find(|e| e.id() == x);
        // The sync after the writes can have brought the edit already.
        let there = state.is_some_and(|e| e.live() && Some(e.rev()) == edit);
        let (code, reason) = match row.code {
            SaveCode::Later if there => (SaveCode::Done, None),
            code => (code, row.reason),
        };
        let git = state.and_then(|e| match e.place {
            Place::Git => Some(true),
            Place::Local => Some(false),
            Place::Off { .. } | Place::Removed => None,
        });
        let in_repos =
            row.act != Act::Keep && (row.git || matches!(row.act, Act::AddGit | Act::GitOn));
        let members = if in_repos {
            self.members(&row.project)
        } else {
            Vec::new()
        };
        let line = row.line.or(edit);
        ProjectSaved {
            project: row.project,
            did: row.act.did(),
            code,
            reason,
            git,
            text_in_repo: state.is_some_and(rules::ExpertState::text_in_repo),
            held: line.map_or(0, |id| self.held(&members, row.project, id)),
            repos: u32::try_from(members.len()).unwrap_or(u32::MAX),
        }
    }
}

/// `no-project`: a new expert names none, or the save takes the last one away (R4.7).
fn check_last(new: bool, copies: &[LiveCopy], rows: &[Row]) -> Result<(), CoreError> {
    let gone: Vec<&Row> = rows
        .iter()
        .filter(|r| matches!(r.act, Act::RemoveGit | Act::RemoveLocal))
        .collect();
    let added = rows
        .iter()
        .any(|r| matches!(r.act, Act::AddGit | Act::AddLocal));
    if added || (!new && (gone.is_empty() || gone.len() < copies.len())) {
        return Ok(());
    }
    let projects = gone.iter().map(|r| ProjectRefusal {
        project: r.project,
        reason: None,
    });
    Err(refusal(ExpertSaveCode::NoProject, projects.collect()))
}
