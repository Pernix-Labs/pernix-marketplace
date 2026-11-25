//! QA phases (R10, R5.2-R5.4).
//!
//! Commands: RecordQaCases, RecordCaseReview, RecordRun, WaiveCase.
//! A FAIL always carries a `FailClass` by type, so `FailUnclassified` cannot arise here.

use pernix_model::{
    Action, AttachmentId, AttachmentKind, CaseOutcome, CaseResult, CommandKind, DocGate, DocKind,
    FailClass, Item, ItemType, Op, QaPhase, Role, RuleError, RunReport, Status, Verdict, Waiver,
    text::{check_qa_case_path, check_reason},
};

use crate::attachments::check_new;
use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::review::{attach, held, independent, wrong};
use crate::roles::{By, primary};

pub enum Plan {
    Cases(AttachmentId),
    CaseReview(AttachmentId),
    Run(AttachmentId),
    Waive { run: usize, case: usize },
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
        C::RecordQaCases { file, paths } => {
            independent(item, by, false, Action::RecordQaCases)?;
            if item.ty == ItemType::Spec {
                let design = item
                    .docs
                    .as_deref()
                    .and_then(|d| d.get(DocKind::Design as usize));
                if design.is_none_or(|d| d.gate != DocGate::Approved) {
                    return Err(RuleError::DocNotApproved {
                        doc: DocKind::Design,
                    });
                }
            } else if !matches!(
                item.status,
                Status::InProgress | Status::CodeReview | Status::Qa | Status::Pr
            ) {
                return Err(wrong(Action::RecordQaCases, item));
            }
            if paths.is_empty() || paths.iter().any(|p| check_qa_case_path(p).is_err()) {
                return Err(RuleError::CasePathInvalid);
            }
            check_new(file, false)?;
            Ok(Plan::Cases(mint_scoped(item, ctx, 0)?))
        }
        C::RecordCaseReview { report, .. } => {
            independent(item, by, true, Action::RecordCaseReview)?;
            if !in_qa || qa.phase != QaPhase::Cases || qa.cases.is_none() {
                return Err(wrong(Action::RecordCaseReview, item));
            }
            check_new(report, false)?;
            Ok(Plan::CaseReview(mint_scoped(item, ctx, 0)?))
        }
        C::RecordRun { report, cases, .. } => {
            independent(item, by, true, Action::RecordRun)?;
            if !in_qa || qa.phase != QaPhase::Execution {
                return Err(wrong(Action::RecordRun, item));
            }
            cases
                .iter()
                .filter_map(|c| c.waiver.as_ref())
                .try_for_each(|w| check_waiver(item, w, ctx))?;
            check_new(report, false)?;
            Ok(Plan::Run(mint_scoped(item, ctx, 0)?))
        }
        C::WaiveCase { run, case, waiver } => {
            let allowed = by.roles.contains(Role::QA) || by.roles.contains(Role::FM);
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
        (Plan::Cases(id), CommandKind::RecordQaCases { file, paths }) => {
            attach(item, id, file, AttachmentKind::QaCases, st);
            let qa = &mut item.qa;
            qa.cases = Some(id);
            qa.case_author = Some(st.actor);
            qa.case_review = None;
            qa.phase = QaPhase::Cases;
            st.push(
                item,
                Op::QaCases {
                    attachment: id,
                    paths,
                },
            );
        }
        (
            Plan::CaseReview(id),
            CommandKind::RecordCaseReview {
                report, verdict, ..
            },
        ) => {
            attach(item, id, report, AttachmentKind::QaCaseReview, st);
            item.qa.case_review = Some((st.actor, verdict));
            if verdict == Verdict::Pass {
                item.qa.phase = QaPhase::Execution;
            }
            st.push(item, Op::QaCaseReview(verdict));
        }
        (
            Plan::Run(id),
            CommandKind::RecordRun {
                report,
                head,
                cases,
            },
        ) => {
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
            } else if case {
                qa.phase = QaPhase::Cases;
                qa.case_review = None;
            }
            st.push(item, Op::QaRun { index });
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
