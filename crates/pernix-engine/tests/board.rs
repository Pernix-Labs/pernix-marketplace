//! `board::counts` equals `pernix_rules::counts_toward_cap` on random items (design Testing > `board.rs`).

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use pernix_engine::board::counts;
use pernix_model::{Assignee, Item, ItemType, Millis, Skips, Stage, Status};
use pernix_rules::counts_toward_cap;
use pernix_store::{Entry, SealState, Who};
use proptest::prelude::*;

/// The entry `Index::put` writes for `item` (fields `counts` reads mapped the same way).
fn entry(item: &Item) -> Entry {
    Entry {
        id: item.id,
        repo: 0,
        project: 0,
        login: 0,
        ty: item.ty,
        status: item.status,
        skips: item.skips,
        seal: SealState::Open,
        assignee: match item.assignee {
            Assignee::None => Who::None,
            Assignee::Human => Who::Human,
            Assignee::Agent(_) => Who::Agent(0),
        },
        agent: None,
        model: None,
        status_since: item.status_since,
        wrote: Millis(0),
        rev: 0,
        title: item.title.clone(),
        deps: Box::new([]),
        error: None,
    }
}

proptest! {
    #[test]
    fn counts_matches_rules(st in 0usize..9, sk in 0u8..8, who in 0u8..3, spec: bool) {
        let ty = if spec { ItemType::Spec } else { ItemType::OneOff };
        let mut item = rules::fixture(ty, Status::ALL[st]);
        let stages = [Stage::CodeReview, Stage::Qa, Stage::Pr];
        item.skips = (0..3).filter(|i| sk & (1 << i) != 0).fold(Skips::NONE, |s, i| s.with(stages[i]));
        item.assignee = [Assignee::None, Assignee::Human, Assignee::Agent(0)][usize::from(who)];
        prop_assert_eq!(counts(&entry(&item)), counts_toward_cap(&item));
    }
}
