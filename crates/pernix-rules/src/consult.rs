//! Consultation rules (experts D6a, D11): which line may be recorded, when a turn ended, and
//! what an open turn is doing. Pure, no clock.

use pernix_model::{
    Actor, ConsultId, ConsultLine, ExpertRef, FailReason, Item, Millis, ORCA_ANSWER_CAP,
    ProjectEventId, ProjectOp, TurnOutcome,
};

use crate::project::{ExpertState, Fold};

/// Why a consultation line is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The item is done or abandoned: its record is sealed.
    Sealed,
    /// `started` for an expert that is not live.
    ExpertGone,
    /// `started` whose turn is not the session's next one.
    TurnOrder,
    /// `started` while the session's last turn is still open (one open turn per session).
    TurnOpen,
    /// `sent`, `stop` or `ended` without an open `started` of that turn.
    NoOpenTurn,
    /// `stop` by someone other than the turn's asker, the foreman or the human.
    StopWho,
    /// `started` of a later turn with another expert than the session's (global-experts D7).
    OtherExpert,
}

/// What to do with an accepted line.
#[derive(Debug, PartialEq, Eq)]
pub enum Accept<'l> {
    Append,
    /// A second `ended` of a turn: nothing is written, the recorded one stands. Only the first
    /// that knows the changed files is `Append` (D3).
    Recorded(&'l ConsultLine),
}

/// Checks `line` against the item and its recorded `lines` (file order). `experts` is the
/// project's expert fold, `global` this computer's global experts fold.
pub fn check<'l>(
    line: &ConsultLine,
    item: &Item,
    lines: &'l [ConsultLine],
    experts: &[ExpertState<'_>],
    global: &Fold<'_>,
) -> Result<Accept<'l>, Refusal> {
    if item.status.is_terminal() {
        return Err(Refusal::Sealed);
    }
    let (id, turn) = (line.id(), line.turn());
    let open = started(lines, id, turn);
    let end = ended(lines, id, turn);
    match line {
        ConsultLine::Started { expert, rev, .. } => {
            let live = match expert {
                ExpertRef::Project(pe) => experts.iter().any(|x| x.id() == *pe && x.live()),
                ExpertRef::Global => rev
                    .and_then(|r| global_expert(r, global))
                    .is_some_and(|x| x.live()),
            };
            if !live {
                return Err(Refusal::ExpertGone);
            }
            let prev = last_started(lines, id);
            if prev.is_some_and(|p| expert_of(p, global) != expert_of(line, global)) {
                return Err(Refusal::OtherExpert);
            }
            let last = prev.map(ConsultLine::turn);
            if turn != last.unwrap_or(0) + 1 {
                return Err(Refusal::TurnOrder);
            }
            if let Some(last) = last
                && ended(lines, id, last).is_none()
            {
                return Err(Refusal::TurnOpen);
            }
            Ok(Accept::Append)
        }
        ConsultLine::Ended { .. } => match (open, end) {
            (_, Some(first)) if lists(line) && !lists(first) => Ok(Accept::Append),
            (_, Some(first)) => Ok(Accept::Recorded(first)),
            (Some(_), None) => Ok(Accept::Append),
            (None, None) => Err(Refusal::NoOpenTurn),
        },
        ConsultLine::Sent { .. } | ConsultLine::Stop { .. } => {
            let Some(ConsultLine::Started { by: asker, .. }) = open.filter(|_| end.is_none())
            else {
                // F1: a stop of an answered chat checks who stops before the missing turn.
                if let ConsultLine::Stop { by, .. } = line
                    && let Some(ConsultLine::Started { by: last, .. }) = last_started(lines, id)
                    && !may_stop(by, last)
                {
                    return Err(Refusal::StopWho);
                }
                return Err(Refusal::NoOpenTurn);
            };
            if let ConsultLine::Stop { by, .. } = line
                && !may_stop(by, asker)
            {
                return Err(Refusal::StopWho);
            }
            Ok(Accept::Append)
        }
    }
}

/// The global expert whose add or edit event is `rev` (global-experts D5): found after a
/// rename, edit or removal, as the global history keeps every event.
pub fn global_expert<'f, 'a>(
    rev: ProjectEventId,
    global: &'f Fold<'a>,
) -> Option<&'f ExpertState<'a>> {
    let ev = global.history.iter().find(|e| e.id == rev)?;
    let added = match ev.op {
        ProjectOp::Expert { expert: None, .. } => ev.id,
        ProjectOp::Expert {
            expert: Some(x), ..
        } => x,
        _ => return None,
    };
    global.experts.iter().find(|x| x.id() == added)
}

/// Which expert a `started` line asked: its scope and add event id. None for a global line
/// whose `rev` leads to no expert here.
pub fn expert_of(line: &ConsultLine, global: &Fold<'_>) -> Option<(ExpertRef, ProjectEventId)> {
    match line {
        ConsultLine::Started {
            expert: ExpertRef::Project(pe),
            ..
        } => Some((ExpertRef::Project(*pe), *pe)),
        ConsultLine::Started {
            expert: ExpertRef::Global,
            rev,
            ..
        } => rev
            .and_then(|r| global_expert(r, global))
            .map(|x| (ExpertRef::Global, x.id())),
        _ => None,
    }
}

/// The first `started` line of turn `turn` of session `id`: the first one wins.
pub fn started(lines: &[ConsultLine], id: ConsultId, turn: u32) -> Option<&ConsultLine> {
    lines
        .iter()
        .find(|l| l.id() == id && l.turn() == turn && matches!(l, ConsultLine::Started { .. }))
}

/// The first `sent` line of the turn.
pub fn sent(lines: &[ConsultLine], id: ConsultId, turn: u32) -> Option<&ConsultLine> {
    lines
        .iter()
        .find(|l| l.id() == id && l.turn() == turn && matches!(l, ConsultLine::Sent { .. }))
}

/// The end of the turn: the first `ended` line that lists the changed files, else the first one.
pub fn ended(lines: &[ConsultLine], id: ConsultId, turn: u32) -> Option<&ConsultLine> {
    let mut ends = lines
        .iter()
        .filter(|l| l.id() == id && l.turn() == turn && matches!(l, ConsultLine::Ended { .. }));
    ends.clone().find(|l| lists(l)).or_else(|| ends.next())
}

/// An `ended` line whose writer compared the snapshots, also when nothing changed.
fn lists(l: &ConsultLine) -> bool {
    matches!(
        l,
        ConsultLine::Ended {
            changed_while_working: Some(_),
            ..
        }
    )
}

/// The first `started` line of the session's last turn.
pub fn last_started(lines: &[ConsultLine], id: ConsultId) -> Option<&ConsultLine> {
    let turn = lines
        .iter()
        .filter(|l| l.id() == id && matches!(l, ConsultLine::Started { .. }))
        .map(ConsultLine::turn)
        .max()?;
    started(lines, id, turn)
}

/// The turn's asker, the foreman and the human (D6a 7).
fn may_stop(by: &Actor, asker: &Actor) -> bool {
    match (by, asker) {
        (Actor::Human, _) => true,
        (Actor::Agent(a), _) if a.foreman => true,
        (Actor::Agent(a), Actor::Agent(b)) => a.handle == b.handle,
        _ => false,
    }
}

/// `state` of an Orca agent row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Working,
    Done,
    Waiting,
    Blocked,
    /// Any other state Orca reports.
    Other,
}

impl RowState {
    /// Orca's `state` word: the one mapping the CLI and pernixd both use.
    pub fn parse(s: &str) -> RowState {
        match s {
            "working" => RowState::Working,
            "done" => RowState::Done,
            "waiting" => RowState::Waiting,
            "blocked" => RowState::Blocked,
            _ => RowState::Other,
        }
    }
}

/// The fields of an Orca `worktree ps` agent row the rules read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentRow<'a> {
    /// Terminal handle of the agent.
    pub address: &'a str,
    pub state: RowState,
    pub state_started_at: Millis,
    pub last_assistant_message: &'a str,
    /// `programStatus.kind`, e.g. `permission`.
    pub program_kind: Option<&'a str>,
    /// `programStatus.message`, e.g. `approve Bash: …`.
    pub program_message: Option<&'a str>,
}

/// The end of a turn: the expert's last message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End<'a> {
    pub a: &'a str,
    /// Orca cut it at `ORCA_ANSWER_CAP` UTF-16 units (a JavaScript string length).
    pub cut: bool,
}

/// How a turn ended: its answer, or none when the text is blank (expert-agents D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended<'a> {
    Answered(End<'a>),
    NoAnswer,
}

/// The recorded outcome of an end: one mapping for the CLI and pernixd, which race to record it.
impl From<Ended<'_>> for TurnOutcome {
    fn from(e: Ended<'_>) -> Self {
        match e {
            Ended::Answered(end) => TurnOutcome::Answered {
                a: end.a.into(),
                cut: end.cut,
            },
            Ended::NoAnswer => TurnOutcome::Failed {
                reason: FailReason::NoAnswer,
            },
        }
    }
}

/// D6a 1: `row` ends the turn sent to `terminal` at `sent_at` when it is that terminal's row,
/// `done`, and its turn started after the send. An older `done` is the previous turn. Blank
/// text after trim is no answer (expert-agents D8), for every agent.
pub fn turn_end<'a>(row: &AgentRow<'a>, terminal: &str, sent_at: Millis) -> Option<Ended<'a>> {
    (row.address == terminal && row.state == RowState::Done && row.state_started_at > sent_at).then(
        || {
            let a = row.last_assistant_message;
            if a.trim().is_empty() {
                Ended::NoAnswer
            } else {
                Ended::Answered(End {
                    a,
                    cut: a.encode_utf16().count() >= ORCA_ANSWER_CAP,
                })
            }
        },
    )
}

/// What an open turn is doing, from its row (D6a 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live<'a> {
    Answering,
    /// Waits for a person in its terminal: `programStatus.kind` and its message.
    Waiting(Option<&'a str>, Option<&'a str>),
}

pub fn live<'a>(row: &AgentRow<'a>) -> Live<'a> {
    match row.state {
        RowState::Waiting | RowState::Blocked => {
            Live::Waiting(row.program_kind, row.program_message)
        }
        RowState::Working | RowState::Done | RowState::Other => Live::Answering,
    }
}
