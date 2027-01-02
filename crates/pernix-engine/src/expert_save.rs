//! One save of an expert over several projects (expert-projects D5): every check first, then the
//! writes, then one result per project.

use pernix_model::text::check_reason;
use pernix_model::wire::{
    DEFAULT_GIT, Did, ExpertReason, ExpertSave, ExpertSaveCode, ExpertSaveRefusal, ExpertSaved,
    ProjectChange, ProjectCommand, ProjectRefusal, ProjectSaved, ProjectWriteResult, ReasonView,
    SaveCode,
};
use pernix_model::{
    Actor, ExpertDef, ExpertMark, IdemKey, Millis, ProjectEvent, ProjectEventId, ProjectKey,
    ProjectOp, RoleAgent, RuleError, mark_of,
};
use pernix_rules::project::{
    self as rules, Fold, Place, expert_def, expert_id, expert_shape, line_order, own_model_set,
    text_version,
};

use crate::core::{Core, CoreError, RepoState, Slot};
use crate::expert_sync::{carried, held, is_place};
use crate::project::{all, global_fold, line_key, project_of, refused};
use crate::settings;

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
    /// The place line an earlier try with the same key stored.
    found: Option<ProjectEvent>,
}

/// A place line that an earlier try with the same key stored in one project.
struct Found {
    line: ProjectEvent,
    /// A repo has it.
    in_repo: bool,
    /// The expert was in git there, so the repos need the line too.
    from_git: bool,
}

impl Found {
    /// What the earlier try did, None when `change` asks for something else.
    fn act(&self, change: &ProjectChange) -> Option<Act> {
        let here = expert_def(&self.line).is_some();
        let off = matches!(mark_of(&self.line), Some(ExpertMark::Off { .. }));
        match change {
            ProjectChange::Add { git, .. } if git.unwrap_or(DEFAULT_GIT) => {
                (here && self.in_repo).then_some(Act::AddGit)
            }
            ProjectChange::Git { git: true, .. } => (here && self.in_repo).then_some(Act::GitOn),
            ProjectChange::Add { .. } if here && !self.in_repo && !self.from_git => {
                Some(Act::AddLocal)
            }
            ProjectChange::Add { .. } | ProjectChange::Git { .. } => {
                (off || (here && !self.in_repo)).then_some(Act::GitOff)
            }
            ProjectChange::Remove { .. } if here || off => None,
            ProjectChange::Remove { .. } if self.from_git => Some(Act::RemoveGit),
            ProjectChange::Remove { .. } => Some(Act::RemoveLocal),
        }
    }
}

/// What earlier tries with the same key stored (R12.8).
struct Prior {
    x: ProjectEventId,
    /// `(at, id)` of the save's edit, None while its text is in no store.
    edit: Option<(Millis, ProjectEventId)>,
    places: Vec<Found>,
    /// Every project with a line of the save.
    projects: Vec<ProjectKey>,
    /// Projects without a place line of the save where somebody chose a place after its first
    /// line: the save makes no choice there any more.
    later: Vec<ProjectKey>,
}

fn conflict() -> CoreError {
    CoreError::Rule(RuleError::IdempotencyConflict)
}

/// `e` is a place line of `x` in `key`.
fn places_in(e: &ProjectEvent, key: &ProjectKey, x: ProjectEventId) -> bool {
    e.project == *key && expert_id(e) == Some(x) && is_place(e)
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
        let (at, rev) = text_version(e);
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
pub(crate) enum Need {
    /// One repo that takes writes.
    Any,
    /// Every git repo takes writes: an edit follows a git off or a removal (D5).
    All,
    /// Every git repo can be read (D4).
    Read,
}

pub(crate) fn reason(code: ExpertReason, repo: Option<&str>, text: String) -> ReasonView {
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

/// Why `name` can't be used (R8.1, R5.3). `name-taken` names the other experts of `fold` that
/// have it. A refusal also gives their ids (D6): `with_id`. A copy's text (`list`, `show` and a
/// later result) names the expert only.
fn name_reason(
    code: ExpertReason,
    fold: &Fold<'_>,
    own: Option<ProjectEventId>,
    name: &str,
    with_id: bool,
) -> ReasonView {
    let holders: Vec<String> = fold
        .live_experts()
        .filter(|e| Some(e.id()) != own)
        .filter_map(|e| {
            let d = e.def().filter(|d| d.name.same(name))?;
            Some(format!("\"{}\" (id {})", d.name.as_str(), e.id()))
        })
        .collect();
    let text = match code {
        ExpertReason::NameTaken if with_id && !holders.is_empty() => {
            format!("another expert is already named {}", holders.join(" and "))
        }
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
    /// A removal, git off or add with git off of an expert this computer does not see in git,
    /// in a project Orca lists: every repo of it must be readable (R5.1, D5).
    unread: Vec<ProjectKey>,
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
            found: None,
        });
    }

    fn found(&mut self, f: &Found, act: Act) {
        let git = matches!(act, Act::GitOff | Act::RemoveGit);
        self.row(f.line.project, act, git);
        if let Some(r) = self.rows.last_mut() {
            r.line = Some(f.line.id);
            r.found = Some(f.line.clone());
        }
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
    /// the save has it, and a repeated key finishes only what is missing (R12.8).
    pub fn expert_save(
        &mut self,
        save: &ExpertSave,
        k: IdemKey,
        actor: &Actor,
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
        if let Some(x) = expert {
            let saves = matches!(save, ExpertSave::Save { .. });
            if saves && self.settings.experts_bad && !self.made_in_project(x) {
                return Err(CoreError::Unavailable("experts"));
            }
            // A global expert is saved here only to go into projects (D7).
            let moves = matches!(save, ExpertSave::Save { projects, .. } if !projects.is_empty());
            let known = self.line_keys().iter().any(|p| self.knows(p, x));
            if !known && !(moves && self.is_global(x)) {
                return Err(CoreError::NoEntry("expert"));
            }
        }
        let prior = self.prior(save, k)?;
        let target = expert.or_else(|| prior.as_ref().map(|p| p.x));
        let saved_edit = prior.as_ref().and_then(|p| p.edit);
        let copies = target.map_or_else(Vec::new, |x| self.copies(x));
        let whole = matches!(save, ExpertSave::Remove { project: None, .. });
        if whole
            && prior.is_none()
            && copies.is_empty()
            && target.is_some_and(|x| self.is_global(x))
        {
            return Err(CoreError::NoEntry("expert"));
        }
        let base = target.and_then(|x| self.newest_text(x)).and_then(Text::of);
        // `def`: the text of this save, a new expert's or an edit's.
        let (def, mut plan, why) = match save {
            ExpertSave::Save { projects, .. } => {
                let def = match saved_edit {
                    Some(_) => None,
                    None => self.new_def(save, base.as_ref().map(|t| &t.def))?,
                };
                let edit = def.is_some() || (expert.is_some() && saved_edit.is_some());
                let plan = self.save_plan(expert, &copies, projects, edit, prior.as_ref())?;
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
                        self.save_plan(expert, &copies, &change, false, prior.as_ref())?
                    }
                    _ => {
                        let mut plan = Plan::default();
                        for f in prior.iter().flat_map(|p| &p.places) {
                            let project = f.line.project;
                            let act = f.act(&ProjectChange::Remove { project });
                            plan.found(f, act.ok_or_else(conflict)?);
                        }
                        let done = |c: &&LiveCopy| {
                            let mut places = prior.iter().flat_map(|p| &p.places);
                            !places.any(|f| f.line.project == c.project)
                        };
                        for c in copies.iter().filter(done) {
                            let later =
                                prior.as_ref().is_some_and(|p| p.later.contains(&c.project));
                            let act = if later { Act::Keep } else { c.removal() };
                            plan.row(c.project, act, c.git);
                        }
                        plan.rows
                            .sort_by(|a, b| a.project.as_str().cmp(b.project.as_str()));
                        // A local copy removed while a repo of its listed project can't be read:
                        // done, and the reason says which repo may still hold the expert (R4.5).
                        for r in plan.rows.iter_mut().filter(|r| r.act == Act::RemoveLocal) {
                            if self.listed(&r.project) && !self.all_readable(&r.project) {
                                r.reason = self.repo_block(&r.project, Need::Read);
                            }
                        }
                        plan
                    }
                };
                (None, plan, reason.as_deref())
            }
        };
        // The edit is still to be written; `editing`: the save has one.
        let missing = expert.is_some() && def.is_some();
        let editing = expert.is_some() && (missing || saved_edit.is_some());
        if missing && plan.rows.iter().any(|r| self.edit_conflicts(r)) {
            return Err(conflict());
        }
        self.check_names(target, &plan.rows, def.as_ref(), base.as_ref())?;
        self.check_writable(&plan, missing, whole)?;
        if matches!(save, ExpertSave::Save { .. }) {
            check_last(target.is_none(), &copies, &plan.rows)?;
        }
        let not_in = plan.not_in.iter().map(|p| ProjectRefusal {
            project: *p,
            reason: None,
        });
        check(ExpertSaveCode::NotInProject, not_in.collect())?;
        if missing && copies.is_empty() && !plan.rows.iter().any(|r| r.act.places()) {
            return Err(CoreError::NoEntry("expert"));
        }

        let x = target.map_or_else(|| self.fresh_project_id(), Ok)?;
        let rows = &mut plan.rows;
        let leaves_first = missing && rows.iter().any(|r| r.act.leaves());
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
        let mut edit = saved_edit.filter(|_| editing).map(|(_, id)| id);
        let mut stored = edit.is_some();
        if open.is_empty() {
            let id = target.map_or_else(|| Ok(x), |_| self.fresh_project_id())?;
            let stamp = self.stamp(x, id, k, actor);
            edit = edit.or_else(|| def.is_some().then_some(stamp.id));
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
                    found: None,
                    ..r.clone()
                };
                let row = match r.act {
                    Act::Keep => continue,
                    // `sync_experts` brings a stored edit to the copies that lack it.
                    Act::Edit | Act::EditHeld if !missing => continue,
                    Act::RemoveGit | Act::RemoveLocal if leaves_first => continue,
                    // Somebody can have removed the copy since an earlier try.
                    Act::GitOff if leaves_first => {
                        let here = |c: &LiveCopy| c.project == r.project && !c.git;
                        if !self.copies(x).iter().any(here) {
                            continue;
                        }
                        &after
                    }
                    _ => r,
                };
                match self.job(x, i, row, stamp, text.as_ref(), why) {
                    Ok(job) => jobs.push(job),
                    Err(r) => late.push((i, r)),
                }
            }
            let wrote = self.write_part(jobs, rows);
            stored |= missing && wrote.iter().any(|w| w.any);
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
        if prior.is_some() {
            // The lines of the first try for the repos that lack them, with its rule for text.
            for key in rows.iter().map(|r| r.project) {
                let members = self.members(&key);
                self.repair(&key, &members);
            }
        }
        self.sync_experts();
        if let Some(edit) = saved_edit {
            let edits = |r: &&mut Row| matches!(r.act, Act::Edit | Act::EditHeld);
            for r in rows.iter_mut().filter(edits) {
                r.reason = self.behind(x, &r.project, edit);
                r.code = if r.reason.is_some() {
                    SaveCode::Later
                } else {
                    SaveCode::Done
                };
            }
        }

        let nothing = !rows.iter().any(|r| r.code == SaveCode::Done) && !stored;
        if nothing && !rows.is_empty() {
            let projects = rows.iter_mut().map(|r| ProjectRefusal {
                project: r.project,
                reason: r.reason.take(),
            });
            return Err(refusal(ExpertSaveCode::NothingSaved, projects.collect()));
        }
        let mut projects: Vec<ProjectSaved> = plan
            .rows
            .into_iter()
            .map(|r| self.saved(x, r, edit))
            .collect();
        // Last: the global expert ends, or gets the edit while it stays (D5 step 3, D7).
        let added = added(save);
        let ends = if whole {
            projects.iter().all(|p| p.code == SaveCode::Done)
        } else {
            let row = |key: &ProjectKey| projects.iter().find(|p| p.project == *key);
            // Somebody can have removed every copy since an earlier try: then the global one stays.
            added
                .iter()
                .any(|p| row(p).is_some_and(|r| r.git.is_some()))
                && added
                    .iter()
                    .all(|p| row(p).is_some_and(|r| r.code == SaveCode::Done))
        };
        let global = if ends {
            self.end_global(x, k, actor, why)
        } else {
            !(editing && stored) || self.edit_global(x)
        };
        if !global {
            for p in &mut projects {
                p.reason = p.reason.take().or_else(|| Some(local_store()));
            }
        }
        Ok(ExpertSaved {
            expert: x,
            complete: global
                && projects.iter().all(|p| p.code == SaveCode::Done)
                && (stored || !editing),
            edit_saved: editing.then_some(stored),
            projects,
        })
    }

    fn is_global(&self, x: ProjectEventId) -> bool {
        let fold = global_fold(&self.settings.experts);
        fold.live_experts().any(|e| e.id() == x)
    }

    /// A line here shows that `x` was made in a project: a global expert has only marked add
    /// lines there (D1).
    fn made_in_project(&self, x: ProjectEventId) -> bool {
        let mut lines = all(&self.projects).chain(&self.settings.local_experts);
        lines.any(|e| {
            e.id == x
                && mark_of(e).is_none()
                && matches!(e.op, ProjectOp::Expert { expert: None, .. })
        })
    }

    /// Ends the global expert `x` (D7). False when the line is not stored: it stays, and the same
    /// key ends it.
    fn end_global(&mut self, x: ProjectEventId, k: IdemKey, by: &Actor, why: Option<&str>) -> bool {
        if !self.is_global(x) {
            return true;
        }
        let Ok(id) = self.fresh_project_id() else {
            return false;
        };
        let op = ProjectOp::Expert {
            expert: Some(x),
            def: None,
            reason: why.map(Into::into),
        };
        let line = self
            .stamp(x, id, k, by)
            .line(settings::global_key(), op, None);
        self.store_global(line)
    }

    /// Brings the stored edit to the global expert `x` while it stays (D7). False when it is not
    /// stored. As a copy whose new name is taken (R8.3), a global one keeps its text then.
    fn edit_global(&mut self, x: ProjectEventId) -> bool {
        let fold = global_fold(&self.settings.experts);
        let Some(own) = fold.live_experts().find(|e| e.id() == x) else {
            return true;
        };
        let Some(src) = self.newest_text(x) else {
            return true;
        };
        let taken =
            expert_def(src).is_some_and(|d| rules::name_free(&fold, &d.name, Some(x)).is_err());
        if taken || text_version(src) <= text_version(own.def_ev) {
            return true;
        }
        let line = carried(src, settings::global_key(), x);
        self.store_global(line)
    }

    fn store_global(&mut self, line: ProjectEvent) -> bool {
        let mut next = self.settings.clone();
        let ok =
            settings::push_expert(&mut next, line).is_some() && self.save_settings(next).is_ok();
        if ok {
            self.log.resync();
        } else {
            eprintln!("pernixd: global expert not saved");
        }
        ok
    }

    /// The lines with key `k`. Err: they are not of this save, or it asks for something else now.
    fn prior(&self, save: &ExpertSave, k: IdemKey) -> Result<Option<Prior>, CoreError> {
        // One key space with the commands of a project and of the global experts.
        let mut global = self.settings.experts.iter().filter(|e| e.k == k);
        let repo = all(&self.projects).map(|e| (e, true));
        let local = self.settings.local_experts.iter().map(|e| (e, false));
        let lines: Vec<_> = repo.chain(local).filter(|(e, _)| e.k == k).collect();
        let Some(&(first, _)) = lines.first() else {
            // The save writes its global line last, so one alone is of another command.
            return global.next().map_or(Ok(None), |_| Err(conflict()));
        };
        let x = expert_id(first).ok_or_else(conflict)?;
        // The local copy of a git off repeats an older text: its mark has an older time.
        let edit = lines.iter().map(|(e, _)| *e);
        let edit = edit
            .filter(|e| expert_def(e).is_some() && text_version(e).0 == e.at)
            .max_by_key(|e| text_version(e));
        let made_new = edit.is_some_and(|e| text_version(e).1 == x);
        let (same, why) = match save {
            ExpertSave::Save { expert, .. } => {
                let def = edit.and_then(expert_def);
                let text = def.is_none() || shape(save, expert.and(def))?.as_ref() == def;
                (
                    text && expert.map_or(made_new, |id| id == x && !made_new),
                    None,
                )
            }
            ExpertSave::Remove { expert, reason, .. } => (
                *expert == x && lines.iter().all(|(e, _)| expert_def(e).is_none()),
                reason.as_deref(),
            ),
        };
        let of_save = |e: &ProjectEvent| match &e.op {
            ProjectOp::Expert {
                def: None, reason, ..
            } => reason.as_deref() == why,
            _ => true,
        };
        let ours = |e: &ProjectEvent| expert_id(e) == Some(x) && of_save(e);
        // The global line of the save: its edit, or the end of the global expert.
        let ends =
            matches!(save, ExpertSave::Remove { project: None, .. }) || !added(save).is_empty();
        let last = |e: &ProjectEvent| match expert_def(e) {
            Some(_) => edit.is_some_and(|own| text_version(own).1 == e.id),
            None => ends,
        };
        if !same || !lines.iter().all(|(e, _)| ours(e)) || !global.all(|e| ours(e) && last(e)) {
            return Err(conflict());
        }
        let mut places: Vec<Found> = Vec::new();
        for &(e, in_repo) in lines.iter().filter(|(e, _)| is_place(e)) {
            if places.iter().all(|f| f.line.project != e.project) {
                let was = self.newest_place(&e.project, x);
                let left =
                    was.is_some_and(|p| expert_def(p).is_some() && line_order(p) < line_order(e));
                // The `on` line can have arrived after the save. A held copy, whose git off can
                // look like an add, has an older local place line (D4). A removal after a local
                // line with text was the removal of that local copy.
                let own = self.settings.local_experts.iter();
                let own =
                    own.filter(|p| places_in(p, &e.project, x) && line_order(p) < line_order(e));
                let own = own.max_by_key(|p| line_order(p));
                let left = left
                    && match expert_def(e) {
                        Some(_) => own.is_some(),
                        None => own.is_none_or(|p| expert_def(p).is_none()),
                    };
                places.push(Found {
                    line: e.clone(),
                    in_repo,
                    from_git: in_repo || left,
                });
            }
        }
        let oldest = lines.iter().map(|(e, _)| line_order(e)).min();
        let later = all(&self.projects).chain(&self.settings.local_experts);
        let later = later
            .filter(|e| places_in(e, &e.project, x) && Some(line_order(e)) > oldest)
            .map(|e| e.project)
            .filter(|p| places.iter().all(|f| f.line.project != *p))
            .collect();
        Ok(Some(Prior {
            x,
            edit: edit.map(text_version),
            places,
            later,
            projects: lines.iter().map(|(e, _)| e.project).collect(),
        }))
    }

    /// The newest place line of `x` in the repos of `key`.
    fn newest_place(&self, key: &ProjectKey, x: ProjectEventId) -> Option<&ProjectEvent> {
        all(&self.projects)
            .filter(|e| places_in(e, key, x))
            .max_by_key(|e| line_order(e))
    }

    /// A stored place line that forbids writing the missing edit: it is of a save without one,
    /// or a newer choice put the expert in git again where this save took it out (R12.8), or the
    /// expert is in git there and no repo has the removal: the text would go to these repos.
    fn edit_conflicts(&self, r: &Row) -> bool {
        let Some(line) = &r.found else {
            return false;
        };
        let newest = expert_id(line).and_then(|x| self.newest_place(&r.project, x));
        let in_git = newest.filter(|p| expert_def(p).is_some());
        let unheld = r.act == Act::RemoveLocal && self.all_readable(&r.project);
        !r.act.leaves() || in_git.is_some_and(|p| unheld || line_order(p) > line_order(line))
    }

    /// Why the live copy of `x` in `key` lacks the stored `edit`, None when it has it.
    fn behind(
        &self,
        x: ProjectEventId,
        key: &ProjectKey,
        edit: (Millis, ProjectEventId),
    ) -> Option<ReasonView> {
        let fold = self.fold_of(key);
        let name = self.newest_text(x).and_then(expert_def)?.name.as_str();
        self.behind_in(&fold, x, key, edit, name)
    }

    /// [`Self::behind`] over the fold of `key` the caller has, and the newest text's `name`
    /// (expert-projects D4, D9): one rule for a save and for a read.
    pub(crate) fn behind_in(
        &self,
        fold: &Fold<'_>,
        x: ProjectEventId,
        key: &ProjectKey,
        edit: (Millis, ProjectEventId),
        name: &str,
    ) -> Option<ReasonView> {
        let copy = fold.live_experts().find(|e| e.id() == x)?;
        if text_version(copy.def_ev) >= edit {
            return None;
        }
        if copy.place == Place::Git && held(self, key, x) {
            return self.repo_block(key, Need::Read);
        }
        if let Some(code) = self.name_block(fold, key, copy, name) {
            return Some(name_reason(code, fold, Some(x), name, false));
        }
        if copy.place == Place::Local {
            return Some(local_store());
        }
        let closed = self.repo_block(key, Need::Any);
        closed.or_else(|| Some(write_failed(None)))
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
        let Some(def) = shape(save, base)? else {
            return Ok(None);
        };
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
        prior: Option<&Prior>,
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
            let mut places = prior.iter().flat_map(|p| &p.places);
            if let Some(f) = places.find(|f| f.line.project == *project) {
                plan.found(f, f.act(change).ok_or_else(conflict)?);
                continue;
            }
            let copy = copies.iter().find(|c| c.project == *project);
            let later = prior.filter(|p| p.later.contains(project));
            let leaves = matches!(
                change,
                ProjectChange::Remove { .. } | ProjectChange::Git { git: false, .. }
            );
            // The missing edit must not go to a repo this save wanted to leave (R12.8).
            if later.is_some_and(|p| edit && p.edit.is_none())
                && leaves
                && copy.is_some_and(|c| c.git)
            {
                return Err(conflict());
            }
            // Not in git here: only the local store or nothing would change, and a closed repo may
            // hold a newer `on` line. So every repo must be readable (R5.1, D5).
            let local_leave = expert.is_some()
                && !copy.is_some_and(|c| c.git)
                && match change {
                    ProjectChange::Remove { .. } => true,
                    ProjectChange::Git { git, .. } => !git,
                    ProjectChange::Add { git, .. } => !git.unwrap_or(DEFAULT_GIT),
                };
            if local_leave && self.listed(project) && !self.all_readable(project) {
                plan.unread.push(*project);
            }
            let act = match (change, copy) {
                (_, Some(c)) if later.is_some() => c.unplaced(edit),
                // The first try edited a copy there that somebody removed since.
                (ProjectChange::Add { .. } | ProjectChange::Git { .. }, None)
                    if prior.is_some_and(|p| p.projects.contains(project)) =>
                {
                    Act::Edit
                }
                (_, None) if later.is_some() => Act::Keep,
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
                    if !expert.is_some_and(|x| self.knows(project, x)) && !self.listed(project) {
                        plan.unseen.push(*project);
                    }
                    Act::Keep
                }
                (ProjectChange::Remove { .. }, Some(c)) => c.removal(),
                (_, Some(c)) => c.unplaced(edit),
            };
            plan.row(*project, act, copy.is_some_and(|c| c.git));
        }
        let mut places = prior.iter().flat_map(|p| &p.places);
        if places.any(|f| !named.contains(&f.line.project)) {
            return Err(conflict());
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
            Act::AddGit | Act::AddLocal | Act::GitOn if r.found.is_some() => false,
            Act::AddGit | Act::AddLocal | Act::GitOn => true,
            Act::Edit | Act::EditHeld | Act::GitOff => renamed,
            Act::Keep | Act::RemoveGit | Act::RemoveLocal => false,
        });
        let taken =
            taken.filter(|r| rules::name_free(&self.fold_of(&r.project), name, expert).is_err());
        let hits = taken.map(|r| ProjectRefusal {
            project: r.project,
            reason: Some(name_reason(
                ExpertReason::NameTaken,
                &self.fold_of(&r.project),
                expert,
                name.as_str(),
                true,
            )),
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
            if plan.unread.contains(&r.project)
                || (everywhere && r.act == Act::RemoveLocal && !self.listed(&r.project))
            {
                continue;
            }
            // A stored removal that no open repo has can be from git: a closed repo may tell.
            let stored = r.act == Act::RemoveLocal && r.found.is_some();
            let all = editing && (stored || matches!(r.act, Act::GitOff | Act::RemoveGit));
            let in_repo =
                |e: &ProjectEvent| self.projects.iter().any(|p| p.ids.contains(&line_key(e)));
            let written = r.found.as_ref().is_some_and(|e| {
                !matches!(r.act, Act::GitOff | Act::RemoveGit)
                    || (expert_def(e).is_none() && in_repo(e))
            });
            if written && !all {
                continue;
            }
            let need = if all { Need::All } else { Need::Any };
            let block = self.repo_block(&r.project, need).or_else(|| {
                (r.act == Act::GitOff && !written).then(|| self.no_machine(&r.project))?
            });
            look(r.project, block);
        }
        for p in plan.not_in.iter().filter(|p| !plan.unread.contains(p)) {
            look(*p, self.repo_block(p, Need::Any));
        }
        for p in &plan.unseen {
            look(*p, self.repo_block(p, Need::Any));
        }
        for p in &plan.unread {
            look(*p, self.repo_block(p, Need::Read));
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
            "repo {repo} ({id}) has no valid name for this computer (git setting pernix.machine). Set one with: pernix repo login {id} --login <login> --machine <name>"
        );
        Some(reason(ExpertReason::ComputerNameMissing, Some(repo), text))
    }

    /// Why the repos of `key` don't meet `need`. A repo still opening goes first, then one
    /// that failed, then one without a login or not scanned yet, a folder that is not git last. [`Need::Any`] asks the repos the project writes to,
    /// the others every listed repo, as `all_readable` does.
    pub(crate) fn repo_block(&self, key: &ProjectKey, need: Need) -> Option<ReasonView> {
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
            if let Some(f) = self.repo_miss(id, slot, need)
                && worst.as_ref().is_none_or(|w| f.0 < w.0)
            {
                worst = Some(f);
            }
        }
        if let Some((_, r)) = worst {
            return Some(r);
        }
        if need != Need::Any && !(writable && snap.projects.partial.is_none()) {
            let text = "Orca's list of repos is incomplete. Pernix waits for the full list".into();
            return Some(reason(ExpertReason::RepoListIncomplete, None, text));
        }
        (!writable).then(|| {
            let text = "the project has no repo that Pernix can use here".into();
            reason(ExpertReason::NoRepo, None, text)
        })
    }

    /// Why repo `id` does not meet `need`, as `slot_block`; without a slot it is not scanned yet.
    pub(crate) fn repo_miss(
        &self,
        id: &str,
        slot: Option<usize>,
        need: Need,
    ) -> Option<(u8, ReasonView)> {
        let Some(i) = slot else {
            let text = format!("repo {id}: is not open");
            return Some((2, reason(ExpertReason::RepoNotSetUp, Some(id), text)));
        };
        self.slot_block(i, need)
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
            (ExpertReason::RepoClosed | ExpertReason::RepoNotSetUp, CoreError::Closed(text)) => {
                text.into()
            }
            _ => format!("the project data in repo {repo} can't be read"),
        };
        let rank = match code {
            ExpertReason::RepoOpening => 0,
            _ if slot.state == RepoState::SkippedNotGit => 3,
            ExpertReason::RepoNotSetUp => 2,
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
            // A local copy whose name blocks the newest text keeps its own (R8.3). Git gets the
            // newest text or none (R3.1): its name is checked in `check_names`.
            let own = copy.and_then(|c| Text::of(c.def_ev));
            let text = match text {
                Some(t) if !git && t.rev != stamp.id && block(t).is_some() => own.as_ref(),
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
        let off = || {
            // `check_writable` found a name in the first repo written.
            let slot = self.members(&key).first().map(|&m| &self.repos[m]);
            let machine = slot.and_then(|s| s.machine());
            let machine = machine.ok_or_else(|| write_failed(None))?;
            Ok(removal(Some(ExpertMark::Off { machine })))
        };
        if let Some(e) = &row.found {
            let git = match row.act {
                // Only the local copy is stored: its `off` line has the same id and time.
                Act::GitOff if expert_def(e).is_some() => Some(ProjectEvent {
                    id: e.id,
                    at: e.at,
                    by: e.by,
                    ..off()?
                }),
                Act::GitOff | Act::RemoveGit => Some(e.clone()),
                _ => None,
            };
            let local = None;
            return Ok(Job { row: i, local, git });
        }
        let (local, git) = match row.act {
            Act::Keep => (None, None),
            Act::Edit => {
                if let Some((code, name)) = text.and_then(block)
                    && !(row.git && code == ExpertReason::NamesUnreadable)
                {
                    return Err(name_reason(code, &fold, Some(x), &name, false));
                }
                if row.git {
                    (None, Some(edit()))
                } else {
                    (Some(edit()), None)
                }
            }
            Act::EditHeld => (Some(edit()), None),
            Act::GitOff => (Some(on(false)), Some(off()?)),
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
                let id = line_key(&line);
                wrote.any = self.projects.iter().any(|p| p.ids.contains(&id));
                let members = self.members(&row.project);
                if members.is_empty() && !wrote.any {
                    wrote.miss = self.repo_block(&row.project, Need::Any);
                }
                for m in members {
                    if self.projects[m].ids.contains(&id) {
                        continue;
                    }
                    if self.append_to(m, vec![line.clone()], now).is_ok() {
                        wrote.any = true;
                    } else if wrote.miss.is_none() {
                        wrote.miss = Some(write_failed(Some(self.repos[m].label())));
                    }
                }
                let mut own = self.settings.local_experts.iter();
                if wrote.any && row.act == Act::RemoveGit && !own.any(|e| line_key(e) == id) {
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
        // A later `on` line can have brought the text of the edit (R12.10).
        let has_edit = |m: &&usize| {
            let mut lines = self.projects[**m].events.iter();
            lines.any(|e| {
                e.project == row.project
                    && expert_id(e) == Some(x)
                    && expert_def(e).is_some()
                    && Some(text_version(e).1) == edit
            })
        };
        let held = match row.line {
            Some(id) => self.held(&members, row.project, id),
            None => u32::try_from(members.iter().filter(has_edit).count()).unwrap_or(u32::MAX),
        };
        // The name the `off` line of this save carries in a repo (R3.6): never the setting.
        let computer = match (row.act, row.line) {
            (Act::GitOff, Some(id)) => self.members(&row.project).iter().find_map(|&m| {
                self.projects[m]
                    .events
                    .iter()
                    .filter(|e| e.project == row.project && e.id == id)
                    .find_map(|e| match mark_of(e) {
                        Some(ExpertMark::Off { machine }) => Some(machine.as_str().into()),
                        _ => None,
                    })
            }),
            _ => None,
        };
        ProjectSaved {
            project: row.project,
            did: row.act.did(),
            code,
            reason,
            git,
            text_in_repo: state.is_some_and(rules::ExpertState::text_in_repo),
            held,
            repos: u32::try_from(members.len()).unwrap_or(u32::MAX),
            computer,
        }
    }
}

/// `no-project`: a new expert names none, or the save takes the last one away (R4.7).
fn check_last(new: bool, copies: &[LiveCopy], rows: &[Row]) -> Result<(), CoreError> {
    let gone: Vec<&Row> = rows
        .iter()
        .filter(|r| r.found.is_none() && matches!(r.act, Act::RemoveGit | Act::RemoveLocal))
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

/// The projects `save` adds.
fn added(save: &ExpertSave) -> Vec<ProjectKey> {
    let ExpertSave::Save { projects, .. } = save else {
        return Vec::new();
    };
    let add = |c: &ProjectChange| match c {
        ProjectChange::Add { project, .. } => Some(*project),
        _ => None,
    };
    projects.iter().filter_map(add).collect()
}

/// The definition `save` asks for: its fields, else those of `base`. None: no edit.
fn shape(save: &ExpertSave, base: Option<&ExpertDef>) -> Result<Option<ExpertDef>, CoreError> {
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
    expert_shape(
        &field(name, base.map(|d| d.name.as_str()), "name")?,
        &field(description, base.map(|d| &*d.description), "description")?,
        &field(instructions, base.map(|d| &*d.persona), "instructions")?,
        agent
            .or(base.map(|d| d.agent))
            .unwrap_or_else(RoleAgent::builtin),
        // The reason belongs to this change only: an edit without one has none (rework 13).
        reason.as_deref(),
    )
    .map(Some)
    .map_err(refused)
}

/// The save that a project expert command is (expert-projects D11): add in `key`, an edit of all
/// copies, removal from `key` only. None for the other commands.
pub(crate) fn expert_save_of(key: &ProjectKey, cmd: &ProjectCommand) -> Option<ExpertSave> {
    Some(match cmd {
        ProjectCommand::AddExpert {
            name,
            description,
            instructions,
            agent,
            reason,
            git,
        } => ExpertSave::Save {
            expert: None,
            name: Some(name.clone()),
            description: Some(description.clone()),
            instructions: Some(instructions.clone()),
            agent: *agent,
            reason: reason.clone(),
            projects: vec![ProjectChange::Add {
                project: *key,
                git: *git,
            }],
        },
        ProjectCommand::EditExpert {
            expert,
            name,
            description,
            instructions,
            agent,
            reason,
        } => ExpertSave::Save {
            expert: Some(*expert),
            name: name.clone(),
            description: description.clone(),
            instructions: instructions.clone(),
            agent: *agent,
            reason: reason.clone(),
            projects: Vec::new(),
        },
        ProjectCommand::RmExpert { expert, reason } => ExpertSave::Remove {
            expert: *expert,
            project: Some(*key),
            reason: reason.clone(),
        },
        _ => return None,
    })
}

/// The project write answer of a save (expert-projects D11): `held` and `repos` of `key`, and the
/// summary names each project that is not done.
pub(crate) fn write_of(
    r: &ExpertSaved,
    key: &ProjectKey,
    id: ProjectEventId,
) -> ProjectWriteResult {
    let row = r.projects.iter().find(|p| p.project == *key);
    let (held, repos) = row.map_or((0, 0), |p| (p.held, p.repos));
    let summary = if r.complete {
        row.map_or_else(|| "Saved.".into(), |_| crate::project::summary(held, repos))
    } else {
        partial(r).into()
    };
    ProjectWriteResult {
        id,
        held,
        repos,
        summary,
        partial: (!r.complete).then_some(true),
    }
}

/// The sentences of a save that reached only some projects: what was saved, then each project
/// not done. "Pernix finishes this by itself" only when a project is `later`.
fn partial(r: &ExpertSaved) -> String {
    let done: Vec<&str> = r
        .projects
        .iter()
        .filter(|p| p.code == SaveCode::Done)
        .map(|p| p.project.as_str())
        .collect();
    let mut parts = Vec::new();
    if !done.is_empty() {
        parts.push(format!("Saved in {}.", done.join(", ")));
    }
    if r.edit_saved == Some(false) {
        parts.push("The edit was not saved.".to_owned());
    }
    let mut later = false;
    for p in r.projects.iter().filter(|p| p.code != SaveCode::Done) {
        let (lead, why) = match (&p.code, &p.reason) {
            (SaveCode::Later, why) => {
                later = true;
                ("Not yet in", why)
            }
            (_, why) => ("Not saved in", why),
        };
        let why = why.as_ref().map_or("", |v| v.text.trim_end_matches('.'));
        parts.push(format!("{lead} {}: {why}.", p.project.as_str()));
    }
    if later {
        parts.push("Pernix finishes this by itself.".to_owned());
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use pernix_model::text::parse_project_key;
    use pernix_model::wire::{Did, ExpertReason, ExpertSaved, ProjectSaved, ReasonView};

    use super::*;

    /// expert-projects D11, R2.9: a partial save says what was saved and what is not yet done.
    #[test]
    fn partial_summary_names_saved_and_pending() {
        let key = |p: &str| parse_project_key(p).unwrap();
        let row = |p: &str, code, reason: Option<ReasonView>| ProjectSaved {
            project: key(p),
            did: Did::Edited,
            code,
            reason,
            git: Some(true),
            text_in_repo: false,
            held: 1,
            repos: 1,
            computer: None,
        };
        let opening = ReasonView {
            code: ExpertReason::RepoOpening,
            repo: Some("rb".into()),
            text: "repo rb is still opening. Try again in a moment.".into(),
        };
        let saved = ExpertSaved {
            expert: ProjectEventId::from_raw([1; 5]),
            complete: false,
            edit_saved: Some(true),
            projects: vec![
                row("alpha", SaveCode::Done, None),
                row("beta", SaveCode::Later, Some(opening)),
            ],
        };
        let r = write_of(&saved, &key("alpha"), saved.expert);
        assert_eq!(
            &*r.summary,
            "Saved in alpha. Not yet in beta: repo rb is still opening. Try again in a moment. \
             Pernix finishes this by itself."
        );
    }
}
