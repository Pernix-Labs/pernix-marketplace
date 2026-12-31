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
    ItemId, MachineName, Millis, RoleAgent, RuleError, TurnOutcome,
};
use pernix_orca::Snapshot;
use pernix_rules::consult::{AgentRow, Live, RowState, live, turn_end};
use pernix_rules::expert::from_elsewhere;
use pernix_rules::project::Fold;

use crate::core::{CoreError, open_repo_mut, save_error};
use crate::project::{actor_view, global_fold};
use crate::verify::TermIndex;

/// The latest turn of one session whose expert terminal runs on this machine.
#[derive(Clone, Debug)]
struct Term {
    item: ItemId,
    id: ConsultId,
    turn: u32,
    terminal: Handle,
    /// Expert name and agent of the `started` line (wait-permission D7, D12).
    name: Box<str>,
    agent: RoleAgent,
    /// The asker's terminal (D16 4); None for a human asker.
    asker: Option<Handle>,
    sent_at: Option<Millis>,
    /// None while the turn is open.
    ended: Option<TurnOutcome>,
    /// Since when the open turn's row waits for a person (D6a 5a).
    waiting_since: Option<Millis>,
    /// `incarnationId` of the terminal when last listed: it stays when an Orca restart gives the
    /// terminal a new handle. Memory only.
    incarnation: Option<Box<str>>,
    /// The item is sealed: never an open turn, its terminal is closed (review R2-1).
    sealed: bool,
}

/// One open consultation turn (`Consults::open_turns`).
pub struct OpenTurn<'a> {
    pub item: ItemId,
    pub id: ConsultId,
    pub terminal: Handle,
    pub name: &'a str,
    pub agent: &'a RoleAgent,
    pub waiting_since: Option<Millis>,
    pub incarnation: Option<&'a str>,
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
    /// A good terminal list: sweep the leftover agent files of `expert ask` (expert-agents D3).
    Sweep,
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

/// The `ended` line `row` gives a turn sent at `sent_at`, if it ended it (D6a 1): its answer, or
/// `failed: no-answer` when the text is blank (expert-agents D8).
fn answered(id: ConsultId, turn: u32, row: &AgentRow<'_>, sent_at: Millis) -> Option<ConsultLine> {
    let outcome = turn_end(row, row.address, sent_at)?.into();
    Some(ConsultLine::Ended {
        id,
        turn,
        at: row.state_started_at,
        outcome,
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

    /// Replaces `item`'s sessions from its `lines`; only those started on `machine` are watched.
    /// A sealed item's terminals stay watched, never as open turns, and close (review R2-1).
    /// True when the item's line count changed since the last note.
    pub fn note(
        &mut self,
        item: &Item,
        machine: Option<MachineName>,
        lines: &[ConsultLine],
    ) -> bool {
        use pernix_rules::consult as rules;
        let sealed = item.status.is_terminal();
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
                name,
                agent,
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
            let incarnation = old
                .iter()
                .find(|t| t.terminal == *terminal)
                .and_then(|t| t.incarnation.clone());
            let term = Term {
                item: item.id,
                id,
                turn,
                terminal: *terminal,
                name: name.clone(),
                agent: *agent,
                asker: match by {
                    Actor::Agent(a) => Some(a.handle),
                    Actor::Human | Actor::System => None,
                },
                sent_at,
                ended,
                waiting_since,
                incarnation,
                sealed,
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
        let open = self.terms.iter().any(|t| t.ended.is_none() && !t.sealed);
        self.open.store(open, Ordering::Release);
    }

    /// Open turns on this machine, with since when each waits (wait-permission D5 3).
    pub fn open_turns(&self) -> impl Iterator<Item = OpenTurn<'_>> {
        self.terms
            .iter()
            .filter(|t| t.ended.is_none() && !t.sealed)
            .map(|t| OpenTurn {
                item: t.item,
                id: t.id,
                terminal: t.terminal,
                name: &t.name,
                agent: &t.agent,
                waiting_since: t.waiting_since,
                incarnation: t.incarnation.as_deref(),
            })
    }

    /// The oldest waiting open turn of `item` (D6a 5a).
    pub fn waiting(&self, item: ItemId) -> Option<(ConsultId, Millis)> {
        self.terms
            .iter()
            .filter(|t| t.item == item && t.ended.is_none() && !t.sealed)
            .filter_map(|t| Some((t.id, t.waiting_since?)))
            .min_by_key(|&(_, at)| at)
    }

    /// One Orca publish (D6a 3-5a, D16 4). A missing handle counts only in a new terminals
    /// read with no `partial`; a failed or unreachable read changes no section, so it decides
    /// nothing.
    pub fn observe(&mut self, snap: &Arc<Snapshot>, terms: &TermIndex, now: Millis) -> Vec<Act> {
        self.snap = Arc::clone(snap);
        let list = &snap.terminals;
        let ok = list.read_at.is_some() && list.partial.is_none();
        let good = ok && list.read_at != self.list_at;
        if good {
            self.list_at = list.read_at;
        }
        let mut acts = Vec::new();
        if good {
            acts.push(Act::Sweep);
        }
        for t in &mut self.terms {
            let found = terms.find(t.terminal.as_str(), t.incarnation.as_deref());
            let r = row(snap, found.map_or(t.terminal.as_str(), |l| &l.handle));
            if let Some(l) = found {
                t.incarnation.clone_from(&l.incarnation);
            }
            if t.ended.is_none() && !t.sealed {
                let end = r
                    .as_ref()
                    .zip(t.sent_at)
                    .and_then(|(r, at)| answered(t.id, t.turn, r, at));
                if let Some(end) = end {
                    acts.push(Act::End(t.item, Box::new(end)));
                } else if good && found.is_none() {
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
            if (stopped || t.sealed || asker_gone)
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

    /// `item` is being sealed: its watched turns are no longer open and their terminals close
    /// on each publish until closed (review R2-1).
    pub fn seal(&mut self, item: ItemId) {
        for t in self.terms.iter_mut().filter(|t| t.item == item) {
            t.sealed = true;
        }
        self.set_open();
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
    /// the CLI listener, which alone gets each turn's `sentAt` and `sentGit`. `global`: the global
    /// experts fold, for `from` of a chat from another computer (global experts D6, D12).
    #[allow(clippy::too_many_arguments)]
    pub fn sessions<'a>(
        &'a self,
        lines: &'a [ConsultLine],
        machine: Option<MachineName>,
        coordinator: Option<&Handle>,
        only: Option<ConsultId>,
        cli: bool,
        project: &Fold<'_>,
        global: &Fold<'_>,
    ) -> Vec<ConsultSessionView<'a>> {
        let mut out: Vec<ConsultSessionView<'a>> = Vec::new();
        // Per session: the last turn's terminal, whether it runs on this machine, and `from`.
        let mut last: Vec<(u32, &'a str, bool, Option<&'a str>)> = Vec::new();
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
                    let from =
                        from_elsewhere(l, project, global, machine.as_ref()).then_some(m.as_str());
                    match ix {
                        Some(i) => {
                            out[i].turns.push(t);
                            if *turn > last[i].0 {
                                last[i] = (*turn, terminal.as_str(), ours, from);
                                out[i].machine = m.as_str();
                            }
                        }
                        None => {
                            out.push(ConsultSessionView {
                                id: *id,
                                expert_name: Cow::Borrowed(name),
                                expert_agent: Cow::Borrowed(agent.agent.as_str()),
                                machine: m.as_str(),
                                expert_model: agent
                                    .model
                                    .as_ref()
                                    .map(|m| Cow::Borrowed(m.as_str())),
                                turns: vec![t],
                                live: None,
                                terminal: None,
                                from: None,
                            });
                            last.push((*turn, terminal.as_str(), ours, from));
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
                    // The first `ended` wins; a later one only adds the list it lacks (D3).
                    if t.changed_while_working.is_none() {
                        t.changed_while_working = changed_while_working
                            .as_ref()
                            .map(|v| v.iter().map(|p| Cow::Borrowed(&**p)).collect());
                    }
                    if t.ended_at.is_some() {
                        continue;
                    }
                    t.ended_at = Some(*at);
                    match outcome {
                        TurnOutcome::Answered { a, cut } => {
                            t.answer = Some(Cow::Borrowed(a));
                            t.cut = *cut;
                        }
                        TurnOutcome::Failed { reason } => t.failed = Some(*reason),
                    }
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
        for (s, &(_, terminal, ours, from)) in out.iter_mut().zip(&last) {
            s.turns.sort_by_key(|t| t.turn);
            s.terminal = (ours && listed(&self.snap, terminal)).then_some(terminal);
            s.from = from;
            let Some(t) = s.turns.last().filter(|t| t.ended_at.is_none()) else {
                continue;
            };
            s.live = Some(if t.stopped_by.is_some() {
                ConsultLive::Stopping
            } else {
                self.live_of(terminal, ours)
            });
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
            eprintln!("pernixd: no thread to close expert terminals: {e}");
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

/// Consultation use cases (experts D6, D6a, D11, D16).
impl crate::core::Core {
    /// Consultation watch of one Orca publish (experts D6a 3-5a, D16 4): saves turn ends as
    /// the system, closes expert terminals, reflags waiting items.
    pub(crate) fn observe_consults(
        &mut self,
        snap: &Arc<pernix_orca::Snapshot>,
        terms: &TermIndex,
    ) {
        self.closes_done();
        let now = self.cfg.clock.now();
        for act in self.consults.observe(snap, terms, now) {
            match act {
                crate::consult::Act::End(id, line) => {
                    if let Err(e) = self.consult_append(id, *line) {
                        eprintln!("pernixd: consultation end on {id} refused: {e:?}");
                    }
                }
                crate::consult::Act::Close(id, handle) => self.consult_close(id, &handle),
                crate::consult::Act::Reflag(id, cs) => {
                    self.reflag(id, now);
                    // Answering and waiting are read from Orca: UI streams reread the sessions.
                    self.log.consultation(id, cs, now);
                }
                crate::consult::Act::Sweep => {
                    let listed = |h: &str| listed(snap, h);
                    crate::expert_run::sweep(&self.cfg.data.0, &listed, &*self.pid_alive);
                }
            }
        }
    }

    /// The flag the Orca thread reads to keep T1 at 10 s while a turn is open (D6a 3).
    pub fn consults_open(&self) -> Arc<AtomicBool> {
        self.consults.open_flag()
    }

    /// Lines of `id` and the machine of its repo slot.
    pub(crate) fn consult_lines(
        &mut self,
        id: ItemId,
    ) -> Result<(usize, Item, Vec<pernix_model::ConsultLine>), CoreError> {
        let (slot, item) = self.load(id)?;
        let repo = open_repo_mut(&mut self.repos[slot])?;
        let lines = repo.consults(id).map_err(CoreError::Store)?;
        Ok((slot, item, lines))
    }

    /// Records one consultation line (experts D11) after the rules and returns the recorded
    /// line: a second `ended` of a turn is a no-op returning the first, except that the first
    /// one with a changed files list adds that list to the recorded end (D3).
    pub fn consult_append(
        &mut self,
        id: ItemId,
        mut line: pernix_model::ConsultLine,
    ) -> Result<pernix_model::ConsultLine, CoreError> {
        use pernix_rules::consult::Accept;
        let (slot, item, lines) = self.consult_lines(id)?;
        let here = self.repos[slot].machine();
        let experts = match &line {
            pernix_model::ConsultLine::Started { .. } => {
                pernix_rules::project::fold(
                    self.projects.iter().flat_map(|p| &p.events),
                    self.settings.local_experts.iter(),
                    &item.project,
                )
                .experts
            }
            _ => Vec::new(),
        };
        let global = global_fold(&self.settings.experts);
        match pernix_rules::consult::check(&line, &item, &lines, &experts, &global) {
            Ok(Accept::Recorded(first)) => return Ok(first.clone()),
            Ok(Accept::Append) => {}
            Err(r) => return Err(consult_refusal(r)),
        }
        drop((experts, global));
        let (line_id, turn) = (line.id(), line.turn());
        if let pernix_model::ConsultLine::Ended {
            at, outcome, ms, ..
        } = &mut line
            && let Some(pernix_model::ConsultLine::Ended {
                at: at0,
                outcome: outcome0,
                ms: ms0,
                ..
            }) = pernix_rules::consult::ended(&lines, line_id, turn)
        {
            (*at, *outcome, *ms) = (*at0, outcome0.clone(), *ms0);
        }
        let now = self.cfg.clock.now();
        let repo = open_repo_mut(&mut self.repos[slot])?;
        repo.append_consult(id, &line, now).map_err(save_error)?;
        let mut lines = lines;
        lines.push(line.clone());
        self.consults.note(&item, here, &lines);
        self.log.consultation(id, line.id(), now);
        self.reflag(id, now);
        Ok(line)
    }

    /// The stored line of a posted one: pernixd sets `by` and `machine` of a `started` line, and
    /// its `name`, `rev` and `agent` from the expert `expert` names; a follow-up into the
    /// session's live terminal keeps those of the session's last turn (experts D16).
    pub(crate) fn consult_line(
        &mut self,
        id: ItemId,
        post: pernix_model::ConsultPost,
        actor: &Actor,
    ) -> Result<pernix_model::ConsultLine, CoreError> {
        use pernix_model::{ConsultLine as L, ConsultPost as P};
        Ok(match post {
            P::Sent {
                id,
                turn,
                sent_at,
                git,
            } => L::Sent {
                id,
                turn,
                sent_at,
                git,
            },
            P::Ended {
                id,
                turn,
                at,
                outcome,
                ms,
                changed_while_working,
                whole_wait,
            } => L::Ended {
                id,
                turn,
                at,
                outcome,
                ms,
                changed_while_working,
                whole_wait,
            },
            P::Started {
                id: cs,
                turn,
                at,
                expert,
                rev: asked,
                terminal,
                q,
                files,
            } => {
                if expert == pernix_model::ExpertRef::Global && asked.is_none() {
                    return Err(CoreError::BadValue {
                        field: "rev",
                        reason: "a global expert needs its rev",
                    });
                }
                let (slot, item, lines) = self.consult_lines(id)?;
                // An expert turn starts an agent: refused in a paused project (pause-agents C3).
                self.refuse_paused(&item)?;
                if q.len() > pernix_model::QUESTION_MAX {
                    return Err(CoreError::BadValue {
                        field: "q",
                        reason: "the question is over 1 MB",
                    });
                }
                let machine = self.repos[slot]
                    .machine()
                    .ok_or(CoreError::Unavailable("machine"))?;
                let global = global_fold(&self.settings.experts);
                let prev = pernix_rules::consult::last_started(&lines, cs);
                // The live terminal keeps its definition only for the same expert (D7).
                let same = prev.is_some_and(|p| {
                    let posted = match expert {
                        pernix_model::ExpertRef::Project(pe) => Some(pe),
                        pernix_model::ExpertRef::Global => asked
                            .and_then(|r| pernix_rules::consult::global_expert(r, &global))
                            .map(|x| x.id()),
                    };
                    posted.is_some() && pernix_rules::consult::expert_of(p, &global) == posted
                });
                let kept = match prev {
                    Some(L::Started {
                        terminal: t,
                        rev,
                        name,
                        agent,
                        ..
                    }) if *t == terminal && same => Some((*rev, name.clone(), *agent)),
                    _ => None,
                };
                let (rev, name, agent) = match (kept, expert) {
                    (Some(k), _) => k,
                    (None, pernix_model::ExpertRef::Project(pe)) => {
                        let events = self.projects.iter().flat_map(|p| &p.events);
                        let fold = pernix_rules::project::fold(
                            events,
                            self.settings.local_experts.iter(),
                            &item.project,
                        );
                        let x = fold.experts.iter().find(|x| x.id() == pe && x.live());
                        let (rev, d) = x
                            .and_then(|x| posted_def(&fold, x, asked))
                            .ok_or(CoreError::NoEntry("expert"))?;
                        (Some(rev), d.name.as_str().into(), d.agent)
                    }
                    (None, pernix_model::ExpertRef::Global) => {
                        let x = asked
                            .and_then(|r| pernix_rules::consult::global_expert(r, &global))
                            .filter(|x| x.live());
                        let (rev, d) = x
                            .and_then(|x| posted_def(&global, x, asked))
                            .ok_or(CoreError::NoEntry("expert"))?;
                        (Some(rev), d.name.as_str().into(), d.agent)
                    }
                };
                L::Started {
                    id: cs,
                    turn,
                    at,
                    by: *actor,
                    expert,
                    rev,
                    name,
                    agent,
                    machine,
                    terminal,
                    q,
                    files,
                }
            }
        })
    }

    /// `POST /api/items/{id}/expert-start`: the expert `name` finds for `id` (project, else
    /// global here, global-experts R3) with its instructions, for `pernix expert ask` to build
    /// the start command. The start route hands the instructions to the CLI of any verified agent
    /// so that it can start the expert, a rule for the normal path, not a secret store. Refused,
    /// nothing written, for an expert terminal of any item this machine watches or that the item
    /// records (experts Q3, D9), on a sealed item, in a paused project (as an agent start), for
    /// a name that finds no expert here (one only on another computer too), and for a `session`
    /// whose expert is another one (D7). An unverified claim never reaches it (`Who`).
    pub fn expert_start(
        &mut self,
        id: ItemId,
        name: &str,
        session: Option<ConsultId>,
        actor: &Actor,
    ) -> Result<pernix_model::wire::ExpertStartView, CoreError> {
        use pernix_rules::expert::Found;
        let (slot, item, lines) = self.consult_lines(id)?;
        let expert_terminal = |h: &Handle| {
            self.consults.is_expert_terminal(h)
                || lines.iter().any(
                    |l| matches!(l, pernix_model::ConsultLine::Started { terminal, .. } if terminal == h),
                )
        };
        match actor {
            Actor::Human => {}
            Actor::Agent(a) if !expert_terminal(&a.handle) => {}
            _ => {
                return Err(CoreError::Rule(RuleError::Consult {
                    code: pernix_model::ConsultRefusal::ExpertAsksExpert,
                }));
            }
        }
        if item.status.is_terminal() {
            return Err(consult_refusal(pernix_rules::consult::Refusal::Sealed));
        }
        self.refuse_paused(&item)?;
        let here = self.repos[slot]
            .machine()
            .ok_or(CoreError::Unavailable("machine"))?;
        let project = pernix_rules::project::fold(
            self.projects.iter().flat_map(|p| &p.events),
            self.settings.local_experts.iter(),
            &item.project,
        );
        let global = global_fold(&self.settings.experts);
        let (expert, x) =
            // An expert elsewhere is `NoEntry` here; its refusal text is the CLI's own, from its lookup.
            match pernix_rules::expert::find(name, &project, &global, &lines, &[], Some(here)) {
                Ok(Found::Project(x)) => (pernix_model::ExpertRef::Project(x.id()), x),
                Ok(Found::Global(x)) => (pernix_model::ExpertRef::Global, x),
                Ok(Found::Elsewhere(_)) | Err(pernix_rules::project::ExpertMiss::Missing) => {
                    return Err(CoreError::NoEntry("expert"));
                }
                Err(pernix_rules::project::ExpertMiss::Ambiguous) => {
                    return Err(CoreError::BadValue {
                        field: "expert",
                        reason: "two experts have this name",
                    });
                }
            };
        if let Some(cs) = session {
            let prev = pernix_rules::consult::last_started(&lines, cs)
                .ok_or(CoreError::NoEntry("consultation"))?;
            if pernix_rules::consult::expert_of(prev, &global) != Some(x.id()) {
                return Err(CoreError::Rule(RuleError::Consult {
                    code: pernix_model::ConsultRefusal::OtherExpert,
                }));
            }
        }
        let d = x.def().ok_or(CoreError::NoEntry("expert"))?;
        Ok(pernix_model::wire::ExpertStartView {
            expert,
            rev: x.rev(),
            name: d.name.as_str().into(),
            agent: d.agent,
            instructions: d.persona.clone(),
            worktree: None,
        })
    }

    /// `POST /api/items/{id}/consultations`: one line per `Idempotency-Key`; the same key with
    /// another body is `idempotency-conflict`, as on the other write routes.
    pub fn consult_post(
        &mut self,
        id: ItemId,
        key: IdemKey,
        post: pernix_model::ConsultPost,
        actor: &Actor,
    ) -> Result<pernix_model::ConsultLine, CoreError> {
        match self.consults.recorded(id, &key, &post) {
            Some(Ok(l)) => return Ok(l),
            Some(Err(())) => return Err(CoreError::Rule(RuleError::IdempotencyConflict)),
            None => {}
        }
        let line = self.consult_line(id, post.clone(), actor)?;
        let l = self.consult_append(id, line)?;
        self.consults.remember(id, key, post, l.clone());
        Ok(l)
    }

    /// Stop of an open turn (D6a 7): `stop`, the row read once (an answer that already ended
    /// the turn is recorded as answered), else `failed: stopped`, then `terminal.close` when the
    /// `started` line's machine is this one. Returns the recorded `ended` line; a turn the watch
    /// ended since the route's check returns that end and still closes. `fresh`: the row read
    /// the route forced; `None` (no fresh read) falls back to the last row seen.
    pub fn consult_stop(
        &mut self,
        id: ItemId,
        cs: pernix_model::ConsultId,
        actor: &Actor,
        fresh: Option<&pernix_orca::Snapshot>,
    ) -> Result<pernix_model::ConsultLine, CoreError> {
        use pernix_model::ConsultLine as L;
        let (slot, _, lines) = self.consult_lines(id)?;
        let Some(L::Started {
            turn,
            terminal,
            machine,
            ..
        }) = pernix_rules::consult::last_started(&lines, cs)
        else {
            return Err(CoreError::NoEntry("consultation"));
        };
        let (turn, terminal, machine) = (*turn, *terminal, *machine);
        let ours = self.repos[slot].machine() == Some(machine);
        if let Some(end) = pernix_rules::consult::ended(&lines, cs, turn) {
            let end = end.clone();
            if ours {
                self.consult_close(id, &terminal);
            }
            return Ok(end);
        }
        let now = self.cfg.clock.now();
        let stop = L::Stop {
            id: cs,
            turn,
            at: now,
            by: *actor,
        };
        self.consult_append(id, stop)?;
        let end = self
            .consults
            .ended_by_row(&lines, cs, turn, fresh)
            .unwrap_or(L::Ended {
                id: cs,
                turn,
                at: now,
                outcome: pernix_model::TurnOutcome::Failed {
                    reason: pernix_model::FailReason::Stopped,
                },
                ms: 0,
                changed_while_working: None,
                whole_wait: false,
            });
        let end = self.consult_append(id, end)?;
        // Another machine's terminal is closed by its own pernixd once the lines sync.
        if ours {
            self.consult_close(id, &terminal);
        }
        Ok(end)
    }

    /// The refusals of `consult_stop` (unknown session, no open turn, not the asker, the
    /// foreman or the human), with nothing written and no Orca call: the stop route checks
    /// them before its row read (D6a 7).
    pub fn consult_may_stop(
        &mut self,
        id: ItemId,
        cs: pernix_model::ConsultId,
        actor: &Actor,
    ) -> Result<(), CoreError> {
        let (_, item, lines) = self.consult_lines(id)?;
        let turn = pernix_rules::consult::last_started(&lines, cs)
            .ok_or(CoreError::NoEntry("consultation"))?
            .turn();
        let stop = pernix_model::ConsultLine::Stop {
            id: cs,
            turn,
            at: self.cfg.clock.now(),
            by: *actor,
        };
        pernix_rules::consult::check(&stop, &item, &lines, &[], &Fold::default())
            .map(drop)
            .map_err(consult_refusal)
    }

    /// Experts D6a, review DATA-6: an item about to be sealed ends its open turns as stopped
    /// and closes their terminals; the watch closes the idle ones of this machine on the next
    /// publish, when Orca still lists them (review R2-1). Once sealed, no line can be added.
    pub(crate) fn consult_seal(&mut self, id: ItemId) {
        use pernix_model::ConsultLine as L;
        let Ok((slot, _, lines)) = self.consult_lines(id) else {
            return;
        };
        let here = self.repos[slot].machine();
        let mut open: Vec<(pernix_model::ConsultId, u32, Handle, bool)> = Vec::new();
        for l in &lines {
            if let Some(L::Started {
                turn,
                terminal,
                machine,
                ..
            }) = pernix_rules::consult::last_started(&lines, l.id())
                && pernix_rules::consult::ended(&lines, l.id(), *turn).is_none()
                && !open.iter().any(|(cs, ..)| *cs == l.id())
            {
                open.push((l.id(), *turn, *terminal, Some(*machine) == here));
            }
        }
        let now = self.cfg.clock.now();
        for (cs, turn, terminal, ours) in open {
            let end = L::Ended {
                id: cs,
                turn,
                at: now,
                outcome: pernix_model::TurnOutcome::Failed {
                    reason: pernix_model::FailReason::Stopped,
                },
                ms: 0,
                changed_while_working: None,
                whole_wait: false,
            };
            if let Err(e) = self.consult_append(id, end) {
                eprintln!("pernixd: consultation end on {id} before its seal refused: {e:?}");
            }
            if ours {
                self.consult_close(id, &terminal);
            }
        }
        self.consults.seal(id);
    }

    /// `terminal.close` of an expert terminal, only for a handle a `started` line of this
    /// machine records (D16): any other handle is refused before Orca is called. The close runs
    /// on the closer thread, off the core lock.
    pub(crate) fn consult_close(&mut self, id: ItemId, handle: &Handle) {
        let Ok((slot, _, lines)) = self.consult_lines(id) else {
            return;
        };
        if !self
            .consults
            .may_close(handle, self.repos[slot].machine(), &lines)
        {
            eprintln!("pernixd: closing {handle} refused: not an expert terminal of this machine");
            return;
        }
        let cfg = &self.cfg.orca;
        self.closer
            .get_or_insert_with(|| crate::consult::Closer::new(cfg))
            .close(*handle);
    }

    /// Closes the closer thread finished: no watch asks for those terminals again.
    pub(crate) fn closes_done(&mut self) {
        if let Some(c) = self.closer.as_mut() {
            for h in c.finished() {
                self.consults.closed(h);
            }
        }
    }

    /// `GET /api/items/{id}/consultations`: the item's sessions, oldest first, only `only` when
    /// given. `cli`: the CLI listener, which alone gets each turn's send time and snapshot.
    pub fn consultations(
        &mut self,
        id: ItemId,
        only: Option<pernix_model::ConsultId>,
        cli: bool,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let (slot, item, lines) = self.consult_lines(id)?;
        let coordinator = match item.assignee {
            pernix_model::Assignee::Agent(i) => item.actors.get(usize::from(i)).map(|a| &a.handle),
            _ => None,
        };
        let global = global_fold(&self.settings.experts);
        let project = pernix_rules::project::fold(
            self.projects.iter().flat_map(|p| &p.events),
            self.settings.local_experts.iter(),
            &item.project,
        );
        let v = self.consults.sessions(
            &lines,
            self.repos[slot].machine(),
            coordinator,
            only,
            cli,
            &project,
            &global,
        );
        out.clear();
        // A `Vec` writer cannot fail.
        let _ = serde_json::to_writer(out, &v);
        Ok(())
    }
}

fn consult_refusal(r: pernix_rules::consult::Refusal) -> CoreError {
    use pernix_model::ConsultRefusal as C;
    use pernix_rules::consult::Refusal;
    let code = match r {
        Refusal::Sealed => return CoreError::Rule(RuleError::ItemTerminal),
        Refusal::ExpertGone => return CoreError::NoEntry("expert"),
        Refusal::TurnOrder => C::TurnOrder,
        Refusal::TurnOpen => C::TurnOpen,
        Refusal::NoOpenTurn => C::NoOpenTurn,
        Refusal::StopWho => C::StopWho,
        Refusal::OtherExpert => C::OtherExpert,
    };
    CoreError::Rule(RuleError::Consult { code })
}

/// The definition the terminal got: that of the posted `rev` when it is an add or edit of `x`,
/// else none; without a `rev` (an older CLI) the newest one (review CTR-2).
fn posted_def<'a>(
    fold: &pernix_rules::project::Fold<'a>,
    x: &pernix_rules::project::ExpertState<'a>,
    rev: Option<pernix_model::ProjectEventId>,
) -> Option<(pernix_model::ProjectEventId, &'a pernix_model::ExpertDef)> {
    let Some(rev) = rev else {
        return Some((x.rev(), x.def()?));
    };
    fold.expert_rev(x.id(), rev).map(|d| (rev, d))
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
        let g = global_fold(&[]);
        serde_json::to_value(c.sessions(lines, None, None, None, false, &g, &g)).unwrap()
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
        let g = global_fold(&[]);
        let v = c.sessions(&lines, None, None, only, false, &g, &g);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, ConsultId::from_raw([8; 5]));
    }

    /// An Orca restart gives the terminal of a working expert a new handle while another host is
    /// not read, so his turn stays open: he still works, and his prompt shows. One whose terminal is
    /// gone does not work.
    #[test]
    fn an_expert_with_a_new_handle_still_works() {
        use crate::liveness::{LiveTracker, Open};
        use crate::orca::Published;
        use crate::verify::tests::{published, term};
        use pernix_orca::{Agent, Path, Sections};

        const NOW: Millis = Millis(10_000_000);
        let item = ItemId::parse("it_0123456789").unwrap();
        let shows = |expert: Option<&str>, state: &str, process: bool, typed: bool| -> Published {
            let mut rows = vec![term("term_c", "pc", None, "w")];
            rows.extend(expert.map(|h| pernix_orca::Terminal {
                incarnation: process.then(|| "inc-e".into()),
                ..term(h, "pe", None, "w")
            }));
            let mut p = published(rows, &[], &[], Path::Socket);
            for (i, s) in [
                (4, Sections::AGENTS),
                (5, Sections::WORKERS),
                (6, Sections::RUNS),
            ] {
                p.paths[i] = (s, Path::Socket);
            }
            p.fresh = Arc::new(std::array::from_fn(|_| 1.into()));
            let agent = |pane: &str, state: &str| Agent {
                worktree_id: "w".into(),
                pane_key: pane.into(),
                parent_pane_key: None,
                state: state.into(),
                agent_type: Some("claude".into()),
                blocked: None,
                blocked_source: None,
                address: None,
                state_started_at: Some(5),
                last_assistant_message: None,
                program_kind: None,
                program_message: None,
                wait_source: None,
                wait_reason: None,
                wait_since: None,
            };
            let snap = Arc::make_mut(&mut p.snap);
            let mut e = agent("pe", state);
            e.address = expert.map(Into::into);
            e.agent_type = e.agent_type.filter(|_| typed);
            e.blocked = (state == "blocked").then_some(true);
            snap.agents.rows = vec![agent("pc", "done"), e].into();
            snap.terminals.read_at = Some(1);
            snap.terminals.partial = Some(pernix_orca::snapshot::Partial {
                shown: 2,
                total: None,
                truncated: false,
                omitted_hosts: 1,
            });
            p
        };
        let open = Open {
            item,
            dispatch: pernix_model::text::parse_dispatch_id("ctx_000000000001").unwrap(),
            handle: parse_handle("term_c").unwrap(),
            agent: pernix_model::text::parse_agent_name("claude").unwrap(),
            model: None,
            started: Millis(1),
        };
        // The watch after `term_e` was listed once.
        let watch = |process| {
            let mut c = Consults::default();
            c.terms.push(Term {
                item,
                id: ConsultId::from_raw(CS),
                turn: 1,
                terminal: parse_handle("term_e").unwrap(),
                name: "DBA".into(),
                agent: RoleAgent::builtin(),
                asker: None,
                sent_at: Some(Millis(4)),
                ended: None,
                waiting_since: None,
                incarnation: None,
                sealed: false,
            });
            let first = shows(Some("term_e"), "working", process, true);
            c.observe(&first.snap, &first.terms, NOW);
            c
        };
        // A read of all hosts ends the turn only when the terminal is gone.
        for (expert, process, ends) in [
            (Some("term_e2"), true, false),
            (Some("term_e2"), false, true),
            (None, true, true),
        ] {
            let mut p = shows(expert, "working", process, true);
            let list = &mut Arc::make_mut(&mut p.snap).terminals;
            (list.partial, list.read_at) = (None, Some(2));
            let acts = watch(process).observe(&p.snap, &p.terms, NOW);
            let end = acts.iter().any(|a| matches!(a, Act::End(..)));
            assert_eq!(end, ends, "{expert:?} process={process}");
        }
        // Label and stopped.
        let after = |expert, state, process, typed| {
            let mut c = watch(process);
            let p = shows(expert, state, process, typed);
            c.observe(&p.snap, &p.terms, NOW);
            let live = LiveTracker::default();
            let a = crate::quiet::agents(Some(&p), item, Some(&open), &live, &c, NOW);
            (c.waiting(item).is_some(), a.unwrap().0.stopped.is_some())
        };
        assert_eq!(after(None, "working", true, true), (false, true), "gone");
        let (mut got, mut want) = (Vec::new(), Vec::new());
        for n in 0..24 {
            let state = ["blocked", "done", "working"][n / 8];
            let (moved, process, typed) = (n & 4 != 0, n & 2 == 0, n & 1 == 0);
            let h = if moved { "term_e2" } else { "term_e" };
            let (label, stopped) = after(Some(h), state, process, typed);
            let row = |s| format!("{state} moved={moved} process={process} type={typed}: {s}");
            // A label excuses the item, whatever `stopped` says.
            got.push(row(match (label, stopped) {
                (true, _) => "waiting on you",
                (false, true) => "stopped",
                (false, false) => "works",
            }));
            want.push(row(match state {
                _ if moved && !process => "stopped",
                "blocked" => "waiting on you",
                "done" => "stopped",
                _ => "works",
            }));
        }
        assert_eq!(got, want);
    }
}
