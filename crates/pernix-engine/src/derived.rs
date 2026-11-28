//! Per-item derived data (DE3, DE4) and the merge event diff (DE5).

use pernix_model::{Dependency, DocGate, FlagSet, IdemKey, Item, ItemId, ItemType, Observations};
use pernix_rules::matrix::Matrix;
use pernix_rules::{Board, Fnv, MoveOption, Summary, flags, moves};
use pernix_store::Index;

use crate::events::group;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Derived {
    pub gates: Option<[DocGate; 3]>,
    pub flags: FlagSet,
    /// `flags` under the other Auto Merge default, on a Spec without its own value only: a
    /// default change swaps the two, no item read (review F3).
    pub other: Option<FlagSet>,
    /// Sorted `identity` of every history event.
    pub seen: Box<[u64]>,
    /// Lowercased description, the search text (R2, DS3).
    pub text: Box<str>,
    /// `moves` for the Human viewer (R6, DS13); the board borrows it.
    pub moves_h: [MoveOption; 9],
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
pub fn derive<B: Board>(
    item: &Item,
    board: &B,
    obs: &Observations,
    cap: u16,
    now: pernix_model::Millis,
) -> Derived {
    let (flags, other) = flag_sets(item, board, obs, cap, now);
    Derived {
        gates: item.docs.as_ref().map(|d| d.each_ref().map(|s| s.gate)),
        flags,
        other,
        seen: seen(item),
        text: item
            .description
            .chars()
            .flat_map(char::to_lowercase)
            .collect::<String>()
            .into(),
        moves_h: moves(item, &pernix_model::Actor::Human, board, cap),
    }
}

/// `Derived::flags` and `Derived::other`.
pub fn flag_sets<B: Board>(
    item: &Item,
    board: &B,
    obs: &Observations,
    cap: u16,
    now: pernix_model::Millis,
) -> (FlagSet, Option<FlagSet>) {
    let other = (item.ty == ItemType::Spec && item.auto_merge.is_none())
        .then(|| flags(item, &Flipped(board), obs, cap, now));
    (flags(item, board, obs, cap, now), other)
}

/// `B` with the other Auto Merge default.
struct Flipped<'a, B>(&'a B);

impl<B: Board> Board for Flipped<'_, B> {
    fn len(&self) -> u32 {
        self.0.len()
    }
    fn index(&self, id: ItemId) -> Option<u32> {
        self.0.index(id)
    }
    fn summary(&self, ix: u32) -> Summary {
        self.0.summary(ix)
    }
    fn deps(&self, ix: u32) -> &[Dependency] {
        self.0.deps(ix)
    }
    fn in_progress(&self) -> u16 {
        self.0.in_progress()
    }
    fn matrix(&self) -> &Matrix {
        self.0.matrix()
    }
    fn auto_merge_default(&self) -> bool {
        !self.0.auto_merge_default()
    }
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
