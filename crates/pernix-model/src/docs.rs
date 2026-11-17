//! Spec doc gates and approvals (R8).

use crate::id::AttachmentId;
use crate::text::ContentHash;
use crate::time::Millis;

/// One of the three Spec docs, in gate order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// Doc gate state (R8.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DocGate {
    #[default]
    Missing,
    Draft,
    PendingReview,
    Approved,
    ChangesRequested,
}

/// One doc's gate, current version and approval.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocState {
    pub gate: DocGate,
    pub current: Option<AttachmentId>,
    pub submitted_at: Option<Millis>,
    pub approval: Option<Approval>,
    pub changes_on: Option<AttachmentId>,
}

/// Hash-bound approval record (R8.8).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Approval {
    pub by: Approver,
    pub via: Via,
    pub quote: Option<Box<str>>,
    pub at: Millis,
    pub hash: ContentHash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Approver {
    Human,
    Foreman,
}

/// How an approval arrived. `Verbal` = human quote recorded by the foreman.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Via {
    Ui,
    Cli,
    Verbal,
    AutoApprove,
}
