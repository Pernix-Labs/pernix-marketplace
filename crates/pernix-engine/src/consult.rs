//! Consultations in pernixd (experts D1, D6a 3-5a, D6a 7, D11, D16 4): every line through
//! `pernix_rules::consult::check`, the item's sessions as views, and the watch over this
//! machine's expert terminals that saves turn ends, raises `ExpertWaiting` and closes terminals.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use pernix_model::wire::{ConsultFileView, ConsultLive, ConsultSessionView, ConsultTurnView};
use pernix_model::{
    Actor, AgentRole, ConsultId, ConsultLine, ConsultPost, FailReason, Handle, IdemKey, Item,
    ItemId, MachineName, Millis, TurnOutcome,
};
use pernix_orca::Snapshot;
use pernix_rules::consult::{AgentRow, Live, RowState, live, turn_end};

use crate::project::actor_view;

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
    /// Recent `Idempotency-Key`s of posted lines, the body and what it recorded, newest last.
    keys: VecDeque<(ItemId, IdemKey, ConsultPost, ConsultLine)>,
    /// Lines of each noted item: a merge that changes the count announces its sessions.
    counts: HashMap<ItemId, usize>,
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
            counts: HashMap::new(),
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
        state: RowState::parse(&a.state),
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
    /// The line a post with `key` recorded on `item`; `Err` when that post had another body.
    pub fn recorded(
        &self,
        item: ItemId,
        key: &IdemKey,
        post: &ConsultPost,
    ) -> Option<Result<ConsultLine, ()>> {
        self.keys
            .iter()
            .find(|(i, k, ..)| *i == item && k == key)
            .map(|(_, _, p, l)| if p == post { Ok(l.clone()) } else { Err(()) })
    }

    pub fn remember(&mut self, item: ItemId, key: IdemKey, post: ConsultPost, line: ConsultLine) {
        if self.keys.len() == KEYS {
            self.keys.pop_front();
        }
        self.keys.push_back((item, key, post, line));
    }

    /// Whether `h` is an expert terminal this machine watches, on any item (experts D9).
    pub fn is_expert_terminal(&self, h: &Handle) -> bool {
        self.terms.iter().any(|t| t.terminal == *h)
    }

    /// Shared with the Orca thread (`orca::Shared::experts`).
    pub fn open_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.open)
    }

    /// Replaces `item`'s sessions from its `lines`; only those started on `machine` are watched,
    /// and none of a sealed item (its lines are refused). True when the item's line count
    /// changed since the last note.
    pub fn note(
        &mut self,
        item: &Item,
        machine: Option<MachineName>,
        lines: &[ConsultLine],
    ) -> bool {
        use pernix_rules::consult as rules;
        let lines = if item.status.is_terminal() {
            &[][..]
        } else {
            lines
        };
        let changed = self.counts.insert(item.id, lines.len()) != Some(lines.len());
        let old: Vec<Term> = self
            .terms
            .iter()
            .filter(|t| t.item == item.id)
            .cloned()
            .collect();
        self.terms.retain(|t| t.item != item.id);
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
            let sent_at = match rules::sent(lines, id, turn) {
                Some(ConsultLine::Sent { sent_at, .. }) => Some(*sent_at),
                _ => None,
            };
            let ended = match rules::ended(lines, id, turn) {
                Some(ConsultLine::Ended { outcome, .. }) => Some(outcome.clone()),
                _ => None,
            };
            let waiting_since = old
                .iter()
                .find(|t| (t.id, t.turn) == (id, turn) && ended.is_none())
                .and_then(|t| t.waiting_since);
            let term = Term {
                item: item.id,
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
            // The latest turn of a session stands for it; the first `started` of a turn wins.
            match self
                .terms
                .iter_mut()
                .find(|t| t.item == item.id && t.id == id)
            {
                Some(t) if t.turn < turn => *t = term,
                Some(_) => {}
                None => self.terms.push(term),
            }
        }
        self.set_open();
        changed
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
        use pernix_rules::consult as rules;
        let Some(ConsultLine::Started { terminal, .. }) = rules::started(lines, id, turn) else {
            return None;
        };
        let Some(ConsultLine::Sent { sent_at, .. }) = rules::sent(lines, id, turn) else {
            return None;
        };
        let sent_at = *sent_at;
        answered(
            id,
            turn,
            &row(fresh.unwrap_or(&self.snap), terminal.as_str())?,
            sent_at,
        )
    }

    /// The item's sessions, oldest first (`GET /api/items/{id}/consultations`), only `only`
    /// when given. `live` and `terminal` come from the last Orca read, never from the lines.
    /// `coordinator`: the assignee's handle, the only asker whose role the board knows. `cli`:
    /// the CLI listener, which alone gets each turn's `sentAt` and `sentGit`.
    pub fn sessions<'a>(
        &'a self,
        lines: &'a [ConsultLine],
        machine: Option<MachineName>,
        coordinator: Option<&Handle>,
        only: Option<ConsultId>,
        cli: bool,
    ) -> Vec<ConsultSessionView<'a>> {
        let mut out: Vec<ConsultSessionView<'a>> = Vec::new();
        // Per session: the last turn's terminal and whether it runs on this machine.
        let mut last: Vec<(u32, &'a str, bool)> = Vec::new();
        for l in lines.iter().filter(|l| only.is_none_or(|c| c == l.id())) {
            let ix = out.iter().position(|s| s.id == l.id());
            let turn_of = |out: &mut Vec<ConsultSessionView<'a>>, turn: u32| {
                ix.and_then(|i| out[i].turns.iter_mut().position(|t| t.turn == turn))
            };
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
                    ..
                } => {
                    // Two computers may both write a turn between syncs: the first one wins.
                    if turn_of(&mut out, *turn).is_some() {
                        continue;
                    }
                    let t = ConsultTurnView {
                        turn: *turn,
                        at: *at,
                        asker: actor_view(by),
                        asker_role: matches!(by, Actor::Agent(a) if Some(&a.handle) == coordinator)
                            .then_some(AgentRole::Coordinator),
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
                    };
                    let ours = Some(*m) == machine;
                    match ix {
                        Some(i) => {
                            out[i].turns.push(t);
                            if *turn > last[i].0 {
                                last[i] = (*turn, terminal.as_str(), ours);
                                out[i].machine = m.as_str();
                            }
                        }
                        None => {
                            out.push(ConsultSessionView {
                                id: *id,
                                expert_name: Cow::Borrowed(name),
                                machine: m.as_str(),
                                expert_model: agent
                                    .model
                                    .as_ref()
                                    .map(|m| Cow::Borrowed(m.as_str())),
                                turns: vec![t],
                                live: None,
                                terminal: None,
                            });
                            last.push((*turn, terminal.as_str(), ours));
                        }
                    }
                }
                ConsultLine::Stop { turn, by, .. } => {
                    if let (Some(i), Some(k)) = (ix, turn_of(&mut out, *turn)) {
                        out[i].turns[k]
                            .stopped_by
                            .get_or_insert_with(|| actor_view(by));
                    }
                }
                ConsultLine::Ended {
                    turn,
                    at,
                    outcome,
                    changed_while_working,
                    ..
                } => {
                    let (Some(i), Some(k)) = (ix, turn_of(&mut out, *turn)) else {
                        continue;
                    };
                    let t = &mut out[i].turns[k];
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
                }
                ConsultLine::Sent {
                    turn, sent_at, git, ..
                } => {
                    if let (true, Some(i), Some(k)) = (cli, ix, turn_of(&mut out, *turn)) {
                        let t = &mut out[i].turns[k];
                        t.sent_at.get_or_insert(*sent_at);
                        if t.sent_git.is_none() {
                            t.sent_git = git.as_ref().map(Cow::Borrowed);
                        }
                    }
                }
            }
        }
        // `live` from the last turn once every line is in: line order across computers is not
        // time order, so a late `stop` of an ended turn changes nothing.
        for (s, &(_, terminal, ours)) in out.iter_mut().zip(&last) {
            s.turns.sort_by_key(|t| t.turn);
            let Some(t) = s.turns.last().filter(|t| t.ended_at.is_none()) else {
                continue;
            };
            s.live = Some(if t.stopped_by.is_some() {
                ConsultLive::Stopping
            } else {
                self.live_of(terminal, ours)
            });
            s.terminal = (ours && listed(&self.snap, terminal)).then_some(terminal);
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

/// `terminal.close` of expert terminals on their own thread, off the core lock: no Orca socket
/// call runs under it (watch-doorbell). A close in flight is not sent twice; a failed one is
/// sent again on a later publish.
pub struct Closer {
    tx: mpsc::Sender<Handle>,
    done: mpsc::Receiver<(Handle, bool)>,
    pending: HashSet<Handle>,
}

impl Closer {
    pub fn new(cfg: &pernix_orca::Config) -> Closer {
        let (tx, rx) = mpsc::channel::<Handle>();
        let (dtx, done) = mpsc::channel();
        let mut w = pernix_orca::Focus::new(cfg);
        let spawned = std::thread::Builder::new()
            .name("pernix-close".into())
            .spawn(move || {
                for h in rx {
                    let r = w.close(h.as_str());
                    if let Err(e) = &r {
                        eprintln!("pernixd: closing expert terminal {h} failed: {e:?}");
                    }
                    if dtx.send((h, r.is_ok())).is_err() {
                        return;
                    }
                }
            });
        if let Err(e) = spawned {
            eprintln!("pernixd: no thread for expert terminal closes: {e}");
        }
        Closer {
            tx,
            done,
            pending: HashSet::new(),
        }
    }

    /// Queues the close of `h` unless one is in flight.
    pub fn close(&mut self, h: Handle) {
        if self.pending.insert(h) && self.tx.send(h).is_err() {
            self.pending.remove(&h);
        }
    }

    /// Closes that finished since the last call: the handles that closed.
    pub fn finished(&mut self) -> Vec<Handle> {
        let mut ok = Vec::new();
        while let Ok((h, closed)) = self.done.try_recv() {
            self.pending.remove(&h);
            if closed {
                ok.push(h);
            }
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    //! `sessions` over lines in union order (review DATA-7, DATA-8, CTR-9) and its filter.

    use pernix_model::text::{parse_handle, parse_machine_name};
    use pernix_model::{ExpertRef, ProjectEventId, RoleAgent};

    use super::*;

    const CS: [u8; 5] = [7; 5];

    fn started(turn: u32, machine: &str, terminal: &str) -> ConsultLine {
        ConsultLine::Started {
            id: ConsultId::from_raw(CS),
            turn,
            at: Millis(i64::from(turn)),
            by: Actor::Human,
            expert: ExpertRef::Project(ProjectEventId::from_raw([1; 5])),
            rev: None,
            name: "DBA".into(),
            agent: RoleAgent::builtin(),
            machine: parse_machine_name(machine).unwrap(),
            terminal: parse_handle(terminal).unwrap(),
            q: format!("q{turn}").into(),
            files: Vec::new(),
        }
    }

    fn answered(turn: u32, a: &str) -> ConsultLine {
        ConsultLine::Ended {
            id: ConsultId::from_raw(CS),
            turn,
            at: Millis(10),
            outcome: TurnOutcome::Answered {
                a: a.into(),
                cut: false,
            },
            ms: 1,
            changed_while_working: None,
            whole_wait: false,
        }
    }

    fn stop(turn: u32) -> ConsultLine {
        ConsultLine::Stop {
            id: ConsultId::from_raw(CS),
            turn,
            at: Millis(11),
            by: Actor::Human,
        }
    }

    fn view(lines: &[ConsultLine]) -> serde_json::Value {
        let c = Consults::default();
        serde_json::to_value(c.sessions(lines, None, None, None, false)).unwrap()
    }

    /// DATA-7: one computer recorded the answer, the other a stop; the union puts the stop
    /// last: the chat is answered, not stopping.
    #[test]
    fn late_stop_of_an_ended_turn_leaves_it_ended() {
        let v = view(&[started(1, "a", "term_e1"), answered(1, "Yes."), stop(1)]);
        assert!(v[0]["live"].is_null(), "{v}");
        assert_eq!(v[0]["turns"][0]["answer"], "Yes.");
    }

    /// DATA-8: two computers wrote turn 2 between syncs: one turn 2, the first, and its end.
    #[test]
    fn first_started_of_a_turn_wins() {
        let v = view(&[
            started(1, "a", "term_e1"),
            answered(1, "one"),
            started(2, "a", "term_e1"),
            started(2, "b", "term_e2"),
            answered(2, "two"),
        ]);
        let turns = v[0]["turns"].as_array().unwrap();
        assert_eq!(turns.len(), 2, "{v}");
        assert_eq!(turns[1]["answer"], "two");
        assert!(v[0]["live"].is_null(), "{v}");
        assert_eq!(v[0]["machine"], "a");
    }

    /// CTR-9: a follow-up from another computer moves the session's machine with it.
    #[test]
    fn machine_follows_the_last_turn() {
        let v = view(&[
            started(1, "a", "term_e1"),
            answered(1, "one"),
            started(2, "b", "term_e2"),
        ]);
        assert_eq!(v[0]["machine"], "b", "{v}");
        assert_eq!(v[0]["live"], "answering");
    }

    /// DATA-9: the filter keeps one session.
    #[test]
    fn filter_keeps_one_session() {
        let mut other = started(1, "a", "term_e3");
        if let ConsultLine::Started { id, .. } = &mut other {
            *id = ConsultId::from_raw([8; 5]);
        }
        let lines = [started(1, "a", "term_e1"), other];
        let c = Consults::default();
        let only = Some(ConsultId::from_raw([8; 5]));
        let v = c.sessions(&lines, None, None, only, false);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, ConsultId::from_raw([8; 5]));
    }
}
