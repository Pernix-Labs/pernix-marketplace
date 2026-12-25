//! Consultations in pernixd (experts D1, D6a 3-5a, D6a 7, D11, D16 4): every line through
//! `pernix_rules::consult::check`, the item's sessions as views, and the watch over this
//! machine's expert terminals that saves turn ends, raises `ExpertWaiting` and closes terminals.

use std::borrow::Cow;
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use pernix_model::wire::{
    ActorView, ConsultFileView, ConsultLive, ConsultSessionView, ConsultTurnView,
};
use pernix_model::{
    Actor, AgentRole, ConsultId, ConsultLine, FailReason, Handle, IdemKey, ItemId, MachineName,
    Millis, TurnOutcome,
};
use pernix_orca::Snapshot;
use pernix_rules::consult::{AgentRow, Live, RowState, live, turn_end};

/// The latest turn of one session whose expert terminal runs on this machine.
#[derive(Clone, Debug)]
struct Term {
    item: ItemId,
    id: ConsultId,
    turn: u32,
    terminal: Handle,
    /// The asker's terminal (D16 4); None for a human asker.
    asker: Option<Handle>,
    sent_at: Option<Millis>,
    /// None while the turn is open.
    ended: Option<TurnOutcome>,
    /// Since when the open turn's row waits for a person (D6a 5a).
    waiting_since: Option<Millis>,
}

/// What the watch asks the core to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    /// Record this `ended` line as the system.
    End(ItemId, Box<ConsultLine>),
    /// `terminal.close` this expert terminal (recorded by a `started` line of this machine).
    Close(ItemId, Handle),
    /// The item's `ExpertWaiting` observation changed with this session's row.
    Reflag(ItemId, ConsultId),
}

/// Memory only: rebuilt from the lines on every derive of an item.
pub struct Consults {
    terms: Vec<Term>,
    /// `read_at` of the last terminals section a decision used (D6a 4: a new good read only).
    list_at: Option<u64>,
    /// Last Orca snapshot seen: rows behind `live`, terminals behind `terminal`.
    snap: Arc<Snapshot>,
    /// Read by the Orca thread: an open turn on this machine keeps T1 at 10 s (D6a 3).
    open: Arc<AtomicBool>,
    /// Expert terminals this pernixd closed, once each.
    closed: HashSet<Handle>,
    /// Recent `Idempotency-Key`s of posted lines and what they recorded, newest last.
    keys: VecDeque<(ItemId, IdemKey, ConsultLine)>,
}

/// Posted keys remembered: a CLI retry comes within seconds.
const KEYS: usize = 256;

impl Default for Consults {
    fn default() -> Consults {
        Consults {
            terms: Vec::new(),
            list_at: None,
            snap: Arc::new(Snapshot::empty()),
            open: Arc::new(AtomicBool::new(false)),
            closed: HashSet::new(),
            keys: VecDeque::new(),
        }
    }
}

/// The row of `terminal` in `snap`, as the rules read it.
fn row<'s>(snap: &'s Snapshot, terminal: &str) -> Option<AgentRow<'s>> {
    let a = snap
        .agents
        .rows
        .iter()
        .find(|a| a.address.as_deref() == Some(terminal))?;
    Some(AgentRow {
        address: a.address.as_deref().unwrap_or(""),
        state: match &*a.state {
            "working" => RowState::Working,
            "done" => RowState::Done,
            "waiting" => RowState::Waiting,
            "blocked" => RowState::Blocked,
            _ => RowState::Other,
        },
        state_started_at: Millis(a.state_started_at.unwrap_or(0)),
        last_assistant_message: a.last_assistant_message.as_deref().unwrap_or(""),
        program_kind: a.program_kind.as_deref(),
        program_message: a.program_message.as_deref(),
    })
}

fn listed(snap: &Snapshot, handle: &str) -> bool {
    snap.terminals.rows.iter().any(|t| &*t.handle == handle)
}

/// The `ended` line `row` gives a turn sent at `sent_at`, if it ended it (D6a 1).
fn answered(id: ConsultId, turn: u32, row: &AgentRow<'_>, sent_at: Millis) -> Option<ConsultLine> {
    let end = turn_end(row, row.address, sent_at)?;
    Some(ConsultLine::Ended {
        id,
        turn,
        at: row.state_started_at,
        outcome: TurnOutcome::Answered {
            a: end.a.into(),
            cut: end.cut,
        },
        ms: u64::try_from(row.state_started_at.0.saturating_sub(sent_at.0)).unwrap_or(0),
        changed_while_working: None,
        whole_wait: false,
    })
}

fn failed(id: ConsultId, turn: u32, reason: FailReason, at: Millis) -> ConsultLine {
    ConsultLine::Ended {
        id,
        turn,
        at,
        outcome: TurnOutcome::Failed { reason },
        ms: 0,
        changed_while_working: None,
        whole_wait: false,
    }
}

impl Consults {
    /// The line a post with `key` recorded on `item`.
    pub fn recorded(&self, item: ItemId, key: &IdemKey) -> Option<ConsultLine> {
        self.keys
            .iter()
            .find(|(i, k, _)| *i == item && k == key)
            .map(|(.., l)| l.clone())
    }

    pub fn remember(&mut self, item: ItemId, key: IdemKey, line: ConsultLine) {
        if self.keys.len() == KEYS {
            self.keys.pop_front();
        }
        self.keys.push_back((item, key, line));
    }

    /// Shared with the Orca thread (`orca::Shared::experts`).
    pub fn open_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.open)
    }

    /// Replaces `item`'s sessions from its `lines`; only those started on `machine` are watched.
    pub fn note(&mut self, item: ItemId, machine: Option<MachineName>, lines: &[ConsultLine]) {
        let old: Vec<Term> = self
            .terms
            .iter()
            .filter(|t| t.item == item)
            .cloned()
            .collect();
        self.terms.retain(|t| t.item != item);
        for l in lines {
            let ConsultLine::Started {
                id,
                turn,
                by,
                machine: m,
                terminal,
                ..
            } = l
            else {
                continue;
            };
            if Some(*m) != machine {
                continue;
            }
            let (id, turn) = (*id, *turn);
            let sent_at = lines.iter().find_map(|l| match l {
                ConsultLine::Sent {
                    id: i,
                    turn: t,
                    sent_at,
                    ..
                } if (*i, *t) == (id, turn) => Some(*sent_at),
                _ => None,
            });
            let ended = lines.iter().find_map(|l| match l {
                ConsultLine::Ended {
                    id: i,
                    turn: t,
                    outcome,
                    ..
                } if (*i, *t) == (id, turn) => Some(outcome.clone()),
                _ => None,
            });
            let waiting_since = old
                .iter()
                .find(|t| (t.id, t.turn) == (id, turn) && ended.is_none())
                .and_then(|t| t.waiting_since);
            let term = Term {
                item,
                id,
                turn,
                terminal: *terminal,
                asker: match by {
                    Actor::Agent(a) => Some(a.handle),
                    Actor::Human | Actor::System => None,
                },
                sent_at,
                ended,
                waiting_since,
            };
            // The latest turn of a session stands for it.
            match self.terms.iter_mut().find(|t| t.item == item && t.id == id) {
                Some(t) if t.turn < turn => *t = term,
                Some(_) => {}
                None => self.terms.push(term),
            }
        }
        self.set_open();
    }

    fn set_open(&self) {
        let open = self.terms.iter().any(|t| t.ended.is_none());
        self.open.store(open, Ordering::Release);
    }

    /// The oldest waiting open turn of `item` (D6a 5a).
    pub fn waiting(&self, item: ItemId) -> Option<(ConsultId, Millis)> {
        self.terms
            .iter()
            .filter(|t| t.item == item && t.ended.is_none())
            .filter_map(|t| Some((t.id, t.waiting_since?)))
            .min_by_key(|&(_, at)| at)
    }

    /// One Orca publish (D6a 3-5a, D16 4). A missing handle counts only in a new terminals
    /// read with no `partial`; a failed or unreachable read changes no section, so it decides
    /// nothing.
    pub fn observe(&mut self, snap: &Arc<Snapshot>, now: Millis) -> Vec<Act> {
        self.snap = Arc::clone(snap);
        let list = &snap.terminals;
        let ok = list.read_at.is_some() && list.partial.is_none();
        let good = ok && list.read_at != self.list_at;
        if good {
            self.list_at = list.read_at;
        }
        let mut acts = Vec::new();
        for t in &mut self.terms {
            let r = row(snap, t.terminal.as_str());
            if t.ended.is_none() {
                let end = r
                    .as_ref()
                    .zip(t.sent_at)
                    .and_then(|(r, at)| answered(t.id, t.turn, r, at));
                if let Some(end) = end {
                    acts.push(Act::End(t.item, Box::new(end)));
                } else if good && !listed(snap, t.terminal.as_str()) {
                    acts.push(Act::End(
                        t.item,
                        Box::new(failed(t.id, t.turn, FailReason::Closed, now)),
                    ));
                }
                if let Some(r) = &r {
                    let was = t.waiting_since;
                    t.waiting_since = match live(r) {
                        Live::Waiting(..) => Some(was.unwrap_or(now)),
                        Live::Answering => None,
                    };
                    if was.is_some() != t.waiting_since.is_some() {
                        acts.push(Act::Reflag(t.item, t.id));
                    }
                }
                continue;
            }
            let stopped = matches!(
                t.ended,
                Some(TurnOutcome::Failed {
                    reason: FailReason::Stopped
                })
            );
            // Any good read will do: a failed close is retried while the asker stays gone.
            let asker_gone = ok && t.asker.is_some_and(|h| !listed(snap, h.as_str()));
            if (stopped || asker_gone)
                && listed(snap, t.terminal.as_str())
                && !self.closed.contains(&t.terminal)
            {
                acts.push(Act::Close(t.item, t.terminal));
            }
        }
        acts
    }

    /// Whether `handle` may be closed: a `started` line of `lines` started on `machine`
    /// records it (D16 "pernixd's second Orca write").
    pub fn may_close(
        &self,
        handle: &Handle,
        machine: Option<MachineName>,
        lines: &[ConsultLine],
    ) -> bool {
        lines.iter().any(|l| {
            matches!(l, ConsultLine::Started { machine: m, terminal, .. }
                if Some(*m) == machine && terminal == handle)
        })
    }

    /// `terminal.close` of `handle` succeeded: no watch asks for it again. A failed close
    /// stays unrecorded, so the next publish retries it.
    pub fn closed(&mut self, handle: Handle) {
        self.closed.insert(handle);
    }

    /// The `ended` line the row of `fresh` (else the last row seen) gives this turn, if it
    /// already ended it (stop).
    pub fn ended_by_row(
        &self,
        lines: &[ConsultLine],
        id: ConsultId,
        turn: u32,
        fresh: Option<&Snapshot>,
    ) -> Option<ConsultLine> {
        let terminal = lines.iter().find_map(|l| match l {
            ConsultLine::Started {
                id: i,
                turn: t,
                terminal,
                ..
            } if (*i, *t) == (id, turn) => Some(*terminal),
            _ => None,
        })?;
        let sent_at = lines.iter().find_map(|l| match l {
            ConsultLine::Sent {
                id: i,
                turn: t,
                sent_at,
                ..
            } if (*i, *t) == (id, turn) => Some(*sent_at),
            _ => None,
        })?;
        answered(
            id,
            turn,
            &row(fresh.unwrap_or(&self.snap), terminal.as_str())?,
            sent_at,
        )
    }

    /// The item's sessions, oldest first (`GET /api/items/{id}/consultations`). `live` and
    /// `terminal` come from the last Orca read, never from the lines. `coordinator`: the
    /// assignee's handle, the only asker whose role the board knows.
    pub fn sessions<'a>(
        &'a self,
        lines: &'a [ConsultLine],
        machine: Option<MachineName>,
        coordinator: Option<&Handle>,
    ) -> Vec<ConsultSessionView<'a>> {
        let mut out: Vec<ConsultSessionView<'a>> = Vec::new();
        for l in lines {
            match l {
                ConsultLine::Started {
                    id,
                    turn,
                    at,
                    by,
                    name,
                    machine: m,
                    terminal,
                    q,
                    agent,
                    files,
                    rev,
                    ..
                } => {
                    let t = ConsultTurnView {
                        turn: *turn,
                        at: *at,
                        q: Cow::Borrowed(q),
                        ended_at: None,
                        answer: None,
                        cut: false,
                        failed: None,
                        changed_while_working: None,
                        files: (!files.is_empty()).then(|| {
                            files
                                .iter()
                                .map(|f| ConsultFileView {
                                    name: Cow::Borrowed(&f.name),
                                    bytes: f.bytes,
                                })
                                .collect()
                        }),
                        stopped_by: None,
                        sent_at: None,
                        sent_git: None,
                        rev: *rev,
                        agent: Some(*agent),
                    };
                    let ours = Some(*m) == machine;
                    let open = ours && listed(&self.snap, terminal.as_str());
                    let live = self.live_of(terminal.as_str(), ours);
                    match out.iter_mut().find(|s| s.id == *id) {
                        Some(s) => {
                            s.turns.push(t);
                            s.terminal = open.then_some(terminal.as_str());
                            s.live = Some(live);
                        }
                        None => out.push(ConsultSessionView {
                            id: *id,
                            expert: Cow::Borrowed(name),
                            machine: m.as_str(),
                            asker: actor_view(by),
                            expert_model: agent.model.as_ref().map(|m| Cow::Borrowed(m.as_str())),
                            asker_role:
                                matches!(by, Actor::Agent(a) if Some(&a.handle) == coordinator)
                                    .then_some(AgentRole::Coordinator),
                            turns: vec![t],
                            live: Some(live),
                            terminal: open.then_some(terminal.as_str()),
                        }),
                    }
                }
                ConsultLine::Stop { id, turn, by, .. } => {
                    if let Some(s) = out.iter_mut().find(|s| s.id == *id) {
                        s.live = Some(ConsultLive::Stopping);
                        if let Some(t) = s.turns.iter_mut().find(|t| t.turn == *turn) {
                            t.stopped_by.get_or_insert_with(|| actor_view(by));
                        }
                    }
                }
                ConsultLine::Ended {
                    id,
                    turn,
                    at,
                    outcome,
                    changed_while_working,
                    ..
                } => {
                    let Some(s) = out.iter_mut().find(|s| s.id == *id) else {
                        continue;
                    };
                    let Some(t) = s.turns.iter_mut().find(|t| t.turn == *turn) else {
                        continue;
                    };
                    if t.ended_at.is_some() {
                        continue; // first `ended` wins
                    }
                    t.ended_at = Some(*at);
                    match outcome {
                        TurnOutcome::Answered { a, cut } => {
                            t.answer = Some(Cow::Borrowed(a));
                            t.cut = *cut;
                        }
                        TurnOutcome::Failed { reason } => t.failed = Some(*reason),
                    }
                    t.changed_while_working = changed_while_working
                        .as_ref()
                        .map(|v| v.iter().map(|p| Cow::Borrowed(&**p)).collect());
                    if s.turns.last().is_some_and(|t| t.turn == *turn) {
                        s.live = None;
                    }
                }
                ConsultLine::Sent {
                    id,
                    turn,
                    sent_at,
                    git,
                } => {
                    let t = out
                        .iter_mut()
                        .find(|s| s.id == *id)
                        .and_then(|s| s.turns.iter_mut().find(|t| t.turn == *turn));
                    if let Some(t) = t {
                        t.sent_at = Some(*sent_at);
                        t.sent_git = git.as_ref().map(Cow::Borrowed);
                    }
                }
            }
        }
        out
    }

    /// `waiting` from the last row of an expert terminal of this machine, else `answering`.
    fn live_of(&self, terminal: &str, ours: bool) -> ConsultLive {
        match ours
            .then(|| row(&self.snap, terminal))
            .flatten()
            .map(|r| live(&r))
        {
            Some(Live::Waiting(..)) => ConsultLive::Waiting,
            _ => ConsultLive::Answering,
        }
    }
}

fn actor_view(a: &Actor) -> ActorView<'_> {
    match a {
        Actor::Human => ActorView::Human,
        Actor::System => ActorView::System,
        Actor::Agent(a) => ActorView::Agent {
            handle: a.handle.as_str(),
            agent: a.agent.as_str(),
            model: a.model.as_ref().map(|m| m.as_str()),
            foreman: a.foreman,
        },
    }
}
