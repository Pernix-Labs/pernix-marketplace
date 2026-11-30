//! Own CPU and memory meter and watchdog (R1.4, R1.7, R3). Pure: samples come from the caller.

use pernix_model::Millis;
use pernix_model::wire::{EndedBreach, FootprintLimits, LimitState, Slowed};

/// 0.2 % of one core, in parts per million (R3.1; human ruling 2026-11-30, was 0.15 %).
pub const LIMIT_CPU_PPM: u32 = 2_000;
/// Resident bytes limit (R3.1).
pub const LIMIT_RSS: u64 = 40 << 20;
/// Samples ignored by the watchdog at start and after each cold scan (R3.2).
pub const HOLD_SAMPLES: u8 = 2;
/// Minimum spacing between samples (R1.1).
pub const MIN_GAP_MS: u64 = 60_000;
/// Breach continuation and clear interval per rung (R3.8, P1, P2).
pub const CLEAR_MS: u64 = 900_000;
/// Samples kept (R1.4).
pub const RING: usize = 16;
/// Highest rung offset (120 s on `RUNGS_S`).
pub const MAX_SLOW: u8 = 5;
/// Consecutive samples over (or under) that start (or end) a breach (R3.2, R3.3).
const RUN: u8 = 2;

/// One measurement. `None` means the source failed (never zero, R1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub mono_ms: u64,
    pub wall: Millis,
    pub cpu_ns: Option<u64>,
    pub rss: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Cpu,
    Rss,
}

/// One log line each (R3.5). `SlowDown(k)` / `SlowUp(k)` carry the new offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    BreachStart(Limit),
    BreachEnd(Limit),
    SlowDown(u8),
    SlowUp(u8),
}

/// Result of one `push`. `changed`: offset differs from before the push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub offset: u8,
    pub changed: bool,
    pub events: [Option<Event>; 4],
}

/// Copy served to `/api/system` (route adds items, cold scan, sample age).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub cpu_ppm15: Option<u32>,
    pub cpu_span_ms: Option<u64>,
    pub cpu_ppm1: Option<u32>,
    pub rss_bytes: Option<u64>,
    pub rss_peak_bytes: Option<u64>,
    pub limits: FootprintLimits,
    pub cpu: LimitState,
    pub rss: LimitState,
    pub idle_tick_allocs: Option<u32>,
    pub slowed: Option<Slowed>,
    pub restored_at: Option<Millis>,
    pub sampled_mono: Option<u64>,
}

/// Per-limit breach tracker. `run` counts overs while clear, unders while in breach.
#[derive(Clone, Copy, Debug)]
struct Watch {
    st: LimitState,
    run: u8,
    run_start: Millis,
    run_peak: u64,
    /// Start of this limit's current 15 min continued-breach interval (P1, per limit).
    step_from: Millis,
}

impl Watch {
    fn in_breach(&self) -> bool {
        self.st.over_since.is_some()
    }

    fn reset(&mut self) {
        self.run = 0;
    }

    /// Absent value is neither over nor under and breaks a run.
    fn judge(&mut self, v: Option<u64>, limit: u64, wall: Millis) -> Option<bool> {
        let Some(v) = v else {
            self.run = 0;
            return None;
        };
        let over = v > limit;
        match self.st.over_since {
            None if over => {
                if self.run == 0 {
                    self.run_start = wall;
                    self.run_peak = v;
                } else {
                    self.run_peak = self.run_peak.max(v);
                }
                self.run += 1;
                if self.run < RUN {
                    return None;
                }
                self.st.over_since = Some(self.run_start);
                self.st.peak = Some(self.run_peak);
                self.step_from = wall;
                self.run = 0;
                Some(true)
            }
            None => {
                self.run = 0;
                None
            }
            Some(start) => {
                self.st.peak = self.st.peak.max(Some(v));
                if over {
                    self.run = 0;
                    return None;
                }
                self.run += 1;
                if self.run < RUN {
                    return None;
                }
                self.st.last = Some(EndedBreach {
                    start,
                    end: wall,
                    peak: self.st.peak.unwrap_or(v),
                });
                self.st.over_since = None;
                self.st.peak = None;
                self.run = 0;
                Some(false)
            }
        }
    }
}

/// Fixed-size meter: no heap, no clock read, no syscall.
#[derive(Clone, Debug)]
pub struct Meter {
    gap_ms: u64,
    ring: [Option<Sample>; RING],
    /// Next write slot.
    head: usize,
    hold: u8,
    /// `mono_ms` of the sample that ended the latest hold: `cpu15` bases on it or later.
    base_mono: u64,
    seen_scans: Option<u32>,
    cpu1: Option<u32>,
    cpu15: Option<(u32, u64)>,
    rss: Option<u64>,
    rss_peak: Option<u64>,
    cpu: Watch,
    mem: Watch,
    offset: u8,
    /// Start of the current 15 min clear interval (P2); `None` while in breach or never breached.
    clear_from: Option<Millis>,
    slowed_since: Option<Millis>,
    restored_at: Option<Millis>,
    idle_allocs: Option<u32>,
    sampled_mono: Option<u64>,
}

impl Meter {
    /// `gap_ms` is `MIN_GAP_MS` in the daemon; tests and seams may shorten it.
    #[must_use]
    pub const fn new(gap_ms: u64) -> Self {
        Self {
            gap_ms,
            ring: [None; RING],
            head: 0,
            hold: HOLD_SAMPLES,
            base_mono: 0,
            seen_scans: None,
            cpu1: None,
            cpu15: None,
            rss: None,
            rss_peak: None,
            cpu: Watch {
                st: LimitState {
                    over_since: None,
                    peak: None,
                    last: None,
                },
                run: 0,
                run_start: Millis(0),
                run_peak: 0,
                step_from: Millis(0),
            },
            mem: Watch {
                st: LimitState {
                    over_since: None,
                    peak: None,
                    last: None,
                },
                run: 0,
                run_start: Millis(0),
                run_peak: 0,
                step_from: Millis(0),
            },
            offset: 0,
            clear_from: None,
            slowed_since: None,
            restored_at: None,
            idle_allocs: None,
            sampled_mono: None,
        }
    }

    /// True when no sample exists or at least the gap passed since the last one.
    #[must_use]
    pub fn due(&self, mono_ms: u64) -> bool {
        self.sampled_mono
            .is_none_or(|last| mono_ms.saturating_sub(last) >= self.gap_ms)
    }

    pub fn set_idle_allocs(&mut self, n: u32) {
        self.idle_allocs = Some(n);
    }

    /// Record `s`; `scans` is the cold scan counter (a change restarts the hold).
    pub fn push(&mut self, s: Sample, scans: u32) -> Step {
        let prev = self.newest();
        self.ring[self.head] = Some(s);
        self.head = (self.head + 1) % RING;
        self.sampled_mono = Some(s.mono_ms);

        if self.seen_scans.is_some_and(|n| n != scans) {
            self.hold = HOLD_SAMPLES;
        }
        self.seen_scans = Some(scans);
        let held = self.hold > 0;
        if held {
            self.hold -= 1;
            if self.hold == 0 {
                // Rebase so the start burst and cold scans stay out of `cpu15` (review F1 ruling).
                self.base_mono = s.mono_ms;
            }
        }

        self.cpu1 = match (prev.and_then(|p| p.cpu_ns), s.cpu_ns) {
            (Some(a), Some(b)) => ppm(a, b, s.wall.0 - prev.map_or(0, |p| p.wall.0)).or(self.cpu1),
            _ => None,
        };
        self.cpu15 = match (self.base15(s.wall), s.cpu_ns) {
            (Some((wall, a)), Some(b)) => {
                let span = s.wall.0 - wall.0;
                ppm(a, b, span)
                    .map(|p| (p, span.unsigned_abs()))
                    .or(self.cpu15)
            }
            _ => None,
        };
        self.rss = s.rss;
        self.rss_peak = self.rss_peak.max(s.rss);

        let mut events = [None; 4];
        let mut n = 0;
        let mut emit = |e: Event| {
            events[n] = Some(e);
            n += 1;
        };
        let mut started = 0;
        let mut ended = false;
        if held {
            self.cpu.reset();
            self.mem.reset();
        } else {
            let cpu = self.cpu15.map(|(p, _)| u64::from(p));
            for (lim, w, v, max) in [
                (Limit::Cpu, &mut self.cpu, cpu, u64::from(LIMIT_CPU_PPM)),
                (Limit::Rss, &mut self.mem, s.rss, LIMIT_RSS),
            ] {
                match w.judge(v, max, s.wall) {
                    Some(true) => {
                        started += 1;
                        emit(Event::BreachStart(lim));
                    }
                    Some(false) => {
                        ended = true;
                        emit(Event::BreachEnd(lim));
                    }
                    None => {}
                }
            }
        }

        let before = self.offset;
        // One rung per limit starting a breach, one more per 15 min each limit stays in it (P1).
        let mut up = started;
        for w in [&mut self.cpu, &mut self.mem] {
            if w.in_breach() && elapsed(w.step_from, s.wall) >= CLEAR_MS {
                up += 1;
                w.step_from = s.wall;
            }
        }
        self.offset = (self.offset + up).min(MAX_SLOW);
        if started > 0 {
            self.clear_from = None;
        } else if !self.cpu.in_breach() && !self.mem.in_breach() {
            if ended {
                self.clear_from = Some(s.wall);
            }
            if let Some(c) = self.clear_from
                && self.offset > 0
                && elapsed(c, s.wall) >= CLEAR_MS
            {
                self.offset -= 1;
                self.clear_from = Some(s.wall);
            }
        }

        let changed = self.offset != before;
        if changed {
            if self.offset > before {
                emit(Event::SlowDown(self.offset));
            } else {
                emit(Event::SlowUp(self.offset));
            }
            match (before, self.offset) {
                (0, _) => {
                    self.slowed_since = Some(s.wall);
                    self.restored_at = None;
                }
                (_, 0) => {
                    self.slowed_since = None;
                    self.restored_at = Some(s.wall);
                }
                _ => {}
            }
        }
        Step {
            offset: self.offset,
            changed,
            events,
        }
    }

    #[must_use]
    pub fn view(&self) -> View {
        View {
            cpu_ppm15: self.cpu15.map(|(p, _)| p),
            cpu_span_ms: self.cpu15.map(|(_, s)| s),
            cpu_ppm1: self.cpu1,
            rss_bytes: self.rss,
            rss_peak_bytes: self.rss_peak,
            limits: FootprintLimits {
                cpu_ppm: LIMIT_CPU_PPM,
                rss_bytes: LIMIT_RSS,
            },
            cpu: self.cpu.st,
            rss: self.mem.st,
            idle_tick_allocs: self.idle_allocs,
            slowed: self.slowed_since.map(|since| Slowed {
                rungs: self.offset,
                since,
            }),
            restored_at: self.restored_at,
            sampled_mono: self.sampled_mono,
        }
    }

    fn newest(&self) -> Option<Sample> {
        self.ring[(self.head + RING - 1) % RING]
    }

    /// Newest older slot with CPU at least 15 min before `wall`, else the oldest older slot with
    /// CPU ("since start"). Slots before the latest hold end are skipped. Called after `s` is
    /// written, so the newest slot is skipped.
    fn base15(&self, wall: Millis) -> Option<(Millis, u64)> {
        let mut oldest = None;
        for i in 2..=RING {
            let Some(x) = self.ring[(self.head + RING - i) % RING] else {
                break;
            };
            if x.mono_ms < self.base_mono {
                break;
            }
            let Some(ns) = x.cpu_ns else { continue };
            if elapsed(x.wall, wall) >= CLEAR_MS {
                return Some((x.wall, ns));
            }
            oldest = Some((x.wall, ns));
        }
        oldest
    }
}

/// CPU ppm of one core: Δns / Δms. Δwall ≤ 0 or CPU going back gives `None` (caller keeps previous).
fn ppm(a: u64, b: u64, dwall_ms: i64) -> Option<u32> {
    let d = u64::try_from(dwall_ms).ok().filter(|&d| d > 0)?;
    Some(u32::try_from(b.checked_sub(a)? / d).unwrap_or(u32::MAX))
}

fn elapsed(from: Millis, to: Millis) -> u64 {
    u64::try_from(to.saturating_sub(from).0).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;
    const T0: i64 = 1_800_000_000_000;
    /// 3 333 ppm: over the CPU limit.
    const HOT: u64 = 200_000_000;
    /// 166 ppm.
    const COOL: u64 = 10_000_000;
    const OVER: u64 = LIMIT_RSS + 1;
    const UNDER: u64 = LIMIT_RSS;

    fn at(m: u64) -> Millis {
        Millis(T0 + i64::try_from(m * MIN).unwrap())
    }

    fn rss(m: u64, v: u64) -> Sample {
        Sample {
            mono_ms: m * MIN,
            wall: at(m),
            cpu_ns: None,
            rss: Some(v),
        }
    }

    /// Feeds RSS samples at minutes `from..` and returns the last step.
    fn feed(m: &mut Meter, from: u64, vals: &[u64]) -> Step {
        let mut last = None;
        for (i, &v) in vals.iter().enumerate() {
            last = Some(m.push(rss(from + i as u64, v), 0));
        }
        last.unwrap()
    }

    fn ev(e: &[Event]) -> [Option<Event>; 4] {
        let mut a = [None; 4];
        for (slot, &x) in a.iter_mut().zip(e) {
            *slot = Some(x);
        }
        a
    }

    /// Past the start hold.
    fn warm() -> Meter {
        let mut m = Meter::new(MIN_GAP_MS);
        feed(&mut m, 0, &[UNDER, UNDER]);
        m
    }

    #[test]
    fn hold_at_start() {
        let mut m = Meter::new(MIN_GAP_MS);
        let st = feed(&mut m, 0, &[OVER, OVER, OVER]);
        assert_eq!(st.events, [None; 4]);
        assert_eq!(m.view().rss.over_since, None);
        let st = m.push(rss(3, OVER), 0);
        assert_eq!(
            st.events,
            ev(&[Event::BreachStart(Limit::Rss), Event::SlowDown(1)])
        );
        assert_eq!(m.view().rss.over_since, Some(at(2)));
        assert_eq!(m.view().rss.peak, Some(OVER));
    }

    #[test]
    fn hold_after_scan() {
        let mut m = warm();
        m.push(rss(2, OVER), 0);
        // Scan count changes: this and the next sample are held, the run restarts.
        m.push(rss(3, OVER), 1);
        m.push(rss(4, OVER), 1);
        let st = m.push(rss(5, OVER), 1);
        assert_eq!(st.events, [None; 4]);
        let st = m.push(rss(6, OVER), 1);
        assert_eq!(st.events[0], Some(Event::BreachStart(Limit::Rss)));
        assert_eq!(m.view().rss.over_since, Some(at(5)));
    }

    #[test]
    fn one_over_is_no_breach() {
        let mut m = warm();
        let st = feed(&mut m, 2, &[OVER, UNDER, OVER, UNDER]);
        assert_eq!(st.events, [None; 4]);
        assert_eq!(st.offset, 0);
        assert_eq!(m.view().rss, LimitState::default());
    }

    #[test]
    fn two_over_then_two_under_ends_and_keeps() {
        let mut m = warm();
        let st = feed(&mut m, 2, &[OVER, OVER + 5]);
        assert_eq!(st.offset, 1);
        assert!(st.changed);
        let st = feed(&mut m, 4, &[UNDER, OVER + 9, UNDER]);
        assert_eq!(st.events, [None; 4]);
        let st = m.push(rss(7, UNDER), 0);
        assert_eq!(st.events, ev(&[Event::BreachEnd(Limit::Rss)]));
        assert!(!st.changed);
        let v = m.view();
        assert_eq!(v.rss.over_since, None);
        assert_eq!(v.rss.peak, None);
        assert_eq!(
            v.rss.last,
            Some(EndedBreach {
                start: at(2),
                end: at(7),
                peak: OVER + 9
            })
        );
        assert_eq!(v.rss_peak_bytes, Some(OVER + 9));
        assert_eq!(v.limits.rss_bytes, 41_943_040);
        assert_eq!(v.limits.cpu_ppm, 2_000);
    }

    fn cpu(m: u64, total: u64, rss: Option<u64>) -> Sample {
        Sample {
            mono_ms: m * MIN,
            wall: at(m),
            cpu_ns: Some(total),
            rss,
        }
    }

    #[test]
    fn cpu_breach_alone() {
        let mut m = Meter::new(MIN_GAP_MS);
        // Held 0-1, first CPU value at 1, over at 2 and 3.
        for i in 0..5 {
            let st = m.push(cpu(i, i * HOT, Some(UNDER)), 0);
            let want: &[Event] = if i == 3 {
                &[Event::BreachStart(Limit::Cpu), Event::SlowDown(1)]
            } else {
                &[]
            };
            assert_eq!(st.events, ev(want), "sample {i}");
        }
        let v = m.view();
        assert_eq!(v.cpu.over_since, Some(at(2)));
        assert_eq!(v.cpu.peak, Some(3_333));
        assert_eq!(v.rss.over_since, None);
    }

    #[test]
    fn cpu_limit_two_tenths_percent() {
        // 0.19 % of a core (114 ms per minute) for 20 min: the 15 min average never breaches.
        let mut m = Meter::new(MIN_GAP_MS);
        for i in 0..20 {
            let st = m.push(cpu(i, i * 114_000_000, Some(UNDER)), 0);
            assert_eq!(st.events, [None; 4], "sample {i}");
        }
        let v = m.view();
        assert_eq!((v.cpu_ppm15, v.cpu_span_ms), (Some(1_900), Some(15 * MIN)));
        assert_eq!(v.cpu.over_since, None);

        // 0.21 % (126 ms per minute): over at 2 and 3, the second sample over starts the breach.
        let mut m = Meter::new(MIN_GAP_MS);
        for i in 0..5 {
            let st = m.push(cpu(i, i * 126_000_000, Some(UNDER)), 0);
            let want: &[Event] = if i == 3 {
                &[Event::BreachStart(Limit::Cpu), Event::SlowDown(1)]
            } else {
                &[]
            };
            assert_eq!(st.events, ev(want), "sample {i}");
        }
        let v = m.view();
        assert_eq!(v.cpu.over_since, Some(at(2)));
        assert_eq!(v.cpu.peak, Some(2_100));
    }

    #[test]
    fn cpu_and_rss_together() {
        let mut m = Meter::new(MIN_GAP_MS);
        let mut last = None;
        for i in 0..4 {
            last = Some(m.push(cpu(i, i * HOT, Some(OVER)), 0));
        }
        let st = last.unwrap();
        assert_eq!(
            st.events,
            ev(&[
                Event::BreachStart(Limit::Cpu),
                Event::BreachStart(Limit::Rss),
                Event::SlowDown(2)
            ])
        );
        assert_eq!(st.offset, 2);
        // RSS ends while CPU stays in breach: no clear clock yet.
        let mut t = 4 * HOT;
        for i in 4..30 {
            t += HOT;
            m.push(cpu(i, t, Some(UNDER)), 0);
        }
        let v = m.view();
        assert!(v.rss.last.is_some());
        assert!(v.cpu.over_since.is_some());
        assert!(v.slowed.is_some());
    }

    #[test]
    fn source_none_is_absent_and_never_breaches() {
        let mut m = Meter::new(MIN_GAP_MS);
        for i in 0..6 {
            let st = m.push(
                Sample {
                    mono_ms: i * MIN,
                    wall: at(i),
                    cpu_ns: None,
                    rss: None,
                },
                0,
            );
            assert_eq!(st.events, [None; 4]);
        }
        let v = m.view();
        assert_eq!((v.cpu_ppm1, v.cpu_ppm15, v.cpu_span_ms), (None, None, None));
        assert_eq!((v.rss_bytes, v.rss_peak_bytes), (None, None));
        // An absent value between two overs breaks the run.
        m.push(rss(6, OVER), 0);
        m.push(
            Sample {
                rss: None,
                ..rss(7, 0)
            },
            0,
        );
        let st = m.push(rss(8, OVER), 0);
        assert_eq!(st.events, [None; 4]);
    }

    #[test]
    fn fewer_than_two_samples_no_cpu() {
        let mut m = Meter::new(MIN_GAP_MS);
        m.push(cpu(0, HOT, Some(UNDER)), 0);
        let v = m.view();
        assert_eq!((v.cpu_ppm1, v.cpu_ppm15, v.cpu_span_ms), (None, None, None));
        assert_eq!(v.rss_bytes, Some(UNDER));
        assert_eq!(v.sampled_mono, Some(0));
        m.push(cpu(1, HOT + COOL, Some(UNDER)), 0);
        assert_eq!(m.view().cpu_ppm1, Some(166));
    }

    #[test]
    fn since_start_span_then_fifteen_minutes() {
        let mut m = Meter::new(MIN_GAP_MS);
        // HOT for 5 min, then COOL.
        let mut t = 0;
        for i in 0..=5 {
            m.push(cpu(i, t, None), 0);
            t += HOT;
        }
        let v = m.view();
        // Since the hold ended at minute 1 (review F1 ruling).
        assert_eq!(v.cpu_span_ms, Some(4 * MIN));
        assert_eq!(v.cpu_ppm15, Some(3_333));
        assert_eq!(v.cpu_ppm1, Some(3_333));
        t -= HOT;
        for i in 6..=40 {
            t += COOL;
            m.push(cpu(i, t, None), 0);
        }
        let v = m.view();
        assert_eq!(v.cpu_span_ms, Some(15 * MIN));
        assert_eq!(v.cpu_ppm15, Some(166));
        assert_eq!(v.cpu_ppm1, Some(166));
    }

    /// 10 s of CPU: far over the limit on any span the meter keeps.
    const BURST: u64 = 10_000_000_000;

    fn no_cpu_breach(m: &Meter, st: Step, i: u64) {
        assert_eq!(st.events, [None; 4], "sample {i}");
        assert_eq!(m.view().cpu, LimitState::default(), "sample {i}");
    }

    #[test]
    fn start_hold_burst_is_no_breach() {
        let mut m = Meter::new(MIN_GAP_MS);
        m.push(cpu(0, 0, None), 0);
        let mut t = BURST;
        for i in 1..=30 {
            let st = m.push(cpu(i, t, None), 0);
            no_cpu_breach(&m, st, i);
            t += COOL;
        }
        assert_eq!(m.view().cpu_ppm15, Some(166));
    }

    #[test]
    fn rescan_burst_is_no_breach() {
        let mut m = Meter::new(MIN_GAP_MS);
        let mut t = 0;
        for i in 0..=40 {
            // Rescan before minute 10: counter bumps, the burst lands inside the hold.
            if i == 10 {
                t += BURST;
            }
            let st = m.push(cpu(i, t, None), u32::from(i >= 10));
            no_cpu_breach(&m, st, i);
            t += COOL;
        }
        assert_eq!(m.view().cpu_ppm15, Some(166));
        assert_eq!(m.view().cpu_span_ms, Some(15 * MIN));
    }

    #[test]
    fn overload_after_hold_still_breaches() {
        let mut m = Meter::new(MIN_GAP_MS);
        let mut t = 0;
        for i in 0..=13 {
            if i == 10 {
                t += BURST;
            }
            // Hold ends at 11. Over at 12 and 13: breach at 13.
            let st = m.push(cpu(i, t, None), u32::from(i >= 10));
            if i == 13 {
                assert_eq!(
                    st.events,
                    ev(&[Event::BreachStart(Limit::Cpu), Event::SlowDown(1)])
                );
            } else {
                no_cpu_breach(&m, st, i);
            }
            t += if i >= 11 { HOT } else { COOL };
        }
        let v = m.view();
        assert_eq!(v.cpu.over_since, Some(at(12)));
        assert_eq!(v.cpu.peak, Some(3_333));
        assert_eq!(v.cpu_span_ms, Some(2 * MIN));
    }

    #[test]
    fn base_skips_slots_without_cpu() {
        let mut m = Meter::new(MIN_GAP_MS);
        // First sample lacks CPU: the average starts at the first CPU sample.
        m.push(rss(0, UNDER), 0);
        m.push(cpu(1, 0, None), 0);
        m.push(cpu(2, HOT, None), 0);
        let v = m.view();
        assert_eq!((v.cpu_ppm15, v.cpu_span_ms), (Some(3_333), Some(MIN)));
        // The slot 15 min back lacks CPU: the oldest CPU slot is used.
        let mut m = Meter::new(MIN_GAP_MS);
        let mut t = 0;
        for i in 0..=15 {
            if i == 0 {
                m.push(rss(i, UNDER), 0);
            } else {
                m.push(cpu(i, t, None), 0);
            }
            t += COOL;
        }
        let v = m.view();
        assert_eq!((v.cpu_ppm15, v.cpu_span_ms), (Some(166), Some(14 * MIN)));
    }

    #[test]
    fn clock_back_keeps_previous_cpu() {
        let mut m = Meter::new(MIN_GAP_MS);
        for i in 0..=3 {
            m.push(cpu(i, i * HOT, None), 0);
        }
        let kept = |m: &Meter| {
            let v = m.view();
            (v.cpu_ppm1, v.cpu_ppm15, v.cpu_span_ms)
        };
        // Post-hold history: both values exist, cpu15 since the hold end at minute 1.
        let before = kept(&m);
        assert_eq!(before, (Some(3_333), Some(3_333), Some(2 * MIN)));
        // Wall goes back before the cpu15 base: Δwall < 0 for both windows, both kept.
        m.push(
            Sample {
                mono_ms: 4 * MIN,
                ..cpu(0, 5 * HOT, None)
            },
            0,
        );
        assert_eq!(kept(&m), before);
        // Same wall ms again: Δwall = 0 for cpu1, still < 0 for cpu15, both kept.
        m.push(
            Sample {
                mono_ms: 5 * MIN,
                ..cpu(0, 7 * HOT, None)
            },
            0,
        );
        assert_eq!(kept(&m), before);
    }

    #[test]
    fn due_uses_gap() {
        let mut m = Meter::new(10);
        assert!(m.due(0));
        m.push(rss(0, UNDER), 0);
        assert!(!m.due(9));
        assert!(m.due(10));
        assert!(Meter::new(MIN_GAP_MS).due(5));
    }

    #[test]
    fn continued_breach_steps_per_fifteen_minutes_capped() {
        let mut m = warm();
        let st = feed(&mut m, 2, &[OVER, OVER]);
        assert_eq!(st.offset, 1);
        for i in 4..=120 {
            let st = m.push(rss(i, OVER), 0);
            let want = match i {
                18 => Some(2),
                33 => Some(3),
                48 => Some(4),
                63 => Some(5),
                _ => None,
            };
            assert_eq!(st.changed, want.is_some(), "minute {i}");
            if let Some(k) = want {
                assert_eq!((st.offset, st.events), (k, ev(&[Event::SlowDown(k)])));
            }
            assert!(st.offset <= MAX_SLOW);
        }
        assert_eq!(m.view().slowed.map(|s| s.rungs), Some(MAX_SLOW));
    }

    #[test]
    fn clear_restores_one_rung_per_fifteen_minutes_and_slowed_state() {
        let mut m = warm();
        feed(&mut m, 2, &[OVER, OVER]); // start at 3: offset 1, since at(3)
        let st = feed(&mut m, 4, &[OVER; 15]); // 18: offset 2
        assert_eq!(st.offset, 2);
        assert_eq!(
            m.view().slowed,
            Some(Slowed {
                rungs: 2,
                since: at(3)
            })
        );
        let st = feed(&mut m, 19, &[UNDER, UNDER]); // end at 20, clear clock starts
        assert_eq!(st.events, ev(&[Event::BreachEnd(Limit::Rss)]));
        let st = feed(&mut m, 21, &[UNDER; 13]); // up to 33: 13 min clear
        assert_eq!(st.offset, 2);
        let st = m.push(rss(35, UNDER), 0); // 15 min clear
        assert_eq!(st.events, ev(&[Event::SlowUp(1)]));
        let v = m.view();
        assert_eq!(
            v.slowed,
            Some(Slowed {
                rungs: 1,
                since: at(3)
            })
        );
        assert_eq!(v.restored_at, None);
        let st = m.push(rss(49, UNDER), 0);
        assert!(!st.changed);
        let st = m.push(rss(50, UNDER), 0);
        assert_eq!(st.events, ev(&[Event::SlowUp(0)]));
        let v = m.view();
        assert_eq!(v.slowed, None);
        assert_eq!(v.restored_at, Some(at(50)));
        // No further step-up below 0.
        assert!(!feed(&mut m, 51, &[UNDER; 30]).changed);
        assert_eq!(m.view().restored_at, Some(at(50)));
        // New step-down clears restored_at and sets a new since.
        let st = feed(&mut m, 81, &[OVER, OVER]);
        assert_eq!(st.offset, 1);
        let v = m.view();
        assert_eq!(v.restored_at, None);
        assert_eq!(
            v.slowed,
            Some(Slowed {
                rungs: 1,
                since: at(82)
            })
        );
    }

    #[test]
    fn new_breach_restarts_clear_clock() {
        let mut m = warm();
        feed(&mut m, 2, &[OVER, OVER]); // 3: offset 1
        feed(&mut m, 4, &[UNDER, UNDER]); // end at 5
        feed(&mut m, 6, &[UNDER; 8]); // to 13
        let st = feed(&mut m, 14, &[OVER, OVER]); // 15: new breach, offset 2
        assert_eq!(st.offset, 2);
        feed(&mut m, 16, &[UNDER, UNDER]); // end at 17
        // 20 min after the first end, 13 after the second: no restore yet.
        let st = feed(&mut m, 18, &[UNDER; 13]); // to 30
        assert_eq!(st.offset, 2);
        let st = m.push(rss(32, UNDER), 0);
        assert_eq!(st.events, ev(&[Event::SlowUp(1)]));
    }

    #[test]
    fn overlapping_breaches_each_step_on_own_clock() {
        let mut m = Meter::new(MIN_GAP_MS);
        // CPU over from minute 2 (start at 3, offset 1); RSS over from 9 (start at 10, offset 2).
        let mut changed = [0u64; 4];
        let mut n = 0;
        for i in 0..=26 {
            let rss = if i >= 9 { OVER } else { UNDER };
            let st = m.push(cpu(i, i * HOT, Some(rss)), 0);
            if st.changed {
                changed[n] = i;
                n += 1;
            }
        }
        // RSS start at 10 does not reset CPU's clock: CPU continues at 18, RSS at 25.
        assert_eq!(changed, [3, 10, 18, 25]);
        let v = m.view();
        assert_eq!(v.cpu.over_since, Some(at(2)));
        assert_eq!(v.rss.over_since, Some(at(9)));
        assert_eq!(v.slowed.map(|s| s.rungs), Some(4));
    }

    #[test]
    fn view_is_copy() {
        fn copy<T: Copy>(_: T) {}
        copy(warm().view());
    }
}
