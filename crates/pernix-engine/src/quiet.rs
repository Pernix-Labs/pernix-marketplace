//! Who works on an item, and the memory of the quiet rule (quiet-items C2): what Orca shows of
//! the coordinator and his helpers, the timers of each active item, and when to check again.
//! Memory only (R3.7). `Core` runs the rule: `Core::judge`.

use std::collections::HashMap;
use std::sync::Arc;

use pernix_model::{AgentName, ItemId, Millis};
use pernix_orca::Agent;
use pernix_orca::snapshot::Sections;
use pernix_rules::quiet::{Judged, Standing, Step, TICK, Timers, Turn};
use tokio::sync::Notify;

use crate::consult::Consults;
use crate::liveness::{LiveTracker, Open, WORKING_MS};
use crate::orca::Published;
use crate::pause::{agent_row, workers_of};

/// Its `done` alone does not mean stopped (R2.4).
const ANTIGRAVITY: &str = "antigravity";
/// It starts a turn on a message but can not read the mail (R9.1).
const CODEX: &str = "codex";

/// Whether a wake-up reaches an agent of this name (R9.1).
pub fn can_wake(agent: &AgentName) -> bool {
    agent.as_str() != CODEX
}

/// [`can_wake`] of an Orca agent row.
pub fn row_wakes(a: &Agent) -> bool {
    a.agent_type.as_deref() != Some(CODEX)
}

/// What Orca shows of an item's agents at one check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Agents {
    /// `Facts::stopped`.
    pub stopped: Option<Millis>,
    /// `Facts::coordinator`.
    pub coordinator: Option<Turn>,
}

/// One agent (the C2 table): `row` its Orca row, `output` its last sign of life. The second value
/// is when an agent that counts as working by its output alone stops without a new Orca row.
fn turn(
    row: Option<&Agent>,
    antigravity: bool,
    output: Option<i64>,
    now: Millis,
) -> (Turn, Option<Millis>) {
    if let Some(a) = row {
        if a.blocked == Some(true) {
            return (Turn::Prompt, None);
        }
        if &*a.state == "working" {
            return (Turn::Works, None);
        }
        if !antigravity && let Some(at) = a.state_started_at {
            return (Turn::Stopped(Millis(at)), None);
        }
    }
    let end = Millis(output.map_or(i64::MIN, |o| o.saturating_add(WORKING_MS)));
    if now < end {
        (Turn::Works, Some(end))
    } else {
        (Turn::Stopped(end), None)
    }
}

/// The agents of the item with open assignment `open` (the foreman is none of them, R2.5), and
/// when to look again without an Orca change. None: Orca can not be read.
pub fn agents(
    p: Option<&Published>,
    item: ItemId,
    open: Option<&Open>,
    live: &LiveTracker,
    consults: &Consults,
    now: Millis,
) -> Option<(Agents, Option<Millis>)> {
    let p = p.filter(|p| crate::orca::up(&p.state))?;
    let ages = p.ages(p.at);
    let needed = [
        Sections::TERMINALS,
        Sections::AGENTS,
        Sections::WORKERS,
        Sections::RUNS,
    ];
    let read = |s: &Sections| ages.iter().any(|a| a.0 == *s && a.2.is_some());
    if !needed.iter().all(read) {
        return None;
    }
    let Some(o) = open else {
        let none = Agents {
            stopped: None,
            coordinator: None,
        };
        return Some((none, None));
    };
    let term = live.term(p, o);
    let output = term.and_then(|t| t.last_output_at);
    let seen = live.obs(&o.dispatch).last_heartbeat.map(|h| h.0);
    let coordinator = turn(
        term.and_then(|t| agent_row(p, t)),
        o.agent.as_str() == ANTIGRAVITY,
        // A start counts as a sign of life: the agent has 60 s to show its first one.
        output.max(seen).max(Some(o.started.0)),
        now,
    );
    // An Orca restart gives a terminal a new handle. `at` knows only agents that ran a `pernix`
    // command, most helpers never do: their terminal process finds the row.
    let helper = |handle: Option<&str>,
                  incarnation: Option<&str>,
                  observed: Option<i64>,
                  antigravity: bool| {
        let t = handle
            .and_then(|h| p.terms.at(h))
            .or_else(|| incarnation.and_then(|i| p.terms.incarnation_row(i)));
        let row = t.and_then(|t| agent_row(p, t));
        let antigravity =
            antigravity || row.is_some_and(|a| a.agent_type.as_deref() == Some(ANTIGRAVITY));
        let output = t.and_then(|t| t.last_output_at).max(observed);
        turn(row, antigravity, output, now)
    };
    let workers = workers_of(p, o).into_iter().map(|w| {
        helper(
            w.terminal_handle.as_deref(),
            w.incarnation.as_deref(),
            w.observed_at,
            false,
        )
    });
    let experts = consults.open_turns().filter(|t| t.item == item).map(|t| {
        helper(
            Some(t.terminal.as_str()),
            t.incarnation,
            None,
            t.agent.agent.as_str() == ANTIGRAVITY,
        )
    });
    // A cut worker list may hide a helper at work.
    let mut works = p.snap.workers.partial.is_some_and(|x| x.cut());
    let mut last = Millis(i64::MIN);
    let mut until: Option<Millis> = None;
    for (t, end) in std::iter::once(coordinator).chain(workers).chain(experts) {
        match t {
            Turn::Stopped(at) => last = last.max(at),
            Turn::Works | Turn::Prompt => works = true,
        }
        until = until.into_iter().chain(end).min();
    }
    let a = Agents {
        stopped: (!works).then_some(last),
        coordinator: Some(coordinator.0),
    };
    Some((a, until))
}

/// One checked item.
#[derive(Debug, Default)]
struct Tracked {
    timers: Timers,
    standing: Standing,
    /// The agents of the last check; None while Orca could not be read.
    agents: Option<Agents>,
    /// When they stop without an Orca change, as of the last check.
    until: Option<Millis>,
    /// The first check with a readable Orca is over (R3.7).
    seen: bool,
    next: Option<Millis>,
}

/// The checked items and the ones to check.
#[derive(Debug, Default)]
pub struct Quiet {
    /// Wakes the bell lane, which runs the checks. Only [`Quiet::mark`] makes an item due before
    /// the time the lane sleeps to: every other next check is set by a check that was due itself,
    /// and the lane reads [`Quiet::due`] again after it.
    wake: Arc<Notify>,
    items: HashMap<ItemId, Tracked>,
    /// Items that changed since their last check, and when.
    dirty: Vec<(ItemId, Millis)>,
}

impl Quiet {
    /// The handle the bell lane listens to.
    pub fn wakes(&mut self, lane: Arc<Notify>) {
        self.wake = lane;
    }

    /// `id` changed: check it at the next chance, by the bell lane if nothing does before.
    pub fn mark(&mut self, id: ItemId, now: Millis) {
        if !self.dirty.iter().any(|d| d.0 == id) {
            self.dirty.push((id, now));
        }
        self.wake.notify_one();
    }

    pub fn tracks(&self, id: ItemId) -> bool {
        self.items.contains_key(&id)
    }

    /// Whether the last check of `id` saw exactly these agents, none of which stops earlier now.
    pub fn saw(&self, id: ItemId, seen: Option<(Agents, Option<Millis>)>) -> bool {
        let (agents, until) = seen.map_or((None, None), |(a, u)| (Some(a), u));
        self.items.get(&id).is_some_and(|t| {
            t.agents == agents && until.is_none_or(|u| t.until.is_some_and(|x| x <= u))
        })
    }

    /// When the next check is due. None: nothing to check, the lane sleeps.
    pub fn due(&self) -> Option<Millis> {
        let next = self.items.values().filter_map(|t| t.next);
        next.chain(self.dirty.iter().map(|d| d.1)).min()
    }

    /// The next item to check at `now`. Its check sets the next time, forgets it or marks it away.
    pub fn take_due(&mut self, now: Millis) -> Option<ItemId> {
        if let Some((id, _)) = self.dirty.pop() {
            return Some(id);
        }
        let due = |t: &Tracked| t.next.is_some_and(|n| n <= now);
        self.items.iter().find(|(_, t)| due(t)).map(|(id, _)| *id)
    }

    /// `id` left the active statuses or the index: its timers go.
    pub fn forget(&mut self, id: ItemId) {
        self.items.remove(&id);
    }

    /// `id` belongs to another computer: nothing runs and nothing shows (R12.2).
    pub fn away(&mut self, id: ItemId, agents: Option<Agents>, until: Option<Millis>) {
        let t = Tracked {
            agents,
            until,
            ..Tracked::default()
        };
        self.items.insert(id, t);
    }

    /// `id` can not be read now: checked again after one tick.
    pub fn retry(&mut self, id: ItemId, now: Millis) {
        self.items.entry(id).or_default().next = Some(tick(now));
    }

    /// The timers of `id`, and whether a check with a readable Orca has been.
    pub fn timers(&self, id: ItemId) -> (Timers, bool) {
        let t = self.items.get(&id);
        t.map_or_else(Default::default, |t| (t.timers.clone(), t.seen))
    }

    /// Keeps the result of a check; returns whether what the pages show changed.
    pub fn put(
        &mut self,
        id: ItemId,
        j: Judged,
        agents: Option<Agents>,
        until: Option<Millis>,
        now: Millis,
    ) -> bool {
        // A line that is refused is tried again after one tick.
        // Orca unreadable: its first read of a section that is still empty is no Orca change.
        let again = (j.line.is_some() || agents.is_none()).then(|| tick(now));
        let next = j.next.into_iter().chain(until).chain(again).min();
        let t = self.items.entry(id).or_default();
        let shown =
            |s: &[Step]| -> Vec<_> { s.iter().map(|s| (s.reason, s.timer.since)).collect() };
        let changed = t.standing != j.standing || shown(&t.timers.steps) != shown(&j.timers.steps);
        *t = Tracked {
            timers: j.timers,
            standing: j.standing,
            agents,
            until,
            seen: t.seen || agents.is_some(),
            next: next.map(|n| n.max(Millis(now.0.saturating_add(1)))),
        };
        changed
    }

    pub fn standing(&self, id: ItemId) -> Option<&Standing> {
        self.items.get(&id).map(|t| &t.standing)
    }

    /// The open foreman steps of `id` at its last check.
    pub fn steps(&self, id: ItemId) -> &[Step] {
        self.items.get(&id).map_or(&[], |t| &t.timers.steps)
    }
}

fn tick(now: Millis) -> Millis {
    Millis(now.0.saturating_add(TICK))
}
