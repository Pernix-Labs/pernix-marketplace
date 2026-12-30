//! Copies of one expert in several projects follow its newest text (expert-projects D2, D4):
//! `sync_experts` after each repair, `line_time` for a new line.

use std::collections::BTreeMap;

use pernix_model::wire::ExpertReason;
use pernix_model::{
    ExpertMark, IdemKey, Millis, ProjectEvent, ProjectEventId, ProjectKey, ProjectOp, mark_of,
};
use pernix_rules::project::{self as rules, ExpertMiss, ExpertState, Fold, Place, expert_def};

use crate::core::Core;
use crate::project::line_key;
use crate::settings;

/// The expert a line is about.
pub(crate) fn expert_of(e: &ProjectEvent) -> Option<ProjectEventId> {
    match e.op {
        ProjectOp::Expert { expert, .. } => Some(expert.unwrap_or(e.id)),
        _ => None,
    }
}

/// `(at, id)` of the edit whose text `e` has: a marked line repeats the text of another edit.
pub(crate) fn version(e: &ProjectEvent) -> (Millis, ProjectEventId) {
    match mark_of(e) {
        Some(ExpertMark::On { rev, at, .. }) => (at, rev),
        _ => (e.at, e.id),
    }
}

/// The line that carries the text of `src` to project `key` (D4 step 3). A marked line has
/// the text but not the edit: the line is built from its mark, so every computer writes the
/// same bytes. Any other line is the original edit with `project` and `expert` set.
pub(crate) fn carried(src: &ProjectEvent, key: ProjectKey, x: ProjectEventId) -> ProjectEvent {
    match mark_of(src) {
        Some(ExpertMark::On { rev, at, by }) => ProjectEvent {
            id: rev,
            // `pe_` and ten hex digits always fit an `IdemKey`.
            k: IdemKey::new(&rev.to_string()).unwrap_or(src.k),
            at,
            by,
            project: key,
            op: ProjectOp::Expert {
                expert: Some(x),
                def: expert_def(src).cloned(),
                reason: None,
            },
            origin: None,
        },
        _ => {
            let mut line = ProjectEvent {
                project: key,
                origin: None,
                ..src.clone()
            };
            if let ProjectOp::Expert { expert, .. } = &mut line.op {
                *expert = Some(x);
            }
            line
        }
    }
}

/// A place line: add, `on`, `off` or removal line (expert-projects D2), not a plain edit.
pub(crate) fn is_place(e: &ProjectEvent) -> bool {
    match &e.op {
        ProjectOp::Expert { expert, def, .. } => {
            mark_of(e).is_some() || def.is_none() || expert.is_none()
        }
        _ => false,
    }
}

/// Order of lines, as the fold sorts them.
pub(crate) fn order(e: &ProjectEvent) -> (Millis, ProjectEventId, &str) {
    (e.at, e.id, e.k.as_str())
}

/// Expert `x` is held in project `key` (expert-projects D4, R2.5): not all repos of the project
/// can be read, and this computer's newest place line of `x` is newer than the newest one seen
/// in the repos. One listed repo is enough: a migrate can name a repo outside the project.
pub(crate) fn held(core: &Core, key: &ProjectKey, x: ProjectEventId) -> bool {
    let place = |e: &&ProjectEvent| e.project == *key && expert_of(e) == Some(x) && is_place(e);
    let Some(own) = core
        .settings
        .local_experts
        .iter()
        .filter(place)
        .map(order)
        .max()
    else {
        return false;
    };
    let seen = core
        .projects
        .iter()
        .flat_map(|p| &p.events)
        .filter(place)
        .map(order)
        .max();
    !core.all_readable(key) && seen.is_none_or(|s| own > s)
}

impl Core {
    /// Every project key of a stored line, repo or local, sorted.
    pub(crate) fn line_keys(&self) -> Vec<ProjectKey> {
        let mut keys: Vec<ProjectKey> = self
            .projects
            .iter()
            .flat_map(|p| &p.events)
            .chain(&self.settings.local_experts)
            .map(|e| e.project)
            .collect();
        keys.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
        keys.dedup();
        keys
    }

    /// The fold of `key` over the repo lines and this computer's local copies.
    pub(crate) fn fold_of(&self, key: &ProjectKey) -> Fold<'_> {
        rules::fold(
            self.projects.iter().flat_map(|p| &p.events),
            self.settings.local_experts.iter(),
            key,
        )
    }

    /// The newest line with text of expert `x`, in any project, repo or local (R6.1), or global:
    /// while an expert is global and in projects, an edit can have reached only one (D7). At an
    /// equal version the unmarked line wins: a marked line is the source only when no unmarked
    /// line has its version.
    pub(crate) fn newest_text(&self, x: ProjectEventId) -> Option<&ProjectEvent> {
        self.projects
            .iter()
            .flat_map(|p| &p.events)
            .chain(&self.settings.local_experts)
            .chain(&self.settings.experts)
            .filter(|e| expert_of(e) == Some(x) && expert_def(e).is_some())
            .max_by_key(|e| (version(e), mark_of(e).is_none(), e.id))
    }

    /// Experts with lines in more than one place (a project, git or local, or global). An expert whose
    /// lines all sit in one project and one kind of store has no other copy to fall behind.
    fn spread_experts(&self) -> Vec<ProjectEventId> {
        let mut homes: BTreeMap<ProjectEventId, Option<(ProjectKey, bool)>> = BTreeMap::new();
        let repo = self
            .projects
            .iter()
            .flat_map(|p| &p.events)
            .map(|e| (e, true));
        let local = self.settings.local_experts.iter().map(|e| (e, false));
        let global = self.settings.experts.iter().map(|e| (e, false));
        for (e, git) in repo.chain(local).chain(global) {
            let Some(x) = expert_of(e) else {
                continue;
            };
            let home = (e.project, git);
            homes
                .entry(x)
                .and_modify(|h| *h = (*h).filter(|old| *old == home))
                .or_insert(Some(home));
        }
        homes
            .into_iter()
            .filter(|(_, h)| h.is_none())
            .map(|(x, _)| x)
            .collect()
    }

    /// Orca id and slot of each repo or folder Orca lists for `key`, also of one whose first
    /// project is another. No slot: None.
    pub(crate) fn repos_of(&self, key: &ProjectKey) -> impl Iterator<Item = (&str, Option<usize>)> {
        let rows = self.orca_projects.projects.rows.iter();
        rows.filter(move |p| *p.name == *key.as_str())
            .flat_map(|p| p.repo_ids.iter())
            .map(|id| (&**id, self.repos.iter().position(|s| *s.orca_id == **id)))
    }

    /// Every repo of `key` can be read: open, with readable project data. A repo without a slot
    /// can't, and a project list Orca or the reader cut short may lack one (expert-projects D4,
    /// condition 1). No listed repo counts as that too: Orca's projects may not be known yet. A
    /// folder never had lines, so it does not count.
    /// Names and holds both use it (R5.3).
    pub(crate) fn all_readable(&self, key: &ProjectKey) -> bool {
        let mut repos = self
            .repos_of(key)
            .map(|(_, slot)| slot)
            .filter(|slot| !slot.is_some_and(|i| self.repos[i].folder))
            .peekable();
        self.orca_projects.projects.partial.is_none()
            && repos.peek().is_some()
            && repos.all(|slot| {
                matches!(slot, Some(i)
                if self.repos[i].repo.is_some()
                    && self.projects.get(i).is_some_and(|p| p.unreadable.is_none()))
            })
    }

    /// Why the copy of an expert in `key` can't take a text named `name` now: the name is taken
    /// there (R8.3), or the names can't be read and the text changes the name (R5.3).
    pub(crate) fn name_block(
        &self,
        fold: &Fold<'_>,
        key: &ProjectKey,
        copy: &ExpertState<'_>,
        name: &str,
    ) -> Option<ExpertReason> {
        if self.all_readable(key) {
            match fold.expert(name) {
                Ok(hit) if hit.id() == copy.id() => None,
                Err(ExpertMiss::Missing) => None,
                Ok(_) | Err(ExpertMiss::Ambiguous) => Some(ExpertReason::NameTaken),
            }
        } else {
            let same = copy.def().is_some_and(|d| d.name.same(name));
            (!same).then_some(ExpertReason::NamesUnreadable)
        }
    }

    /// The line that brings `src` to the copy of `x` in `key`, with whether that copy is in
    /// git. None when the copy is not live, is up to date already, or its name blocks it.
    fn plan(
        &self,
        fold: &Fold<'_>,
        key: &ProjectKey,
        x: ProjectEventId,
        src: &ProjectEvent,
    ) -> Option<(bool, ProjectEvent)> {
        let copy = fold.live_experts().find(|c| c.id() == x)?;
        // A copy in git gets no text while its expert is held (R2.5).
        if matches!(copy.place, Place::Git) && held(self, key, x) {
            return None;
        }
        if expert_def(copy.def_ev).is_some() && version(copy.def_ev) >= version(src) {
            return None;
        }
        let name = expert_def(src)?.name.as_str();
        let free = self.name_block(fold, key, copy, name).is_none();
        free.then(|| (matches!(copy.place, Place::Git), carried(src, *key, x)))
    }

    /// Appends `line` to each member of `key` that lacks it. True when one write went through.
    fn write_git(&mut self, key: &ProjectKey, line: &ProjectEvent) -> bool {
        let now = self.cfg.clock.now();
        let id = line_key(line);
        let mut wrote = false;
        for m in self.members(key) {
            if self.projects[m].ids.contains(&id) {
                continue;
            }
            wrote |= self.append_to(m, vec![line.clone()], now).is_ok();
        }
        if wrote {
            self.log.project(key);
        }
        wrote
    }

    /// Stores `line` as a local copy. True when it was saved; a line that is there already is not
    /// stored again.
    fn write_local(&mut self, key: &ProjectKey, line: ProjectEvent) -> bool {
        let id = line_key(&line);
        let known = |e: &ProjectEvent| line_key(e) == id;
        if self.settings.local_experts.iter().any(known) || !self.store_local(vec![line]) {
            return false;
        }
        self.log.project(key);
        true
    }

    /// Stores `lines` in the local store in one write, all or none. The list in memory changes
    /// only when the save goes through, so a failed one leaves the old copies served (R7.6).
    pub(crate) fn store_local(&mut self, lines: Vec<ProjectEvent>) -> bool {
        let mut next = self.settings.clone();
        let ok =
            settings::push_local(&mut next, lines).is_some() && self.save_settings(next).is_ok();
        if !ok {
            eprintln!("pernixd: local expert copies not saved");
        }
        ok
    }

    /// The first line of `key` the fold asks for, among the experts not tried yet in this pass.
    fn next_write(
        &self,
        key: &ProjectKey,
        srcs: &[(ProjectEventId, ProjectEvent)],
        tried: &[ProjectEventId],
    ) -> Option<(ProjectEventId, bool, ProjectEvent)> {
        let fold = self.fold_of(key);
        srcs.iter()
            .filter(|(x, _)| !tried.contains(x))
            .find_map(|(x, src)| {
                self.plan(&fold, key, *x, src)
                    .map(|(in_git, line)| (*x, in_git, line))
            })
    }

    /// One pass over every spread expert and project. True when a write went through. Each
    /// project is folded once, and again only after a write to it.
    fn sync_pass(&mut self, keys: &[ProjectKey]) -> bool {
        let srcs: Vec<(ProjectEventId, ProjectEvent)> = self
            .spread_experts()
            .into_iter()
            .filter_map(|x| Some((x, self.newest_text(x)?.clone())))
            .collect();
        let mut wrote = false;
        for key in keys {
            let mut tried = Vec::new();
            while let Some((x, in_git, line)) = self.next_write(key, &srcs, &tried) {
                tried.push(x);
                wrote |= if in_git {
                    self.write_git(key, &line)
                } else {
                    self.write_local(key, line)
                };
            }
        }
        wrote
    }

    /// Brings the newest text of every expert to each live copy (expert-projects D4). Runs at
    /// the end of `repair_all`, and stops when a pass wrote nothing: at most one pass per live
    /// copy, no timer. Only git and local copies are written: off and removed experts get nothing.
    pub fn sync_experts(&mut self) {
        let keys = self.line_keys();
        let copies: usize = keys
            .iter()
            .map(|k| self.fold_of(k).live_experts().count())
            .sum();
        for _ in 0..copies {
            if !self.sync_pass(&keys) {
                break;
            }
        }
    }

    /// Time of a new line of expert `x`: after every line of it known here, and never before
    /// now (expert-projects D2, R6.2). Global experts count too.
    pub fn line_time(&self, x: ProjectEventId) -> Millis {
        let now = self.cfg.clock.now();
        let newest = self
            .projects
            .iter()
            .flat_map(|p| &p.events)
            .chain(&self.settings.local_experts)
            .chain(&self.settings.experts)
            .filter(|e| expert_of(e) == Some(x))
            .map(|e| e.at)
            .max();
        newest.map_or(now, |t| now.max(Millis(t.0.saturating_add(1))))
    }
}
