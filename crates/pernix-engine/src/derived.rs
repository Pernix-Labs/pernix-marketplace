//! Per-item derived data (DE3, DE4) and the merge event diff (DE5).

use pernix_model::role_agent::{RoleAgent, own_at};
use pernix_model::{
    AgentName, AgentRole, Assignee, DocGate, Effort, FlagSet, IdemKey, Item, ItemId, Millis,
    ModelName, Observations, Op, Outcome,
};
use pernix_rules::{Fnv, MoveOption, flags, moves};
use pernix_store::Index;

use crate::board::IndexBoard;
use crate::events::group;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Derived {
    pub gates: Option<[DocGate; 4]>,
    /// The item's own effort: the index entry has none.
    pub effort: Option<Effort>,
    /// The agent that really started, when an agent is assigned (`Assignee::Agent`).
    pub started: Option<Box<Started>>,
    pub flags: FlagSet,
    /// `flags` under the other Auto Merge default, on a Spec without its own value only: a
    /// default change swaps the two, no item read (review F3).
    pub other: Option<FlagSet>,
    /// `flags` under the other Auto Approve default, on a Spec following it (D10).
    pub other_approve: Option<FlagSet>,
    /// `flags` under both defaults flipped, on a Spec following both (D10).
    pub other_both: Option<FlagSet>,
    /// Sorted `identity` of every history event.
    pub seen: Box<[u64]>,
    /// Lowercased description, the search text (R2, DS3).
    pub text: Box<str>,
    /// `moves` for the Human viewer (R6, DS13); the board borrows it.
    pub moves_h: [MoveOption; 9],
    pub outcome: Option<Outcome>,
}

/// The agent assigned to an item, as its last start recorded it (`Derived::started`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    pub agent: AgentName,
    pub model: Option<ModelName>,
    /// When the start was recorded; None when no record or start event was found.
    pub at: Option<Millis>,
    /// The Coordinator entry the start used, when it was a one-start choice or the item's own
    /// entry at that start (`own_at`).
    pub own: Option<RoleAgent>,
}

/// `Derived::started` of an item with an agent assigned (C2).
fn started_of(item: &Item) -> Option<Box<Started>> {
    let Assignee::Agent(i) = item.assignee else {
        return None;
    };
    let actor = item.actors.get(usize::from(i))?;
    let events = item.history.as_slice();
    let mut started = Started {
        agent: actor.agent,
        model: actor.model,
        at: None,
        own: None,
    };
    let ix = item.assignments.iter().rposition(|r| r.actor == i);
    let position = ix.and_then(|ix| {
        events.iter().position(
            |ev| matches!(ev.op, Op::AssignmentStarted { index } if usize::from(index) == ix),
        )
    });
    if let (Some(ix), Some(p)) = (ix, position) {
        started.at = Some(item.assignments[ix].started);
        let key = &events[p].key;
        started.own = events
            .iter()
            .find_map(|ev| match &ev.op {
                Op::RoleAgent(c)
                    if ev.key == *key && c.role == AgentRole::Coordinator && c.once =>
                {
                    Some(c.to)
                }
                _ => None,
            })
            .unwrap_or_else(|| own_at(item, p));
    }
    Some(Box::new(started))
}

/// `fnv64(item id ‖ key ‖ group index)` (DE5).
pub fn identity(item: ItemId, key: &IdemKey, group: u16) -> u64 {
    let mut h = Fnv::new();
    h.bytes(&item.raw())
        .count(key.as_str().len())
        .bytes(key.as_str().as_bytes())
        .bytes(&group.to_le_bytes());
    h.finish()
}

/// Sorted identities of every history event of `item`.
pub fn seen(item: &Item) -> Box<[u64]> {
    let mut v: Vec<u64> = (0..item.history.len())
        .map(|ix| identity(item.id, &item.history.as_slice()[ix].key, group(item, ix)))
        .collect();
    v.sort_unstable();
    v.into_boxed_slice()
}

/// Gates, flags, seen ids, search text and Human moves of one loaded item.
pub fn derive(
    item: &Item,
    board: &IndexBoard<'_>,
    obs: &Observations,
    cap: u16,
    now: pernix_model::Millis,
) -> Derived {
    let (flags, other, other_approve, other_both) = flag_sets(item, board, obs, cap, now);
    Derived {
        gates: item.docs.as_ref().map(|d| d.each_ref().map(|s| s.gate)),
        effort: item.effort,
        started: started_of(item),
        flags,
        other,
        other_approve,
        other_both,
        seen: seen(item),
        text: item
            .description
            .chars()
            .flat_map(char::to_lowercase)
            .collect::<String>()
            .into(),
        moves_h: moves(item, &pernix_model::Actor::Human, board, cap),
        outcome: item.outcome,
    }
}

/// `Derived::flags`, `other`, `other_approve` and `other_both` (D10).
pub type FlagSets = (FlagSet, Option<FlagSet>, Option<FlagSet>, Option<FlagSet>);

/// `Derived::flags` and its variants under each flipped default (D10).
pub fn flag_sets(
    item: &Item,
    board: &IndexBoard<'_>,
    obs: &Observations,
    cap: u16,
    now: pernix_model::Millis,
) -> FlagSets {
    let under = |merge: bool, approve: bool| {
        let b = IndexBoard {
            auto_merge_default: board.auto_merge_default != merge,
            auto_approve_default: board.auto_approve_default != approve,
            ..*board
        };
        flags(item, &b, obs, cap, now)
    };
    let (m, a) = (item.follows_default(), item.approve_follows_default());
    (
        under(false, false),
        m.then(|| under(true, false)),
        a.then(|| under(false, true)),
        (m && a).then(|| under(true, true)),
    )
}

/// History positions of `item` whose identity is not in `seen` (sorted), in file order, with their group index.
pub fn unseen(item: &Item, seen: &[u64], out: &mut Vec<(usize, u16)>) {
    out.clear();
    for (ix, ev) in item.history.as_slice().iter().enumerate() {
        let g = group(item, ix);
        if seen.binary_search(&identity(item.id, &ev.key, g)).is_err() {
            out.push((ix, g));
        }
    }
}

/// Index positions of items whose `deps` name `id` (DE4 reverse scan).
pub fn dependents(index: &Index, id: ItemId, out: &mut Vec<u32>) {
    out.clear();
    out.extend((0..index.len()).filter(|&ix| index.get(ix).deps.iter().any(|d| d.target == id)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::text::parse_idem_key;

    #[test]
    fn identity_separates_fields() {
        let (a, b) = (ItemId::from_raw([1; 5]), ItemId::from_raw([2; 5]));
        let k = parse_idem_key("k1").unwrap();
        let k2 = parse_idem_key("k2").unwrap();
        let ids = [
            identity(a, &k, 0),
            identity(a, &k, 1),
            identity(b, &k, 0),
            identity(a, &k2, 0),
        ];
        for i in 0..ids.len() {
            for j in i + 1..ids.len() {
                assert_ne!(ids[i], ids[j]);
            }
        }
        assert_eq!(identity(a, &k, 0), ids[0]);
    }
}
