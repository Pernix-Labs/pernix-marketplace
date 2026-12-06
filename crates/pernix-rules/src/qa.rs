//! QA runs (R10, R5): runs name the approved test-cases ids. Legacy items with recorded
//! `qa.cases` finish under the old case-review checks until their test cases are approved (Q4).
//!
//! Commands: RecordRun, WaiveCase.
//! A FAIL always carries a `FailClass` by type, so `FailUnclassified` cannot arise here.

use pernix_model::{
    Action, AttachmentId, AttachmentKind, CaseOutcome, CaseResult, CommandKind, DocGate, DocKind,
    FailClass, Item, Op, QaPhase, Role, RuleError, RunReport, Status, Waiver, text::check_reason,
};

use crate::attachments::check_new;
use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::docs::send_back;
use crate::review::{attach, held, independent, wrong};
use crate::roles::{By, primary};

pub enum Plan {
    Run(AttachmentId),
    Waive { run: usize, case: usize },
}

/// Q4: recorded legacy cases and test cases not approved: the old checks apply.
pub fn legacy_qa(item: &Item) -> bool {
    item.qa.cases.is_some() && test_cases(item).is_none()
}

/// Case ids of the approved test-cases doc.
fn test_cases(item: &Item) -> Option<&[Box<str>]> {
    let s = item.docs.as_deref()?.get(DocKind::TestCases as usize)?;
    (s.gate == DocGate::Approved).then_some(s.cases.as_deref()?)
}

pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    let qa = &item.qa;
    let in_qa = item.status == Status::Qa;
    match kind {
        C::RecordRun { report, cases, .. } => {
            independent(item, by, true, Action::RecordRun)?;
            if !in_qa {
                return Err(wrong(Action::RecordRun, item));
            }
            if legacy_qa(item) {
                if qa.phase != QaPhase::Execution {
                    return Err(wrong(Action::RecordRun, item));
                }
            } else {
                let ids = test_cases(item).ok_or(RuleError::DocNotApproved {
                    doc: DocKind::TestCases,
                })?;
                check_ids(ids, cases)?;
            }
            cases
                .iter()
                .filter_map(|c| c.waiver.as_ref())
                .try_for_each(|w| check_waiver(item, w, ctx))?;
            check_new(report, false)?;
            Ok(Plan::Run(mint_scoped(item, ctx, 0)?))
        }
        C::WaiveCase { run, case, waiver } => {
            // PF23: the current case author holds no role (R4) but is the round's QA agent, as
            // for RecordPush (PF13).
            let author = by.aref.is_some_and(|r| item.qa.case_author == Some(r));
            let allowed = by.roles.contains(Role::QA) || by.roles.contains(Role::FM) || author;
            if !allowed {
                return Err(RuleError::ActorNotAllowed {
                    role: primary(by.roles),
                    action: Action::WaiveCase,
                });
            }
            if !in_qa {
                return Err(wrong(Action::WaiveCase, item));
            }
            check_waiver(item, waiver, ctx)?;
            let run = usize::from(*run);
            let cases = qa.runs.get(run).map_or(&[][..], |r| &r.cases[..]);
            let named = |c: &CaseResult| *c.case == **case;
            let ix = cases
                .iter()
                .position(|c| named(c) && c.outcome != CaseOutcome::Pass)
                .ok_or_else(|| {
                    if cases.iter().any(named) {
                        RuleError::CasePassed
                    } else {
                        RuleError::UnknownCase
                    }
                })?;
            Ok(Plan::Waive { run, case: ix })
        }
        _ => Err(wrong(Action::RecordRun, item)),
    }
}

/// R5.3: the run names every approved id exactly once.
fn check_ids(ids: &[Box<str>], cases: &[CaseResult]) -> Result<(), RuleError> {
    let mismatch = |case: &str| RuleError::CaseMismatch { case: case.into() };
    for (i, c) in cases.iter().enumerate() {
        let repeat = cases.iter().take(i).any(|p| p.case == c.case);
        if repeat || !ids.contains(&c.case) {
            return Err(mismatch(&c.case));
        }
    }
    match ids.iter().find(|id| !cases.iter().any(|c| c.case == **id)) {
        Some(id) => Err(mismatch(id)),
        None => Ok(()),
    }
}

/// Reason present and follow-up an existing other item (R10.7).
fn check_waiver<B: Board>(item: &Item, w: &Waiver, ctx: &Ctx<'_, B>) -> Result<(), RuleError> {
    let ok = check_reason(&w.reason).is_ok()
        && w.follow_up != item.id
        && ctx.board.index(w.follow_up).is_some();
    if ok {
        Ok(())
    } else {
        Err(RuleError::WaiverInvalid)
    }
}

pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    match (plan, kind) {
        (
            Plan::Run(id),
            CommandKind::RecordRun {
                report,
                head,
                cases,
            },
        ) => {
            let legacy = legacy_qa(item);
            attach(item, id, report, AttachmentKind::QaRun, st);
            let fails = |class| cases.iter().any(|c| c.outcome == CaseOutcome::Fail(class));
            let (code, case) = (fails(FailClass::Code), fails(FailClass::Case));
            let qa = &mut item.qa;
            let index = u16::try_from(qa.runs.len()).unwrap_or(u16::MAX);
            qa.runs.push(RunReport {
                attachment: id,
                by: st.actor,
                head,
                at: st.at,
                cases,
            });
            // R10.4-R10.6: code -> rejection and cap; case only -> back to cases; env -> stays.
            if code {
                qa.rejections = qa.rejections.saturating_add(1);
                qa.held_since = held(qa.rejections, qa.overrides, st.at).or(qa.held_since);
            } else if case && legacy {
                qa.phase = QaPhase::Cases;
                qa.case_review = None;
                qa.case_reviews = Vec::new();
            }
            st.push(item, Op::QaRun { index });
            // R5.4: the test cases go back for a new version; the approval moves to history.
            if case && !legacy {
                let current = item
                    .docs
                    .as_deref()
                    .and_then(|d| d.get(DocKind::TestCases as usize).and_then(|s| s.current));
                send_back(item, DocKind::TestCases, current, st);
            }
        }
        (Plan::Waive { run, case }, CommandKind::WaiveCase { waiver, .. }) => {
            let previous = item
                .qa
                .runs
                .get_mut(run)
                .and_then(|r| r.cases.get_mut(case))
                .and_then(|c| c.waiver.replace(waiver))
                .map(Box::new);
            st.push(
                item,
                Op::Waiver {
                    run: u16::try_from(run).unwrap_or(u16::MAX),
                    case: u16::try_from(case).unwrap_or(u16::MAX),
                    previous,
                },
            );
        }
        _ => {}
    }
}
