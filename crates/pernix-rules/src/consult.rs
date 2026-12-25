//! Consultation rules (experts D6a, D11): which line may be recorded, when a turn ended, and
//! what an open turn is doing. Pure, no clock.

use pernix_model::{Actor, ConsultId, ConsultLine, ExpertRef, Item, Millis, ORCA_ANSWER_CAP};

use crate::project::ExpertState;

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
}

/// What to do with an accepted line.
#[derive(Debug, PartialEq, Eq)]
pub enum Accept<'l> {
    Append,
    /// A second `ended` of a turn: nothing is written, the first one stands.
    Recorded(&'l ConsultLine),
}

/// Checks `line` against the item and its recorded `lines` (file order). `experts` is the
/// project's expert fold; a global expert's liveness is the caller's check (it lives in this
/// machine's settings).
pub fn check<'l>(
    line: &ConsultLine,
    item: &Item,
    lines: &'l [ConsultLine],
    experts: &[ExpertState<'_>],
) -> Result<Accept<'l>, Refusal> {
    if item.status.is_terminal() {
        return Err(Refusal::Sealed);
    }
    let (id, turn) = (line.id(), line.turn());
    let open = started(lines, id, turn);
    let end = ended(lines, id, turn);
    match line {
        ConsultLine::Started { expert, .. } => {
            if let ExpertRef::Project(pe) = expert
                && !experts.iter().any(|x| x.id() == *pe && x.live())
            {
                return Err(Refusal::ExpertGone);
            }
            let last = lines
                .iter()
                .filter(|l| l.id() == id && matches!(l, ConsultLine::Started { .. }))
                .map(ConsultLine::turn)
                .max();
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
            (_, Some(first)) => Ok(Accept::Recorded(first)),
            (Some(_), None) => Ok(Accept::Append),
            (None, None) => Err(Refusal::NoOpenTurn),
        },
        ConsultLine::Sent { .. } | ConsultLine::Stop { .. } => {
            let Some(ConsultLine::Started { by: asker, .. }) = open.filter(|_| end.is_none())
            else {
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

fn started(lines: &[ConsultLine], id: ConsultId, turn: u32) -> Option<&ConsultLine> {
    lines
        .iter()
        .find(|l| l.id() == id && l.turn() == turn && matches!(l, ConsultLine::Started { .. }))
}

fn ended(lines: &[ConsultLine], id: ConsultId, turn: u32) -> Option<&ConsultLine> {
    lines
        .iter()
        .find(|l| l.id() == id && l.turn() == turn && matches!(l, ConsultLine::Ended { .. }))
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
    /// Orca cut it at `ORCA_ANSWER_CAP` characters.
    pub cut: bool,
}

/// D6a 1: `row` ends the turn sent to `terminal` at `sent_at` when it is that terminal's row,
/// `done`, and its turn started after the send. An older `done` is the previous turn.
pub fn turn_end<'a>(row: &AgentRow<'a>, terminal: &str, sent_at: Millis) -> Option<End<'a>> {
    (row.address == terminal && row.state == RowState::Done && row.state_started_at > sent_at).then(
        || End {
            a: row.last_assistant_message,
            cut: row.last_assistant_message.chars().count() >= ORCA_ANSWER_CAP,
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
