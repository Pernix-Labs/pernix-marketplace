//! Spec doc gates and approvals (R8).

use serde::{Deserialize, Serialize};

use crate::id::AttachmentId;
use crate::text::ContentHash;
use crate::time::Millis;

/// One of the three Spec docs, in gate order.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DocKind {
    Requirements,
    Design,
    Tasks,
}

impl DocKind {
    pub const ALL: [Self; 3] = [Self::Requirements, Self::Design, Self::Tasks];
}

/// `u8` bitset of docs (Auto Approve set).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DocSet(u8);

impl DocSet {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(0b111);

    #[must_use]
    pub const fn with(self, d: DocKind) -> Self {
        Self(self.0 | 1 << d as u8)
    }

    #[must_use]
    pub const fn without(self, d: DocKind) -> Self {
        Self(self.0 & !(1 << d as u8))
    }

    pub const fn contains(self, d: DocKind) -> bool {
        self.0 & 1 << d as u8 != 0
    }
}

/// Wire form: list of doc names in gate order.
impl Serialize for DocSet {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(DocKind::ALL.iter().filter(|d| self.contains(**d)))
    }
}

crate::ts_as!(DocSet => Vec<DocKind>);

impl<'de> Deserialize<'de> for DocSet {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Vec::<DocKind>::deserialize(d)?
            .into_iter()
            .fold(Self::NONE, Self::with))
    }
}

/// Doc gate state (R8.1).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DocGate {
    #[default]
    Missing,
    Draft,
    PendingReview,
    Approved,
    ChangesRequested,
}

/// One doc's gate, current version and approval.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub gate: DocGate,
    pub current: Option<AttachmentId>,
    pub submitted_at: Option<Millis>,
    pub approval: Option<Approval>,
    pub changes_on: Option<AttachmentId>,
}

/// Hash-bound approval record (R8.8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub by: Approver,
    pub via: Via,
    pub quote: Option<Box<str>>,
    pub at: Millis,
    pub hash: ContentHash,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Approver {
    Human,
    Foreman,
    /// Migrated approval with no recorded approver; written only by the migrate route.
    System,
}

/// How an approval arrived. `Verbal` = human quote recorded by the foreman.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    Ui,
    Cli,
    Verbal,
    AutoApprove,
    /// Approval carried over by `pernix migrate`; never accepted from a client.
    Migrated,
}
