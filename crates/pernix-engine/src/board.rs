//! `pernix_rules::Board` over the store `Index`.

use pernix_model::wire::BoardQuery;
use pernix_model::{
    AgentRole, Dependency, ItemId, Millis, ProjectKey, RoleAgent, RoleAgentSet, Status,
};
use std::sync::Arc;

use pernix_rules::matrix::Matrix;
use pernix_rules::{Board, Summary};
use pernix_store::{Entry, Index};

#[derive(Clone, Copy)]
pub struct IndexBoard<'a> {
    pub index: &'a Index,
    pub matrix: &'a Matrix,
    /// `Core::in_progress_for`: open-assignment count plus other items' live leases (D18).
    pub in_progress: u16,
    /// `Core::auto_merge_default` (auto-merge-default D6).
    pub auto_merge_default: bool,
    /// Auto Approve default (auto-approve-default D6).
    pub auto_approve_default: bool,
    /// Project and global role agents (it_59e90fcbf6).
    pub roles: RoleDefaults<'a>,
    /// What the CI recorder knows about each repo's CI (it_80e0f27af1).
    pub ci: &'a crate::ci::Recorder,
}

/// Where the project and global role agents are read from.
#[derive(Clone, Copy, Debug, Default)]
pub struct RoleDefaults<'a> {
    pub projects: &'a [crate::project::SlotProject],
    /// Every change, oldest first: the last one of a role counts.
    pub global: &'a [RoleAgentSet],
}

impl RoleDefaults<'_> {
    pub fn get(&self, project: &ProjectKey, role: AgentRole) -> [Option<RoleAgent>; 2] {
        self.get_at(project, role, Millis(i64::MAX))
    }

    /// The project and global entries of `role` as set at or before `until`.
    pub fn get_at(
        &self,
        project: &ProjectKey,
        role: AgentRole,
        until: Millis,
    ) -> [Option<RoleAgent>; 2] {
        let global = self
            .global
            .iter()
            .rfind(|s| s.role == role && s.at <= until)
            .and_then(|s| s.entry);
        [
            crate::project::role_agent(self.projects, project, role, until),
            global,
        ]
    }
}

/// Same predicate as `pernix_rules::counts_toward_cap`; `open` = the item has an open agent
/// assignment (the entry does not carry it).
pub fn counts(e: &Entry, open: bool) -> bool {
    matches!(e.status, Status::Specifying | Status::InProgress) && open
}

pub fn matches(index: &Index, e: &Entry, q: &BoardQuery) -> bool {
    q.project.is_none_or(|p| *index.project(e) == p)
        && q.repo.is_none_or(|r| *index.repo_key(e) == r)
}

impl Board for IndexBoard<'_> {
    fn len(&self) -> u32 {
        self.index.len()
    }
    fn index(&self, id: ItemId) -> Option<u32> {
        self.index.index(id)
    }
    fn summary(&self, ix: u32) -> Summary {
        let e = self.index.get(ix);
        Summary {
            id: e.id,
            ty: e.ty,
            status: e.status,
            repo: *self.index.repo_key(e),
        }
    }
    fn deps(&self, ix: u32) -> &[Dependency] {
        &self.index.get(ix).deps
    }
    fn in_progress(&self) -> u16 {
        self.in_progress
    }
    fn matrix(&self) -> &Matrix {
        self.matrix
    }
    fn related_to(&self, target: ItemId) -> bool {
        self.index.related_to(target)
    }
    fn auto_merge_default(&self) -> bool {
        self.auto_merge_default
    }
    fn auto_approve_default(&self) -> bool {
        self.auto_approve_default
    }
    fn role_defaults(&self, project: &ProjectKey, role: AgentRole) -> [Option<RoleAgent>; 2] {
        self.roles.get(project, role)
    }
    fn known_no_ci(&self, item: ItemId) -> bool {
        self.ci.known_no_ci(item)
    }
}

/// Owned copy of what `pernix_rules::moves` reads from a board (DS13): the agent-viewer board
/// read computes moves against it outside the core lock.
#[derive(Clone, Debug)]
pub struct SnapBoard {
    /// Per index position: summary and dependencies.
    rows: Vec<(Summary, Box<[Dependency]>)>,
    /// `(id, index position)` sorted by id.
    by_id: Vec<(ItemId, u32)>,
    /// Ids some item relates to, sorted (Spike follow-up, R2.4).
    related: Vec<ItemId>,
    /// Ids whose repo is known to have no CI, sorted (it_80e0f27af1).
    no_ci: Vec<ItemId>,
    in_progress: u16,
    /// `in_progress` over the whole daemon, and the leased ids it counts by lease only (D18).
    total: u16,
    leased: Vec<ItemId>,
    matrix: Arc<Matrix>,
    auto_merge_default: bool,
    auto_approve_default: bool,
}

impl SnapBoard {
    /// `b.in_progress()` is the whole-daemon count; `leased` = ids it counts by lease only.
    pub fn new<B: Board>(b: &B, matrix: Arc<Matrix>, leased: Vec<ItemId>) -> SnapBoard {
        let rows: Vec<_> = (0..b.len())
            .map(|ix| (b.summary(ix), b.deps(ix).into()))
            .collect();
        let mut by_id: Vec<_> = (0..b.len())
            .map(|ix| (rows[ix as usize].0.id, ix))
            .collect();
        by_id.sort_unstable();
        let related = by_id
            .iter()
            .map(|r| r.0)
            .filter(|&id| b.related_to(id))
            .collect();
        let no_ci = by_id
            .iter()
            .map(|r| r.0)
            .filter(|&id| b.known_no_ci(id))
            .collect();
        SnapBoard {
            rows,
            by_id,
            related,
            no_ci,
            in_progress: b.in_progress(),
            total: b.in_progress(),
            leased,
            matrix,
            auto_merge_default: b.auto_merge_default(),
            auto_approve_default: b.auto_approve_default(),
        }
    }

    /// Count as `id`'s moves see it: its own lease excluded (`Core::in_progress_for(Some(id))`).
    pub fn view_as(&mut self, id: ItemId) {
        self.in_progress = self.total - u16::from(self.leased.contains(&id));
    }
}

impl Board for SnapBoard {
    fn len(&self) -> u32 {
        u32::try_from(self.rows.len()).unwrap_or(u32::MAX)
    }
    fn index(&self, id: ItemId) -> Option<u32> {
        let at = self.by_id.binary_search_by_key(&id, |r| r.0).ok()?;
        Some(self.by_id[at].1)
    }
    fn summary(&self, ix: u32) -> Summary {
        self.rows[ix as usize].0
    }
    fn deps(&self, ix: u32) -> &[Dependency] {
        &self.rows[ix as usize].1
    }
    fn in_progress(&self) -> u16 {
        self.in_progress
    }
    fn matrix(&self) -> &Matrix {
        &self.matrix
    }
    fn related_to(&self, target: ItemId) -> bool {
        self.related.binary_search(&target).is_ok()
    }
    fn known_no_ci(&self, item: ItemId) -> bool {
        self.no_ci.binary_search(&item).is_ok()
    }
    fn auto_merge_default(&self) -> bool {
        self.auto_merge_default
    }
    fn auto_approve_default(&self) -> bool {
        self.auto_approve_default
    }
}
