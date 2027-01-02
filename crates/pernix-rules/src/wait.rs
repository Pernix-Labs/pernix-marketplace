//! The coordinator's recorded wait (quiet-items R5, design C4).

use pernix_model::{
    Action, CommandKind, Event, Item, Millis, Op, PrVerdict, Role, RuleError, TextError, TextField,
    text::check_note_title,
};

use crate::board::Stamp;
use crate::roles::{By, primary};

/// The longest wait (R5.2).
pub const WAIT_MAX: i64 = 4 * 3_600_000;

/// `what` of a wait for the foreman (R5.7).
pub const FOREMAN: &str = "foreman";

/// A recorded wait, read from the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait<'a> {
    pub at: Millis,
    pub until: Millis,
    pub what: &'a str,
}

/// Pernix writes these itself or they only say that somebody waits: no progress on the item.
pub(crate) const fn board_change(op: &Op) -> bool {
    !matches!(op, Op::Nudge(_) | Op::Waits { .. } | Op::WaitEnded { .. })
}

/// The foreman's answer to a wait for him: a doc, a review, a PR verdict, an override or a merge.
/// A pending verdict is no answer: a push writes it.
const fn answer(op: &Op) -> bool {
    matches!(
        op,
        Op::DocApproved { .. }
            | Op::ChangesRequested { .. }
            | Op::PrVerdict(PrVerdict::Approved | PrVerdict::Changes)
            | Op::Override { .. }
            | Op::Merged(_)
    )
}

/// An answer cuts last: a `WaitEnded` or a new line of the coordinator is never hidden by it.
const fn cut_rank(op: &Op) -> u8 {
    match op {
        Op::WaitEnded { .. } => 2,
        Op::Waits { .. } | Op::AssignmentStarted { .. } => 1,
        _ => 0,
    }
}

/// `e` as a wait, and the line after it that ends or replaces it before its time: a `WaitEnded` if
/// there is one. For a wait for the foreman, his answer ends it too.
fn wait_of<'a>(item: &'a Item, e: &'a Event) -> Option<(Wait<'a>, Option<&'a Event>)> {
    let Op::Waits { what, until, .. } = &e.op else {
        return None;
    };
    let foreman = &**what == FOREMAN;
    let cut = item
        .history
        .as_slice()
        .iter()
        .filter(|x| (x.at, x.seq) > (e.at, e.seq) && x.at < *until)
        .filter(|x| {
            matches!(
                x.op,
                Op::Waits { .. } | Op::WaitEnded { .. } | Op::AssignmentStarted { .. }
            ) || (foreman && answer(&x.op))
        })
        .max_by_key(|x| (cut_rank(&x.op), x.at, x.seq));
    let wait = Wait {
        at: e.at,
        until: *until,
        what,
    };
    Some((wait, cut))
}

/// The newest wait whose time is not over, and the line that cut it short.
pub(crate) fn newest(item: &Item, now: Millis) -> Option<(Wait<'_>, Option<&Event>)> {
    let e = item.newest(|op| matches!(op, Op::Waits { .. }))?;
    wait_of(item, e).filter(|(w, _)| w.until > now)
}

/// The wait that runs at `now` (R5.3, R5.8, R5.9).
pub fn running(item: &Item, now: Millis) -> Option<Wait<'_>> {
    newest(item, now)
        .filter(|(_, cut)| cut.is_none())
        .map(|w| w.0)
}

/// The newest end time that a wait reached (R5.4).
pub(crate) fn full_end(item: &Item, now: Millis) -> Option<Millis> {
    item.history
        .as_slice()
        .iter()
        .filter_map(|e| wait_of(item, e))
        .filter(|(w, cut)| w.until <= now && cut.is_none())
        .map(|(w, _)| w.until)
        .max()
}

pub fn check(item: &Item, kind: &CommandKind, by: &By<'_>, now: Millis) -> Result<(), RuleError> {
    use CommandKind as C;
    let (action, role) = match kind {
        C::Wait { .. } => (Action::Wait, Role::AS),
        C::RecordNudge(_) => (Action::RecordNudge, Role::SYS),
        _ => (Action::RecordWaitEnd, Role::SYS),
    };
    if !by.roles.contains(role) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        });
    }
    let C::Wait { what, until } = kind else {
        return Ok(());
    };
    if !item.status.is_active() {
        return Err(RuleError::WaitNotActive {
            status: item.status,
        });
    }
    if what.trim().is_empty() {
        return Err(RuleError::WaitForNothing);
    }
    // The limits of a note title, 120 B on one line; the refusal must not speak of a title.
    check_note_title(what).map_err(|e| {
        let field = TextField::Reason;
        match e {
            TextError::TooShort { min, .. } => TextError::TooShort { field, min },
            TextError::TooLong { max, .. } => TextError::TooLong { field, max },
            TextError::Shape { .. } => TextError::Shape { field },
        }
    })?;
    if *until <= now {
        return Err(RuleError::WaitTimePassed);
    }
    let latest = Millis(now.0.saturating_add(WAIT_MAX));
    if *until > latest {
        return Err(RuleError::WaitTooLong { latest });
    }
    Ok(())
}

pub fn commit(item: &mut Item, kind: CommandKind, st: &Stamp) {
    let op = match kind {
        CommandKind::Wait { what, until } => {
            let change = item.newest(board_change).map(|e| (e.at, e.seq));
            let before = item
                .history
                .as_slice()
                .iter()
                .filter(|e| matches!(e.op, Op::Waits { .. }) && Some((e.at, e.seq)) > change)
                .count();
            Op::Waits {
                what,
                until,
                again: before == 1,
            }
        }
        CommandKind::RecordNudge(n) => Op::Nudge(n),
        CommandKind::RecordWaitEnd { why } => Op::WaitEnded { why },
        // lib.rs dispatches only the kinds above.
        _ => return,
    };
    st.push(item, op);
}
