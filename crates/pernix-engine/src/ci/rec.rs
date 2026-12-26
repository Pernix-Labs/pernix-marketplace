//! Recorder state and schedule (D6, D7, DS1, DS2, DS5). Pure over `now` and entropy passed in.

use std::collections::HashMap;

use pernix_model::wire::{CiRecState, CiWait};
use pernix_model::{Ci, CommandKind, GitSha, ItemId, Millis, PrState};

use super::github_slug;
use super::map::{AggCtx, Ask, Decision, Obs, closed_change, conflict_change, decide, parse};
use super::port::Fail;
use crate::sched::SlotIx;

const SEC: i64 = 1_000;
const MIN: i64 = 60 * SEC;
const FIRST: i64 = 15 * SEC;
const START_SPREAD: i64 = 30 * SEC;
const WINDOW: i64 = 5 * SEC;
const FAST: i64 = MIN;
const SLOW: i64 = 10 * MIN;
/// Branch lookup cadence while the branch has no open PR (E8).
const FIND: i64 = 2 * MIN;
const NO_ACCESS: i64 = 30 * MIN;
const LADDER: [i64; 6] = [MIN, 2 * MIN, 4 * MIN, 8 * MIN, 16 * MIN, 30 * MIN];
const AUTH_WAIT: i64 = 30 * MIN;
/// Auth failures that make it persistent: an attention flag and the sign-in advice (R5-1).
const AUTH_PERSIST: u8 = 3;
/// Stalled token reads in a row that raise the `ci-stalled` flag.
const STALL_PERSIST: u8 = 3;
/// Doubles per stalled token read: a busy machine is read again soon, while a locked keychain
/// still gets few unlock dialogs (RK1).
const STALL_BASE: i64 = MIN;
/// Least time between two forced reads (`poke`) of one login (F5).
const FORCE_GAP: i64 = 30 * SEC;
const STALL_CAP: i64 = 360 * MIN;
const RATE_CAP: i64 = 60 * MIN;
const SLOW_FACTOR: i64 = 4;
pub const MAX_ASKS: usize = 50;

fn at(now: Millis, ms: i64) -> Millis {
    Millis(now.0.saturating_add(ms))
}

/// `e` spread over `[0, ms)`.
fn spread(ms: i64, e: u16) -> i64 {
    ms * i64::from(e) / 65_536
}

/// The item part of R1.1; the repo part is checked in `round`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub login: Box<str>,
    pub slot: SlotIx,
    pub number: u32,
    pub head: GitSha,
    /// Set: the item has no PR yet; find the open PR of this branch (E8). `number` is 0.
    pub branch: Option<Box<str>>,
    /// The item is in the PR stage, where a merge can be recorded: entering it reads the PR
    /// again, also after a merge seen earlier closed the poll (F2).
    pub pr_stage: bool,
}

struct Poll {
    t: Target,
    due: Millis,
    /// First fold that saw this PR head with zero checks (Q1, A3); a new head is a new `Poll`.
    zero_since: Option<Millis>,
    closed: bool,
    skip_repo: bool,
    mismatch: bool,
    no_access: bool,
    /// Last observed "any check running"; `None` = not observed since note.
    running: Option<bool>,
    /// Read forced while a round of the login ran: still owed when that round folds.
    forced: Option<Millis>,
    /// Read owed a minute after a merge moved the base: a round that starts earlier leaves it.
    recheck: Option<Millis>,
    /// The GitHub repo of the last read.
    slug: Option<Slug>,
}

impl Poll {
    fn live(&self) -> bool {
        !self.closed && !self.skip_repo
    }
}

struct LoginState {
    login: Box<str>,
    fail: Option<Fail>,
    streak: u8,
    /// Consecutive `TokenStall`; reset only by a successful token read (A2).
    stalls: u8,
    wait_until: Option<Millis>,
    last_ok: Option<Millis>,
    slow_until: Option<Millis>,
    /// `Auth` rounds since the last good read and when the first failed (R5-1).
    auth_fails: u8,
    auth_since: Option<Millis>,
    /// `TokenStall` rounds in a row and when the first failed; any answer of `gh` ends the run.
    stall_run: u8,
    stall_since: Option<Millis>,
    /// Earliest next forced read (F5).
    force_at: Option<Millis>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub login: Box<str>,
    pub asks: Vec<Ask>,
}

/// Per-repo recorder status (D11); the wire view adds the command text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CiStatus {
    pub state: CiRecState,
    pub items: u32,
    pub head_mismatch: u32,
    pub last_ok: Option<Millis>,
    pub next: Option<Millis>,
    pub until: Option<Millis>,
    /// A login fails to sign in persistently: the human has to sign in.
    pub sign_in: bool,
}

#[derive(Default)]
pub struct Recorder {
    polls: HashMap<ItemId, Poll>,
    logins: Vec<LoginState>,
    next: Option<Millis>,
    /// Login of the round in flight.
    flight: Option<Box<str>>,
    /// The CI lane is gone: nothing is planned again (see `off`).
    off: bool,
    /// Per GitHub owner and repo: has CI (a check seen, or a pull request workflow) or has none
    /// (probe answered, no check seen). Absent: not known yet (it_80e0f27af1). Keyed by name, not
    /// slot: a slot moves to another repo when the roots change.
    repo_has_ci: HashMap<Slug, bool>,
}

/// GitHub owner and repo.
type Slug = (Box<str>, Box<str>);

fn login<'l>(logins: &'l [LoginState], name: &str) -> Option<&'l LoginState> {
    logins.iter().find(|l| *l.login == *name)
}

/// A poll's due time, held back while its login waits.
fn effective(logins: &[LoginState], p: &Poll) -> Millis {
    login(logins, &p.t.login)
        .and_then(|l| l.wait_until)
        .map_or(p.due, |w| w.max(p.due))
}

/// Makes `p` due at `t` and lifts its login's wait, except a rate limit GitHub set.
fn force(p: &mut Poll, l: &mut LoginState, t: Millis) {
    p.due = p.due.min(t);
    if !matches!(l.fail, Some(Fail::RateLimited { .. })) {
        l.wait_until = l.wait_until.map(|w| w.min(t));
    }
}

impl Recorder {
    /// Insert, update or remove `id`. New target, or head, number, login or stage changed -> due in 15 s
    /// plus `jitter` spread over 30 s (pass entropy at startup, R4.6; 0 otherwise).
    pub fn note(&mut self, id: ItemId, target: Option<Target>, now: Millis, jitter: u16) {
        match target {
            None => {
                if self.polls.remove(&id).is_none() {
                    return;
                }
            }
            Some(t) => {
                if login(&self.logins, &t.login).is_none() {
                    self.logins.push(LoginState {
                        login: t.login.clone(),
                        fail: None,
                        streak: 0,
                        stalls: 0,
                        wait_until: None,
                        last_ok: None,
                        slow_until: None,
                        auth_fails: 0,
                        auth_since: None,
                        stall_run: 0,
                        stall_since: None,
                        force_at: None,
                    });
                }
                match self.polls.get_mut(&id) {
                    Some(p) if p.t == t => return,
                    Some(p)
                        if (p.t.head, p.t.number, &p.t.login, p.t.pr_stage)
                            == (t.head, t.number, &t.login, t.pr_stage) =>
                    {
                        p.t = t;
                        p.skip_repo = false;
                    }
                    _ => {
                        let poll = Poll {
                            t,
                            due: at(now, FIRST + spread(START_SPREAD, jitter)),
                            zero_since: None,
                            closed: false,
                            skip_repo: false,
                            mismatch: false,
                            no_access: false,
                            running: None,
                            forced: None,
                            slug: None,
                            recheck: None,
                        };
                        self.polls.insert(id, poll);
                    }
                }
            }
        }
        self.plan();
    }

    /// Live polls `pick` selects are due now: an on-demand read (`repo sync`, PF26; an approval
    /// refused for CI not green, R2-12), also while their login backs off (R5-1), except for a
    /// rate limit GitHub set. Forced reads of one login are `FORCE_GAP` apart (F5). A poke during
    /// a round of the login reads again after it: that round began earlier. Returns how many.
    pub fn poke(&mut self, now: Millis, pick: impl Fn(ItemId, &Target) -> bool) -> u32 {
        let mut n = 0;
        let mut forced: Vec<(Box<str>, Millis)> = Vec::new();
        for (id, p) in &mut self.polls {
            if !(p.live() && pick(*id, &p.t)) {
                continue;
            }
            n += 1;
            let Some(l) = self.logins.iter_mut().find(|l| l.login == p.t.login) else {
                continue;
            };
            // A reserved forced read still pending: join its slot, do not reserve another (F10).
            let slot = l.force_at.map(|f| at(f, -FORCE_GAP)).filter(|s| *s > now);
            let t = slot.unwrap_or_else(|| l.force_at.map_or(now, |f| f.max(now)));
            let before = l.wait_until.map_or(p.due, |w| w.max(p.due));
            force(p, l, t);
            let flying = self.flight.as_ref() == Some(&l.login);
            if flying {
                p.forced = Some(p.forced.map_or(t, |f| f.min(t)));
            }
            let moved = flying || l.wait_until.map_or(p.due, |w| w.max(p.due)) < before;
            // Only a poke that moves a read earlier reserves the next gap (F10).
            if moved && slot.is_none() && !forced.iter().any(|(who, _)| *who == l.login) {
                forced.push((l.login.clone(), t));
            }
        }
        for (who, t) in forced {
            if let Some(l) = self.logins.iter_mut().find(|l| l.login == who) {
                l.force_at = Some(at(t, FORCE_GAP));
            }
        }
        if n > 0 {
            self.plan();
        }
        n
    }

    /// Reads the live polls `pick` selects at `t`, a minute after a merge (R6-4), also while their
    /// login backs off. No forced read: a `poke` before `t` neither waits for it nor replaces it.
    pub fn recheck(&mut self, t: Millis, pick: impl Fn(ItemId, &Target) -> bool) {
        for (id, p) in &mut self.polls {
            if p.live()
                && pick(*id, &p.t)
                && let Some(l) = self.logins.iter_mut().find(|l| l.login == p.t.login)
            {
                p.recheck = Some(t);
                force(p, l, t);
            }
        }
        self.plan();
    }

    /// After a `poke` of `slot`: set when some of its reads do not start by `now`.
    pub fn late(&self, slot: SlotIx, now: Millis) -> Option<CiWait> {
        if self.off {
            return Some(CiWait {
                rate_limited: false,
                next: None,
            });
        }
        let (next, p) = self
            .polls
            .values()
            .filter(|p| p.t.slot == slot && p.live())
            .map(|p| (p.forced.unwrap_or_else(|| effective(&self.logins, p)), p))
            .max_by_key(|(t, _)| *t)
            .filter(|(t, _)| *t > now)?;
        let limited = |l: &LoginState| {
            matches!(l.fail, Some(Fail::RateLimited { .. })) && l.wait_until > Some(now)
        };
        Some(CiWait {
            rate_limited: login(&self.logins, &p.t.login).is_some_and(limited),
            next: Some(next),
        })
    }

    /// Roots changed: a remote may now be GitHub.
    pub fn roots_changed(&mut self) {
        self.polls.values_mut().for_each(|p| p.skip_repo = false);
        self.plan();
    }

    /// Cached earliest due round; `None` when nothing is eligible or a round is in flight. O(1).
    pub fn due(&self) -> Option<Millis> {
        self.next
    }

    /// The CI lane is gone for good: no round is planned, status shows bad-output and no `next`.
    pub fn off(&mut self) {
        self.off = true;
        self.plan();
    }

    fn plan(&mut self) {
        let logins = &self.logins;
        self.next = if self.flight.is_some() || self.off {
            None
        } else {
            self.polls
                .values()
                .filter(|p| p.live())
                .map(|p| effective(logins, p))
                .min()
        };
    }

    /// The earliest-due login not waiting: its asks due by `now + 5 s`, oldest first, at most 50 (DS5).
    /// Items whose slot remote is not `github.com/<owner>/<repo>` get `skip_repo`.
    pub fn round<'r>(
        &mut self,
        now: Millis,
        remote: impl Fn(SlotIx) -> Option<&'r str>,
    ) -> Option<Round> {
        if self.flight.is_some() || self.off {
            return None;
        }
        loop {
            let logins = &self.logins;
            let first = self
                .polls
                .iter()
                .filter(|(_, p)| p.live())
                .map(|(id, p)| (effective(logins, p), *id, &p.t.login))
                .filter(|(d, ..)| *d <= now)
                // Item id breaks due ties so the pick never depends on map order.
                .min_by_key(|(d, id, _)| (*d, *id));
            let Some(first) = first else {
                // Items may have just been marked `skip_repo`: drop their stale due from `next`.
                self.plan();
                return None;
            };
            let who = first.2.clone();
            let window = at(now, WINDOW);
            let mut due: Vec<(Millis, ItemId)> = self
                .polls
                .iter()
                .filter(|(_, p)| p.live() && p.t.login == who && p.due <= window)
                .map(|(id, p)| (p.due, *id))
                .collect();
            due.sort_unstable();
            let first = due.first().map(|d| d.0);
            let mut asks = Vec::new();
            let mut probed: Vec<Slug> = Vec::new();
            for (_, id) in due {
                if asks.len() == MAX_ASKS {
                    break;
                }
                let Some(p) = self.polls.get_mut(&id) else {
                    continue;
                };
                match remote(p.t.slot).and_then(github_slug) {
                    Some((owner, repo)) => {
                        let slug: Slug = (owner.into(), repo.into());
                        // One workflow read per unknown repo, only for a PR seen with zero checks.
                        let probe = p.zero_since.is_some()
                            && !self.repo_has_ci.contains_key(&slug)
                            && !probed.contains(&slug);
                        if probe {
                            probed.push(slug.clone());
                        }
                        asks.push(Ask {
                            id,
                            owner: slug.0.clone(),
                            repo: slug.1.clone(),
                            number: p.t.number,
                            head: p.t.head,
                            branch: p.t.branch.clone(),
                            probe,
                        });
                        p.slug = Some(slug);
                    }
                    None => p.skip_repo = true,
                }
            }
            if !asks.is_empty() {
                // F11: a reserved forced slot read now, early or late (an ask due by the slot), is
                // spent: the next forced read waits a gap from this read.
                if let Some(l) = self.logins.iter_mut().find(|l| l.login == who) {
                    let slot = l.force_at.map(|f| at(f, -FORCE_GAP));
                    if slot.is_some_and(|s| s <= window && first.is_some_and(|f| f <= s)) {
                        l.force_at = Some(at(now, FORCE_GAP));
                    }
                }
                for p in self.polls.values_mut().filter(|p| p.t.login == who) {
                    p.recheck = p.recheck.filter(|t| *t > now);
                }
                self.flight = Some(who.clone());
                self.next = None;
                return Some(Round { login: who, asks });
            }
        }
    }

    /// Folds the port's answer for `round`: login state (D7, DS2) and per item `due` (D6, DS1).
    /// `pr_of` gives the stored PR state; returns every item decision for the caller to apply.
    pub fn fold<'p>(
        &mut self,
        round: &Round,
        res: Result<&[u8], Fail>,
        now: Millis,
        entropy: u16,
        pr_of: impl Fn(ItemId) -> Option<&'p PrState>,
    ) -> Vec<(ItemId, Decision)> {
        self.flight = None;
        let out = match res.and_then(|b| parse(b, round.asks.len())) {
            Err(Fail::Cancelled) => Vec::new(),
            Err(f) => {
                self.fail(&round.login, f, now, entropy);
                Vec::new()
            }
            Ok(parsed) => {
                let mut slow = false;
                if let Some(l) = self.logins.iter_mut().find(|l| l.login == round.login) {
                    l.fail = None;
                    l.streak = 0;
                    l.stalls = 0;
                    l.wait_until = None;
                    l.auth_fails = 0;
                    l.auth_since = None;
                    l.stall_run = 0;
                    l.stall_since = None;
                    l.last_ok = Some(now);
                    if let Some(r) = parsed.rate {
                        l.slow_until = r.reset_at.filter(|_| r.remaining * 10 < r.limit);
                    }
                    slow = l.slow_until.is_some_and(|u| u > now);
                }
                let factor = if slow { SLOW_FACTOR } else { 1 };
                // A check recorded or seen on any PR of the repo, or a pull request workflow:
                // the repo has CI. A probe that finds neither: it has none, until a check shows.
                for (ask, obs) in round.asks.iter().zip(&parsed.obs) {
                    let slug: Slug = (ask.owner.clone(), ask.repo.clone());
                    let recorded = pr_of(ask.id).is_some_and(|pr| pr.checks.is_some());
                    let (seen, wf) = match obs {
                        Obs::Pr(o) => (!o.checks.is_empty(), o.pr_workflow),
                        _ => (false, None),
                    };
                    if recorded || seen || wf == Some(true) {
                        self.repo_has_ci.insert(slug, true);
                    } else if wf == Some(false) {
                        self.repo_has_ci.entry(slug).or_insert(false);
                    }
                }
                let mut out = Vec::with_capacity(round.asks.len());
                for (ask, obs) in round.asks.iter().zip(&parsed.obs) {
                    let Some(p) = self.polls.get_mut(&ask.id) else {
                        continue;
                    };
                    let same = (p.t.head, p.t.number, &p.t.login, &p.t.branch)
                        == (ask.head, ask.number, &round.login, &ask.branch);
                    if !same {
                        continue; // re-planned since the round started
                    }
                    if ask.branch.is_some() {
                        // Only a same-repository PR whose head is the item's head is its PR.
                        let hit = match obs {
                            Obs::Found(prs) => prs.iter().find(|(_, h)| *h == ask.head),
                            _ => None,
                        };
                        p.due = at(
                            now,
                            factor
                                * match (obs, hit) {
                                    (_, Some(_)) => 0,
                                    (Obs::Missing, _) => NO_ACCESS,
                                    _ => FIND,
                                },
                        );
                        p.no_access = matches!(obs, Obs::Missing);
                        if let Some((number, _)) = hit {
                            // Recorded as `record-pr`; the item then has a PR and leaves this poll.
                            p.closed = true;
                            let kind = CommandKind::RecordPr { number: *number };
                            let d = Decision::Record {
                                kind,
                                running: false,
                                mismatch: false,
                            };
                            out.push((ask.id, d));
                        }
                        continue;
                    }
                    p.zero_since = match obs {
                        Obs::Pr(o) if o.head == ask.head && o.checks.is_empty() => {
                            Some(p.zero_since.unwrap_or(now))
                        }
                        Obs::Pr(_) => None,
                        Obs::Missing | Obs::Found(_) => p.zero_since,
                    };
                    let Some(pr) = pr_of(ask.id) else {
                        // No stored PR to decide on: keep the DS1 cadence so no past due remains.
                        let wait = if p.running == Some(true) { FAST } else { SLOW };
                        p.due = at(now, wait * factor);
                        continue;
                    };
                    let cx = AggCtx {
                        now,
                        zero_since: p.zero_since.unwrap_or(now),
                        conflict: match obs {
                            Obs::Pr(o) => o.conflict.unwrap_or(pr.conflict),
                            _ => pr.conflict,
                        },
                        repo_has_ci: self
                            .repo_has_ci
                            .get(&(ask.owner.clone(), ask.repo.clone()))
                            .copied(),
                    };
                    for kind in [conflict_change(pr, obs), closed_change(pr, obs)]
                        .into_iter()
                        .flatten()
                    {
                        let d = Decision::Record {
                            kind,
                            running: false,
                            mismatch: false,
                        };
                        out.push((ask.id, d));
                    }
                    let d = decide(pr, ask.head, obs, &cx);
                    let wait = match &d {
                        Decision::Stop | Decision::Merged { .. } => {
                            p.closed = true;
                            0
                        }
                        Decision::NoAccess => {
                            p.no_access = true;
                            NO_ACCESS
                        }
                        Decision::Same { running, mismatch }
                        | Decision::Record {
                            running, mismatch, ..
                        } => {
                            p.no_access = false;
                            p.mismatch = *mismatch;
                            p.running = Some(*running);
                            // D6: the stored ci after this poll's record, if any.
                            let ci = match &d {
                                Decision::Record {
                                    kind: CommandKind::RecordCi { ci, .. },
                                    ..
                                } => *ci,
                                _ => pr.ci,
                            };
                            // R5-3: GitHub computes `mergeable` after the base moves;
                            // `UNKNOWN` reads again soon so a conflict shows within a minute.
                            let unknown = matches!(obs, Obs::Pr(o) if o.conflict.is_none());
                            if *running || ci == Ci::Pending || unknown {
                                FAST
                            } else {
                                SLOW
                            }
                        }
                    };
                    p.due = at(now, wait * factor);
                    out.push((ask.id, d));
                }
                out
            }
        };
        for p in self.polls.values_mut() {
            if let Some(t) = p.forced.take()
                && let Some(l) = self.logins.iter_mut().find(|l| l.login == p.t.login)
            {
                force(p, l, t);
            }
            p.due = p.recheck.map_or(p.due, |t| t.min(p.due));
        }
        self.plan();
        out
    }

    fn fail(&mut self, who: &str, f: Fail, now: Millis, entropy: u16) {
        let Some(l) = self.logins.iter_mut().find(|l| *l.login == *who) else {
            return;
        };
        if f.token_ok() {
            l.stalls = 0;
        }
        let w = LADDER
            .get(usize::from(l.streak))
            .copied()
            .unwrap_or(LADDER[LADDER.len() - 1]);
        let rung = w - w / 10 + spread(w / 5, entropy);
        let wait = match f {
            Fail::GhMissing => AUTH_WAIT,
            // R5-1: one failed `gh` call is often transient; retry on the ladder (1 min .. 30 min).
            Fail::Auth => rung,
            Fail::TokenStall => {
                l.stalls = l.stalls.saturating_add(1);
                (STALL_BASE << u32::from(l.stalls - 1).min(9)).min(STALL_CAP)
            }
            // A reset at or before our clock (clock skew) must not re-poll at once (D7).
            Fail::RateLimited { until: Some(u) } => (u.0 - now.0).max(rung).min(RATE_CAP),
            Fail::RateLimited { until: None }
            | Fail::Offline
            | Fail::BadOutput
            | Fail::Cancelled => rung,
        };
        // F4: only a good read resets the count (in `fold`), not an Offline round between.
        if f == Fail::Auth {
            l.auth_since = l.auth_since.or(Some(now));
            l.auth_fails = l.auth_fails.saturating_add(1);
        }
        match f {
            Fail::TokenStall => {
                l.stall_since = l.stall_since.or(Some(now));
                l.stall_run = l.stall_run.saturating_add(1);
            }
            Fail::GhMissing | Fail::Cancelled => {}
            _ => {
                l.stall_run = 0;
                l.stall_since = None;
            }
        }
        // Stalls have their own ladder: they do not lengthen the wait of another failure.
        if f != Fail::TokenStall {
            l.streak = l.streak.saturating_add(1);
        }
        l.fail = Some(f);
        l.wait_until = Some(at(now, wait));
    }

    /// First failure of a persistent auth failure of the login polling `id` (R5-1).
    pub fn auth_since(&self, id: ItemId) -> Option<Millis> {
        let p = self.polls.get(&id).filter(|p| p.live())?;
        self.login_auth(&p.t.login)
    }

    /// First of the repeated stalled token reads of the login polling `id`.
    pub fn stalled_since(&self, id: ItemId) -> Option<Millis> {
        let p = self.polls.get(&id).filter(|p| p.live())?;
        self.login_stalled(&p.t.login)
    }

    /// First of the repeated stalled token reads of `who`.
    pub fn login_stalled(&self, who: &str) -> Option<Millis> {
        login(&self.logins, who)
            .filter(|l| l.stall_run >= STALL_PERSIST)
            .and_then(|l| l.stall_since)
    }

    /// First failure of a persistent auth failure of `who`.
    pub fn login_auth(&self, who: &str) -> Option<Millis> {
        login(&self.logins, who)
            .filter(|l| l.auth_fails >= AUTH_PERSIST)
            .and_then(|l| l.auth_since)
    }

    /// The repo of `id`'s poll is known to have no CI: a green without checks counts.
    pub fn known_no_ci(&self, id: ItemId) -> bool {
        self.polls.get(&id).is_some_and(|p| {
            p.slug
                .as_ref()
                .is_some_and(|s| self.repo_has_ci.get(s) == Some(&false))
        })
    }

    /// The live polls of `who`.
    pub fn live_of(&self, who: &str) -> Vec<ItemId> {
        let mine = |p: &Poll| p.live() && *p.t.login == *who;
        self.polls
            .iter()
            .filter(|(_, p)| mine(p))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Status of the eligible items in `slot`; `None` when it has none (R5.2).
    pub fn status(&self, slot: SlotIx) -> Option<CiStatus> {
        let rank = |s: CiRecState| match s {
            CiRecState::Polling => 0,
            CiRecState::NoAccess => 1,
            _ => 2,
        };
        let mut s = CiStatus {
            state: CiRecState::Polling,
            items: 0,
            head_mismatch: 0,
            last_ok: None,
            next: None,
            until: None,
            sign_in: false,
        };
        for p in self.polls.values().filter(|p| p.t.slot == slot && p.live()) {
            s.items += 1;
            s.head_mismatch += u32::from(p.mismatch);
            let l = login(&self.logins, &p.t.login);
            let e = effective(&self.logins, p);
            s.next = (!self.off).then(|| s.next.map_or(e, |n| n.min(e)));
            s.last_ok = s.last_ok.max(l.and_then(|l| l.last_ok));
            let state = match l.and_then(|l| l.fail) {
                _ if self.off => CiRecState::BadOutput,
                Some(Fail::GhMissing) => CiRecState::GhMissing,
                Some(Fail::Auth) => {
                    s.sign_in |= self.login_auth(&p.t.login).is_some();
                    CiRecState::AuthFailed
                }
                Some(Fail::TokenStall) => CiRecState::GhStalled,
                Some(Fail::Offline) => CiRecState::Offline,
                Some(Fail::RateLimited { .. }) => CiRecState::RateLimited,
                Some(Fail::BadOutput) => CiRecState::BadOutput,
                Some(Fail::Cancelled) | None if p.no_access => CiRecState::NoAccess,
                Some(Fail::Cancelled) | None => CiRecState::Polling,
            };
            if rank(state) > rank(s.state) {
                s.state = state;
                s.until = l
                    .and_then(|l| l.wait_until)
                    .filter(|_| state == CiRecState::RateLimited);
            }
        }
        (s.items > 0).then_some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ci::map::tests::{pr, sha};
    use serde_json::json;

    const T0: Millis = Millis(1_000_000_000);
    const MID: u16 = 32_768; // zero jitter

    fn id(n: u8) -> ItemId {
        ItemId::from_raw([n, 0, 0, 0, 1])
    }

    fn target(login: &str) -> Target {
        Target {
            branch: None,
            pr_stage: true,
            login: login.into(),
            slot: 0,
            number: 7,
            head: sha('a'),
        }
    }

    fn gh(_: SlotIx) -> Option<&'static str> {
        Some("github.com/o/r")
    }

    /// One alias per entry: checks `(name, status, conclusion)` on the item head.
    fn body(prs: &[&[(&str, &str, Option<&str>)]], rate: Option<(u64, u64)>) -> Vec<u8> {
        let mut data = serde_json::Map::new();
        for (i, checks) in prs.iter().enumerate() {
            let nodes: Vec<_> = checks
                .iter()
                .map(|(name, status, conclusion)| {
                    json!({"__typename": "CheckRun", "name": name, "status": status,
                           "conclusion": conclusion, "startedAt": "2026-11-25T15:00:00Z", "isRequired": true})
                })
                .collect();
            data.insert(
                format!("i{i}"),
                json!({"pullRequest": {"state": "OPEN", "headRefOid": "a".repeat(40), "mergeable": "MERGEABLE"},
                       "object": {"statusCheckRollup": {"contexts": {"nodes": nodes}}}}),
            );
        }
        if let Some((limit, remaining)) = rate {
            data.insert(
                "rateLimit".into(),
                json!({"limit": limit, "remaining": remaining, "resetAt": "2026-11-25T16:00:00Z"}),
            );
        }
        serde_json::to_vec(&json!({ "data": data })).unwrap()
    }

    const RUN: (&str, &str, Option<&str>) = ("build", "IN_PROGRESS", None);
    const PASS: (&str, &str, Option<&str>) = ("build", "COMPLETED", Some("SUCCESS"));

    fn pending() -> PrState {
        pr(Ci::Pending)
    }

    /// Runs one round at `now` with `res` for every ask; returns the round.
    fn cycle(r: &mut Recorder, now: Millis, res: Result<&[u8], Fail>, e: u16) -> Round {
        let round = r.round(now, gh).expect("a round is due");
        let st = pending();
        r.fold(&round, res, now, e, |_| Some(&st));
        round
    }

    fn poll_due(r: &Recorder, n: u8) -> Millis {
        r.polls[&id(n)].due
    }

    #[test]
    fn due_none_when_empty() {
        let mut r = Recorder::default();
        assert_eq!(r.due(), None);
        assert_eq!(r.round(T0, gh), None);
        r.note(id(1), Some(target("alpha")), T0, 0);
        assert_eq!(r.due(), Some(at(T0, FIRST)));
        r.note(id(1), None, T0, 0);
        assert_eq!(r.due(), None);
        assert_eq!(r.status(0), None);
    }

    #[test]
    fn startup_jitter_window() {
        let mut r = Recorder::default();
        for (n, j) in [(1, 0), (2, MID), (3, u16::MAX)] {
            r.note(id(n), Some(target("alpha")), T0, j);
        }
        assert_eq!(poll_due(&r, 1), at(T0, FIRST));
        assert_eq!(poll_due(&r, 2), at(T0, FIRST + START_SPREAD / 2));
        let last = poll_due(&r, 3);
        assert!(last > at(T0, FIRST + START_SPREAD - SEC) && last < at(T0, FIRST + START_SPREAD));
    }

    #[test]
    fn cadence_fast_slow_shared_round() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        r.note(id(2), Some(target("alpha")), at(T0, 3 * SEC), 0);
        r.note(id(3), Some(target("beta")), T0, 0);
        assert_eq!(r.round(at(T0, 14 * SEC), gh), None, "first poll after 15 s");
        let now = at(T0, FIRST);
        let round = r.round(now, gh).unwrap();
        assert_eq!(&*round.login, "alpha");
        let ids: Vec<_> = round.asks.iter().map(|a| a.id).collect();
        assert_eq!(ids, [id(1), id(2)], "due within 5 s share the round");
        let st = pending();
        let ds = r.fold(
            &round,
            Ok(&body(&[&[RUN], &[PASS]], None)),
            now,
            MID,
            |_| Some(&st),
        );
        assert_eq!(ds.len(), 2);
        assert_eq!(poll_due(&r, 1), at(now, FAST));
        assert_eq!(poll_due(&r, 2), at(now, SLOW));
        assert_eq!(r.due(), Some(at(T0, FIRST)), "beta still due");
        let round = r.round(now, gh).unwrap();
        assert_eq!(&*round.login, "beta");
        // A repeat of a stopped item is out of the due set until note sees a new head.
        let closed = br#"{"data":{"i0":{"pullRequest":{"state":"CLOSED","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}}"#;
        let ds = r.fold(&round, Ok(closed), now, MID, |_| Some(&st));
        // The closed fact is recorded once, then the item stops (it_a420aa4cb8).
        let record = Decision::Record {
            kind: pernix_model::CommandKind::RecordClosed { closed: true },
            running: false,
            mismatch: false,
        };
        assert_eq!(ds, [(id(3), record), (id(3), Decision::Stop)]);
        assert_eq!(r.due(), Some(at(now, FAST)));
        r.note(
            id(3),
            Some(Target {
                head: sha('b'),
                ..target("beta")
            }),
            now,
            0,
        );
        assert_eq!(r.due(), Some(at(now, FIRST)));
    }

    #[test]
    fn stored_pending_polls_fast_with_zero_checks_or_head_mismatch() {
        let st = pending();
        let other_head = String::from_utf8(body(&[&[PASS]], None))
            .unwrap()
            .replace(&"a".repeat(40), &"b".repeat(40))
            .into_bytes();
        for b in [body(&[&[]], None), other_head] {
            let mut r = Recorder::default();
            r.note(id(1), Some(target("alpha")), T0, 0);
            let now = at(T0, FIRST);
            let round = r.round(now, gh).unwrap();
            r.fold(&round, Ok(&b), now, MID, |_| Some(&st));
            assert_eq!(poll_due(&r, 1), at(now, FAST));
            // Polled again 60 s later: still fast while stored ci is pending.
            let now = at(now, FAST);
            let round = r.round(now, gh).unwrap();
            r.fold(&round, Ok(&b), now, MID, |_| Some(&st));
            assert_eq!(poll_due(&r, 1), at(now, FAST));
        }
    }

    #[test]
    fn off_shows_bad_output_without_next() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        r.off();
        assert_eq!(r.due(), None);
        let s = r.status(0).unwrap();
        assert_eq!((s.state, s.next), (CiRecState::BadOutput, None));
        r.note(id(2), Some(target("beta")), T0, 0);
        assert_eq!(r.due(), None, "no round is planned once off");
        assert_eq!(r.status(0).unwrap().next, None);
    }

    #[test]
    fn status_skips_closed_polls() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        r.note(id(2), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        let merged = br#"{"data":{"i0":{"pullRequest":{"state":"MERGED","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"i1":{"pullRequest":{"state":"MERGED","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}}"#;
        let st = pending();
        let round = r.round(now, gh).unwrap();
        let ds = r.fold(&round, Ok(merged), now, MID, |_| Some(&st));
        assert_eq!(ds.len(), 2);
        assert_eq!(r.status(0), None, "only closed polls: no ci status");
        r.note(id(3), Some(target("alpha")), now, 0);
        assert_eq!(r.status(0).unwrap().items, 1, "closed polls not counted");
    }

    #[test]
    fn fast_after_early_red_while_running() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        let round = r.round(now, gh).unwrap();
        let st = pending();
        let red = body(&[&[("lint", "COMPLETED", Some("FAILURE")), RUN]], None);
        let ds = r.fold(&round, Ok(&red), now, MID, |_| Some(&st));
        assert!(matches!(ds[0].1, Decision::Record { running: true, .. }));
        assert_eq!(poll_due(&r, 1), at(now, FAST));
    }

    #[test]
    fn backoff_ladder_and_reset() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let mut now = at(T0, FIRST);
        for m in [1, 2, 4, 8, 16, 30, 30] {
            cycle(&mut r, now, Err(Fail::Offline), MID);
            assert_eq!(r.due(), Some(at(now, m * MIN)), "{m} min");
            assert_eq!(r.status(0).unwrap().state, CiRecState::Offline);
            now = at(now, m * MIN);
        }
        // Jitter +-10 %.
        cycle(&mut r, now, Err(Fail::BadOutput), 0);
        assert_eq!(r.due(), Some(at(now, 27 * MIN)));
        now = at(now, 27 * MIN);
        cycle(&mut r, now, Err(Fail::BadOutput), u16::MAX);
        let d = r.due().unwrap().0 - now.0;
        assert!(d > 32 * MIN + 59 * SEC && d < 33 * MIN, "{d}");
        now = Millis(now.0 + d);
        // Success resets.
        cycle(&mut r, now, Ok(&body(&[&[PASS]], None)), MID);
        assert_eq!(r.status(0).unwrap().state, CiRecState::Polling);
        assert_eq!(r.status(0).unwrap().last_ok, Some(now));
        now = at(now, SLOW);
        cycle(&mut r, now, Err(Fail::Offline), MID);
        assert_eq!(r.due(), Some(at(now, MIN)));
        now = at(now, MIN);
        // R5-1: auth stays on the ladder (streak 1 -> 2 min); gh missing waits 30 min.
        for (f, m) in [(Fail::Auth, 2), (Fail::GhMissing, 30)] {
            cycle(&mut r, now, Err(f), MID);
            assert_eq!(r.due(), Some(at(now, m * MIN)));
            now = at(now, m * MIN);
        }
        let s = r.status(0).unwrap();
        assert_eq!(s.state, CiRecState::GhMissing);
    }

    /// O1: a first sign-in failure waits as one, however many stalls came before.
    #[test]
    fn stalls_do_not_lengthen_the_first_auth_wait() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let mut now = at(T0, FIRST);
        for _ in 0..5 {
            cycle(&mut r, now, Err(Fail::TokenStall), MID);
            now = r.due().unwrap();
        }
        for m in [1, 2] {
            cycle(&mut r, now, Err(Fail::Auth), MID);
            assert_eq!(r.due(), Some(at(now, m * MIN)), "{m} min");
            now = at(now, m * MIN);
        }
    }

    /// F1: a merge read ahead holds no sync back, also while the login stalls; a read before it
    /// leaves it owed, and its failure still waits.
    #[test]
    fn recheck_neither_delays_nor_is_replaced_by_a_sync() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let t0 = at(T0, FIRST);
        cycle(&mut r, t0, Err(Fail::TokenStall), MID);
        r.recheck(at(t0, MIN), |_, _| true);
        let synced = at(t0, SEC);
        r.poke(synced, |_, _| true);
        assert_eq!((r.due(), r.late(0, synced)), (Some(synced), None));
        let ok = body(&[&[PASS]], None);
        cycle(&mut r, synced, Ok(&ok), MID);
        assert_eq!(r.due(), Some(at(t0, MIN)), "still owed");
        cycle(&mut r, at(t0, MIN), Ok(&ok), MID);
        assert_eq!(r.due(), Some(at(t0, MIN + SLOW)), "once");

        r.recheck(at(t0, 3 * MIN), |_, _| true);
        let synced = at(t0, 2 * MIN);
        r.poke(synced, |_, _| true);
        cycle(
            &mut r,
            synced,
            Err(Fail::RateLimited {
                until: Some(at(t0, 9 * MIN)),
            }),
            MID,
        );
        assert_eq!(r.due(), Some(at(t0, 9 * MIN)), "a backoff holds it");
    }

    /// A sync lifts the wait after a killed token read.
    #[test]
    fn poke_lifts_token_stall_wait() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        cycle(&mut r, now, Err(Fail::TokenStall), MID);
        assert_eq!(r.due(), Some(at(now, MIN)), "one killed read: soon");
        assert_eq!(r.poke(now, |_, _| true), 1);
        assert_eq!(r.due(), Some(now), "a stall wait is lifted");
        assert_eq!(r.late(0, now), None);
    }

    /// A sync while a round runs reads again after it, also when that round fails.
    #[test]
    fn poke_during_a_round_reads_after_it() {
        let ok = body(&[&[PASS]], None);
        for res in [Ok(&ok[..]), Err(Fail::TokenStall), Err(Fail::Auth)] {
            let mut r = Recorder::default();
            r.note(id(1), Some(target("alpha")), T0, 0);
            let t0 = at(T0, FIRST);
            let round = r.round(t0, gh).expect("a round is due");
            let synced = at(t0, 5 * SEC);
            assert_eq!(r.poke(synced, |_, _| true), 1);
            assert_eq!(r.late(0, synced), None, "read as soon as the round ends");
            let end = at(t0, 10 * SEC);
            let st = pending();
            r.fold(&round, res, end, MID, |_| Some(&st));
            assert!(r.due() <= Some(end), "{res:?}");
            cycle(&mut r, end, Ok(&ok), MID);
            assert_eq!(r.due(), Some(at(end, SLOW)), "once");
        }
    }

    /// A sync says when its reads start later: the gap, a rate limit, a stopped recorder.
    #[test]
    fn late_reads_are_reported() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        cycle(&mut r, now, Ok(&body(&[&[PASS]], None)), MID);
        r.poke(now, |_, _| true);
        assert_eq!(r.late(0, now), None);
        let until = at(now, 20 * MIN);
        let limit = Fail::RateLimited { until: Some(until) };
        cycle(&mut r, now, Ok(&body(&[&[PASS]], None)), MID);
        let soon = at(now, SEC);
        r.poke(soon, |_, _| true);
        let wait = |rate_limited, next| Some(CiWait { rate_limited, next });
        let gap = at(now, FORCE_GAP);
        assert_eq!(r.late(0, soon), wait(false, Some(gap)));
        assert_eq!(r.late(1, soon), None, "no poll in that slot");
        cycle(&mut r, gap, Err(limit), MID);
        r.poke(gap, |_, _| true);
        assert_eq!(r.late(0, gap), wait(true, Some(until)));
        r.off();
        assert_eq!(r.late(0, gap), wait(false, None));
    }

    /// The sign-in advice needs sign-in failures in a row; killed reads never give it.
    #[test]
    fn sign_in_advised_only_after_persistent_auth_failure() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let mut now = at(T0, FIRST);
        let mut seen = Vec::new();
        for f in [
            Fail::TokenStall,
            Fail::TokenStall,
            Fail::TokenStall,
            Fail::Auth,
            Fail::Auth,
            Fail::Auth,
            Fail::TokenStall,
        ] {
            cycle(&mut r, now, Err(f), MID);
            now = r.due().unwrap();
            let s = r.status(0).unwrap();
            seen.push((s.state, s.sign_in));
        }
        use CiRecState::{AuthFailed, GhStalled};
        assert_eq!(
            seen,
            [
                (GhStalled, false),
                (GhStalled, false),
                (GhStalled, false),
                (AuthFailed, false),
                (AuthFailed, false),
                (AuthFailed, true),
                (GhStalled, false),
            ]
        );
    }

    /// F5: forced reads of one login are at least `FORCE_GAP` apart.
    #[test]
    fn forced_reads_spaced_per_login() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        let ok = body(&[&[PASS]], None);
        cycle(&mut r, now, Ok(&ok), MID);
        r.poke(now, |_, _| true);
        assert_eq!(r.due(), Some(now), "first forced read at once");
        cycle(&mut r, now, Ok(&ok), MID);
        r.poke(at(now, SEC), |_, _| true);
        assert_eq!(r.due(), Some(at(now, 30 * SEC)), "second waits the gap");
        let now = at(now, 30 * SEC);
        cycle(&mut r, now, Ok(&ok), MID);
        r.poke(at(now, SEC), |_, _| true);
        assert_eq!(r.due(), Some(at(now, 30 * SEC)));
    }

    /// F10: syncs inside the gap reserve no extra gaps; a sync after the gap reads at once.
    #[test]
    fn syncs_in_gap_do_not_stack() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let t0 = at(T0, FIRST);
        let ok = body(&[&[PASS]], None);
        cycle(&mut r, t0, Ok(&ok), MID);
        for s in 0..10 {
            let now = at(t0, s * SEC);
            r.poke(now, |_, _| true);
            if r.due().is_some_and(|d| d <= now) {
                cycle(&mut r, now, Ok(&ok), MID);
            }
        }
        assert_eq!(
            r.due(),
            Some(at(t0, 30 * SEC)),
            "one forced read after the gap"
        );
        cycle(&mut r, at(t0, 30 * SEC), Ok(&ok), MID);
        let later = at(t0, 130 * SEC);
        r.poke(later, |_, _| true);
        assert_eq!(r.due(), Some(later), "read at once");
    }

    /// F10: two syncs 5 s apart give at most one forced read within 30 s.
    #[test]
    fn two_syncs_one_forced_read_per_gap() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let t0 = at(T0, FIRST);
        let ok = body(&[&[PASS]], None);
        cycle(&mut r, t0, Ok(&ok), MID);
        r.poke(t0, |_, _| true);
        cycle(&mut r, t0, Ok(&ok), MID);
        r.poke(at(t0, 5 * SEC), |_, _| true);
        assert_eq!(r.due(), Some(at(t0, 30 * SEC)));
        cycle(&mut r, at(t0, 30 * SEC), Ok(&ok), MID);
        r.poke(at(t0, 31 * SEC), |_, _| true);
        assert_eq!(
            r.due(),
            Some(at(t0, 60 * SEC)),
            "next forced read waits its gap"
        );
    }

    /// Effective read time of item `n`.
    fn read_at(r: &Recorder, n: u8) -> Millis {
        effective(&r.logins, &r.polls[&id(n)])
    }

    /// Four alpha items, read once at `t0`; then item 1 gets a forced read at `t0`, done.
    fn four_items_forced_at_t0() -> (Recorder, Millis) {
        let mut r = Recorder::default();
        for n in 1..=4 {
            r.note(id(n), Some(target("alpha")), T0, 0);
        }
        let t0 = at(T0, FIRST);
        cycle(&mut r, t0, Ok(&body(&[&[PASS] as &[_]; 4], None)), MID);
        r.poke(t0, |i, _| i == id(1));
        assert_eq!(read_at(&r, 1), t0);
        cycle(&mut r, t0, Ok(&body(&[&[PASS]], None)), MID);
        (r, t0)
    }

    /// F10: pokes for other items of one login inside the gap join one slot.
    #[test]
    fn pokes_across_items_join_one_slot() {
        let (mut r, t0) = four_items_forced_at_t0();
        for n in 2..=4u8 {
            let now = at(t0, i64::from(n - 1) * SEC);
            r.poke(now, |i, _| i == id(n));
            assert!(
                read_at(&r, n).0 - now.0 <= FORCE_GAP,
                "item {n} waits one gap at most"
            );
        }
        for n in 2..=4 {
            assert_eq!(read_at(&r, n), at(t0, 30 * SEC), "item {n}");
        }
    }

    /// F10: a merge-request poke then a repo sync read at one slot.
    #[test]
    fn merge_poke_then_sync_one_slot() {
        let (mut r, t0) = four_items_forced_at_t0();
        r.poke(at(t0, SEC), |i, _| i == id(3));
        let now = at(t0, 2 * SEC);
        r.poke(now, |_, _| true);
        for n in 1..=4 {
            assert_eq!(read_at(&r, n), at(t0, 30 * SEC), "item {n}");
            assert!(read_at(&r, n).0 - now.0 <= FORCE_GAP);
        }
    }

    /// F11: a normal round in the window before a reserved forced slot reads it early; the slot is
    /// spent, so a later poke reserves a new one a full gap after that read.
    #[test]
    fn early_read_spends_forced_slot() {
        let (mut r, t0) = four_items_forced_at_t0();
        r.poke(at(t0, SEC), |i, _| i == id(2));
        assert_eq!(read_at(&r, 2), at(t0, 30 * SEC));
        r.note(id(5), Some(target("alpha")), at(t0, 11 * SEC), 0);
        let early = at(t0, 26 * SEC);
        let round = cycle(&mut r, early, Ok(&body(&[&[PASS] as &[_]; 2], None)), MID);
        let ids: Vec<_> = round.asks.iter().map(|a| a.id).collect();
        assert_eq!(ids, [id(5), id(2)], "the forced ask is read early");
        r.poke(at(t0, 28 * SEC), |i, _| i == id(3));
        assert_eq!(
            read_at(&r, 3),
            at(early, FORCE_GAP),
            "a new slot, a gap after the read"
        );
    }

    /// F11: a reserved forced slot read late is spent too: the next poke waits a gap from that read.
    #[test]
    fn late_read_spends_forced_slot() {
        let (mut r, t0) = four_items_forced_at_t0();
        r.poke(at(t0, SEC), |i, _| i == id(2));
        assert_eq!(read_at(&r, 2), at(t0, 30 * SEC));
        let late = at(t0, 40 * SEC);
        let round = cycle(&mut r, late, Ok(&body(&[&[PASS]], None)), MID);
        assert_eq!(round.asks[0].id, id(2), "the forced ask is read late");
        r.poke(at(t0, 41 * SEC), |i, _| i == id(3));
        assert_eq!(
            read_at(&r, 3),
            at(late, FORCE_GAP),
            "a gap after the late read"
        );
    }

    /// F4: only a good read resets the auth failure count, not an Offline round.
    #[test]
    fn offline_between_auth_failures_keeps_count() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let first = at(T0, FIRST);
        let mut now = first;
        for f in [Fail::Auth, Fail::Offline, Fail::Auth, Fail::Auth] {
            cycle(&mut r, now, Err(f), MID);
            now = r.due().unwrap();
        }
        assert_eq!(r.auth_since(id(1)), Some(first));
        cycle(&mut r, now, Ok(&body(&[&[PASS]], None)), MID);
        assert_eq!(r.auth_since(id(1)), None);
    }

    #[test]
    fn token_stall_backoff_doubles_to_6h_reset_on_token_ok() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let mut now = at(T0, FIRST);
        let stall = |r: &mut Recorder, now: &mut Millis, f: Fail| {
            cycle(r, *now, Err(f), MID);
            let w = r.due().unwrap().0 - now.0;
            *now = Millis(now.0 + w);
            w / MIN
        };
        let waits: Vec<_> = (0..11)
            .map(|_| stall(&mut r, &mut now, Fail::TokenStall))
            .collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 64, 128, 256, 360, 360]);
        assert_eq!(r.status(0).unwrap().state, CiRecState::GhStalled);

        // Auth / GhMissing rounds read no token: the streak continues.
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let mut now = at(T0, FIRST);
        assert_eq!(stall(&mut r, &mut now, Fail::TokenStall), 1);
        assert_eq!(stall(&mut r, &mut now, Fail::TokenStall), 2);
        assert_eq!(
            stall(&mut r, &mut now, Fail::Auth),
            1,
            "stalls do not count"
        );
        assert_eq!(stall(&mut r, &mut now, Fail::TokenStall), 4);
        assert_eq!(stall(&mut r, &mut now, Fail::GhMissing), 30);
        assert_eq!(stall(&mut r, &mut now, Fail::TokenStall), 8);
        // A stage-2 failure means the token was read: reset.
        stall(&mut r, &mut now, Fail::Offline);
        assert_eq!(stall(&mut r, &mut now, Fail::TokenStall), 1);
        assert_eq!(stall(&mut r, &mut now, Fail::TokenStall), 2);
        // Success too.
        cycle(&mut r, now, Ok(&body(&[&[PASS]], None)), MID);
        now = at(now, SLOW);
        assert_eq!(stall(&mut r, &mut now, Fail::TokenStall), 1);
    }

    #[test]
    fn rate_limit_waits_until_reset() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        let until = at(now, 20 * MIN);
        cycle(
            &mut r,
            now,
            Err(Fail::RateLimited { until: Some(until) }),
            MID,
        );
        assert_eq!(r.due(), Some(until));
        assert_eq!(r.round(at(until, -SEC), gh), None, "no call before reset");
        let s = r.status(0).unwrap();
        assert_eq!((s.state, s.until), (CiRecState::RateLimited, Some(until)));
        cycle(
            &mut r,
            until,
            Err(Fail::RateLimited {
                until: Some(at(until, 180 * MIN)),
            }),
            MID,
        );
        assert_eq!(r.due(), Some(at(until, 60 * MIN)), "capped at 1 h");
        let now = at(until, 60 * MIN);
        cycle(&mut r, now, Err(Fail::RateLimited { until: None }), MID);
        assert!(r.due().unwrap() > now, "no time -> ladder");
    }

    #[test]
    fn rate_limit_reset_in_past_waits_ladder_rung() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let mut now = at(T0, FIRST);
        for (m, past) in [(1, 0), (2, 5 * MIN)] {
            let until = Some(at(now, -past));
            cycle(&mut r, now, Err(Fail::RateLimited { until }), MID);
            assert_eq!(r.due(), Some(at(now, m * MIN)), "rung {m} min");
            now = at(now, m * MIN);
        }
    }

    #[test]
    fn low_remaining_slows_x4() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        let reset = pernix_store::parse_utc_seconds("2026-11-25T16:00:00Z").unwrap();
        assert!(now < reset);
        cycle(&mut r, now, Ok(&body(&[&[PASS]], Some((5000, 499)))), MID);
        assert_eq!(poll_due(&r, 1), at(now, SLOW * 4));
        let now = at(now, SLOW * 4);
        cycle(&mut r, now, Ok(&body(&[&[PASS]], Some((5000, 500)))), MID);
        assert_eq!(poll_due(&r, 1), at(now, SLOW));
    }

    /// Polls item 1 at `now` (forcing it due) and returns the recorded `ci`, keeping `st` as stored.
    fn ci_at(r: &mut Recorder, now: Millis, b: &[u8], st: &mut PrState) -> Ci {
        r.polls.get_mut(&id(1)).unwrap().due = now;
        r.plan();
        let round = r.round(now, gh).expect("a round is due");
        let ds = r.fold(&round, Ok(b), now, MID, |_| Some(&*st));
        if let Decision::Record {
            kind: pernix_model::CommandKind::RecordCi { ci, .. },
            ..
        } = &ds[0].1
        {
            st.ci = *ci;
        }
        st.ci
    }

    #[test]
    fn zero_checks_green_after_10_min_from_first_zero_seen() {
        use pernix_model::RedCause;
        // A repo without workflow files (`wf` null) and no check seen: no CI (A3, it_80e0f27af1).
        let mut v: serde_json::Value = serde_json::from_slice(&body(&[&[]], None)).unwrap();
        v["data"]["i0"]["wf"] = serde_json::Value::Null;
        let zero = serde_json::to_vec(&v).unwrap();
        let on_b = |b: Vec<u8>| {
            String::from_utf8(b)
                .unwrap()
                .replace(&"a".repeat(40), &"b".repeat(40))
                .into_bytes()
        };
        let mut r = Recorder::default();
        let mut st = pending();
        // Noted long before the first zero-check fold: the 10 min start at that fold.
        r.note(id(1), Some(target("alpha")), T0, 0);
        let t1 = at(T0, 30 * MIN);
        assert_eq!(ci_at(&mut r, t1, &zero, &mut st), Ci::Pending);
        assert_eq!(poll_due(&r, 1), at(t1, FAST), "stored pending: 60 s");
        assert_eq!(
            ci_at(&mut r, at(t1, SLOW - SEC), &zero, &mut st),
            Ci::Pending
        );
        assert_eq!(ci_at(&mut r, at(t1, SLOW), &zero, &mut st), Ci::Green);

        // A check appearing later: ci follows it.
        let t2 = at(t1, SLOW + MIN);
        assert_eq!(
            ci_at(&mut r, t2, &body(&[&[RUN]], None), &mut st),
            Ci::Pending
        );
        assert_eq!(r.polls[&id(1)].zero_since, None);
        let fail = body(&[&[("build", "COMPLETED", Some("FAILURE"))]], None);
        assert_eq!(
            ci_at(&mut r, at(t2, MIN), &fail, &mut st),
            Ci::Red(RedCause::Own)
        );
        assert_eq!(
            ci_at(&mut r, at(t2, 2 * MIN), &body(&[&[PASS]], None), &mut st),
            Ci::Green
        );

        // A new head restarts the zero-check wait.
        let t3 = at(t2, 3 * MIN);
        assert_eq!(ci_at(&mut r, t3, &zero, &mut st), Ci::Pending);
        let t4 = at(t3, 9 * MIN);
        r.note(
            id(1),
            Some(Target {
                head: sha('b'),
                ..target("alpha")
            }),
            t4,
            0,
        );
        let zero_b = on_b(zero.clone());
        let t5 = at(t4, MIN);
        assert_eq!(ci_at(&mut r, t5, &zero_b, &mut st), Ci::Pending);
        assert_eq!(
            ci_at(&mut r, at(t5, SLOW - SEC), &zero_b, &mut st),
            Ci::Pending
        );
        // The repo ran a check above: it has CI, zero checks never turn green.
        assert_eq!(ci_at(&mut r, at(t5, SLOW), &zero_b, &mut st), Ci::Pending);
    }

    /// CTR-1 of review round 1 (it_80e0f27af1): a slot that holds another repo after the roots
    /// change does not take the old repo's "no CI".
    #[test]
    fn repo_ci_follows_the_repo_not_the_slot() {
        let ci_yml =
            json!({"entries": [{"name": "ci.yml", "object": {"text": "on: pull_request"}}]});
        // Polls item `n` at `now` with zero checks; `wf` is in the answer only when asked, as on
        // GitHub. Returns the recorded ci.
        let poll =
            |r: &mut Recorder, n: u8, now: Millis, remote: &'static str, wf: &serde_json::Value| {
                r.polls.get_mut(&id(n)).unwrap().due = now;
                r.plan();
                let round = r.round(now, |_| Some(remote)).expect("a round is due");
                let mut v: serde_json::Value = serde_json::from_slice(&body(&[&[]], None)).unwrap();
                if round.asks[0].probe {
                    v["data"]["i0"]["wf"] = wf.clone();
                }
                let st = pending();
                let ds = r.fold(
                    &round,
                    Ok(&serde_json::to_vec(&v).unwrap()),
                    now,
                    MID,
                    |_| Some(&st),
                );
                ds.iter().find_map(|(_, d)| match d {
                    Decision::Record {
                        kind: pernix_model::CommandKind::RecordCi { ci, .. },
                        ..
                    } => Some(*ci),
                    _ => None,
                })
            };
        let mut r = Recorder::default();
        // Repo a in slot 0 has no workflows: no CI.
        r.note(id(1), Some(target("alpha")), T0, 0);
        poll(
            &mut r,
            1,
            at(T0, MIN),
            "github.com/o/a",
            &serde_json::Value::Null,
        );
        poll(
            &mut r,
            1,
            at(T0, 2 * MIN),
            "github.com/o/a",
            &serde_json::Value::Null,
        );
        assert!(r.known_no_ci(id(1)));
        // The roots change: slot 0 now holds repo b, which has a pull request workflow.
        r.note(id(1), None, at(T0, 3 * MIN), 0);
        r.roots_changed();
        r.note(id(2), Some(target("alpha")), at(T0, 3 * MIN), 0);
        let t = at(T0, 4 * MIN);
        for now in [t, at(t, MIN), at(t, 11 * MIN)] {
            let ci = poll(&mut r, 2, now, "github.com/o/b", &ci_yml);
            assert_ne!(ci, Some(Ci::Green), "repo b has CI");
        }
        assert!(!r.known_no_ci(id(2)));
    }

    #[test]
    fn round_none_when_only_non_github_due() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        assert_eq!(r.round(now, |_| Some("gitlab.com/o/r")), None);
        assert_eq!(r.due(), None, "skipped item leaves no stale due");
    }

    #[test]
    fn fold_without_stored_pr_advances_due() {
        let mut r = Recorder::default();
        r.note(id(1), Some(target("alpha")), T0, 0);
        let now = at(T0, FIRST);
        let round = r.round(now, gh).unwrap();
        let ds = r.fold(&round, Ok(&body(&[&[PASS]], None)), now, MID, |_| None);
        assert!(ds.is_empty());
        assert_eq!(r.due(), Some(at(now, SLOW)));
    }

    #[test]
    fn round_caps_50_one_flight() {
        let mut r = Recorder::default();
        for n in 0..60 {
            r.note(id(n), Some(target("alpha")), T0, 0);
        }
        r.note(
            id(200),
            Some(Target {
                slot: 1,
                ..target("alpha")
            }),
            T0,
            0,
        );
        let now = at(T0, FIRST);
        let not_github = |s: SlotIx| (s == 0).then_some("github.com/o/r");
        let round = r.round(now, not_github).unwrap();
        assert_eq!(round.asks.len(), MAX_ASKS);
        assert!(round.asks.iter().all(|a| a.id != id(200)));
        assert_eq!(r.due(), None, "one round in flight");
        assert_eq!(r.round(now, not_github), None);
        let st = pending();
        let all: Vec<&[_]> = vec![&[PASS]; MAX_ASKS];
        r.fold(&round, Ok(&body(&all, None)), now, MID, |_| Some(&st));
        let rest = r.round(now, not_github).unwrap();
        assert_eq!(rest.asks.len(), 10);
        let polled = r.status(1);
        assert_eq!(polled, None, "non-GitHub repo is not polled");
        r.fold(&rest, Err(Fail::Cancelled), now, MID, |_| Some(&st));
        assert_eq!(r.due(), Some(now), "cancelled round changes nothing");
    }
}
