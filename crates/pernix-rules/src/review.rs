//! Code Review rounds (R9, R5.2-R5.4), plus the independence and report-attachment
//! helpers QA shares.
//!
//! Commands: RecordReview.

use pernix_model::{
    Action, Actor, ActorRef, Attachment, AttachmentId, AttachmentKind, CommandKind, DocKind,
    IndependenceRole, Item, Millis, NewAttachment, Op, Origin, RuleError, Status, Verdict,
};

use crate::attachments::check_new;
use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::roles::{By, handle_of, primary};

/// Rejections per stage before the round cap holds (design D11).
pub const ROUND_CAP: u8 = 3;

#[derive(Clone, Copy)]
pub struct Plan {
    id: AttachmentId,
    n: u16,
}

pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    let CommandKind::RecordReview { report, head, .. } = kind else {
        return Err(wrong(Action::RecordReview, item));
    };
    independent(item, by, false, Action::RecordReview)?;
    let round = item
        .review
        .rounds
        .last()
        .filter(|_| item.status == Status::CodeReview)
        .ok_or_else(|| wrong(Action::RecordReview, item))?;
    if round.report.is_some() {
        return Err(RuleError::ReportExists { round: round.n });
    }
    // R4-7: the verdict is for the head the reviewer read; a push since moved the round on.
    let head = head.ok_or(RuleError::HeadRequired)?;
    if head != round.to {
        return Err(RuleError::StaleHead { head });
    }
    // R5.2: a reviewer that pushed the round's head reviews its own code. Compares the
    // terminal handle (design D6), whatever agent or model string the push carried.
    let me = match by.actor {
        Actor::Agent(a) => Some(a.handle),
        _ => None,
    };
    let own = item.history.as_slice().iter().any(|e| {
        matches!(e.op, Op::Push(sha) if sha == round.to)
            && me.is_some()
            && handle_of(item, e.actor) == me
    });
    if own {
        return Err(RuleError::NotIndependent {
            role: IndependenceRole::Implementer,
        });
    }
    check_new(report, false)?;
    Ok(Plan {
        id: mint_scoped(item, ctx, 0)?,
        n: round.n,
    })
}

pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let CommandKind::RecordReview {
        report,
        verdict,
        findings,
        ..
    } = kind
    else {
        return;
    };
    let mut report = report;
    report.name = format!("review-{}.md", plan.n).into();
    attach(
        item,
        plan.id,
        report,
        AttachmentKind::ReviewReport(plan.n),
        st,
    );
    if let Some(r) = item.review.rounds.last_mut() {
        r.report = Some(plan.id);
        r.reviewer = Some(st.actor);
        r.verdict = Some(verdict);
        r.findings = findings;
        item.review.last_reviewed = Some(r.to);
    }
    if verdict == Verdict::ChangesRequested {
        let r = &mut item.review;
        r.rejections = r.rejections.saturating_add(1);
        r.held_since = held(r.rejections, r.overrides, st.at).or(r.held_since);
    }
    st.push(
        item,
        Op::ReviewReport {
            round: plan.n,
            verdict,
        },
    );
}

/// `Some(now)` once rejections reach the cap plus overrides (design D11).
pub fn held(rejections: u8, overrides: u8, now: Millis) -> Option<Millis> {
    (u16::from(rejections) >= u16::from(ROUND_CAP) + u16::from(overrides)).then_some(now)
}

pub fn wrong(action: Action, item: &Item) -> RuleError {
    RuleError::WrongStage {
        action,
        status: item.status,
    }
}

/// Recorder must be an agent outside the implementer set (R5.2, requirements D5), and
/// with `vs_author` not the case author (R5.3). Compares interned handles (design D6).
pub fn independent(
    item: &Item,
    by: &By<'_>,
    vs_author: bool,
    action: Action,
) -> Result<(), RuleError> {
    let Actor::Agent(me) = by.actor else {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        });
    };
    let is_me = |r: ActorRef| handle_of(item, r) == Some(me.handle);
    if item
        .assignments
        .iter()
        .any(|a| is_me(ActorRef::Agent(a.actor)))
    {
        return Err(RuleError::NotIndependent {
            role: IndependenceRole::Implementer,
        });
    }
    // R5.8: the legacy case author, or whoever uploaded a test-cases version.
    let uploaded = || {
        item.history.as_slice().iter().any(|e| {
            matches!(
                e.op,
                Op::DocUploaded {
                    doc: DocKind::TestCases,
                    ..
                }
            ) && is_me(e.actor)
        })
    };
    if vs_author && (item.qa.case_author.is_some_and(is_me) || uploaded()) {
        return Err(RuleError::NotIndependent {
            role: IndependenceRole::CaseAuthor,
        });
    }
    Ok(())
}

/// Adds a report attachment by the acting actor.
pub fn attach(
    item: &mut Item,
    id: AttachmentId,
    a: NewAttachment,
    kind: AttachmentKind,
    st: &Stamp,
) {
    item.attachments.push(Attachment {
        id,
        name: a.name,
        media: a.media,
        size: a.size,
        hash: a.hash,
        lines: a.lines,
        kind,
        origin: Origin::Item,
        by: st.actor,
        at: st.at,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_cap_arithmetic() {
        let now = Millis(5);
        assert_eq!(held(2, 0, now), None);
        assert_eq!(held(3, 0, now), Some(now));
        assert_eq!(held(3, 1, now), None);
        assert_eq!(held(4, 1, now), Some(now));
        assert_eq!(held(u8::MAX, u8::MAX, now), None);
    }
}
