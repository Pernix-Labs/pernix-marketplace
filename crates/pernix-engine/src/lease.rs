//! Per-item start lease (assignee-start D12): taken by the start check, released by record or
//! abort, expired lazily. Memory only, so a daemon start begins with none (R5.10).

use std::collections::HashMap;
use std::time::Duration;

use pernix_model::{AgentName, Handle, ItemId, Millis, ModelName, RuleError};

/// CLI kill bound 150 s (D4) + 30 s margin.
pub const START_LEASE: Duration = Duration::from_secs(180);

struct Lease {
    token: Box<str>,
    holder: Handle,
    until: Millis,
    /// Item agent and model at check time: the record phase records what was spawned.
    pick: (Option<AgentName>, Option<ModelName>),
}

/// How a release or the gate names a lease.
#[derive(Clone, Copy, Debug)]
pub enum LeaseRef<'a> {
    Token(&'a str),
    Holder(&'a Handle),
}

impl Lease {
    fn matches(&self, by: LeaseRef<'_>) -> bool {
        match by {
            LeaseRef::Token(t) => *self.token == *t,
            LeaseRef::Holder(h) => self.holder == *h,
        }
    }
}

#[derive(Default)]
pub struct Leases {
    map: HashMap<ItemId, Lease>,
}

impl Leases {
    /// Drops `id`'s lease once expired; returns the live one.
    fn live(&mut self, id: ItemId, now: Millis) -> Option<&Lease> {
        if self.map.get(&id).is_some_and(|l| l.until <= now) {
            self.map.remove(&id);
        }
        self.map.get(&id)
    }

    /// A live lease on `id` refuses with `AssignmentOpen` (D11b), whoever holds it.
    pub fn take(
        &mut self,
        id: ItemId,
        holder: Handle,
        token: Box<str>,
        now: Millis,
    ) -> Result<(), RuleError> {
        if self.live(id, now).is_some() {
            return Err(RuleError::AssignmentOpen);
        }
        let ms = i64::try_from(START_LEASE.as_millis()).unwrap_or(i64::MAX);
        self.map.insert(
            id,
            Lease {
                token,
                holder,
                until: Millis(now.0.saturating_add(ms)),
                pick: (None, None),
            },
        );
        Ok(())
    }

    /// Passes when no live lease exists or any of `by` names it.
    pub fn gate(&mut self, id: ItemId, by: &[LeaseRef<'_>], now: Millis) -> Result<(), RuleError> {
        match self.live(id, now) {
            Some(l) if !by.iter().any(|b| l.matches(*b)) => Err(RuleError::AssignmentOpen),
            _ => Ok(()),
        }
    }

    /// Items with a live lease at `now`; expired ones are skipped, not dropped.
    pub fn live_ids(&self, now: Millis) -> impl Iterator<Item = ItemId> + '_ {
        self.map
            .iter()
            .filter(move |(_, l)| l.until > now)
            .map(|(id, _)| *id)
    }

    /// Stores the checked agent and model on `id`'s lease.
    pub fn stamp(&mut self, id: ItemId, pick: (Option<AgentName>, Option<ModelName>)) {
        if let Some(l) = self.map.get_mut(&id) {
            l.pick = pick;
        }
    }

    /// Agent and model stamped on `id`'s live lease named by `token`.
    pub fn pick(
        &mut self,
        id: ItemId,
        token: &str,
        now: Millis,
    ) -> Option<(Option<AgentName>, Option<ModelName>)> {
        self.live(id, now)
            .filter(|l| l.matches(LeaseRef::Token(token)))
            .map(|l| l.pick)
    }

    /// Drops `id`'s lease, whoever holds it.
    pub fn clear(&mut self, id: ItemId) {
        self.map.remove(&id);
    }

    /// No-op when absent, expired or named by neither token nor holder.
    pub fn release(&mut self, id: ItemId, by: LeaseRef<'_>, now: Millis) {
        if self.live(id, now).is_some_and(|l| l.matches(by)) {
            self.map.remove(&id);
        }
    }
}
