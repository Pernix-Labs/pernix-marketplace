//! Pure tier timing: bands, gates, backoff, CLI-mode floors (R6, design "Tick flow").

use crate::method::{Method, Tier};

/// Cadence rungs in seconds (R6.4); the backoff walks the same steps (R6.6).
pub const RUNGS_S: [u64; 6] = [2, 5, 10, 20, 60, 120];

const S: u64 = 1_000;
/// Tiers read while the runtime answers, in `Tier` order (bit = `Tier as u8`).
const TIERS: [Tier; 5] = [Tier::T0, Tier::T1, Tier::T2, Tier::T2r, Tier::T2b];
const ALL_TIERS: u8 = 0b1_1111;
/// `status.get` rides this T0 (every 5th T0, or forced).
const STATUS: u8 = 1 << 7;
const READ_NOW_MIN_MS: u64 = 2 * S;
const SHOW_MAX_AGE_MS: u64 = 60 * S;
const INBOX_HOT_MS: u64 = 60 * S;

const fn bit(t: Tier) -> u8 {
    1 << t as u8
}

/// Tiers due at one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Due(u8);

impl Due {
    pub fn contains(self, tier: Tier) -> bool {
        self.0 & bit(tier) != 0
    }

    /// This tick's T0 includes `status.get`.
    pub fn status_get(self) -> bool {
        self.0 & STATUS != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Due times per tier from the caller's clock. No allocation, no clock reads.
#[derive(Clone, Debug)]
pub struct Schedule {
    watched: bool,
    /// This machine has an open expert turn: T1 at the watched band (experts D6a 3).
    consults_open: bool,
    /// Any agent `working`/`waiting` or blocked (R6.4).
    hot: bool,
    inbox_moved_at: Option<u64>,
    t0_count: u64,
    /// Last read per tier; `None` = due now (start).
    last_at: [Option<u64>; 5],
    /// Tiers (and `STATUS`, `Probe`) due at the next tick regardless of cadence.
    forced: u8,
    /// `Some(i)` while Unavailable: the last wait was `RUNGS_S[i]`.
    backoff_step: Option<u8>,
    probe_at: u64,
    last_read_now: Option<u64>,
    /// A `read_now` inside the 2 s limit, served when the limit ends instead of dropped.
    deferred_read_now: bool,
    /// Watchdog rung offset (R3.7, R3.8); 0 = normal cadences.
    slow: u8,
}

impl Schedule {
    pub fn new(now_ms: u64) -> Schedule {
        Schedule {
            watched: false,
            consults_open: false,
            hot: false,
            inbox_moved_at: None,
            t0_count: 0,
            last_at: [None; 5],
            forced: 0,
            backoff_step: None,
            probe_at: now_ms,
            last_read_now: None,
            deferred_read_now: false,
            slow: 0,
        }
    }

    pub fn set_watched(&mut self, watched: bool) {
        self.watched = watched;
    }

    /// Counts as watched for T1 only (experts D6a 3).
    pub fn set_consults_open(&mut self, open: bool) {
        self.consults_open = open;
    }

    pub fn set_hot(&mut self, hot: bool) {
        self.hot = hot;
    }

    /// Watchdog rung offset `k` (R3.7, R3.8): laddered cadences move `k` rungs up `RUNGS_S`, capped at
    /// 120 s. Off-ladder T2b, probe backoff and forced reads are untouched (P3-P5).
    pub fn set_slow(&mut self, k: u8) {
        self.slow = k;
    }

    /// T0 band in seconds (R6.4).
    pub fn band_s(&self, now_ms: u64) -> u64 {
        let inbox_hot = self
            .inbox_moved_at
            .is_some_and(|t| now_ms.saturating_sub(t) < INBOX_HOT_MS);
        match (self.watched, self.hot || inbox_hot) {
            (false, _) => 10,
            (true, true) => 2,
            (true, false) => 5,
        }
    }

    fn cadence_ms(&self, tier: Tier, now_ms: u64) -> u64 {
        S * self.slowed_s(match tier {
            Tier::T0 => self.band_s(now_ms),
            Tier::T1 if self.watched || self.consults_open => 10,
            Tier::T1 => 60,
            Tier::T2 | Tier::T2r => 60,
            Tier::T2b => 300,
            Tier::Probe | Tier::OnDemand => return u64::MAX,
        })
    }

    fn slowed_s(&self, s: u64) -> u64 {
        match RUNGS_S.iter().position(|&r| r == s) {
            Some(i) => RUNGS_S[(i + usize::from(self.slow)).min(RUNGS_S.len() - 1)],
            None => s,
        }
    }

    fn tier_due_at(&self, tier: Tier, now_ms: u64) -> u64 {
        if self.forced & bit(tier) != 0 {
            return now_ms;
        }
        self.last_at[tier as usize]
            .map_or(now_ms, |l| l.saturating_add(self.cadence_ms(tier, now_ms)))
    }

    pub fn is_unavailable(&self) -> bool {
        self.backoff_step.is_some()
    }

    pub fn next_due(&self, now_ms: u64) -> u64 {
        let deferred = if self.deferred_read_now {
            self.read_now_at()
        } else {
            u64::MAX
        };
        self.next_due_tiers(now_ms).min(deferred.max(now_ms))
    }

    /// Earliest time the 2 s `read_now` limit accepts another one.
    fn read_now_at(&self) -> u64 {
        self.last_read_now
            .map_or(0, |t| t.saturating_add(READ_NOW_MIN_MS))
    }

    fn next_due_tiers(&self, now_ms: u64) -> u64 {
        if self.is_unavailable() {
            if self.forced & bit(Tier::Probe) != 0 {
                return now_ms;
            }
            return self.probe_at;
        }
        TIERS
            .iter()
            .map(|&t| self.tier_due_at(t, now_ms))
            .min()
            .unwrap_or(now_ms)
    }

    /// Due tiers at `now_ms`, each rescheduled from `now_ms` (single-flight: the caller reads them before
    /// the next call). While Unavailable only `Probe` (discovery + `status.get`, CLI probe per DD8) is due.
    pub fn due(&mut self, now_ms: u64) -> Due {
        if self.deferred_read_now && now_ms >= self.read_now_at() {
            self.read_now(now_ms);
        }
        if self.is_unavailable() {
            let due = self.forced & bit(Tier::Probe) != 0 || now_ms >= self.probe_at;
            self.forced = 0;
            return Due(if due { bit(Tier::Probe) } else { 0 });
        }
        let mut d = 0;
        for t in TIERS {
            if now_ms >= self.tier_due_at(t, now_ms) {
                d |= bit(t);
                self.last_at[t as usize] = Some(now_ms);
            }
        }
        if d & bit(Tier::T0) != 0 {
            if self.forced & STATUS != 0 || self.t0_count.is_multiple_of(5) {
                d |= STATUS;
            }
            self.t0_count += 1;
        }
        self.forced = 0;
        Due(d)
    }

    /// T0 saw a change (terminal set, `lastOutputAt`, inbox `sequence`): T1 is due now (R6.3).
    pub fn t0_changed(&mut self, now_ms: u64, inbox_moved: bool) {
        self.forced |= bit(Tier::T1);
        if inbox_moved {
            self.inbox_moved_at = Some(now_ms);
        }
    }

    /// R6.8: every tier due at the next tick, at most once per 2 s. Returns whether it was accepted
    /// now; one inside the limit is deferred to the limit's end, never dropped.
    pub fn read_now(&mut self, now_ms: u64) -> bool {
        if self.last_read_now.is_some() && now_ms < self.read_now_at() {
            self.deferred_read_now = true;
            return false;
        }
        self.deferred_read_now = false;
        self.last_read_now = Some(now_ms);
        self.forced = ALL_TIERS | STATUS | bit(Tier::Probe);
        true
    }

    /// R6.7: re-probe reads every method once, T2 and T2b included.
    pub fn reprobe(&mut self) {
        self.forced |= ALL_TIERS | STATUS;
    }

    /// Probe failed (or a tier read found the runtime gone): enter or walk the backoff (R6.6).
    pub fn probe_failed(&mut self, now_ms: u64) {
        let step = self
            .backoff_step
            .map_or(0, |s| (s + 1).min(RUNGS_S.len() as u8 - 1));
        self.backoff_step = Some(step);
        self.probe_at = now_ms.saturating_add(RUNGS_S[step as usize] * S);
    }

    /// Probe answered: backoff reset, tiers resume (stale tiers are due at once).
    pub fn probe_ok(&mut self) {
        self.backoff_step = None;
    }
}

/// CLI-mode floor (design "CLI fallback cost"): whether `m` may spawn the CLI now. Bands, gates and
/// `read_now` never shorten it. `None` floor = no CLI path.
pub(crate) fn cli_ready(m: Method, last_cli_at: Option<u64>, now_ms: u64) -> bool {
    match (m.cli_floor_s(), last_cli_at) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(f), Some(l)) => now_ms >= l.saturating_add(u64::from(f) * S),
    }
}

/// R6.5: `terminal.show` for one agent terminal. Never when `ps` rows carry `agentWait`.
pub(crate) fn show_due(
    agent_wait: bool,
    output_moved: bool,
    state_changed: bool,
    last_show_at: Option<u64>,
    now_ms: u64,
) -> bool {
    !agent_wait
        && (output_moved
            || state_changed
            || last_show_at.is_none_or(|l| now_ms >= l.saturating_add(SHOW_MAX_AGE_MS)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::{Reason, Route};
    use crate::snapshot::Path;

    /// Ticks from `from` until `to` (exclusive), returning each tick's time and due set.
    fn run(s: &mut Schedule, from: u64, to: u64) -> Vec<(u64, Due)> {
        let mut now = from;
        let mut out = Vec::new();
        while now < to {
            let d = s.due(now);
            if !d.is_empty() {
                out.push((now, d));
            }
            let next = s.next_due(now);
            assert!(next > now, "no progress at {now}");
            now = next;
        }
        out
    }

    fn times(ticks: &[(u64, Due)], t: Tier) -> Vec<u64> {
        ticks
            .iter()
            .filter(|(_, d)| d.contains(t))
            .map(|(n, _)| n / S)
            .collect()
    }

    #[test]
    fn everything_due_at_start() {
        let mut s = Schedule::new(0);
        assert_eq!(s.next_due(0), 0);
        let d = s.due(0);
        for t in TIERS {
            assert!(d.contains(t), "{t:?}");
        }
        assert!(d.status_get());
        assert!(!d.contains(Tier::Probe));
        assert!(s.due(0).is_empty());
    }

    #[test]
    fn t0_bands_unwatched_watched_hot() {
        let mut s = Schedule::new(0);
        assert_eq!(times(&run(&mut s, 0, 31 * S), Tier::T0), [0, 10, 20, 30]);

        let mut s = Schedule::new(0);
        s.set_watched(true);
        assert_eq!(times(&run(&mut s, 0, 16 * S), Tier::T0), [0, 5, 10, 15]);

        let mut s = Schedule::new(0);
        s.set_watched(true);
        s.set_hot(true);
        assert_eq!(times(&run(&mut s, 0, 7 * S), Tier::T0), [0, 2, 4, 6]);
        // Hot but unwatched stays at 10 s.
        s.set_watched(false);
        assert_eq!(s.band_s(0), 10);
    }

    #[test]
    fn inbox_move_keeps_band_hot_for_60s() {
        let mut s = Schedule::new(0);
        s.set_watched(true);
        s.t0_changed(1_000, true);
        assert_eq!(s.band_s(1_000), 2);
        assert_eq!(s.band_s(60_999), 2);
        assert_eq!(s.band_s(61_000), 5);
    }

    #[test]
    fn bands_sit_on_rungs_and_never_below_2s() {
        for watched in [false, true] {
            for hot in [false, true] {
                let mut s = Schedule::new(0);
                s.set_watched(watched);
                s.set_hot(hot);
                assert!(RUNGS_S.contains(&s.band_s(0)));
                let t0 = times(&run(&mut s, 0, 600 * S), Tier::T0);
                assert!(t0.windows(2).all(|w| w[1] - w[0] >= 2), "{t0:?}");
            }
        }
    }

    #[test]
    fn status_get_every_5th_t0() {
        let mut s = Schedule::new(0);
        let ticks = run(&mut s, 0, 100 * S);
        let st: Vec<_> = ticks
            .iter()
            .filter(|(_, d)| d.status_get())
            .map(|(n, _)| n / S)
            .collect();
        assert_eq!(st, [0, 50]);
    }

    #[test]
    fn t1_cadence_and_gate() {
        let mut s = Schedule::new(0);
        assert_eq!(times(&run(&mut s, 0, 121 * S), Tier::T1), [0, 60, 120]);
        let mut s = Schedule::new(0);
        s.set_watched(true);
        assert_eq!(times(&run(&mut s, 0, 21 * S), Tier::T1), [0, 10, 20]);

        // A T0 change makes T1 due in the same tick.
        let mut s = Schedule::new(0);
        s.due(0);
        assert!(s.due(10 * S).contains(Tier::T0));
        s.t0_changed(10 * S, false);
        assert_eq!(s.next_due(10 * S), 10 * S);
        let d = s.due(10 * S);
        assert!(d.contains(Tier::T1) && !d.contains(Tier::T0));
        // Next T1 counts from the gated read.
        assert_eq!(times(&run(&mut s, 11 * S, 71 * S), Tier::T1), [70]);
    }

    #[test]
    fn t2_t2r_t2b_cadences() {
        let mut s = Schedule::new(0);
        let ticks = run(&mut s, 0, 601 * S);
        assert_eq!(
            times(&ticks, Tier::T2),
            [0, 60, 120, 180, 240, 300, 360, 420, 480, 540, 600]
        );
        assert_eq!(times(&ticks, Tier::T2r), times(&ticks, Tier::T2));
        assert_eq!(times(&ticks, Tier::T2b), [0, 300, 600]);
    }

    // R12.3 / FD4: both catalog rows read on T2b only; the CLI twin of the agent list keeps its floor.
    #[test]
    fn catalog_rows_ride_t2b() {
        for m in [Method::AgentsInstalled, Method::ModelCatalog] {
            assert_eq!(m.tier(), Tier::T2b, "{m}");
        }
        assert_eq!(Method::ModelCatalog.cli_args(), None);
        assert!(!cli_ready(Method::ModelCatalog, None, 0));
        assert!(cli_ready(Method::AgentsInstalled, None, 0));
        assert!(!cli_ready(Method::AgentsInstalled, Some(0), 1799 * S));
        assert!(cli_ready(Method::AgentsInstalled, Some(0), 1800 * S));
        let mut s = Schedule::new(0);
        let ticks = run(&mut s, 0, 601 * S);
        assert_eq!(times(&ticks, Tier::T2b), [0, 300, 600]);
    }

    #[test]
    fn backoff_walks_rungs_caps_and_resets() {
        let mut s = Schedule::new(0);
        s.due(0);
        let mut now = 0;
        s.probe_failed(now);
        let mut waits = Vec::new();
        for _ in 0..8 {
            let next = s.next_due(now);
            waits.push((next - now) / S);
            assert!(s.due(next - 1).is_empty());
            let d = s.due(next);
            assert_eq!(d, Due(bit(Tier::Probe)), "only the probe while Unavailable");
            now = next;
            s.probe_failed(now);
        }
        assert_eq!(waits, [2, 5, 10, 20, 60, 120, 120, 120]);
        s.probe_ok();
        assert!(!s.is_unavailable());
        // Tiers resume at once; a new outage starts again at 2 s.
        assert!(s.due(now).contains(Tier::T0));
        s.probe_failed(now);
        assert_eq!(s.next_due(now) - now, 2 * S);
    }

    #[test]
    fn read_now_marks_all_due_at_most_every_2s() {
        let mut s = Schedule::new(0);
        s.due(0);
        assert!(s.read_now(1_000));
        assert_eq!(s.next_due(1_000), 1_000);
        let d = s.due(1_000);
        for t in TIERS {
            assert!(d.contains(t), "{t:?}");
        }
        assert!(d.status_get());
        assert!(!s.read_now(2_999));
        assert!(s.due(2_999).is_empty());
        // Deferred, not dropped: served when the limit ends, runs included.
        assert_eq!(s.next_due(2_999), 3_000);
        let d = s.due(3_000);
        assert!(d.contains(Tier::T2r) && d.contains(Tier::T2b), "{d:?}");
        assert!(!s.read_now(3_000));
        assert!(s.due(4_999).is_empty());
        assert!(s.due(5_000).contains(Tier::T2r));
        s.due(5_000);
        assert!(s.read_now(7_000));
        assert!(s.due(7_000).contains(Tier::T2b));

        // While Unavailable it forces the probe.
        s.probe_failed(7_000);
        assert!(s.read_now(9_000));
        assert_eq!(s.due(9_000), Due(bit(Tier::Probe)));
    }

    #[test]
    fn reprobe_marks_all_due() {
        let mut s = Schedule::new(0);
        s.due(0);
        s.due(10 * S);
        s.reprobe();
        let d = s.due(12 * S);
        for t in TIERS {
            assert!(d.contains(t), "{t:?}");
        }
        assert!(d.status_get());
    }

    fn slowed(watched: bool, hot: bool, k: u8) -> Schedule {
        let mut s = Schedule::new(0);
        s.set_watched(watched);
        s.set_hot(hot);
        s.set_slow(k);
        s
    }

    // Design C5 effect table: cadence in s per tier (and band) for offsets 0-5.
    #[test]
    fn slow_offset_table_per_tier() {
        let rows: [(Tier, bool, bool, [u64; 6]); 8] = [
            (Tier::T0, true, true, [2, 5, 10, 20, 60, 120]),
            (Tier::T0, true, false, [5, 10, 20, 60, 120, 120]),
            (Tier::T0, false, false, [10, 20, 60, 120, 120, 120]),
            (Tier::T1, true, false, [10, 20, 60, 120, 120, 120]),
            (Tier::T1, false, false, [60, 120, 120, 120, 120, 120]),
            (Tier::T2, false, false, [60, 120, 120, 120, 120, 120]),
            (Tier::T2r, false, false, [60, 120, 120, 120, 120, 120]),
            (Tier::T2b, false, false, [300; 6]),
        ];
        for (tier, watched, hot, want) in rows {
            for k in 0..6u8 {
                let got = slowed(watched, hot, k).cadence_ms(tier, 0) / S;
                assert_eq!(
                    got, want[k as usize],
                    "{tier:?} watched={watched} hot={hot} k={k}"
                );
                assert!(got >= 2);
            }
        }
        // Past the cap stays at the top rung.
        assert_eq!(slowed(true, true, 9).cadence_ms(Tier::T0, 0), 120 * S);
    }

    #[test]
    fn slow_offset_0_keeps_next_due_sequence() {
        for watched in [false, true] {
            for hot in [false, true] {
                let mut a = slowed(watched, hot, 0);
                let mut b = Schedule::new(0);
                b.set_watched(watched);
                b.set_hot(hot);
                assert_eq!(run(&mut a, 0, 900 * S), run(&mut b, 0, 900 * S));
            }
        }
    }

    #[test]
    fn slow_offset_ticks_and_t2b() {
        let mut s = slowed(false, false, 1);
        let ticks = run(&mut s, 0, 601 * S);
        assert_eq!(times(&ticks, Tier::T0)[..4], [0, 20, 40, 60]);
        assert_eq!(times(&ticks, Tier::T2), [0, 120, 240, 360, 480, 600]);
        assert_eq!(times(&ticks, Tier::T2b), [0, 300, 600]);
    }

    #[test]
    fn slow_offset_leaves_backoff_and_read_now() {
        let mut s = slowed(true, true, 5);
        s.due(0);
        let mut now = 0;
        s.probe_failed(now);
        let mut waits = Vec::new();
        for _ in 0..7 {
            let next = s.next_due(now);
            waits.push((next - now) / S);
            s.due(next);
            now = next;
            s.probe_failed(now);
        }
        assert_eq!(waits, [2, 5, 10, 20, 60, 120, 120]);
        s.probe_ok();

        let mut s = slowed(true, true, 5);
        s.due(0);
        assert!(s.read_now(1_000));
        assert_eq!(s.next_due(1_000), 1_000);
        assert!(s.due(1_000).contains(Tier::T0));
        assert!(!s.read_now(2_999));
        assert!(s.read_now(3_000));
    }

    #[test]
    fn show_gate() {
        assert!(!show_due(true, true, true, None, 0), "agentWait present");
        assert!(show_due(false, false, false, None, 0), "never shown");
        assert!(show_due(false, true, false, Some(0), 1));
        assert!(show_due(false, false, true, Some(0), 1));
        assert!(!show_due(false, false, false, Some(0), 59_999));
        assert!(show_due(false, false, false, Some(0), 60_000));
    }

    #[test]
    fn cli_floors_per_method() {
        let floors = [
            (Method::StatusGet, 1800),
            (Method::TerminalList, 300),
            (Method::Inbox, 600),
            (Method::WorktreePs, 300),
            (Method::WorkerList, 300),
            (Method::RunList, 600),
            (Method::RepoList, 1800),
            (Method::ProjectList, 1800),
        ];
        for (m, f) in floors {
            assert!(cli_ready(m, None, 0), "{m}");
            assert!(!cli_ready(m, Some(1), f * S), "{m}");
            assert!(cli_ready(m, Some(1), f * S + 1), "{m}");
        }
        assert!(!cli_ready(Method::TerminalShow, None, 0), "no CLI path");
    }

    /// One simulated hour, every method CLI-routed from the start. Returns CLI spawns per method and
    /// socket retries. `force` fires `read_now` and the T1 gate at every chance.
    fn cli_routed_hour(watched: bool, hot: bool, force: bool) -> ([u32; Method::COUNT], u32) {
        const HOUR: u64 = 3_600 * S;
        let mut s = Schedule::new(0);
        s.set_watched(watched);
        s.set_hot(hot);
        let mut routes: [Route; Method::COUNT] = std::array::from_fn(|_| Route::new());
        for m in Method::ALL {
            routes[m.index()].route_cli(m, Reason::Unreachable, 0);
        }
        let (mut now, mut spawns, mut socket_retries) = (0, [0u32; Method::COUNT], 0u32);
        while now < HOUR {
            if force {
                s.read_now(now);
            }
            let mut d = s.due(now);
            if force && d.contains(Tier::T0) {
                s.t0_changed(now, true);
                let gated = s.due(now);
                d = Due(d.0 | gated.0);
            }
            for m in Method::ALL {
                let due = match m {
                    Method::StatusGet => d.status_get(),
                    _ => d.contains(m.tier()),
                };
                if !due {
                    continue;
                }
                let r = &mut routes[m.index()];
                match r.next(m, now) {
                    Some(Path::Cli) => {
                        spawns[m.index()] += 1;
                        r.cli_ok(now);
                    }
                    Some(Path::Socket) => {
                        socket_retries += 1;
                        r.socket_failed(m, Reason::Unreachable, now);
                    }
                    None => {}
                }
            }
            let next = s.next_due(now);
            assert!(next > now);
            now = next;
        }
        (spawns, socket_retries)
    }

    /// Per hour: 3 x 12 (300 s) + 2 x 6 (600 s) + 3 x 2 (1800 s); `terminal.show` has no CLI path.
    fn assert_once_per_floor_slot(spawns: &[u32; Method::COUNT]) {
        for m in Method::ALL {
            let want = m.cli_floor_s().map_or(0, |f| 3_600 / f);
            assert_eq!(spawns[m.index()], want, "{m}");
        }
    }

    /// Worst case: watched, hot, `read_now` and the T1 gate at every chance. Floors still bound spawns to
    /// <= 0.94/min (design "CLI fallback cost").
    #[test]
    fn fully_cli_routed_hour_spawns_per_min() {
        let (spawns, socket_retries) = cli_routed_hour(true, true, true);
        let total: u32 = spawns.iter().sum();
        let per_min = f64::from(total) / 60.0;
        println!(
            "fully CLI-routed: {total} spawns/h = {per_min:.2}/min, {socket_retries} socket retries"
        );
        assert!(per_min <= 0.94, "{per_min}");
        assert_once_per_floor_slot(&spawns);
        assert!(socket_retries > 0, "socket retried free while CLI-routed");
    }

    /// Unwatched, no forcing: socket retries on the 60 s tiers must not starve the CLI slots (R5.7).
    #[test]
    fn unwatched_cli_routed_hour_spawns_once_per_floor_slot() {
        let (spawns, socket_retries) = cli_routed_hour(false, false, false);
        assert_once_per_floor_slot(&spawns);
        assert!(socket_retries > 0, "socket retried while CLI-routed");
    }
}
