//! Read-only board view, apply context and id minting (design D5, D10).

use crate::matrix::Matrix;
use pernix_model::{
    ActorRef, Channel, Dependency, Id, IdemKey, Item, ItemId, ItemType, Millis, Op, RepoKey,
    RuleError, Status,
};

/// What rules read about another item on the board. `Copy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub id: ItemId,
    pub ty: ItemType,
    pub status: Status,
    pub repo: RepoKey,
}

/// Read-only board view filled by the caller. Indices are dense `0..len()` (design D10).
pub trait Board {
    fn len(&self) -> u32;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn index(&self, id: ItemId) -> Option<u32>;
    /// `ix` comes from `index`.
    fn summary(&self, ix: u32) -> Summary;
    fn deps(&self, ix: u32) -> &[Dependency];
    /// In-progress count over the whole board (R13.3): items that `counts_toward_cap`, plus
    /// live start leases of items other than the one being checked (D18).
    fn in_progress(&self) -> u16;
    /// Agent matrix the create, edit and start checks read (design D14).
    fn matrix(&self) -> &Matrix;
    /// True when some item's `relates_to` holds `target` (Spike follow-up, R2.4).
    fn related_to(&self, _target: ItemId) -> bool {
        false
    }
    /// Auto Merge default for Spec and Task items set to Use default (auto-merge-default D6).
    fn auto_merge_default(&self) -> bool {
        false
    }
    /// Auto Approve default (On = all four docs on a Spec, test cases on a Task) for items set to
    /// Use default (auto-approve-default D6). Required: the initial On is permissive, a missed override must not compile.
    fn auto_approve_default(&self) -> bool;
    /// The repo of `item` is known to have no CI, so a green without checks counts
    /// (it_80e0f27af1). Not known by default: such a green does not count.
    fn known_no_ci(&self, _item: ItemId) -> bool {
        false
    }
    /// Project and global entries of `role` (it_59e90fcbf6); none by default.
    fn role_defaults(
        &self,
        _project: &pernix_model::ProjectKey,
        _role: pernix_model::AgentRole,
    ) -> [Option<pernix_model::RoleAgent>; 2] {
        [None, None]
    }
}

/// Everything `apply` reads besides the item: time, entropy, board, running cap.
pub struct Ctx<'a, B: Board> {
    pub now: Millis,
    /// 5 bytes per minted id, consumed in order.
    pub entropy: &'a [u8],
    pub board: &'a B,
    /// In-progress item limit, global (R13.1; stored, default 3).
    pub cap: u16,
    /// Recorded on every event; no rule reads it (P5 DE7).
    pub channel: Channel,
}

/// Event metadata for one accepted command. Commit handlers append through it.
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub at: Millis,
    pub actor: ActorRef,
    pub channel: Channel,
    pub key: IdemKey,
    pub fp: u64,
}

impl Stamp {
    /// Appends one event for this command.
    pub fn push(&self, item: &mut Item, op: Op) {
        item.history
            .append(self.at, self.actor, self.channel, self.key, self.fp, op);
    }
}

/// The `n`th id (0-based) from `ctx.entropy`. `EntropyExhausted` when short.
pub fn mint<K, B: Board>(ctx: &Ctx<'_, B>, n: usize) -> Result<Id<K>, RuleError> {
    let start = n.checked_mul(5).ok_or(RuleError::EntropyExhausted)?;
    ctx.entropy
        .get(start..start + 5)
        .and_then(|b| <[u8; 5]>::try_from(b).ok())
        .map(Id::from_raw)
        .ok_or(RuleError::EntropyExhausted)
}

/// A new item id from the first 5 entropy bytes, unique on the board.
pub fn mint_item<B: Board>(ctx: &Ctx<'_, B>) -> Result<ItemId, RuleError> {
    let id = mint(ctx, 0)?;
    if ctx.board.index(id).is_some() {
        return Err(RuleError::IdCollision);
    }
    Ok(id)
}

/// The `n`th id scoped to `item` (thread, post, attachment, note, submission),
/// rejected with `IdCollision` if any scoped id of the item has the same bytes.
pub fn mint_scoped<K, B: Board>(
    item: &Item,
    ctx: &Ctx<'_, B>,
    n: usize,
) -> Result<Id<K>, RuleError> {
    let id: Id<K> = mint(ctx, n)?;
    if scoped_in_use(item, id.raw()) {
        return Err(RuleError::IdCollision);
    }
    Ok(id)
}

fn scoped_in_use(item: &Item, raw: [u8; 5]) -> bool {
    item.threads
        .iter()
        .any(|t| t.id.raw() == raw || t.posts.iter().any(|p| p.id.raw() == raw))
        || item.attachments.iter().any(|a| a.id.raw() == raw)
        || item.notes.iter().any(|n| n.id.raw() == raw)
        || item.submissions.iter().any(|s| s.id.raw() == raw)
}
