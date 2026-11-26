//! Channel policy per command kind (R4.13, R4.14), checked before rules.

use pernix_model::wire::CmdTag;
use pernix_model::{Channel, CommandKind};

/// Bitset of `Channel`s, one bit per variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelSet(pub u8);

impl ChannelSet {
    pub const NONE: ChannelSet = ChannelSet(0);
    pub const ALL: ChannelSet = ChannelSet(u8::MAX);

    pub const fn of(ch: Channel) -> ChannelSet {
        ChannelSet(1 << ch as u8)
    }

    pub const fn contains(self, ch: Channel) -> bool {
        self.0 & ChannelSet::of(ch).0 != 0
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
    CmdTag::of(kind)
}

pub fn check(table: &[ChannelSet], tag: CmdTag, ch: Channel) -> Result<(), ChannelNotAllowed> {
    if table.get(tag as usize).is_some_and(|set| set.contains(ch)) {
        Ok(())
    } else {
        Err(ChannelNotAllowed {
            kind: tag,
            channel: ch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::{DocKind, NoteId, Via};

    const ALL_CH: [Channel; 5] = [
        Channel::Ui,
        Channel::CliHuman,
        Channel::CliTerminal,
        Channel::System,
        Channel::Unknown,
    ];

    #[test]
    fn every_tag_allows_every_channel() {
        assert_eq!(CHANNELS.len(), CmdTag::COUNT);
        assert!(CHANNELS.iter().all(|s| *s == ChannelSet::ALL));
        for set in CHANNELS {
            assert!(ALL_CH.iter().all(|ch| set.contains(*ch)));
        }
        assert_eq!(check(&CHANNELS, CmdTag::RecordRuling, Channel::Ui), Ok(()));
        for tag in [CmdTag::RequestStart, CmdTag::CancelStartRequest] {
            for ch in [Channel::Ui, Channel::CliHuman, Channel::CliTerminal] {
                assert_eq!(check(&CHANNELS, tag, ch), Ok(()));
            }
        }
    }

    #[test]
    fn tag_is_cmd_tag_of() {
        assert_eq!(tag(&CommandKind::Resume), CmdTag::Resume);
        let k = CommandKind::DeleteNote {
            note: NoteId::from_raw([1; 5]),
        };
        assert_eq!(tag(&k), CmdTag::DeleteNote);
    }

    /// Restricting an entry is a data change to the table only (R4.14).
    #[test]
    fn restricted_table_rejects() {
        let mut table = CHANNELS;
        table[CmdTag::ApproveDoc as usize] = ChannelSet::of(Channel::Ui);
        let k = CommandKind::ApproveDoc {
            doc: DocKind::Design,
            hash: pernix_model::ContentHash::parse(&format!("sha256:{}", "0".repeat(64))).unwrap(),
            via: Via::Cli,
            quote: None,
        };
        assert_eq!(
            check(&table, tag(&k), Channel::CliHuman),
            Err(ChannelNotAllowed {
                kind: CmdTag::ApproveDoc,
                channel: Channel::CliHuman
            })
        );
        assert_eq!(check(&table, tag(&k), Channel::Ui), Ok(()));
        assert_eq!(check(&table, CmdTag::Move, Channel::CliHuman), Ok(()));
        assert!(!ChannelSet::NONE.contains(Channel::Ui));
    }
}
