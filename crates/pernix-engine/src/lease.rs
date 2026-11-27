//! Per-item leases (assignee-start D12, spec-engine "Leases"): taken by a check, released by
//! record or abort, expired lazily. Memory only, so a daemon start begins with none (R5.10).
//! `Core` keeps two maps: start leases and DAG leases, each with its own payload.

use std::collections::HashMap;
use std::time::Duration;

use pernix_model::{AgentName, Handle, ItemId, Millis, ModelName};

/// CLI kill bound 150 s (D4) + 30 s margin.
pub const START_LEASE: Duration = Duration::from_secs(180);
/// One Orca child kill bound in the CLI (spec-engine "Leases").
pub const ORCA_CALL_KILL: Duration = Duration::from_secs(30);
/// Event mint: one Orca call + 30 s margin.
pub const DAG_MINT_LEASE: Duration = Duration::from_secs(60);

/// Materialize: one `task-list`, one block and one create per coord, one block per orphan,
/// each `ORCA_CALL_KILL`, + 30 s margin.
pub fn materialize_lease(coords: usize, orphans: usize) -> Duration {
    let calls = 1 + 2 * coords + orphans;
    ORCA_CALL_KILL * u32::try_from(calls).unwrap_or(u32::MAX) + ORCA_CALL_KILL
}

/// Item agent and model at start check time: the record phase records what was spawned.
pub type StartPick = (Option<AgentName>, Option<ModelName>);

/// A live lease held by another caller, until `until`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    pub until: Millis,
}

struct Lease<T> {
    token: Box<str>,
    holder: Handle,
    until: Millis,
    data: T,
}

/// How a release or the gate names a lease.
#[derive(Clone, Copy, Debug)]
pub enum LeaseRef<'a> {
    Token(&'a str),
    Holder(&'a Handle),
}

impl<T> Lease<T> {
    fn matches(&self, by: LeaseRef<'_>) -> bool {
        match by {
            LeaseRef::Token(t) => *self.token == *t,
            LeaseRef::Holder(h) => self.holder == *h,
        }
    }
}

pub struct Leases<T = StartPick> {
    map: HashMap<ItemId, Lease<T>>,
}

impl<T> Default for Leases<T> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
        }
    }
}

fn add(now: Millis, dur: Duration) -> Millis {
    Millis(
        now.0
            .saturating_add(i64::try_from(dur.as_millis()).unwrap_or(i64::MAX)),
    )
}

impl<T: Default> Leases<T> {
    /// Drops `id`'s lease once expired; returns the live one.
    fn live(&mut self, id: ItemId, now: Millis) -> Option<&Lease<T>> {
        if self.map.get(&id).is_some_and(|l| l.until <= now) {
            self.map.remove(&id);
        }
        self.map.get(&id)
    }

    /// A live lease on `id` refuses with `Held`, whoever holds it.
    pub fn take(
        &mut self,
        id: ItemId,
        holder: Handle,
        token: Box<str>,
        now: Millis,
        dur: Duration,
    ) -> Result<Millis, Held> {
        if let Some(l) = self.live(id, now) {
            return Err(Held { until: l.until });
        }
        let until = add(now, dur);
        self.map.insert(
            id,
            Lease {
                token,
                holder,
                until,
                data: T::default(),
            },
        );
        Ok(until)
    }

    /// Passes when no live lease exists or any of `by` names it.
    pub fn gate(&mut self, id: ItemId, by: &[LeaseRef<'_>], now: Millis) -> Result<(), Held> {
        match self.live(id, now) {
            Some(l) if !by.iter().any(|b| l.matches(*b)) => Err(Held { until: l.until }),
            _ => Ok(()),
        }
    }

    /// True when `id` has a live lease at `now`.
    pub fn is_live(&mut self, id: ItemId, now: Millis) -> bool {
        self.live(id, now).is_some()
    }

    /// Items with a live lease at `now`; expired ones are skipped, not dropped.
    pub fn live_ids(&self, now: Millis) -> impl Iterator<Item = ItemId> + '_ {
        self.map
            .iter()
            .filter(move |(_, l)| l.until > now)
            .map(|(id, _)| *id)
    }

    /// Stores `data` on `id`'s lease.
    pub fn stamp(&mut self, id: ItemId, data: T) {
        if let Some(l) = self.map.get_mut(&id) {
            l.data = data;
        }
    }

    /// Data stamped on `id`'s live lease named by `token`.
    pub fn data(&mut self, id: ItemId, token: &str, now: Millis) -> Option<&T> {
        self.live(id, now)
            .filter(|l| l.matches(LeaseRef::Token(token)))
            .map(|l| &l.data)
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

impl Leases<StartPick> {
    /// Agent and model stamped on `id`'s live lease named by `token`.
    pub fn pick(&mut self, id: ItemId, token: &str, now: Millis) -> Option<StartPick> {
        self.data(id, token, now).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materialize_duration() {
        // 1 task-list + 2 per coord + 1 per orphan, 30 s each, + 30 s.
        assert_eq!(materialize_lease(0, 0), Duration::from_secs(60));
        assert_eq!(
            materialize_lease(3, 2),
            Duration::from_secs((1 + 6 + 2) * 30 + 30)
        );
    }
}
