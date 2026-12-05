//! Actors and roles (R4).

use serde::{Deserialize, Serialize};

use crate::text::{AgentName, Handle, ModelName};

/// Who issued a command. Rules trust it as given (R4.1).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Actor {
    Human,
    System,
    Agent(AgentActor),
}

/// An agent identity, flagged foreman or not.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentActor {
    pub handle: Handle,
    pub agent: AgentName,
    // `None` when neither the claim nor Orca names it (E2): never a placeholder.
    #[serde(default)]
    pub model: Option<ModelName>,
    pub foreman: bool,
}

/// Compact actor stored in history: `Agent(i)` indexes `Item.actors` (design D6). 4 B.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActorRef {
    Human,
    System,
    Agent(u16),
}

/// Role an actor holds on an item.
#[allow(clippy::upper_case_acronyms)] // role codes are the spec's vocabulary
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Role {
    /// Human.
    H,
    /// Foreman.
    FM,
    /// Assignee.
    AS,
    /// Reviewer.
    RV,
    QA,
    /// Any agent.
    AG,
    SYS,
}

/// `u8` bitset of roles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoleSet(u8);

impl RoleSet {
    pub const EMPTY: Self = Self(0);

    pub const fn of(r: Role) -> Self {
        Self(1 << r as u8)
    }

    #[must_use]
    pub const fn with(self, r: Role) -> Self {
        Self(self.0 | Self::of(r).0)
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, r: Role) -> bool {
        self.0 & Self::of(r).0 != 0
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert!(size_of::<ActorRef>() <= 4);
        assert_eq!(size_of::<RoleSet>(), 1);
    }

    #[test]
    fn role_set() {
        let s = RoleSet::of(Role::FM).with(Role::H);
        assert!(s.contains(Role::H) && s.contains(Role::FM));
        assert!(!s.contains(Role::SYS) && !s.contains(Role::QA));
        assert!(RoleSet::EMPTY.is_empty());
        assert!(s.intersects(RoleSet::of(Role::H)));
        assert!(!s.intersects(RoleSet::of(Role::AG)));
        assert_eq!(
            RoleSet::of(Role::AS).union(RoleSet::of(Role::RV)),
            RoleSet::of(Role::RV).with(Role::AS)
        );
    }
}
