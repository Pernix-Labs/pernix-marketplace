//! Statuses, item types, stages and skips (R3, R6).

use serde::{Deserialize, Serialize};

/// Item status (R3.1).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Status {
    Draft,
    Planned,
    Specifying,
    InProgress,
    CodeReview,
    Qa,
    Pr,
    Done,
    Abandoned,
}

impl Status {
    pub const ALL: [Self; 9] = [
        Self::Draft,
        Self::Planned,
        Self::Specifying,
        Self::InProgress,
        Self::CodeReview,
        Self::Qa,
        Self::Pr,
        Self::Done,
        Self::Abandoned,
    ];

    /// Done or Abandoned.
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Abandoned)
    }

    /// Work is running: Specifying through PR (counts toward capacity, R5.8).
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Specifying | Self::InProgress | Self::CodeReview | Self::Qa | Self::Pr
        )
    }
}

/// `u16` bitset of statuses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StatusSet(u16);

impl StatusSet {
    pub const EMPTY: Self = Self(0);

    pub const fn of(s: Status) -> Self {
        Self(1 << s as u8)
    }

    #[must_use]
    pub const fn with(self, s: Status) -> Self {
        Self(self.0 | Self::of(s).0)
    }

    pub const fn contains(self, s: Status) -> bool {
        self.0 & Self::of(s).0 != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Item type. 1 B.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ItemType {
    Spec,
    Task,
    Spike,
}

impl ItemType {
    /// Task: tiny. Spec: small, medium, large. Spike: all four.
    pub const fn sizes(self) -> &'static [Size] {
        match self {
            Self::Task => &[Size::Tiny],
            Self::Spec => &[Size::Small, Size::Medium, Size::Large],
            Self::Spike => &[Size::Tiny, Size::Small, Size::Medium, Size::Large],
        }
    }
}

/// Item priority. Stored on every item from create on.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Priority {
    Low,
    Medium,
    High,
    Urgent,
}

/// Item size.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Size {
    Tiny,
    Small,
    Medium,
    Large,
}

/// Item category, on any type.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Category {
    Feature,
    Bug,
    Nfr,
    Chore,
}

/// Skippable stage, in stage order (R6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Stage {
    CodeReview,
    Qa,
    Pr,
}

impl Stage {
    pub const ALL: [Self; 3] = [Self::CodeReview, Self::Qa, Self::Pr];
}

/// `u8` bitset over code-review, qa, pr.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Skips(u8);

impl Skips {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(0b111);

    #[must_use]
    pub const fn with(self, s: Stage) -> Self {
        Self(self.0 | 1 << s as u8)
    }

    pub const fn contains(self, s: Stage) -> bool {
        self.0 & 1 << s as u8 != 0
    }

    /// All three stages skipped: a Spike.
    pub const fn is_all(self) -> bool {
        self.0 == Self::ALL.0
    }
}

/// Wire form: list of skipped stage names.
impl Serialize for Skips {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(Stage::ALL.iter().filter(|st| self.contains(**st)))
    }
}

crate::ts_as!(Skips => Vec<Stage>);

impl<'de> Deserialize<'de> for Skips {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Vec::<Stage>::deserialize(d)?
            .into_iter()
            .fold(Self::NONE, Self::with))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(size_of::<Status>(), 1);
        assert_eq!(size_of::<StatusSet>(), 2);
        assert_eq!(size_of::<Skips>(), 1);
    }

    #[test]
    fn predicates() {
        let terminal: Vec<_> = Status::ALL
            .into_iter()
            .filter(|s| s.is_terminal())
            .collect();
        assert_eq!(terminal, [Status::Done, Status::Abandoned]);
        let active = Status::ALL.into_iter().filter(|s| s.is_active()).count();
        assert_eq!(active, 5);
        assert!(!Status::Draft.is_active() && !Status::Planned.is_active());
    }

    #[test]
    fn status_set() {
        let set = StatusSet::of(Status::Draft).with(Status::Abandoned);
        assert!(set.contains(Status::Draft) && set.contains(Status::Abandoned));
        assert!(!set.contains(Status::Pr));
        assert!(StatusSet::EMPTY.is_empty());
    }

    #[test]
    fn item_type_kebab() {
        for (t, w) in [
            (ItemType::Spec, "\"spec\""),
            (ItemType::Task, "\"task\""),
            (ItemType::Spike, "\"spike\""),
        ] {
            assert_eq!(serde_json::to_string(&t).unwrap(), w);
            assert_eq!(serde_json::from_str::<ItemType>(w).unwrap(), t);
        }
        assert!(serde_json::from_str::<ItemType>("\"one-off\"").is_err());
        assert_eq!(size_of::<ItemType>(), 1);
    }

    #[test]
    fn skips() {
        let s = Skips::NONE.with(Stage::Qa);
        assert!(s.contains(Stage::Qa) && !s.contains(Stage::Pr) && !s.is_all());
        let all = Stage::ALL.into_iter().fold(Skips::NONE, Skips::with);
        assert_eq!(all, Skips::ALL);
        assert!(all.is_all());
    }
}
