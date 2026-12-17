//! Pure scheduling over slots: commit, push, fetch per `Repo::due`, staging sweep hourly.

use pernix_model::Millis;
use pernix_store::Due;

use crate::core::Slot;

/// Position in `Core.repos`.
pub type SlotIx = u16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Commit,
    Push,
    Fetch,
    Sweep,
}

/// Staging sweep period.
pub const SWEEP_EVERY_MS: i64 = 3_600_000;
/// Staged uploads older than this are swept (`older_than = now - 24 h`).
pub const STAGING_TTL_MS: i64 = 86_400_000;

/// Single-flight flags of one slot: a net job is queued or running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flight {
    pub fetch: bool,
    pub push: bool,
}

/// Earliest due operation over every slot, skipping `parked` ones (a no-job or failed op at an
/// unchanged due time); ties go to the lower slot, then commit, push, fetch, sweep.
pub fn next(
    slots: &[Slot],
    now: Millis,
    parked: &[(Millis, SlotIx, Op)],
) -> Option<(Millis, SlotIx, Op)> {
    (0..)
        .zip(slots)
        .filter_map(|(ix, s)| Some((ix, s, s.repo.as_ref()?.due())))
        .flat_map(|(ix, s, due)| {
            ops(due, s.flight, s.last.sweep, now).map(move |(t, op)| (t, ix, op))
        })
        .filter(|e| !parked.contains(e))
        .min_by_key(|&(at, ix, _)| (at, ix))
}

/// One slot's due operations; a net op in flight is skipped, a never-swept slot sweeps now.
fn ops(
    due: Due,
    f: Flight,
    swept: Option<Millis>,
    now: Millis,
) -> impl Iterator<Item = (Millis, Op)> {
    let sweep = swept.map_or(now, |t| Millis(t.0.saturating_add(SWEEP_EVERY_MS)));
    [
        due.commit.map(|t| (t, Op::Commit)),
        due.push.filter(|_| !f.push).map(|t| (t, Op::Push)),
        (!f.fetch).then_some((due.fetch, Op::Fetch)),
        Some((sweep, Op::Sweep)),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{LastOps, RepoState, Ring};

    const NOW: Millis = Millis(10_000_000);

    fn earliest(due: Due, f: Flight, swept: Option<Millis>, now: Millis) -> Option<(Millis, Op)> {
        ops(due, f, swept, now).min_by_key(|&(t, _)| t)
    }

    fn due(commit: Option<i64>, push: Option<i64>, fetch: i64) -> Due {
        Due {
            commit: commit.map(Millis),
            push: push.map(Millis),
            fetch: Millis(fetch),
        }
    }

    #[test]
    fn earliest_due_wins_in_op_order() {
        let swept = Some(NOW);
        let d = due(Some(300), Some(200), 100);
        assert_eq!(
            earliest(d, Flight::default(), swept, NOW),
            Some((Millis(100), Op::Fetch))
        );
        let d = due(Some(100), Some(100), 100);
        assert_eq!(
            earliest(d, Flight::default(), swept, NOW),
            Some((Millis(100), Op::Commit))
        );
        let d = due(None, None, NOW.0 + 5 * SWEEP_EVERY_MS);
        assert_eq!(
            earliest(d, Flight::default(), swept, NOW),
            Some((Millis(NOW.0 + SWEEP_EVERY_MS), Op::Sweep))
        );
    }

    #[test]
    fn single_flight_skips_net_ops() {
        let d = due(None, Some(100), 50);
        let f = Flight {
            fetch: true,
            push: false,
        };
        assert_eq!(
            earliest(d, f, Some(NOW), NOW),
            Some((Millis(100), Op::Push))
        );
        let f = Flight {
            fetch: true,
            push: true,
        };
        assert_eq!(
            earliest(d, f, Some(NOW), NOW),
            Some((Millis(NOW.0 + SWEEP_EVERY_MS), Op::Sweep))
        );
    }

    #[test]
    fn sweep_hourly_with_24h_ttl() {
        let d = due(None, None, i64::MAX);
        let f = Flight::default();
        assert_eq!(earliest(d, f, None, NOW), Some((NOW, Op::Sweep)));
        assert_eq!(
            earliest(d, f, Some(Millis(NOW.0 - 1)), NOW),
            Some((Millis(NOW.0 - 1 + 3_600_000), Op::Sweep))
        );
        assert_eq!(STAGING_TTL_MS, 24 * 3_600_000);
    }

    #[test]
    fn closed_slots_are_never_due() {
        let slot = Slot {
            repo: None,
            orca_id: "r1".into(),
            name: "".into(),
            path: "r1".into(),
            folder: false,
            remote: None,
            state: RepoState::NeedsLogin,
            last: LastOps::default(),
            reports: Ring::new(),
            flight: Flight::default(),
            opening: None,
            retry: crate::core::Retry::default(),
        };
        assert_eq!(next(&[slot], NOW, &[]), None);
        assert_eq!(next(&[], NOW, &[]), None);
    }
}
