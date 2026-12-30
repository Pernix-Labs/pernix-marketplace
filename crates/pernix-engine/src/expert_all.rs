//! One read of every expert on this computer (expert-projects D9, R12.12, R14.1, R14.2): each
//! expert once with its newest text, every project it has here, the projects a form can offer
//! and the projects whose experts can't be read. Each project is folded once.

use pernix_model::text::parse_project_key;
use pernix_model::wire::{
    CopyState, CopyView, DEFAULT_GIT, ExpertEverywhere, ExpertFacts, ExpertReason, ExpertView,
    ExpertsAll, ItemRecord, LeftPlace, LeftView, ProjectOffer, UnreadableProject,
};
use pernix_model::{
    ExpertMark, Millis, ProjectEvent, ProjectEventId, ProjectKey, ProjectOp, mark_of,
};
use pernix_rules::project::{ExpertState, Fold, Place, expert_def};

use crate::core::Core;
use crate::expert_save::{Need, reason};
use crate::expert_sync::{expert_of, version};
use crate::project::{actor_view, all, expert_view_of, global_fold};

/// What an item record stores for a local expert (expert-projects R2.6). The same for every expert.
const ITEM_RECORDS: [ItemRecord; 5] = [
    ItemRecord::Name,
    ItemRecord::Agent,
    ItemRecord::Computer,
    ItemRecord::Questions,
    ItemRecord::Answers,
];
const GIT_OFF_RECORDS: [ItemRecord; 1] = [ItemRecord::Computer];

impl Core {
    /// `GET /api/experts/all` JSON into `out` (cleared first). `reveal`: the reader gets
    /// instructions (expert-projects D9, R14.7).
    pub fn experts_all(&self, reveal: bool, out: &mut Vec<u8>) {
        let global = global_fold(&self.settings.experts);
        let folds = self.folds();
        let live = folds
            .iter()
            .flat_map(|(_, f)| f.live_experts())
            .chain(global.live_experts());
        let mut ids: Vec<ProjectEventId> = live.map(ExpertState::id).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut rows: Vec<((Millis, ProjectEventId), ExpertEverywhere<'_>)> = ids
            .into_iter()
            .filter_map(|x| self.expert_everywhere(x, &folds, &global, reveal))
            .collect();
        rows.sort_by_key(|(added, _)| *added);
        let experts = rows.into_iter().map(|(_, e)| e).collect();
        let read = ExpertsAll {
            experts,
            projects: self.offers(),
            unreadable: self.unreadable(),
            default_git: DEFAULT_GIT,
            facts: ExpertFacts {
                item_records: ITEM_RECORDS,
                git_off_records: GIT_OFF_RECORDS,
                computer: self
                    .repos
                    .iter()
                    .find_map(|s| s.machine())
                    .map(|m| m.as_str().to_owned().into_boxed_str()),
            },
        };
        out.clear();
        // Wire views hold only serializable data and a `Vec` writer cannot fail.
        let _ = serde_json::to_writer(out, &read);
    }

    /// The view of expert `x` from the line `def` (expert-projects D9): `by` and `at` are those of
    /// the text, also when a place line carries it. One rule for every read of an expert.
    pub(crate) fn expert_text_view<'a>(
        &'a self,
        x: ProjectEventId,
        added: &'a ProjectEvent,
        def: &'a ProjectEvent,
        rev: ProjectEventId,
        reveal: bool,
    ) -> Option<ExpertView<'a>> {
        let mut view = expert_view_of(x, added, def, rev, reveal)?;
        let text = self.text_line(def);
        view.by = actor_view(&text.by);
        view.at = text.at;
        Some(view)
    }

    /// Every project fold of this computer, once each (expert-projects D9).
    pub(crate) fn folds(&self) -> Vec<(ProjectKey, Fold<'_>)> {
        self.line_keys()
            .into_iter()
            .map(|k| (k, self.fold_of(&k)))
            .collect()
    }

    /// The copies of expert `x` for a `GET /api/experts` row (expert-projects D9): empty when no
    /// line has its text.
    pub(crate) fn expert_copies<'a>(
        &'a self,
        x: ProjectEventId,
        folds: &[(ProjectKey, Fold<'a>)],
    ) -> Vec<CopyView<'a>> {
        match self.newest_all(x) {
            Some(newest) => self.placed(x, newest, folds).0,
            None => Vec::new(),
        }
    }

    /// The live copies and the left places of expert `x` over each fold.
    fn placed<'a>(
        &'a self,
        x: ProjectEventId,
        newest: &'a ProjectEvent,
        folds: &[(ProjectKey, Fold<'a>)],
    ) -> (Vec<CopyView<'a>>, Vec<LeftView>) {
        let mut copies = Vec::new();
        let mut left = Vec::new();
        for (key, fold) in folds {
            let Some(st) = fold.experts.iter().find(|s| s.id() == x) else {
                continue;
            };
            if st.live() {
                copies.push(self.copy_view(key, fold, st, newest));
            } else if let Some(l) = self.left_view(key, st) {
                left.push(l);
            }
        }
        (copies, left)
    }

    /// Expert `x` with its newest text and every project it is in, ordered by its add line. None
    /// when no line has its text.
    fn expert_everywhere<'a>(
        &'a self,
        x: ProjectEventId,
        folds: &[(ProjectKey, Fold<'a>)],
        global: &Fold<'a>,
        reveal: bool,
    ) -> Option<((Millis, ProjectEventId), ExpertEverywhere<'a>)> {
        let newest = self.newest_all(x)?;
        let added = self.added_of(x).unwrap_or(newest);
        let expert = self.expert_text_view(x, added, newest, version(newest).1, reveal)?;
        let (copies, left) = self.placed(x, newest, folds);
        let is_global = global.live_experts().any(|s| s.id() == x);
        let order = (added.at, added.id);
        Some((
            order,
            ExpertEverywhere {
                expert,
                global: is_global,
                copies,
                left,
            },
        ))
    }

    /// One live copy: its state is the rule of a save (`behind_in`, D4, D9). A project Orca does
    /// not list is `project-not-here` when it is behind.
    fn copy_view<'a>(
        &'a self,
        key: &ProjectKey,
        fold: &Fold<'a>,
        st: &ExpertState<'a>,
        newest: &'a ProjectEvent,
    ) -> CopyView<'a> {
        let listed = self.listed(key);
        let name = expert_def(newest).map_or("", |d| d.name.as_str());
        let block = self.behind_in(fold, st.id(), key, version(newest), name);
        let (state, why) = match block {
            None => (CopyState::InStep, None),
            Some(_) if !listed => {
                let text = "the project is not on this computer".into();
                let why = reason(ExpertReason::ProjectNotHere, None, text);
                (CopyState::Later, Some(why))
            }
            Some(r) => match r.code {
                ExpertReason::NameTaken => (CopyState::NameTaken, Some(r)),
                _ => (CopyState::Later, Some(r)),
            },
        };
        let text = self.text_line(st.def_ev);
        CopyView {
            project: *key,
            here: listed,
            git: st.place == Place::Git,
            state,
            reason: why,
            by: actor_view(&text.by),
            at: text.at,
            text_in_repo: st.text_in_repo(),
        }
    }

    /// The place of an expert that is not live in `key`; None when it is live.
    fn left_view(&self, key: &ProjectKey, st: &ExpertState<'_>) -> Option<LeftView> {
        let (place, computer) = match &st.place {
            Place::Off { computers } => (
                LeftPlace::Off,
                computers
                    .first()
                    .map(|m| m.as_str().to_owned().into_boxed_str()),
            ),
            Place::Removed => (LeftPlace::Removed, None),
            Place::Git | Place::Local => return None,
        };
        Some(LeftView {
            project: *key,
            place,
            computer,
            text_in_repo: st.text_in_repo(),
        })
    }

    /// Every projects a form can offer: the ones Orca lists here, each with the reason it can't
    /// be written, if any (R14.2).
    fn offers(&self) -> Vec<ProjectOffer> {
        self.listed_keys()
            .into_iter()
            .map(|project| ProjectOffer {
                reason: self.repo_block(&project, Need::Any),
                project,
            })
            .collect()
    }

    /// Each repo of a listed project that can't be read, with its reason (R12.13): a project
    /// with one good repo and one bad one is listed too.
    fn unreadable(&self) -> Vec<UnreadableProject> {
        let mut out = Vec::new();
        for project in self.listed_keys() {
            for (id, slot) in self.repos_of(&project) {
                let found = match slot {
                    None => {
                        let text = format!("repo {id}: is not open");
                        Some(reason(ExpertReason::RepoClosed, Some(id), text))
                    }
                    Some(i) => self.slot_block(i, Need::Read).map(|(_, r)| r),
                };
                if let Some(why) = found {
                    out.push(UnreadableProject {
                        project,
                        reason: why,
                    });
                }
            }
        }
        out
    }

    /// Projects Orca lists here, sorted and once each. Projects only known from lines are left out
    /// (expert-projects R5.7).
    fn listed_keys(&self) -> Vec<ProjectKey> {
        let mut keys: Vec<ProjectKey> = self
            .orca_projects
            .projects
            .rows
            .iter()
            .filter_map(|p| parse_project_key(&p.name).ok())
            .collect();
        keys.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
        keys.dedup();
        keys
    }

    fn listed(&self, key: &ProjectKey) -> bool {
        self.orca_projects
            .projects
            .rows
            .iter()
            .any(|p| *p.name == *key.as_str())
    }

    /// Every line here: repo, local and global.
    fn every_line(&self) -> impl Iterator<Item = &ProjectEvent> + '_ {
        all(&self.projects)
            .chain(&self.settings.local_experts)
            .chain(&self.settings.experts)
    }

    /// Newest text of expert `x` over every line here (expert-projects D4, R6.1). At an equal
    /// version the unmarked line wins.
    fn newest_all(&self, x: ProjectEventId) -> Option<&ProjectEvent> {
        self.every_line()
            .filter(|e| expert_of(e) == Some(x) && expert_def(e).is_some())
            .max_by_key(|e| (version(e), mark_of(e).is_none(), e.id))
    }

    /// The first add line of expert `x` over every line here.
    fn added_of(&self, x: ProjectEventId) -> Option<&ProjectEvent> {
        self.every_line()
            .filter(|e| {
                expert_of(e) == Some(x) && matches!(e.op, ProjectOp::Expert { expert: None, .. })
            })
            .min_by_key(|e| (e.at, e.id))
    }

    /// The line `def` takes its text from (expert-projects D2): the edit a marked line repeats
    /// when this computer has it, else `def`. `by` and `at` belong to that edit, not to the place
    /// line that carries it.
    fn text_line<'a>(&'a self, def: &'a ProjectEvent) -> &'a ProjectEvent {
        let Some(ExpertMark::On { rev, .. }) = mark_of(def) else {
            return def;
        };
        let x = expert_of(def);
        self.every_line()
            .find(|e| {
                e.id == rev && expert_of(e) == x && expert_def(e).is_some() && mark_of(e).is_none()
            })
            .unwrap_or(def)
    }
}
