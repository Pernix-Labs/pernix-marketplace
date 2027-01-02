//! Who has to act when nobody works on an item, when to wake them and when it is red
//! (quiet-items C1). Pure: the caller brings the time, what Orca says and the timers.
//! Called on the item's home computer only.

use pernix_model::{
    Action, Assignee, CaseOutcome, Ci, Command, CommandKind, DocGate, DocKind, Event, Flag,
    FlagKind, FlagReason, GitSha, Item, ItemType, Millis, Nudge, NudgeTo, NudgeWhy, Op, OpenStep,
    Pre, Status, Until, Verdict, WaitEnd, text::parse_idem_key,
};

use crate::board::Board;
use crate::deps::{
    EdgeState, any_edge, first_open_doc, merge_ready, still_open, stopped_by_dependency,
};
use crate::docs::allowed;
use crate::idem::Fnv;
use crate::table::{linked_pr, open_assignment};
use crate::wait::{self, Wait};

const MIN: i64 = 60_000;
/// Wake-up of the coordinator or the foreman (R1.1, R6.1).
pub const WAKE: i64 = 15 * MIN;
/// Red (R1.4, R6.2).
pub const RED: i64 = 30 * MIN;
/// Red without any agent (R4.1).
pub const NO_AGENT: i64 = 5 * MIN;
/// Pending CI is an excuse for this long per head (R3.2).
pub const CI_WAIT: i64 = 120 * MIN;
/// Two checks further apart than this: the computer slept, the time does not count (R3.5).
pub const GAP: i64 = MIN;
/// Time between two checks while a timer runs.
pub const TICK: i64 = 30_000;

/// The coordinator's own agent, as Orca shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Works,
    /// Waits on a prompt for a person: his turn goes on.
    Prompt,
    Stopped(Millis),
}

/// What the caller observed for this check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// When the last of coordinator and helpers stopped; None while one of them works.
    pub stopped: Option<Millis>,
    /// None without a coordinator.
    pub coordinator: Option<Turn>,
    /// Orca could be read. If not, `stopped` and `coordinator` are not read.
    pub orca_ok: bool,
    pub foreman_runs: bool,
    /// Pernix can wake the coordinator (R9.1).
    pub can_wake: bool,
    /// First check of this item with a readable Orca since pernixd started (R3.7).
    pub first: bool,
}

/// A running limit. It exists exactly while its condition holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// Wall time of the start.
    pub from: Millis,
    /// `now - since` is the counted time: time that must not count moves it forward.
    pub since: Millis,
    /// Red at an earlier check or before pernixd restarted: it stays red until the timer ends
    /// (R1.6), also when a board change allows a new wake-up.
    red: bool,
}

impl Timer {
    const fn at(at: Millis) -> Self {
        Self {
            from: at,
            since: at,
            red: false,
        }
    }

    const fn was_red(at: Millis) -> Self {
        Self {
            red: true,
            ..Self::at(at)
        }
    }

    fn age(&self, now: Millis) -> i64 {
        now.saturating_sub(self.since).0
    }

    fn is_red(&self, now: Millis, limit: i64) -> bool {
        self.red || self.age(now) >= limit
    }
}

/// One open foreman step. A step that begins again (`raised_at`) is a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub reason: FlagReason,
    pub raised_at: Millis,
    pub timer: Timer,
}

impl Step {
    pub fn late(&self, now: Millis) -> bool {
        self.timer.is_red(now, RED)
    }
}

/// Timers of one item, kept in memory between two checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    checked: Option<Millis>,
    pub quiet: Option<Timer>,
    pub no_agent: Option<Timer>,
    ci: Option<(GitSha, Timer)>,
    pub steps: Vec<Step>,
    /// Nobody worked at the last check with a readable Orca.
    idle: bool,
    /// At the last check only an agent at work kept the item from being quiet.
    busy: bool,
    /// The wait (its time) after which the coordinator was seen stopped (R5.8).
    seen_stopped: Option<Millis>,
    /// An open dependency blocked the item at the last check.
    blocked: bool,
}

impl Timers {
    fn each(&mut self, mut f: impl FnMut(&mut Timer)) {
        self.quiet.iter_mut().for_each(&mut f);
        self.no_agent.iter_mut().for_each(&mut f);
        self.ci.iter_mut().for_each(|(_, t)| f(t));
        self.steps.iter_mut().for_each(|s| f(&mut s.timer));
    }
}

/// What the board, the item page and the CLI show (C6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// Quiet since, while it is not red.
    pub quiet_since: Option<Millis>,
    /// The running wait while nobody works: until when, for whom or what.
    pub wait: Option<(Millis, Box<str>)>,
    /// A foreman step is open for 30 minutes ([`Step::late`]).
    pub foreman_late: bool,
    /// `agent-stopped` or `no-agent`, and since when.
    pub red: Option<(FlagReason, Millis)>,
    /// Approved docs that wait for a decision (R7).
    pub decisions: Vec<DocKind>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    pub timers: Timers,
    pub standing: Standing,
    /// At most one history line, to apply as `System`. Its key makes a repeat replay.
    pub line: Option<Command>,
    /// When to check again without any change. None: no timer runs.
    pub next: Option<Millis>,
}

/// Judges `item` at `now`. `flags`: every reason of [`crate::each_flag`], plus the caller's own.
pub fn judge<B: Board>(
    item: &Item,
    board: &B,
    flags: &[Flag],
    facts: &Facts,
    timers: Timers,
    now: Millis,
) -> Judged {
    if !item.status.is_active() {
        return Judged::default();
    }
    let mut t = if facts.first {
        Timers::default()
    } else {
        timers
    };
    let last = t.checked.replace(now);
    let gap = last.map_or(0, |l| now.saturating_sub(l).0.max(0));
    let lost = if facts.orca_ok && gap <= GAP { 0 } else { gap };
    t.each(|x| x.since = Millis(x.since.0.saturating_add(lost)).min(now));

    let has = |k| flags.iter().any(|f| f.kind == k);
    let on_human = has(FlagKind::WaitingHuman);
    let parked = has(FlagKind::Paused)
        || item.assignee == Assignee::Human
        || stopped_by_dependency(item, board);
    let excused = on_human || parked;
    // Mutes the wake-up and the red, not the quiet time (2027-01-01-waiting-coordinators R4.1).
    let blocked = flags.iter().any(|f| {
        f.kind == FlagKind::Blocked
            && matches!(
                f.reason,
                FlagReason::Dependency {
                    abandoned: false,
                    ..
                }
            )
    });
    if core::mem::replace(&mut t.blocked, blocked) && !blocked {
        // From zero (R4.6).
        (t.quiet, t.busy) = (None, false);
    }
    let coordinator = open_assignment(item).is_some();
    if facts.orca_ok {
        t.idle = facts.stopped.is_some();
    }
    let wait = wait::running(item, now);
    let points = Points::of(item, now);

    let ci_runs = ci(item, board, facts, &mut t, now);
    foreman_steps(item, flags, facts, &mut t, excused, now);

    let held = excused || !coordinator || !t.steps.is_empty() || wait.is_some() || ci_runs;
    t.quiet = (t.idle && !held).then(|| quiet_timer(&t, &points, facts, last, now));
    t.busy = !t.idle && !held;

    let closing = flags.iter().any(|f| f.reason == FlagReason::Close);
    t.no_agent = (!coordinator && !excused && !closing)
        .then(|| t.no_agent.unwrap_or_else(|| Timer::at(now)));

    let wait_line = early_end(item, wait.as_ref(), facts, &mut t, now);
    let told_line = (t.idle && facts.can_wake && !has(FlagKind::Paused))
        .then(|| wait_ended(item, board, now))
        .flatten();
    let (stopped, quiet_line) = if blocked {
        (None, None)
    } else {
        quiet(item, board, facts, &t, &points, now)
    };
    if let Some(x) = t.quiet.as_mut() {
        x.red = stopped.is_some();
    }
    let line = wait_line
        .or(told_line)
        .or(quiet_line)
        .or_else(|| late_line(item, facts, &t, now))
        .filter(|_| facts.orca_ok);

    let no_agent = t
        .no_agent
        .filter(|x| x.is_red(now, NO_AGENT))
        .map(|x| (FlagReason::NoAgent, x.since));
    let red = stopped.or(no_agent);
    let standing = Standing {
        quiet_since: t.quiet.filter(|_| stopped.is_none()).map(|x| x.since),
        wait: wait
            .filter(|_| t.idle && coordinator && !parked)
            // Beside "Waiting on you" only the wait that raises no label of its own (R10.1).
            .filter(|w| !on_human || w.what == wait::FOREMAN)
            .map(|w| (w.until, w.what.into())),
        foreman_late: t.steps.iter().any(|s| s.late(now)),
        red,
        decisions: decisions(item).collect(),
    };
    let ticks = ci_runs || t.quiet.is_some() || t.no_agent.is_some() || !t.steps.is_empty();
    let tick = ticks.then(|| Millis(now.0.saturating_add(TICK)));
    let next = tick.into_iter().chain(wait.map(|w| w.until)).min();
    Judged {
        timers: t,
        standing,
        line,
        next,
    }
}

/// The times in the history that wake-ups and messages count from (C1). Read by time: a merge
/// appends the other computer's lines.
struct Points<'a> {
    change: (Millis, u32),
    full_end: Millis,
    early_end: (Millis, u32),
    /// The newest wake-up of the coordinator, or the message in its place (R9.1).
    woken: Option<&'a Event>,
    /// The newest `agent-stopped` message.
    told: Option<&'a Event>,
}

fn place(e: Option<&Event>) -> (Millis, u32) {
    e.map_or((Millis(i64::MIN), 0), |e| (e.at, e.seq))
}

impl<'a> Points<'a> {
    fn of(item: &'a Item, now: Millis) -> Self {
        let nudge = |whys: &'static [NudgeWhy]| {
            item.newest(move |op| matches!(op, Op::Nudge(n) if whys.contains(&n.why)))
        };
        let mut p = Self {
            change: place(item.newest(wait::board_change)),
            full_end: wait::full_end(item, now).unwrap_or(Millis(i64::MIN)),
            early_end: place(item.newest(|op| matches!(op, Op::WaitEnded { .. }))),
            woken: nudge(&[NudgeWhy::Quiet, NudgeWhy::CannotWake]),
            told: nudge(&[NudgeWhy::AgentStopped]),
        };
        // An early wait end allows no new wake-up (R1.9), but a new message (R1.10).
        p.woken = p.woken.filter(|e| p.is_new(e));
        p.told = p
            .told
            .filter(|e| p.is_new(e) && (e.at, e.seq) > p.early_end);
        p
    }

    /// `e` stands after the last board change and after the last wait that ran to its end.
    fn is_new(&self, e: &Event) -> bool {
        (e.at, e.seq) > self.change && e.at >= self.full_end
    }

    /// When Pernix woke the coordinator, if it did.
    fn woken_at(&self) -> Option<Millis> {
        self.woken
            .filter(|e| matches!(e.op, Op::Nudge(n) if n.why == NudgeWhy::Quiet))
            .map(|e| e.at)
    }
}

/// CI of the linked PR is pending and still an excuse (R3.2, R3.6).
fn ci<B: Board>(item: &Item, board: &B, facts: &Facts, t: &mut Timers, now: Millis) -> bool {
    let pending = linked_pr(item)
        .filter(|p| p.ci == Ci::Pending && p.merged.is_none() && !board.known_no_ci(item.id));
    t.ci = pending.map(|p| match t.ci {
        Some((head, x)) if head == p.head => (head, x),
        _ if facts.first => (p.head, Timer::at(p.ci_at.min(now))),
        _ => (p.head, Timer::at(now)),
    });
    t.ci.is_some_and(|(_, x)| x.age(now) < CI_WAIT)
}

/// One timer per open foreman step (R6).
fn foreman_steps(
    item: &Item,
    flags: &[Flag],
    facts: &Facts,
    t: &mut Timers,
    excused: bool,
    now: Millis,
) {
    let old = core::mem::take(&mut t.steps);
    let open = flags
        .iter()
        .filter(|f| f.kind == FlagKind::WaitingForeman && !excused);
    t.steps.extend(open.map(|f| {
        let same = |s: &&Step| s.reason == f.reason && s.raised_at == f.raised_at;
        let start = || match late_since(item, f.reason, f.raised_at) {
            // R3.7: red again at once when its wake-up is old enough.
            Some(at) if facts.first && now.saturating_sub(at).0 >= WAKE => Timer::was_red(at),
            _ => Timer::at(now),
        };
        Step {
            reason: f.reason,
            raised_at: f.raised_at,
            timer: old.iter().find(same).map_or_else(start, |s| s.timer),
        }
    }));
}

/// When the foreman was woken for this step (R6.1): counted from the step's own begin, so a timer
/// back at zero sends no second wake-up.
fn late_since(item: &Item, reason: FlagReason, raised_at: Millis) -> Option<Millis> {
    let step = foreman_step(reason)?;
    item.newest(|op| matches!(op, Op::Nudge(n) if n.why == NudgeWhy::Late && n.step == step))
        .map(|e| e.at)
        .filter(|at| *at >= raised_at)
}

/// The quiet timer of this check: the running one, or a new one.
fn quiet_timer(
    t: &Timers,
    points: &Points<'_>,
    facts: &Facts,
    last: Option<Millis>,
    now: Millis,
) -> Timer {
    // Orca unreadable: `stopped` says nothing new.
    let stop = facts.stopped.filter(|_| facts.orca_ok);
    if facts.first {
        // R3.7: still quiet since the foreman was told.
        return points
            .told
            .filter(|e| stop.is_none_or(|s| s <= e.at))
            .map_or_else(|| Timer::at(now), |e| Timer::was_red(e.at));
    }
    // Never before the last check, and never more than one gap ago.
    let since_stop = || {
        let floor = Millis(now.0.saturating_sub(GAP)).max(last.unwrap_or(now));
        Timer::at(stop.unwrap_or(now).max(floor).min(now))
    };
    match t.quiet {
        // A whole turn between two checks: it stopped again.
        Some(x) if stop.is_some_and(|s| s > x.from) => since_stop(),
        Some(x) => x,
        None if t.busy => since_stop(),
        // An excuse ended: from zero (R3.3, R3.4, R5.4, R6.5).
        None => Timer::at(now),
    }
}

/// `agent-stopped` with its time if red (R1.4, R1.5), and the wake-up or message that is due.
fn quiet<B: Board>(
    item: &Item,
    board: &B,
    facts: &Facts,
    t: &Timers,
    points: &Points<'_>,
    now: Millis,
) -> (Option<(FlagReason, Millis)>, Option<Command>) {
    let Some(x) = t.quiet else {
        return (None, None);
    };
    let limit = match points.woken {
        // Woken before this quiet time: the agent worked and stopped again, or pernixd restarted.
        Some(w) if w.at < x.from => WAKE,
        _ => RED,
    };
    let red = x.is_red(now, limit).then(|| {
        let woken = points.woken_at();
        (FlagReason::AgentStopped { woken }, x.since)
    });
    let from = points.change.0.max(points.full_end);
    let nudge = |to, why, from| {
        let step = open_step(item, board);
        (to == NudgeTo::Coordinator || facts.foreman_runs)
            .then(|| nudge(item, Nudge { to, why, step }, from))
    };
    let line = match points.woken {
        None if x.age(now) < WAKE => None,
        None if facts.can_wake => nudge(NudgeTo::Coordinator, NudgeWhy::Quiet, from),
        None => nudge(NudgeTo::Foreman, NudgeWhy::CannotWake, from),
        // R1.4: the woken agent has 15 minutes, also after a late wake-up.
        Some(w) if w.at >= x.from && now.saturating_sub(w.at).0 < WAKE => None,
        Some(_) if red.is_some() && points.told.is_none() => nudge(
            NudgeTo::Foreman,
            NudgeWhy::AgentStopped,
            from.max(points.early_end.0),
        ),
        Some(_) => None,
    };
    (red, line)
}

/// The wake-up of the foreman for a step that is open for 15 minutes (R6.1, R6.6).
fn late_line(item: &Item, facts: &Facts, t: &Timers, now: Millis) -> Option<Command> {
    t.steps
        .iter()
        .filter(|s| facts.foreman_runs && s.timer.age(now) >= WAKE)
        .find(|s| late_since(item, s.reason, s.raised_at).is_none())
        .and_then(|s| {
            let n = Nudge {
                to: NudgeTo::Foreman,
                why: NudgeWhy::Late,
                step: foreman_step(s.reason)?,
            };
            Some(nudge(item, n, s.raised_at))
        })
}

/// The line that ends a wait before its time (R5.8, R5.13).
fn early_end(
    item: &Item,
    wait: Option<&Wait<'_>>,
    facts: &Facts,
    t: &mut Timers,
    now: Millis,
) -> Option<Command> {
    let Some(w) = wait else {
        t.seen_stopped = None;
        let (w, cut) = wait::newest(item, now)?;
        return matches!(cut?.op, Op::AssignmentStarted { .. })
            .then(|| wait_end(item, &w, WaitEnd::NewCoordinator));
    };
    match facts.coordinator.filter(|_| facts.orca_ok) {
        Some(Turn::Stopped(at)) if at >= w.at => t.seen_stopped = Some(w.at),
        Some(Turn::Works) if t.seen_stopped == Some(w.at) => {
            return Some(wait_end(item, w, WaitEnd::LaterTurn));
        }
        _ => {}
    }
    None
}

/// The message that a later turn ended the wait (2027-01-01-waiting-coordinators R3): once per
/// wait, never past the wait's own end, and not to a new coordinator.
fn wait_ended<B: Board>(item: &Item, board: &B, now: Millis) -> Option<Command> {
    let (w, cut) = wait::newest(item, now)?;
    let cut = cut.filter(|e| {
        let why = WaitEnd::LaterTurn;
        e.op == Op::WaitEnded { why }
    })?;
    let after = item.newest(|op| match op {
        Op::Nudge(n) => n.why == NudgeWhy::WaitEnded,
        Op::AssignmentStarted { .. } => true,
        _ => false,
    });
    let n = Nudge {
        to: NudgeTo::Coordinator,
        why: NudgeWhy::WaitEnded,
        step: open_step(item, board),
    };
    (place(after) < place(Some(cut))).then(|| nudge(item, n, w.at))
}

fn wait_end(item: &Item, w: &Wait<'_>, why: WaitEnd) -> Command {
    command(item, w.at, CommandKind::RecordWaitEnd { why })
}

fn nudge(item: &Item, n: Nudge, from: Millis) -> Command {
    command(item, from, CommandKind::RecordNudge(n))
}

/// Key: hash of the item, the line and the time it counts from. A repeat after a crash replays.
fn command(item: &Item, from: Millis, kind: CommandKind) -> Command {
    let mut h = Fnv::new();
    h.bytes(&item.id.raw()).put(&kind).put(&from);
    // 22 chars of `[a-z0-9-]` always fit the idem key shape.
    let key =
        parse_idem_key(&format!("nudge-{:016x}", h.finish())).unwrap_or_else(|_| unreachable!());
    Command { key, kind }
}

/// Open decisions on docs the item holds, as `docs::check_decisions` counts them.
fn decisions(item: &Item) -> impl Iterator<Item = DocKind> + '_ {
    let held = |d: &DocKind| allowed(item, *d, Action::DecideDoc).is_ok();
    DocKind::ALL.into_iter().filter(held).filter(|d| {
        item.docs
            .as_deref()
            .and_then(|s| s.get(*d as usize))
            .is_some_and(|s| s.outdated.is_some())
    })
}

/// What the coordinator has to do next, from item data only (R1.3).
pub fn open_step<B: Board>(item: &Item, board: &B) -> OpenStep {
    use OpenStep as S;
    // The edge that gates the next move of an active item, as `flags::gates_next`.
    let until = match item.status {
        Status::Specifying => Until::Implement,
        _ => Until::Merge,
    };
    if any_edge(item, board, until, |s| s == EdgeState::Abandoned)
        && !any_edge(item, board, until, still_open)
    {
        return S::AbandonedDependency;
    }
    if let Some(doc) = decisions(item).next() {
        return S::DecideDoc(doc);
    }
    if item.ty == ItemType::Spike {
        return S::WriteReport;
    }
    match item.status {
        Status::Specifying => match first_open_doc(item) {
            None => S::StartWork,
            Some((d, DocGate::Missing)) => S::WriteDoc(d),
            Some((d, DocGate::ChangesRequested)) => S::ReworkDoc(d),
            Some((d, _)) => S::SubmitDoc(d),
        },
        Status::CodeReview => match item.review.rounds.last().and_then(|r| r.verdict) {
            Some(Verdict::ChangesRequested) => S::FixReview,
            _ => S::StartReview,
        },
        Status::Qa => {
            let failed = item.qa.runs.last().is_some_and(|r| {
                r.cases
                    .iter()
                    .any(|c| c.outcome != CaseOutcome::Pass && c.waiver.is_none())
            });
            if failed { S::FixCases } else { S::StartQa }
        }
        Status::Pr => {
            // The conflict first: GitHub runs no CI on it.
            let failed = |p| merge_ready(item, board).is_err_and(|r| r.failed.contains(p));
            if failed(Pre::NoConflict) {
                S::FixConflict
            } else if failed(Pre::CiGreen) {
                S::FixCi
            } else if failed(Pre::VerdictApproved) {
                S::FixReview
            } else {
                S::RequestMerge
            }
        }
        _ => S::Implement,
    }
}

/// The step behind a `waiting-foreman` reason.
const fn foreman_step(reason: FlagReason) -> Option<OpenStep> {
    use FlagReason as R;
    use OpenStep as S;
    Some(match reason {
        R::DocApproval(d) => S::ApproveDoc(d),
        R::PrVerdict => S::Verdict,
        R::RoundCap(s) => S::RoundCap(s),
        R::QaEnv => S::QaEnv,
        R::DagCap => S::DagCap,
        R::SpikeReview => S::AcceptReport,
        R::StartRequested => S::StartAgent,
        R::Asked => S::Answer,
        R::Close => S::Close,
        _ => return None,
    })
}
