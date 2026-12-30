//! Derived flags and the observations they read (R13).

use serde::{Deserialize, Serialize};

use crate::docs::DocKind;
use crate::id::{ConsultId, ItemId, ThreadId};
use crate::item::Until;
use crate::status::Stage;
use crate::time::Millis;

/// Flag kind, declared in severity order (R13.8): most severe first.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum FlagKind {
    Tampered,
    Attention,
    WaitingHuman,
    WaitingForeman,
    Blocked,
    Paused,
}

/// Why a flag is raised. The kind fixes which reasons apply (design "Flags").
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum FlagReason {
    Dependency {
        target: ItemId,
        until: Until,
        abandoned: bool,
    },
    Capacity,
    DocApproval(DocKind),
    ThreadTurn(ThreadId),
    MergePermission,
    // Not raised any more; kept so stored and wire values still parse.
    Proposal,
    AgentBlocked,
    PrVerdict,
    RoundCap(Stage),
    QaEnv,
    DispatchFailed,
    DispatchLost,
    TerminalGone,
    NoHeartbeat,
    Paused,
    SealMismatch,
    StartRequested,
    /// `waiting: foreman` while a DAG coord is escalated.
    DagCap,
    /// The open PR conflicts with its base (GitHub `mergeable: CONFLICTING`); no CI runs.
    PrConflict,
    /// `attention` while GitHub's merge refusal stands (R8.7).
    MergeRefused,
    /// `waiting: foreman` while a Spike report awaits acceptance.
    SpikeReview,
    /// `attention` while `gh` auth keeps failing for the login that reads this item's PR (R5-1).
    CiAuth,
    /// `attention` while `gh` keeps not answering the token read for that login. `CiAuth` wins.
    CiStalled,
    /// `attention` while no doorbell to the item's agent is accepted.
    AgentUnreachable,
    /// `waiting: human` while an expert's open turn waits in its terminal (experts D6a 5a).
    ExpertWaiting(ConsultId),
    /// `attention`: nobody works on the item for too long (quiet-items R1.4). `woken`: when Pernix
    /// woke the coordinator, left out when it can not wake him (R9.1).
    AgentStopped {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        woken: Option<Millis>,
    },
    /// `attention`: an active item without an open assignment (quiet-items R4.1).
    NoAgent,
    /// `waiting: foreman` while the coordinator's wait for the foreman runs (quiet-items R5.7).
    Asked,
    /// `waiting: foreman` while a merged item or an accepted Spike is not Done (quiet-items R6.4).
    Close,
}

impl FlagReason {
    /// An agent, Pernix or the foreman handles this reason by itself: it never hides one that does not.
    pub const fn others_handle(self) -> bool {
        match self {
            Self::PrConflict | Self::CiStalled | Self::MergeRefused => true,
            Self::Dependency { .. }
            | Self::Capacity
            | Self::DocApproval(_)
            | Self::ThreadTurn(_)
            | Self::MergePermission
            | Self::Proposal
            | Self::AgentBlocked
            | Self::PrVerdict
            | Self::RoundCap(_)
            | Self::QaEnv
            | Self::DispatchFailed
            | Self::DispatchLost
            | Self::TerminalGone
            | Self::NoHeartbeat
            | Self::Paused
            | Self::SealMismatch
            | Self::StartRequested
            | Self::DagCap
            | Self::SpikeReview
            | Self::CiAuth
            | Self::AgentUnreachable
            | Self::ExpertWaiting(_)
            | Self::AgentStopped { .. }
            | Self::NoAgent
            | Self::Asked
            | Self::Close => false,
        }
    }
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flag {
    pub kind: FlagKind,
    pub reason: FlagReason,
    pub raised_at: Millis,
}

/// At most one flag per kind, slot = `FlagKind as usize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlagSet([Option<Flag>; 6]);

impl FlagSet {
    pub const EMPTY: Self = Self([None; 6]);

    /// Stores `flag` unless its kind already holds a flag that wins: a reason others do not handle
    /// beats one they handle ([`FlagReason::others_handle`]); among equals the older `raised_at` wins
    /// (design: oldest reason wins), a tie keeps the stored one.
    pub fn insert(&mut self, flag: Flag) {
        let rank = |f: &Flag| (f.reason.others_handle(), f.raised_at);
        if let Some(slot) = self.0.get_mut(flag.kind as usize)
            && slot.is_none_or(|old| rank(&flag) < rank(&old))
        {
            *slot = Some(flag);
        }
    }

    pub fn get(&self, kind: FlagKind) -> Option<Flag> {
        self.0.get(kind as usize).copied().flatten()
    }

    /// Flags in severity order.
    pub fn iter(&self) -> impl Iterator<Item = Flag> + '_ {
        self.0.iter().flatten().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }
}

/// Plain observed facts with their observation times (R13.6). Rules never fetch them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Observations {
    pub liveness: Option<(Liveness, Millis)>,
    pub dispatch: Option<(DispatchHealth, Millis)>,
    pub last_heartbeat: Option<Millis>,
    pub seal: Option<(SealCheck, Millis)>,
    /// First of the consecutive CI auth failures, once they persist (R5-1).
    pub ci_auth: Option<Millis>,
    /// First of the stalled CI token reads in a row, once they repeat.
    pub ci_stalled: Option<Millis>,
    /// The oldest open consultation turn whose expert waits for a person, since when (D6a 5a).
    pub expert_waiting: Option<(ConsultId, Millis)>,
    /// The oldest non-expert wait of the item, since when (D9).
    pub agent_waiting: Option<Millis>,
    /// The agent runs on another computer: no flag about its silence here (R12.2).
    pub elsewhere: bool,
}

/// Assignee terminal state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Liveness {
    Working,
    BlockedOnInput,
    TerminalGone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DispatchHealth {
    Ok,
    Failed,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SealCheck {
    Match,
    Mismatch,
}

crate::ts_as!(FlagSet => Vec<Flag>);

/// Wire form: array of raised flags, severity order.
impl Serialize for FlagSet {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.iter())
    }
}

impl<'de> Deserialize<'de> for FlagSet {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut set = Self::EMPTY;
        for f in Vec::<Flag>::deserialize(d)? {
            set.insert(f);
        }
        Ok(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flag(kind: FlagKind, at: i64) -> Flag {
        Flag {
            kind,
            reason: FlagReason::Paused,
            raised_at: Millis(at),
        }
    }

    #[test]
    fn severity_order_and_oldest_wins() {
        let mut s = FlagSet::EMPTY;
        assert!(s.is_empty());
        s.insert(flag(FlagKind::Paused, 1));
        s.insert(flag(FlagKind::Blocked, 5));
        s.insert(flag(FlagKind::Blocked, 3));
        s.insert(flag(FlagKind::Blocked, 9));
        s.insert(flag(FlagKind::Tampered, 2));
        s.insert(flag(FlagKind::WaitingHuman, 4));
        let kinds: Vec<_> = s.iter().map(|f| f.kind).collect();
        assert_eq!(
            kinds,
            [
                FlagKind::Tampered,
                FlagKind::WaitingHuman,
                FlagKind::Blocked,
                FlagKind::Paused
            ]
        );
        assert_eq!(
            s.get(FlagKind::Blocked).map(|f| f.raised_at),
            Some(Millis(3))
        );
        assert_eq!(s.get(FlagKind::Attention), None);
    }

    #[test]
    fn a_reason_others_handle_never_hides_one_for_the_human() {
        let at = |reason, at| Flag {
            kind: FlagKind::Attention,
            reason,
            raised_at: Millis(at),
        };
        let (conflict, failed) = (
            at(FlagReason::PrConflict, 1),
            at(FlagReason::DispatchFailed, 5),
        );
        for order in [[conflict, failed], [failed, conflict]] {
            let mut s = FlagSet::EMPTY;
            order.into_iter().for_each(|f| s.insert(f));
            assert_eq!(s.get(FlagKind::Attention), Some(failed), "{order:?}");
        }
    }

    #[test]
    fn sizes() {
        assert!(size_of::<Flag>() <= 32, "Flag {}", size_of::<Flag>());
    }
}
