//! `pernix_rules::Board` over the store `Index`.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use pernix_model::{Dependency, ItemId, RepoKey};
use pernix_rules::{Board, Summary};
use pernix_store::{Entry, Index};

pub struct IndexBoard<'a> {
    pub index: &'a Index,
}

/// Same predicate as `pernix_rules::counts_toward_cap`: active, not report-only, not human.
pub fn counts(e: &Entry) -> bool {
    todo!()
}

impl Board for IndexBoard<'_> {
    fn len(&self) -> u32 {
        todo!()
    }
    fn index(&self, id: ItemId) -> Option<u32> {
        todo!()
    }
    fn summary(&self, ix: u32) -> Summary {
        todo!()
    }
    fn deps(&self, ix: u32) -> &[Dependency] {
        todo!()
    }
    fn running(&self, repo: &RepoKey) -> u16 {
        todo!()
    }
}
