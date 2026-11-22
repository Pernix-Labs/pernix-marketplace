//! `pernix_rules::Board` over the store `Index`.

use pernix_model::wire::BoardQuery;
use pernix_model::{Dependency, ItemId, RepoKey};
use pernix_rules::{Board, Summary};
use pernix_store::{Entry, Index, Who};

pub struct IndexBoard<'a> {
    pub index: &'a Index,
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
}
