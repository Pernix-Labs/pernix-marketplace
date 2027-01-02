//! One read of every expert on this computer (expert-projects D9, R12.12, R14.1, R14.2): each
//! expert once with its newest text, every project it has here, the projects a form can offer
//! and the projects whose experts can't be read. Each project is folded once.

use std::collections::HashMap;

use pernix_model::text::{MachineName, parse_project_key};
use pernix_model::wire::{
    CopyState, CopyView, DEFAULT_GIT, ExpertEverywhere, ExpertFacts, ExpertReason, ExpertView,
    ExpertsAll, ItemRecord, LeftPlace, LeftView, ProjectOffer, ReasonView, UnreadableProject,
};
use pernix_model::{
    ExpertMark, Millis, ProjectEvent, ProjectEventId, ProjectKey, ProjectOp, mark_of,
};
use pernix_rules::expert::other_holder;
use pernix_rules::project::{ExpertState, Fold, Place, expert_def, expert_id, fold, text_version};

use crate::core::Core;
use crate::expert_save::{Need, reason};
use crate::expert_sync::text_rank;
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

/// Every line of this computer, read once per read (expert-projects D9): per expert its newest
/// text and its first add line, and each unmarked text line by id.
pub(crate) struct LineIndex<'a> {
    newest: HashMap<ProjectEventId, &'a ProjectEvent>,
    added: HashMap<ProjectEventId, &'a ProjectEvent>,
    texts: HashMap<ProjectEventId, &'a ProjectEvent>,
}

impl<'a> LineIndex<'a> {
    /// Newest text of expert `x` over every line (expert-projects D4, R6.1).
    fn newest(&self, x: ProjectEventId) -> Option<&'a ProjectEvent> {
        self.newest.get(&x).copied()
    }

    /// The first add line of expert `x` over every line.
    fn added(&self, x: ProjectEventId) -> Option<&'a ProjectEvent> {
        self.added.get(&x).copied()
    }

    /// The line `def` takes its text from (expert-projects D2): the edit a marked line repeats
    /// when this computer has it, else `def`. `by` and `at` belong to that edit, not to the place
    /// line that carries it.
    fn text(&self, def: &'a ProjectEvent) -> &'a ProjectEvent {
        let Some(ExpertMark::On { rev, .. }) = mark_of(def) else {
            return def;
        };
        let x = expert_id(def);
        self.texts
            .get(&rev)
            .copied()
            .filter(|e| expert_id(e) == x)
            .unwrap_or(def)
    }
}

impl Core {
    /// `GET /api/experts/all` JSON into `out` (cleared first). `reveal`: the reader gets
    /// instructions (expert-projects D9, R14.7).
    pub fn experts_all(&self, reveal: bool, out: &mut Vec<u8>) {
        let global = global_fold(&self.settings.experts);
        let folds = self.folds();
        let ix = self.line_index();
        let live = folds
            .iter()
            .flat_map(|(_, f)| f.live_experts())
            .chain(global.live_experts());
        let mut ids: Vec<ProjectEventId> = live.map(ExpertState::id).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut rows: Vec<((Millis, ProjectEventId), ExpertEverywhere<'_>)> = ids
            .into_iter()
            .filter_map(|x| self.expert_everywhere(&ix, x, &folds, &global, reveal))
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
                computer: self.here().map(|m| m.as_str().to_owned().into_boxed_str()),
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
        ix: &LineIndex<'a>,
        x: ProjectEventId,
        added: &'a ProjectEvent,
        def: &'a ProjectEvent,
        rev: ProjectEventId,
        reveal: bool,
    ) -> Option<ExpertView<'a>> {
        let mut view = expert_view_of(x, added, def, rev, reveal)?;
        let text = ix.text(def);
        view.by = actor_view(&text.by);
        view.at = text.at;
        Some(view)
    }

    /// Every project fold of this computer, once each (expert-projects D9). The lines are grouped by
    /// project in one walk, so each fold reads only its own lines.
    pub(crate) fn folds(&self) -> Vec<(ProjectKey, Fold<'_>)> {
        let mut repo: HashMap<&str, Vec<&ProjectEvent>> = HashMap::new();
        for e in self.projects.iter().flat_map(|p| &p.events) {
            repo.entry(e.project.as_str()).or_default().push(e);
        }
        let mut local: HashMap<&str, Vec<&ProjectEvent>> = HashMap::new();
        for e in &self.settings.local_experts {
            local.entry(e.project.as_str()).or_default().push(e);
        }
        self.line_keys()
            .into_iter()
            .map(|k| {
                let own = repo.get(k.as_str()).into_iter().flatten().copied();
                let mine = local.get(k.as_str()).into_iter().flatten().copied();
                let f = fold(own, mine, &k);
                (k, f)
            })
            .collect()
    }

    /// The copies of expert `x` for a `GET /api/experts` row (expert-projects D9): empty when no
    /// line has its text.
    pub(crate) fn expert_copies<'a>(
        &'a self,
        ix: &LineIndex<'a>,
        x: ProjectEventId,
        folds: &[(ProjectKey, Fold<'a>)],
    ) -> Vec<CopyView<'a>> {
        match ix.newest(x) {
            Some(newest) => self.placed(ix, x, newest, folds).0,
            None => Vec::new(),
        }
    }

    /// The live copies and the left places of expert `x` over each fold.
    fn placed<'a>(
        &'a self,
        ix: &LineIndex<'a>,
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
                copies.push(self.copy_view(ix, key, fold, st, newest));
            } else if self.listed(key)
                && let Some(l) = self.left_view(key, st)
            {
                left.push(l);
            }
        }
        (copies, left)
    }

    /// Expert `x` with its newest text and every project it is in, ordered by its add line. None
    /// when no line has its text.
    fn expert_everywhere<'a>(
        &'a self,
        ix: &LineIndex<'a>,
        x: ProjectEventId,
        folds: &[(ProjectKey, Fold<'a>)],
        global: &Fold<'a>,
        reveal: bool,
    ) -> Option<((Millis, ProjectEventId), ExpertEverywhere<'a>)> {
        let newest = ix.newest(x)?;
        let added = ix.added(x).unwrap_or(newest);
        let expert = self.expert_text_view(ix, x, added, newest, text_version(newest).1, reveal)?;
        let (copies, left) = self.placed(ix, x, newest, folds);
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
        ix: &LineIndex<'a>,
        key: &ProjectKey,
        fold: &Fold<'a>,
        st: &ExpertState<'a>,
        newest: &'a ProjectEvent,
    ) -> CopyView<'a> {
        let listed = self.listed(key);
        let name = expert_def(newest).map_or("", |d| d.name.as_str());
        let block = self.behind_in(fold, st.id(), key, text_version(newest), name);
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
        let text = ix.text(st.def_ev);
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
            Place::Off { computers } => match other_holder(computers, self.here().as_ref(), None) {
                Some(m) => (LeftPlace::Off, Some(m.as_str().to_owned().into_boxed_str())),
                None => (LeftPlace::Removed, None),
            },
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
                reason: self.offer_block(&project),
                project,
            })
            .collect()
    }

    /// [`Self::repo_block`] for a form. A project that writes to no repo, as each is another
    /// project's first, gets the reason of its repos when none of them can be used.
    fn offer_block(&self, key: &ProjectKey) -> Option<ReasonView> {
        let why = self.repo_block(key, Need::Any)?;
        if why.code != ExpertReason::NoRepo {
            return Some(why);
        }
        let missed: Option<Vec<_>> = self
            .repos_of(key)
            .map(|(id, slot)| self.repo_miss(id, slot, Need::Any))
            .collect();
        let worst = missed.and_then(|m| m.into_iter().min_by_key(|(rank, _)| *rank));
        Some(worst.map_or(why, |(_, r)| r))
    }

    /// Each repo of a listed project that can't be read, with its reason (R12.13): a project
    /// with one good repo and one bad one is listed too.
    fn unreadable(&self) -> Vec<UnreadableProject> {
        let mut out = Vec::new();
        for project in self.listed_keys() {
            for (id, slot) in self.repos_of(&project) {
                if let Some((_, why)) = self.repo_miss(id, slot, Need::Read) {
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

    /// Orca lists `key` (D1): its repos are known to Orca, so a closed one counts (R5.8).
    pub(crate) fn listed(&self, key: &ProjectKey) -> bool {
        self.orca_projects
            .projects
            .rows
            .iter()
            .any(|p| *p.name == *key.as_str())
    }

    /// The machine of this computer: `Slot::machine` of the first open repo that has one.
    fn here(&self) -> Option<MachineName> {
        self.repos.iter().find_map(|s| s.machine())
    }

    /// Every line here, walked once: repo, local and global.
    pub(crate) fn line_index(&self) -> LineIndex<'_> {
        let mut ix = LineIndex {
            newest: HashMap::new(),
            added: HashMap::new(),
            texts: HashMap::new(),
        };
        let lines = all(&self.projects)
            .chain(&self.settings.local_experts)
            .chain(&self.settings.experts);
        for e in lines {
            let Some(x) = expert_id(e) else {
                continue;
            };
            if matches!(e.op, ProjectOp::Expert { expert: None, .. }) {
                let first = ix.added.entry(x).or_insert(e);
                if (e.at, e.id) < (first.at, first.id) {
                    *first = e;
                }
            }
            if expert_def(e).is_some() {
                let newest = ix.newest.entry(x).or_insert(e);
                if text_rank(e) > text_rank(newest) {
                    *newest = e;
                }
                if mark_of(e).is_none() {
                    ix.texts.entry(e.id).or_insert(e);
                }
            }
        }
        ix
    }
}
