//! `pernix_rules::Board` over the store `Index`.

use pernix_model::wire::BoardQuery;
use pernix_model::{Dependency, ItemId, RepoKey};
use std::sync::Arc;

use pernix_rules::matrix::Matrix;
use pernix_rules::{Board, Summary};
use pernix_store::{Entry, Index, Who};

pub struct IndexBoard<'a> {
    pub index: &'a Index,
    pub matrix: &'a Matrix,
}

/// Same predicate as `pernix_rules::counts_toward_cap`: active, not report-only, not human.
pub fn counts(e: &Entry) -> bool {
    e.status.is_active() && !e.skips.is_all() && e.assignee != Who::Human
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
            counts_toward_cap: counts(e),
        }
    }
    fn deps(&self, ix: u32) -> &[Dependency] {
        &self.index.get(ix).deps
    }
    fn running(&self, repo: &RepoKey) -> u16 {
        let n = (0..self.index.len())
            .map(|ix| self.index.get(ix))
            .filter(|e| counts(e) && self.index.repo_key(e) == repo)
            .count();
        u16::try_from(n).unwrap_or(u16::MAX)
    }
    fn matrix(&self) -> &Matrix {
        self.matrix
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
    matrix: Arc<Matrix>,
}

impl SnapBoard {
    pub fn new<B: Board>(b: &B, matrix: Arc<Matrix>) -> SnapBoard {
        let rows: Vec<_> = (0..b.len())
            .map(|ix| (b.summary(ix), b.deps(ix).into()))
            .collect();
        let mut by_id: Vec<_> = (0..b.len())
            .map(|ix| (rows[ix as usize].0.id, ix))
            .collect();
        by_id.sort_unstable();
        SnapBoard {
            rows,
            by_id,
            matrix,
        }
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
    fn running(&self, repo: &RepoKey) -> u16 {
        let n = self
            .rows
            .iter()
            .filter(|(s, _)| s.counts_toward_cap && s.repo == *repo)
            .count();
        u16::try_from(n).unwrap_or(u16::MAX)
    }
    fn matrix(&self) -> &Matrix {
        &self.matrix
    }
}
