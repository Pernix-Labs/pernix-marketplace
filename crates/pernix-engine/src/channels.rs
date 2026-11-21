//! Channel policy per command kind (R4.13, R4.14), checked before rules.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use pernix_model::wire::CmdTag;
use pernix_model::{Channel, CommandKind};

/// Bitset of `Channel`s, one bit per variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelSet(pub u8);

impl ChannelSet {
    pub const NONE: ChannelSet = ChannelSet(0);
    pub const ALL: ChannelSet = ChannelSet(u8::MAX);

    pub const fn of(ch: Channel) -> ChannelSet {
        todo!()
    }

    pub const fn contains(self, ch: Channel) -> bool {
        todo!()
    }
}

/// Every command allowed on every channel today (R4.14).
pub const CHANNELS: [ChannelSet; CmdTag::COUNT] = [ChannelSet::ALL; CmdTag::COUNT];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelNotAllowed {
    pub kind: CmdTag,
    pub channel: Channel,
}

/// Exhaustive over `CommandKind` (via `CmdTag::of`).
pub fn tag(kind: &CommandKind) -> CmdTag {
    todo!()
}

pub fn check(table: &[ChannelSet], tag: CmdTag, ch: Channel) -> Result<(), ChannelNotAllowed> {
    todo!()
}
