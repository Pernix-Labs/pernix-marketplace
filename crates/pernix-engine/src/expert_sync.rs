//! Copies of one expert in several projects follow its newest text (expert-projects D2, D4):
//! `sync_experts` after each repair, `line_time` for a new line.

use std::collections::BTreeMap;

use pernix_model::{
    ExpertMark, IdemKey, Millis, ProjectEvent, ProjectEventId, ProjectKey, ProjectOp, mark_of,
};
use pernix_rules::project::{self as rules, ExpertMiss, Fold, Place, expert_def};

use crate::core::Core;
use crate::project::{line_key, project_of};
use crate::settings;

/// The expert a line is about.
fn expert_of(e: &ProjectEvent) -> Option<ProjectEventId> {
    match e.op {
        ProjectOp::Expert { expert, .. } => Some(expert.unwrap_or(e.id)),
        _ => None,
    }
}

/// `(at, id)` of the edit whose text `e` has: a marked line repeats the text of another edit.
fn version(e: &ProjectEvent) -> (Millis, ProjectEventId) {
    match mark_of(e) {
        Some(ExpertMark::On { rev, at, .. }) => (at, rev),
        _ => (e.at, e.id),
    }
}

/// The line that carries the text of `src` to project `key` (D4 step 3). A marked line has
/// the text but not the edit: the line is built from its mark, so every computer writes the
/// same bytes. Any other line is the original edit with `project` and `expert` set.
fn carried(src: &ProjectEvent, key: ProjectKey, x: ProjectEventId) -> ProjectEvent {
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

impl Core {
    /// Every project key of a stored line, repo or local, sorted.
    fn line_keys(&self) -> Vec<ProjectKey> {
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
    fn fold_of(&self, key: &ProjectKey) -> Fold<'_> {
        rules::fold(
            self.projects.iter().flat_map(|p| &p.events),
            self.settings.local_experts.iter(),
            key,
        )
    }

    /// The newest line with text of expert `x`, in any project, repo or local (R6.1). At an
    /// equal version the unmarked line wins: a marked line is the source only when no unmarked
    /// line has its version.
    fn newest_text(&self, x: ProjectEventId) -> Option<&ProjectEvent> {
        self.projects
            .iter()
            .flat_map(|p| &p.events)
            .chain(&self.settings.local_experts)
            .filter(|e| expert_of(e) == Some(x) && expert_def(e).is_some())
            .max_by_key(|e| (version(e), mark_of(e).is_none(), e.id))
    }

    /// Experts with lines in more than one place (a project, git or local). An expert whose
    /// lines all sit in one project and one kind of store has no other copy to fall behind.
    fn spread_experts(&self) -> Vec<ProjectEventId> {
        let mut homes: BTreeMap<ProjectEventId, Option<(ProjectKey, bool)>> = BTreeMap::new();
        let repo = self
            .projects
            .iter()
            .flat_map(|p| &p.events)
            .map(|e| (e, true));
        let local = self.settings.local_experts.iter().map(|e| (e, false));
        for (e, git) in repo.chain(local) {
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

    /// Every name of the project can be read: no repo of it is closed or unreadable (R5.3).
    fn names_readable(&self, key: &ProjectKey) -> bool {
        self.repos
            .iter()
            .enumerate()
            .filter(|(_, s)| project_of(&self.orca_projects, &s.orca_id) == Some(key.as_str()))
            .all(|(i, s)| {
                s.repo.is_some() && self.projects.get(i).is_some_and(|p| p.unreadable.is_none())
            })
    }

    /// The line that brings `src` to the copy of `x` in `key`, with whether that copy is in
    /// git. None when the copy is not live, is up to date already, or its name is taken there
    /// (R8.3). A name that cannot be read blocks only a change of name (R5.3).
    fn plan(
        &self,
        fold: &Fold<'_>,
        key: &ProjectKey,
        x: ProjectEventId,
        src: &ProjectEvent,
    ) -> Option<(bool, ProjectEvent)> {
        let copy = fold.live_experts().find(|c| c.id() == x)?;
        if expert_def(copy.def_ev).is_some() && version(copy.def_ev) >= version(src) {
            return None;
        }
        let name = expert_def(src)?.name.as_str();
        let free = if self.names_readable(key) {
            match fold.expert(name) {
                Ok(hit) => hit.id() == x,
                Err(ExpertMiss::Missing) => true,
                Err(ExpertMiss::Ambiguous) => false,
            }
        } else {
            copy.def().is_some_and(|d| d.name.same(name))
        };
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

    /// Stores `line` as a local copy. The list in memory changes only when the save goes
    /// through, so a failed save leaves the old copy served (R7.6). True when it was saved.
    fn write_local(&mut self, key: &ProjectKey, line: ProjectEvent) -> bool {
        let mut next = self.settings.clone();
        if settings::push_local(&mut next, vec![line]).is_none() {
            eprintln!("pernixd: local copy of project {key} not written");
            return false;
        }
        if self.save_settings(next).is_err() {
            eprintln!("pernixd: local copy of project {key} not saved");
            return false;
        }
        self.log.project(key);
        true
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
