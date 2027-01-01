//! `Op -> EventKind` table and the event summary writer (R3.2).

use std::fmt::Write as _;

use pernix_model::wire::{EventKind, WaitRole};
use pernix_model::{
    Assignee, Ci, DagChange, DagVerdict, DocKind, EndReason, Event, Item, ItemId, ItemPart, Millis,
    MissingExpert, Nudge, NudgeWhy, Op, OpenStep, PrVerdict, Status, Until, Verdict, WaitEnd,
};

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
        | Op::QaDeclared { .. }
        | Op::RoleAgent(_)
        | Op::AutoApprove { .. }
        | Op::AutoMerge { .. }
        | Op::DependencyAdded(_)
        | Op::DependencyRemoved(_)
        | Op::Branch { .. }
        | Op::Push(_)
        | Op::Priority { .. }
        | Op::Size { .. }
        | Op::Category { .. } => K::Field,
        Op::Assignee { .. }
        | Op::AssignmentStarted { .. }
        | Op::AssignmentEnded { .. }
        | Op::Paused { .. }
        | Op::Resumed { .. }
        | Op::StartRequested { .. }
        | Op::StartRequestCancelled { .. } => K::Assign,
        Op::AttachmentAdded(_) | Op::DocUploaded { .. } | Op::SpikeReport(_) => K::Attach,
        Op::DocSubmitted(_)
        | Op::DocApproved { .. }
        | Op::DocReset { .. }
        | Op::DocOutdated { .. }
        | Op::DocDecided { .. } => K::Doc,
        Op::ChangesRequested { .. } => K::ChangesRequested,
        Op::NoteAdded(_) | Op::NoteEdited { .. } | Op::NoteDeleted(_) => K::Note,
        Op::ThreadOpened { .. } => K::ThreadOpen,
        Op::Post { .. } => K::ThreadPost,
        Op::ThreadResolved { .. } | Op::ThreadReopened(_) => K::ThreadState,
        Op::ReviewOpened { .. } | Op::ReviewReport { .. } | Op::SpikeAccepted(_) => K::Review,
        Op::QaCases { .. } | Op::QaCaseReview(_) | Op::QaRun { .. } | Op::Waiver { .. } => K::Qa,
        Op::PrOpened { .. }
        | Op::PrCi { .. }
        | Op::PrConflict(_)
        | Op::PrClosed(_)
        | Op::PrVerdict(_)
        | Op::MergeGranted
        | Op::MergeRevoked
        | Op::Merged(_)
        | Op::Cleanup
        | Op::MergeRequested
        | Op::MergeRefused(_) => K::Pr,
        Op::Override { .. } => K::Override,
        Op::Ruling { .. } => K::Ruling,
        Op::Lww(_) => K::Lww,
        Op::Dag(_) => K::Dag,
        Op::ExpertAssigned { .. }
        | Op::ExpertChanged { .. }
        | Op::ExpertUnassigned { .. }
        | Op::DocApprovedWithout { .. } => K::ItemExperts,
        Op::StartBlocked(_) => K::StartBlocked,
        Op::Nudge(_) | Op::Waits { .. } | Op::WaitEnded { .. } => K::Nudge,
    }
}

/// Role of a waiting agent in the History and watch lines (wait-permission D12).
pub const fn wait_role_text(r: WaitRole) -> &'static str {
    match r {
        WaitRole::Coordinator => "coordinator",
        WaitRole::Product => "product",
        WaitRole::Architect => "architect",
        WaitRole::Teamlead => "teamlead",
        WaitRole::Qa => "qa",
        WaitRole::Expert => "expert",
        WaitRole::Worker => "worker",
    }
}

/// Part of an expert assignment as the History and lists say it (design "Texts").
pub const fn part_label(p: ItemPart) -> &'static str {
    match p {
        ItemPart::Whole => "Whole item",
        ItemPart::Requirements => "Requirements · Product",
        ItemPart::Design => "Design · Architect",
        ItemPart::TestCases => "Test cases · QA",
        ItemPart::Tasks => "Tasks · Team lead",
    }
}

/// Writes the summary of `op` on `item` into `out` (cleared first): `<title>: <what>`,
/// at most `SUMMARY_MAX` chars, CR/LF/TAB replaced by a space. DAG changes lead with the
/// coord instead of the title (spec-engine D12, DD1). `before`: the history before `op`.
pub fn summary(item: &Item, before: &[Event], op: &Op, out: &mut String) {
    out.clear();
    if let Op::Dag(c) = op {
        dag(item, c, out);
        clean(out);
        return;
    }
    // R7.3: the watch line names the changed doc and the decision; the CLI adds the command.
    if let Op::DocOutdated {
        doc,
        by,
        asked: true,
    } = op
    {
        let _ = write!(
            out,
            ": {} changed after {} was approved",
            by.name(),
            doc.name()
        );
        titled(&item.title, out);
        return;
    }
    if quiet(item.id, &item.title, item.status, before, op, out) {
        return;
    }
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
        Op::DocOutdated {
            doc,
            by,
            asked: false,
        } => write!(out, "{} back to draft: {} changed", doc.name(), by.name()),
        Op::DocOutdated { .. } => write!(out, "decision open"),
        Op::Nudge(_) | Op::Waits { .. } => Ok(()),
        Op::WaitEnded { why } => write!(
            out,
            "wait ended early: {}",
            match why {
                WaitEnd::LaterTurn => "the coordinator works again",
                WaitEnd::NewCoordinator => "a new coordinator started",
            }
        ),
        Op::DocDecided { doc, fits, .. } => write!(
            out,
            "{} decision: {}",
            doc.name(),
            if *fits { "still fits" } else { "it matters" }
        ),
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
        Op::Push(sha) => write!(out, "pushed {:.7}", sha.to_string()),
        Op::Branch { to, .. } => write!(out, "branch {to}"),
        Op::QaDeclared { to, .. } => write!(out, "qa {}", if *to { "yes" } else { "no" }),
        Op::PrOpened { number, .. } => write!(out, "pr #{number} opened"),
        Op::PrCi { head, ci, .. } => write!(out, "ci {ci:?} at {:.7}", head.to_string()),
        Op::PrConflict(true) => write!(out, "pr conflict"),
        Op::PrConflict(false) => write!(out, "pr conflict cleared"),
        Op::PrClosed(true) => write!(out, "pr closed unmerged"),
        Op::PrClosed(false) => write!(out, "pr open again"),
        // R8-2: a recorded Pending is the reset by a push (or the foreman's own reset).
        Op::PrVerdict(PrVerdict::Pending) => write!(out, "pr verdict reset to pending"),
        Op::PrVerdict(v) => write!(out, "pr verdict {v:?}"),
        Op::MergeGranted => write!(out, "merge granted"),
        Op::MergeRevoked => write!(out, "merge revoked"),
        Op::Cleanup => write!(out, "cleanup"),
        Op::ReviewOpened { round } => write!(out, "review round {round} opened"),
        Op::ReviewReport { round, verdict: v } => {
            write!(out, "review round {round} {}", verdict(*v))
        }
        // R7-6: qa, thread and assignment events name what changed.
        Op::QaCases { paths, .. } => write!(out, "qa cases recorded ({})", paths.len()),
        Op::QaCaseReview(v) => write!(out, "qa cases {}", verdict(*v)),
        // Review F4: the op records no counts; the current item's outcomes may have changed since.
        Op::QaRun { index } => write!(out, "qa run {}", usize::from(*index) + 1),
        Op::Waiver { run, case, .. } => {
            let name = item
                .qa
                .runs
                .get(usize::from(*run))
                .and_then(|r| r.cases.get(usize::from(*case)))
                .map_or("", |c| &*c.case);
            write!(out, "qa run {} waived {name}", run + 1)
        }
        Op::ThreadOpened { thread, .. } => {
            match item
                .threads
                .iter()
                .find(|t| t.id == *thread)
                .and_then(|t| t.title.as_deref())
            {
                Some(t) => write!(out, "thread opened: {t}"),
                None => write!(out, "thread opened"),
            }
        }
        Op::ThreadResolved { .. } => write!(out, "thread resolved"),
        Op::ThreadReopened(_) => write!(out, "thread reopened"),
        Op::ExpertAssigned { name, part, .. } => {
            write!(out, "assigned {name} to {}", part_label(*part))
        }
        Op::ExpertChanged {
            from,
            expert,
            name,
            part,
            ..
        } if from == expert => write!(out, "changed {name} to {}", part_label(*part)),
        Op::ExpertChanged {
            from_name,
            name,
            part,
            ..
        } => write!(
            out,
            "replaced {from_name} with {name} on {}",
            part_label(*part)
        ),
        Op::ExpertUnassigned { name, .. } => write!(out, "unassigned {name}"),
        Op::StartBlocked(b) => write!(
            out,
            "{} start failed while waiting for {}: {} ({})",
            wait_role_text(b.role),
            b.kind.text(),
            b.reason,
            b.terminal
        ),
        Op::DocApprovedWithout { doc, experts } => {
            let names: Vec<&str> = experts.iter().map(|e| &*e.name).collect();
            write!(
                out,
                "{doc:?} approved without an answer from {}",
                names.join(", ")
            )
        }
        Op::Assignee { to, .. } => match to {
            Assignee::None => write!(out, "assignee cleared"),
            Assignee::Human => write!(out, "assignee human"),
            Assignee::Agent(i) => write!(out, "assignee {}", handle(item, *i)),
        },
        Op::AssignmentStarted { index } => {
            let a = item
                .assignments
                .get(usize::from(*index))
                .map_or(u16::MAX, |r| r.actor);
            write!(out, "assignment started by {}", handle(item, a))
        }
        Op::AssignmentEnded { reason, .. } => {
            let r = match reason {
                EndReason::Done => "done",
                EndReason::Dropped => "dropped",
                EndReason::Failed => "failed",
                EndReason::Superseded => "superseded",
            };
            write!(out, "assignment ended: {r}")
        }
        Op::Paused { .. } => write!(out, "assignment paused"),
        Op::Resumed { .. } => write!(out, "assignment resumed"),
        Op::Merged(sha) => write!(out, "merged at {:.7}", sha.to_string()),
        Op::MergeRequested => write!(out, "merge requested"),
        Op::MergeRefused(r) => write!(out, "merge refused: {}", r.message),
        Op::DependencyAdded(d) => write!(
            out,
            "dependency added: {} until {}",
            d.target,
            until(d.until)
        ),
        Op::DependencyRemoved(d) => {
            write!(
                out,
                "dependency removed: {} until {}",
                d.target,
                until(d.until)
            )
        }
        _ => write!(out, "{:?}", kind(op)),
    };
    if asks_verdict(before, op) {
        out.push_str("; waiting for foreman verdict");
    }
    clean(out);
}

/// R8-2: `op` raises waiting-foreman/pr-verdict: it holds after `op` and not before.
fn asks_verdict(before: &[Event], op: &Op) -> bool {
    let ops = || before.iter().map(|e| &e.op);
    matches!(
        op,
        Op::Status { to: Status::Pr, .. } | Op::PrCi { ci: Ci::Green, .. } | Op::PrConflict(false)
    ) && waits(ops().chain([op]))
        && !waits(ops())
}

/// The pr-verdict rule of `pernix_rules::flags` replayed from history: in PR, CI green on
/// the head, no conflict, verdict pending; the PR ops count from the last `PrOpened`.
fn waits<'a>(ops: impl DoubleEndedIterator<Item = &'a Op>) -> bool {
    let (mut status, mut ci, mut conflict, mut verdict, mut pr) = (None, None, None, None, true);
    for op in ops.rev() {
        match op {
            Op::Status { to, .. } if status.is_none() => status = Some(*to),
            Op::PrOpened { .. } => pr = false,
            Op::PrCi { ci: c, .. } if pr && ci.is_none() => ci = Some(*c),
            Op::PrConflict(c) if pr && conflict.is_none() => conflict = Some(*c),
            Op::PrVerdict(v) if pr && verdict.is_none() => verdict = Some(*v),
            _ => {}
        }
        if status.is_some() && !pr {
            break;
        }
    }
    status == Some(Status::Pr)
        && ci == Some(Ci::Green)
        && conflict != Some(true)
        && verdict.is_none_or(|v| v == PrVerdict::Pending)
}

const fn verdict(v: Verdict) -> &'static str {
    match v {
        Verdict::Pass => "pass",
        Verdict::ChangesRequested => "changes requested",
    }
}

/// Handle of `item.actors[i]`; `?` if out of range.
fn handle(item: &Item, i: u16) -> &str {
    item.actors
        .get(usize::from(i))
        .map_or("?", |a| a.handle.as_str())
}

/// `--until` value of a dependency edge.
const fn until(u: Until) -> &'static str {
    match u {
        Until::Start => "start",
        Until::Implement => "implement",
        Until::Merge => "merge",
    }
}

/// spec-engine design "Events".
fn dag(item: &Item, c: &DagChange, out: &mut String) {
    let sha7 = |s: &pernix_model::GitSha| s.to_string().chars().take(7).collect::<String>();
    // `fmt::Write` into a `String` cannot fail.
    let _ = match c {
        DagChange::Materialized {
            created,
            replaced,
            orphaned,
            unchanged,
            warned,
            ..
        } => write!(
            out,
            "DAG materialized: {created} created, {replaced} replaced, {orphaned} orphaned, {unchanged} unchanged, {warned} warning(s)"
        ),
        DagChange::Round {
            coord,
            round,
            sha,
            verify_task: Some(_),
        } => write!(
            out,
            "{coord} impl done at {}: verify round {round} minted",
            sha7(sha)
        ),
        DagChange::Round {
            coord,
            sha,
            verify_task: None,
            ..
        } => write!(
            out,
            "{coord} impl done at {}: approved (Verify none)",
            sha7(sha)
        ),
        DagChange::Verdict {
            coord,
            round,
            verdict,
            ..
        } => {
            let v = match verdict {
                DagVerdict::Approve => "approve",
                DagVerdict::Reject => "reject",
            };
            write!(out, "{coord} round {round} {v}")
        }
        DagChange::Rework { coord, n, .. } => write!(out, "{coord} rework {n} minted"),
        DagChange::Escalated { coord, rejects } => write!(
            out,
            "{coord} escalated after {rejects} rejects | decide: pernix spec event {} override --coord {coord} --reason \"<text>\"",
            item.id
        ),
        DagChange::Override { coord, reason } => {
            write!(out, "{coord} override: one more round ({reason})")
        }
    };
}

/// Summary of a `doc-submitted` whose doc waits for required experts without an answer
/// (required-consult D8): `<title>: Design submitted; no answer yet from required expert A and
/// B`. The title is shortened first, so the names stay inside `SUMMARY_MAX`.
pub fn submitted_missing(item: &Item, doc: DocKind, experts: &[MissingExpert], out: &mut String) {
    out.clear();
    let _ = write!(
        out,
        ": {doc:?} submitted; no answer yet from required expert "
    );
    for (i, e) in experts.iter().enumerate() {
        if i > 0 {
            out.push_str(if i + 1 == experts.len() {
                " and "
            } else {
                ", "
            });
        }
        out.push_str(&e.name);
    }
    titled(&item.title, out);
}

/// The line of a wake-up, of a message to the foreman or of a wait, in the board's words
/// (quiet-items C3). False for every other op.
fn quiet(
    id: ItemId,
    title: &str,
    status: Status,
    before: &[Event],
    op: &Op,
    out: &mut String,
) -> bool {
    match op {
        Op::Nudge(n) => {
            nudge(id, status, before, *n, out);
            // R1.1: the title comes last. The wait-ended line has none (R3.1).
            if n.why != NudgeWhy::WaitEnded {
                out.push(' ');
                out.push_str(title);
                clean(out);
            }
        }
        Op::Waits { what, until, .. } => {
            let _ = write!(out, ": Waits until {}: {what}", clock(*until));
            titled(title, out);
        }
        _ => return false,
    }
    true
}

/// The instruction first, then the state and the open step (R1.1, R1.5).
fn nudge(id: ItemId, status: Status, before: &[Event], n: Nudge, out: &mut String) {
    let wait =
        format!("pernix item wait {id} --for \"<foreman|what>\" --until <YYYY-MM-DDTHH:MM:SSZ>");
    let _ = match n.why {
        NudgeWhy::Quiet if n.step == OpenStep::AbandonedDependency => write!(
            out,
            "Its dependency was abandoned: ask the foreman to remove or replace it ({status:?})."
        ),
        NudgeWhy::Quiet => write!(
            out,
            "Waiting for anything? {wait}. Else: {} ({status:?}, inactive 15m).",
            n.step
        ),
        NudgeWhy::CannotWake => write!(
            out,
            "Type to the agent in its terminal, Pernix can't wake it. Open step: {}. Inactive for 15m ({status:?}).",
            n.step
        ),
        NudgeWhy::Late => write!(
            out,
            "Do this step: {}. Waiting on foreman for 15m ({status:?}).",
            n.step
        ),
        NudgeWhy::AgentStopped => {
            let woken = before
                .iter()
                .filter_map(|e| match e.op {
                    Op::Nudge(n) if matches!(n.why, NudgeWhy::Quiet | NudgeWhy::CannotWake) => {
                        Some((e.at, e.seq, n.why))
                    }
                    _ => None,
                })
                .max_by_key(|w| (w.0, w.1));
            let hold = "Does the agent hold on purpose? If not, restart or replace it.";
            match woken {
                Some((at, _, NudgeWhy::Quiet)) => write!(
                    out,
                    "{hold} Agent stopped ({status:?}), woken at {}, without a result. Open step: {}.",
                    clock(at),
                    n.step
                ),
                _ => write!(
                    out,
                    "{hold} Agent stopped ({status:?}), never woken. Open step: {}.",
                    n.step
                ),
            }
        }
        NudgeWhy::WaitEnded => {
            // The newest wait in the history: its `what`, cut to 71 chars.
            let what = before
                .iter()
                .filter_map(|e| match &e.op {
                    Op::Waits { what, .. } => Some((e.at, e.seq, what)),
                    _ => None,
                })
                .max_by_key(|w| (w.0, w.1))
                .map_or_else(String::new, |w| w.2.chars().take(71).collect());
            write!(
                out,
                "Your wait ended. Still waiting? {wait} It was for: {what}"
            )
        }
    };
}

/// `HH:MM UTC`: the daemon does not know the reader's time zone.
fn clock(at: Millis) -> String {
    let min = at.0.div_euclid(60_000).rem_euclid(24 * 60);
    format!("{:02}:{:02} UTC", min / 60, min % 60)
}

/// Puts `title` in front of the text in `out` and cuts at `SUMMARY_MAX`. The title is shortened
/// first, so the text after it stays whole (C3, required-consult D8).
fn titled(title: &str, out: &mut String) {
    let room = SUMMARY_MAX.saturating_sub(out.chars().count());
    let short = title
        .char_indices()
        .nth(room)
        .map_or(title, |(at, _)| &title[..at]);
    out.insert_str(0, short);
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
    use pernix_model::{DocKind, ItemId, NoteId, Stage, Status, SubmissionId};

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
    fn titled_keeps_the_text_after_a_long_title() {
        let tail = ": requirements changed after design was approved";
        let title = format!("{}\nend", "t".repeat(180));
        let mut out = String::from(tail);
        titled(&title, &mut out);
        // The title gives way: the tail stays whole, the line is one line of SUMMARY_MAX.
        assert_eq!(out.chars().count(), SUMMARY_MAX);
        assert!(out.ends_with(tail));
        assert!(out.starts_with(&"t".repeat(SUMMARY_MAX - tail.chars().count())));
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
        // C5: an asking `DocOutdated` line with a 120 char title and a line break keeps its step.
        let mut line = String::from(": requirements changed after design was approved");
        titled(&format!("{}\nend", "t".repeat(120)), &mut line);
        assert!(
            line.ends_with("requirements changed after design was approved"),
            "{line}"
        );
        assert!(!line.contains(['\r', '\n']) && line.chars().count() <= SUMMARY_MAX);
    }

    /// quiet-items C3 and 2027-01-01-waiting-coordinators R1.2: for every `NudgeWhy`, `OpenStep`
    /// and `Status`, the line with its 55 char prefix, cut at `SUMMARY_MAX`, holds the whole
    /// instruction of its row. The title gives way and stays last.
    #[test]
    fn quiet_lines_shorten_the_title() {
        let id = ItemId::from_raw([1, 0, 0, 0, 0x77]);
        let prefix = format!("{id} nudge nudge-cdba2c4eebe71874/0 by=system ");
        assert_eq!(prefix.chars().count(), 55);
        let title = format!("{}\nend", "t".repeat(116));
        let cmd = format!(
            "pernix item wait {id} --for \"<foreman|what>\" --until <YYYY-MM-DDTHH:MM:SSZ>"
        );
        let at = Millis(14 * 3_600_000);
        let mut woken = pernix_model::History::new();
        woken.append(
            at,
            pernix_model::ActorRef::System,
            pernix_model::Channel::System,
            pernix_model::text::parse_idem_key("n").unwrap(),
            0,
            Op::Nudge(Nudge {
                to: pernix_model::NudgeTo::Foreman,
                why: NudgeWhy::Quiet,
                step: OpenStep::Implement,
            }),
        );
        let mut waits = pernix_model::History::new();
        waits.append(
            at,
            pernix_model::ActorRef::System,
            pernix_model::Channel::System,
            pernix_model::text::parse_idem_key("n").unwrap(),
            0,
            Op::Waits {
                what: "w".repeat(120).as_str().into(),
                until: at,
                again: true,
            },
        );
        for why in [
            NudgeWhy::Quiet,
            NudgeWhy::AgentStopped,
            NudgeWhy::CannotWake,
            NudgeWhy::Late,
            NudgeWhy::WaitEnded,
        ] {
            let befores: Vec<&[Event]> = match why {
                NudgeWhy::WaitEnded => vec![waits.as_slice()],
                _ => vec![&[], woken.as_slice()],
            };
            for step in steps() {
                for status in Status::ALL {
                    for before in &befores {
                        let op = Op::Nudge(Nudge {
                            to: pernix_model::NudgeTo::Foreman,
                            why,
                            step,
                        });
                        let mut line = String::new();
                        assert!(quiet(id, &title, status, before, &op, &mut line));
                        assert!(
                            line.chars().count() <= SUMMARY_MAX && !line.contains('\n'),
                            "{line}"
                        );
                        let head: String = format!("{prefix}{line}")
                            .chars()
                            .take(SUMMARY_MAX)
                            .collect();
                        let must = match (why, step) {
                            (NudgeWhy::Quiet, OpenStep::AbandonedDependency) => format!(
                                "Its dependency was abandoned: ask the foreman to remove or replace it ({status:?})."
                            ),
                            (NudgeWhy::Quiet, _) => format!("Waiting for anything? {cmd}."),
                            (NudgeWhy::WaitEnded, _) => {
                                format!("Your wait ended. Still waiting? {cmd}")
                            }
                            (NudgeWhy::CannotWake, _) => {
                                "Type to the agent in its terminal, Pernix can't wake it.".into()
                            }
                            (NudgeWhy::Late, _) => format!("Do this step: {step}."),
                            (NudgeWhy::AgentStopped, _) => {
                                "Does the agent hold on purpose? If not, restart or replace it."
                                    .into()
                            }
                        };
                        assert!(head.contains(&must), "{must} not in {head}");
                        if why == NudgeWhy::Quiet && step == OpenStep::AbandonedDependency {
                            assert!(!line.contains("pernix item wait"), "{line}");
                        }
                        if why == NudgeWhy::WaitEnded {
                            assert!(!line.contains("ttt"), "{line}");
                        }
                    }
                }
            }
        }
    }

    fn steps() -> Vec<OpenStep> {
        let mut v = Vec::new();
        for d in DocKind::ALL {
            v.extend([
                OpenStep::DecideDoc(d),
                OpenStep::WriteDoc(d),
                OpenStep::SubmitDoc(d),
                OpenStep::ReworkDoc(d),
                OpenStep::ApproveDoc(d),
            ]);
        }
        v.extend([
            OpenStep::StartWork,
            OpenStep::Implement,
            OpenStep::StartReview,
            OpenStep::FixReview,
            OpenStep::StartQa,
            OpenStep::FixCases,
            OpenStep::FixConflict,
            OpenStep::FixCi,
            OpenStep::RequestMerge,
            OpenStep::WriteReport,
            OpenStep::Verdict,
            OpenStep::DagCap,
            OpenStep::QaEnv,
            OpenStep::AcceptReport,
            OpenStep::StartAgent,
            OpenStep::Answer,
            OpenStep::Close,
            OpenStep::AbandonedDependency,
        ]);
        v.extend([Stage::CodeReview, Stage::Qa, Stage::Pr].map(OpenStep::RoundCap));
        v
    }
}
