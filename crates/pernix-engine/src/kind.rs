//! `Op -> EventKind` table and the event summary writer (R3.2).

use std::fmt::Write as _;

use pernix_model::wire::EventKind;
use pernix_model::{Item, Op};

/// Summary cap in chars; CR, LF and TAB become spaces.
pub const SUMMARY_MAX: usize = 200;

/// Exhaustive `match` over `Op`: a new variant fails to compile here.
pub const fn kind(op: &Op) -> EventKind {
    use EventKind as K;
    match op {
        Op::Created { .. } => K::Created,
        Op::Status { .. } | Op::Outcome(_) => K::Status,
        Op::Title { .. }
        | Op::Description { .. }
        | Op::AgentModel(_)
        | Op::Effort { .. }
        | Op::Type { .. }
        | Op::Skips { .. }
        | Op::AutoApprove { .. }
        | Op::AutoMerge { .. }
        | Op::DependencyAdded(_)
        | Op::DependencyRemoved(_)
        | Op::Branch { .. }
        | Op::Push(_) => K::Field,
        Op::Assignee { .. }
        | Op::AssignmentStarted { .. }
        | Op::AssignmentEnded { .. }
        | Op::Paused { .. }
        | Op::Resumed { .. }
        | Op::StartRequested { .. }
        | Op::StartRequestCancelled { .. } => K::Assign,
        Op::AttachmentAdded(_) | Op::DocUploaded { .. } => K::Attach,
        Op::DocSubmitted(_) | Op::DocApproved { .. } | Op::DocReset { .. } => K::Doc,
        Op::ChangesRequested { .. } => K::ChangesRequested,
        Op::NoteAdded(_) | Op::NoteEdited { .. } | Op::NoteDeleted(_) => K::Note,
        Op::ThreadOpened { .. } => K::ThreadOpen,
        Op::Post { .. } => K::ThreadPost,
        Op::ThreadResolved { .. } | Op::ThreadReopened(_) => K::ThreadState,
        Op::ReviewOpened { .. } | Op::ReviewReport { .. } => K::Review,
        Op::QaCases { .. } | Op::QaCaseReview(_) | Op::QaRun { .. } | Op::Waiver { .. } => K::Qa,
        Op::PrOpened { .. }
        | Op::PrCi { .. }
        | Op::PrConflict(_)
        | Op::PrVerdict(_)
        | Op::MergeGranted
        | Op::MergeRevoked
        | Op::Merged(_)
        | Op::Cleanup => K::Pr,
        Op::Override { .. } => K::Override,
        Op::Ruling { .. } => K::Ruling,
        Op::Lww(_) => K::Lww,
        Op::Dag(_) => K::Dag,
    }
}

/// Writes the summary of `op` on `item` into `out` (cleared first): `<title>: <what>`,
/// at most `SUMMARY_MAX` chars, CR/LF/TAB replaced by a space.
pub fn summary(item: &Item, op: &Op, out: &mut String) {
    out.clear();
    out.push_str(&item.title);
    out.push_str(": ");
    // `fmt::Write` into a `String` cannot fail.
    let _ = match op {
        Op::Created { status, .. } => write!(out, "created in {status:?}"),
        Op::Status { from, to, .. } => write!(out, "{from:?} -> {to:?}"),
        Op::Outcome(o) => write!(out, "outcome {o:?}"),
        Op::Title { to, .. } => write!(out, "title set to {to}"),
        Op::ChangesRequested { doc, .. } => match doc {
            Some(d) => write!(out, "changes requested on {d:?}"),
            None => write!(out, "changes requested"),
        },
        Op::DocUploaded { doc, .. } => write!(out, "{doc:?} uploaded"),
        Op::DocSubmitted(d) => write!(out, "{d:?} submitted"),
        Op::DocApproved { doc, .. } => write!(out, "{doc:?} approved"),
        Op::DocReset { doc, .. } => write!(out, "{doc:?} approval reset"),
        Op::StartRequested {
            agent,
            model,
            restart,
        } => {
            let what = if *restart { "restart" } else { "start" };
            write!(out, "{what} requested for {agent} \u{b7} {model}")
        }
        Op::StartRequestCancelled { reason: Some(r) } => {
            write!(out, "start request cancelled: {r}")
        }
        Op::StartRequestCancelled { reason: None } => write!(out, "start request cancelled"),
        // shortcut: one text for every change, task 4 of spec-engine writes the real summaries.
        Op::Dag(_) => write!(out, "DAG updated"),
        _ => write!(out, "{:?}", kind(op)),
    };
    clean(out);
}

/// CR/LF/TAB -> space, then cut at `SUMMARY_MAX` chars.
fn clean(s: &mut String) {
    if s.contains(['\r', '\n', '\t']) {
        *s = s.replace(['\r', '\n', '\t'], " ");
    }
    if let Some((at, _)) = s.char_indices().nth(SUMMARY_MAX) {
        s.truncate(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::{DocKind, ItemId, NoteId, Status, SubmissionId};

    #[test]
    fn table_rows() {
        let n = NoteId::from_raw([1; 5]);
        for (op, k) in [
            (
                Op::Created {
                    status: Status::Draft,
                    quote: None,
                },
                EventKind::Created,
            ),
            (Op::Cleanup, EventKind::Pr),
            (Op::NoteAdded(n), EventKind::Note),
            (
                Op::ChangesRequested {
                    submission: SubmissionId::from_raw([2; 5]),
                    doc: Some(DocKind::Design),
                },
                EventKind::ChangesRequested,
            ),
            (Op::DocSubmitted(DocKind::Tasks), EventKind::Doc),
            (Op::Ruling { quote: "q".into() }, EventKind::Ruling),
            (
                Op::StartRequestCancelled { reason: None },
                EventKind::Assign,
            ),
            (
                Op::Outcome(pernix_model::Outcome::Superseded(ItemId::from_raw([3; 5]))),
                EventKind::Status,
            ),
        ] {
            assert_eq!(kind(&op), k, "{op:?}");
        }
    }

    #[test]
    fn clean_rule() {
        let mut s = format!("a\r\nb\tc{}", "é".repeat(300));
        clean(&mut s);
        assert!(s.starts_with("a  b c"));
        assert_eq!(s.chars().count(), SUMMARY_MAX);
        let mut short = String::from("ok");
        clean(&mut short);
        assert_eq!(short, "ok");
    }
}
