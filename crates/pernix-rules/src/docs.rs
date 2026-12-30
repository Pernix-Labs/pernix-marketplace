//! Doc gates (R8): the four Spec docs and a Task's test cases (R3).
//!
//! Commands: UploadDoc, SubmitDoc, ApproveDoc, DecideDoc.

use pernix_model::{
    Action, ActorRef, Approval, Approver, AttachmentId, AttachmentKind, Channel, CommandKind,
    DocGate, DocKind, DocSet, DocState, Item, ItemType, MediaType, Op, Role, RuleError, Stage,
    Status, Via,
    text::{check_quote, check_reason},
};

use crate::attachments::check_new;
use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::review::{attach, wrong};
use crate::roles::{By, primary};

pub enum Plan {
    Upload(AttachmentId),
    Submit,
    Approve(Approver),
    Decide,
}

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    let (doc, action) = match kind {
        C::UploadDoc { doc, .. } => (*doc, Action::UploadDoc),
        C::SubmitDoc { doc } => (*doc, Action::SubmitDoc),
        C::ApproveDoc { doc, .. } => (*doc, Action::ApproveDoc),
        C::DecideDoc { doc, .. } => (*doc, Action::DecideDoc),
        // lib.rs dispatches only the kinds above.
        _ => return Err(RuleError::NothingHeld),
    };
    allowed(item, doc, action)?;
    let author = by.roles.contains(Role::AS) || by.roles.contains(Role::FM);
    Ok(match kind {
        C::UploadDoc { doc, file, cases } => {
            allow(author, by, Action::UploadDoc)?;
            state(item, *doc, Action::UploadDoc)?;
            check_new(file, false)?;
            if file.media != MediaType::Markdown {
                return Err(RuleError::NotMarkdown);
            }
            // The engine parses the ids from the staged bytes; none means it did not (R5.1).
            if *doc == DocKind::TestCases && cases.as_deref().is_none_or(<[_]>::is_empty) {
                return Err(RuleError::CasesInvalid { line: 1 });
            }
            Plan::Upload(mint_scoped(item, ctx, 0)?)
        }
        C::SubmitDoc { doc } => {
            allow(author, by, Action::SubmitDoc)?;
            cases_first(item, *doc)?;
            let s = state(item, *doc, Action::SubmitDoc)?;
            let ready = match s.gate {
                DocGate::Draft => true,
                DocGate::ChangesRequested => s.current != s.changes_on,
                _ => false,
            };
            if !ready {
                return Err(RuleError::DocGateInvalid {
                    doc: *doc,
                    gate: s.gate,
                });
            }
            if !by.roles.contains(Role::H) {
                check_decisions(item, Some(*doc))?;
            }
            Plan::Submit
        }
        C::ApproveDoc {
            doc,
            hash,
            via,
            quote,
        } => {
            let approve = Approve::of(item, ctx.board.auto_approve_default());
            let exempt = by.roles.contains(Role::H) || *via == Via::Verbal;
            let by = approver(&approve, *doc, *via, quote.as_deref(), by)?;
            if !exempt {
                check_decisions(item, Some(*doc))?;
            }
            let s = state(item, *doc, Action::ApproveDoc)?;
            if s.gate != DocGate::PendingReview {
                return Err(RuleError::DocGateInvalid {
                    doc: *doc,
                    gate: s.gate,
                });
            }
            if let Some(needs) = before(item, *doc)
                && state(item, needs, Action::ApproveDoc)?.gate != DocGate::Approved
            {
                return Err(RuleError::DocOrder { doc: *doc, needs });
            }
            cases_first(item, *doc)?;
            let current = s
                .current
                .and_then(|id| item.attachments.iter().find(|a| a.id == id))
                .ok_or_else(|| wrong(Action::ApproveDoc, item))?;
            if current.hash != *hash {
                return Err(RuleError::DocHashMismatch { doc: *doc });
            }
            if let Some(q) = quote {
                check_quote(q)?;
            }
            Plan::Approve(by)
        }
        C::DecideDoc { doc, reason, .. } => {
            allowed(item, *doc, Action::DecideDoc)?;
            allow(by.roles.contains(Role::AS), by, Action::DecideDoc)?;
            check_reason(reason)?;
            if state(item, *doc, Action::DecideDoc)?.outdated.is_none() {
                return Err(RuleError::NoDocDecision { doc: *doc });
            }
            Plan::Decide
        }
        // lib.rs dispatches only the kinds above.
        _ => return Err(RuleError::NothingHeld),
    })
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    use CommandKind as C;
    match (plan, kind) {
        (Plan::Upload(id), C::UploadDoc { doc, file, cases }) => {
            attach(item, id, file, AttachmentKind::SpecDoc(doc), st);
            st.push(
                item,
                Op::DocUploaded {
                    doc,
                    attachment: id,
                },
            );
            let previous = slot(item, doc).and_then(|s| {
                s.gate = DocGate::Draft;
                s.current = Some(id);
                s.submitted_at = None;
                s.cases = cases.filter(|_| doc == DocKind::TestCases);
                s.outdated = None;
                s.approval.take()
            });
            // R8.4: the approval moves to history, status stays.
            if let Some(p) = previous {
                st.push(
                    item,
                    Op::DocReset {
                        doc,
                        previous: Box::new(p),
                    },
                );
            }
            outdate_later(item, doc, st);
        }
        (Plan::Decide, C::DecideDoc { doc, fits, reason }) => {
            // Before any reset, so `qa_send_back` does not read the reset as a QA one (R7.8).
            st.push(item, Op::DocDecided { doc, fits, reason });
            let previous = slot(item, doc).and_then(|s| {
                s.outdated = None;
                if fits {
                    return None;
                }
                s.gate = DocGate::Draft;
                s.approval.take()
            });
            if let Some(p) = previous {
                st.push(
                    item,
                    Op::DocReset {
                        doc,
                        previous: Box::new(p),
                    },
                );
            }
        }
        (Plan::Submit, C::SubmitDoc { doc }) => {
            if let Some(s) = slot(item, doc) {
                s.gate = DocGate::PendingReview;
                s.submitted_at = Some(st.at);
            }
            st.push(item, Op::DocSubmitted(doc));
        }
        (
            Plan::Approve(by),
            C::ApproveDoc {
                doc,
                hash,
                via,
                quote,
            },
        ) => {
            let approval = Approval {
                by,
                via,
                quote,
                at: st.at,
                hash,
            };
            let event = Box::new(approval.clone());
            if let Some(s) = slot(item, doc) {
                s.gate = DocGate::Approved;
                s.approval = Some(approval);
            }
            st.push(
                item,
                Op::DocApproved {
                    doc,
                    approval: event,
                },
            );
        }
        _ => {}
    }
}

/// R7.1, R7.2: after `by` gets a new version, each later doc waiting for review goes back to
/// draft, and each later approved doc keeps its approval and asks for one decision. A doc the
/// item does not hold is left alone: `decide` would refuse it. Pernix is the actor, so the watch
/// also gives the line to the uploader (R7.3); the upload stands before it under the same key.
fn outdate_later(item: &mut Item, by: DocKind, st: &Stamp) {
    let st = Stamp {
        actor: ActorRef::System,
        channel: Channel::System,
        ..*st
    };
    for later in DocKind::ALL.into_iter().filter(|d| *d > by) {
        if allowed(item, later, Action::DecideDoc).is_err() {
            continue;
        }
        let Some(s) = slot(item, later) else {
            continue;
        };
        let asked = match s.gate {
            DocGate::PendingReview => {
                s.gate = DocGate::Draft;
                s.submitted_at = None;
                false
            }
            DocGate::Approved => {
                s.outdated = Some(pernix_model::docs::Outdated { by, at: st.at });
                true
            }
            _ => continue,
        };
        st.push(
            item,
            Op::DocOutdated {
                doc: later,
                by,
                asked,
            },
        );
    }
}

/// The decision open on `doc`, if any (R7.2).
fn decision(item: &Item, doc: DocKind) -> Option<pernix_model::docs::Outdated> {
    item.docs.as_deref()?.get(doc as usize)?.outdated
}

/// Refuses while a decision is open on an earlier doc than `doc`, or on any doc when `doc` is
/// None (R7.6). Callers skip the human and a verbal approval.
pub fn check_decisions(item: &Item, doc: Option<DocKind>) -> Result<(), RuleError> {
    let open = DocKind::ALL
        .into_iter()
        .filter(|x| doc.is_none_or(|d| *x < d))
        .filter(|x| allowed(item, *x, Action::DecideDoc).is_ok())
        .find_map(|x| decision(item, x).map(|o| (x, o.by)));
    match open {
        Some((x, by)) => Err(RuleError::DocDecisionOpen {
            item: item.id,
            doc: x,
            by,
        }),
        None => Ok(()),
    }
}

/// A move from `from` to `to` that continues the work: a working status after the one the item
/// is in (R7.6). Moves back and moves to Done or Abandoned do not count, and neither does the
/// start from Planned: the new coordinator has to answer the decision (R7.11).
pub fn starts_work(from: Status, to: Status) -> bool {
    fn rank(s: Status) -> Option<u8> {
        match s {
            Status::Specifying => Some(1),
            Status::InProgress => Some(2),
            Status::CodeReview => Some(3),
            Status::Qa => Some(4),
            Status::Pr => Some(5),
            _ => None,
        }
    }
    rank(to).is_some_and(|t| rank(from).is_some_and(|f| f < t))
}

/// A Task's slot before its first upload.
static MISSING: DocState = DocState {
    gate: DocGate::Missing,
    current: None,
    submitted_at: None,
    approval: None,
    changes_on: None,
    cases: None,
    outdated: None,
};

/// The doc's state. A Task without docs yet reads `Missing`, a Spike has none.
pub fn state(item: &Item, doc: DocKind, action: Action) -> Result<&DocState, RuleError> {
    match &item.docs {
        Some(d) => d.get(doc as usize).ok_or_else(|| wrong(action, item)),
        None if item.ty == ItemType::Task => Ok(&MISSING),
        None => Err(wrong(action, item)),
    }
}

/// The doc's slot; a Task gets its docs on first write. Callers checked `allowed`.
pub fn slot(item: &mut Item, doc: DocKind) -> Option<&mut DocState> {
    if item.docs.is_none() && item.ty == ItemType::Task {
        item.docs = Some(Box::default());
    }
    item.docs.as_mut().and_then(|d| d.get_mut(doc as usize))
}

/// Which docs the item type holds (R3.1, R3.4, R3.5): Spec all four, except test cases with QA
/// skipped; Task test cases only, and only with QA declared yes; Spike none.
pub fn allowed(item: &Item, doc: DocKind, action: Action) -> Result<(), RuleError> {
    let tc = doc == DocKind::TestCases;
    match item.ty {
        ItemType::Spike => Err(RuleError::SpecOnly { action }),
        ItemType::Task if !tc => Err(RuleError::SpecOnly { action }),
        ItemType::Task if item.needs_qa != Some(true) => Err(RuleError::NoTestCases),
        ItemType::Spec if tc && item.skips.contains(Stage::Qa) => Err(RuleError::NoTestCases),
        _ => Ok(()),
    }
}

/// Docs `DocsApproved` needs (R3.3, R3.5, R5.2). A legacy QA item finishes without test
/// cases (Q4).
pub fn required_docs(item: &Item) -> impl Iterator<Item = DocKind> + '_ {
    let qa = !item.skips.contains(Stage::Qa) && !crate::qa::legacy_qa(item);
    DocKind::ALL.into_iter().filter(move |&d| match item.ty {
        ItemType::Spec => d != DocKind::TestCases || qa,
        ItemType::Task => d == DocKind::TestCases && qa && item.needs_qa == Some(true),
        ItemType::Spike => false,
    })
}

/// Sends `doc` back to `ChangesRequested` on version `on`; the approval moves to history
/// (D7, R5.4).
pub fn send_back(item: &mut Item, doc: DocKind, on: Option<AttachmentId>, st: &Stamp) {
    let previous = slot(item, doc).and_then(|s| {
        s.gate = DocGate::ChangesRequested;
        s.changes_on = on;
        s.outdated = None;
        s.approval.take()
    });
    if let Some(p) = previous {
        st.push(
            item,
            Op::DocReset {
                doc,
                previous: Box::new(p),
            },
        );
    }
}

/// An item's resolved Auto Approve set (auto-approve-default C2). Callers name it `item` so the
/// manuals role-table check (`tests/unit/pernix-manuals.test.mjs` GUARDS) reads the rule unchanged.
pub struct Approve {
    pub auto_approve: DocSet,
}

impl Approve {
    pub fn of(item: &Item, default: bool) -> Self {
        Self {
            auto_approve: item.auto_approve_resolved(default),
        }
    }
}

/// Who may approve `doc` (R8.7): H any doc, FM a doc in the resolved Auto Approve set.
/// `RequestChanges` on a Spec doc uses the same rule (R8.9).
pub fn may_approve(
    item: &Approve,
    doc: DocKind,
    by: &By<'_>,
    action: Action,
) -> Result<(), RuleError> {
    let fm = by.roles.contains(Role::FM);
    if by.roles.contains(Role::H) || (fm && item.auto_approve.contains(doc)) {
        Ok(())
    } else if fm {
        Err(RuleError::HumanOnly { action })
    } else {
        Err(not_allowed(by, action))
    }
}

/// Approval record author for `via` (R8.7). FM records a human's verbal approval with its quote.
fn approver(
    item: &Approve,
    doc: DocKind,
    via: Via,
    quote: Option<&str>,
    by: &By<'_>,
) -> Result<Approver, RuleError> {
    let action = Action::ApproveDoc;
    let approver = match (by.roles.contains(Role::H), by.roles.contains(Role::FM), via) {
        (true, _, Via::Ui | Via::Cli | Via::Verbal) | (false, true, Via::Verbal) => Approver::Human,
        (false, true, Via::AutoApprove) => {
            may_approve(item, doc, by, action)?;
            Approver::Foreman
        }
        (false, true, _) => return Err(RuleError::HumanOnly { action }),
        _ => return Err(not_allowed(by, action)),
    };
    match (via, quote) {
        (Via::Verbal, None) => Err(RuleError::QuoteRequired),
        (Via::AutoApprove, Some(_)) => Err(RuleError::QuoteNotAllowed),
        _ => Ok(approver),
    }
}

/// R8.6, R3.3: Design needs Requirements; Tasks and a Spec's test cases need Design.
fn before(item: &Item, doc: DocKind) -> Option<DocKind> {
    match (doc, item.ty) {
        (DocKind::Requirements, _) | (DocKind::TestCases, ItemType::Task | ItemType::Spike) => None,
        (DocKind::Design, _) => Some(DocKind::Requirements),
        (DocKind::TestCases | DocKind::Tasks, _) => Some(DocKind::Design),
    }
}

/// R4-2: a Spec that runs QA submits and approves `tasks` only after `test-cases` is approved.
/// One exception: test cases last sent back by a QA `fail:case` (R5.4) do not gate a new tasks
/// version. A later design or test-cases send-back outside QA gates again.
fn cases_first(item: &Item, doc: DocKind) -> Result<(), RuleError> {
    let needs = DocKind::TestCases;
    let gated = doc == DocKind::Tasks
        && item.ty == ItemType::Spec
        && required_docs(item).any(|d| d == needs)
        && !qa_send_back(item);
    if gated && state(item, needs, Action::SubmitDoc)?.gate != DocGate::Approved {
        return Err(RuleError::DocOrder { doc, needs });
    }
    Ok(())
}

/// The latest design or test-cases reset is the test-cases reset a QA run pushed (qa.rs).
fn qa_send_back(item: &Item) -> bool {
    use DocKind::{Design, TestCases};
    let h = item.history.as_slice();
    h.iter()
        .enumerate()
        .rev()
        .find_map(|(i, e)| match e.op {
            Op::DocReset { doc: TestCases, .. } => Some(
                i.checked_sub(1)
                    .and_then(|j| h.get(j))
                    .is_some_and(|p| matches!(p.op, Op::QaRun { .. })),
            ),
            Op::DocReset { doc: Design, .. }
            | Op::DocOutdated {
                doc: Design | TestCases,
                asked: false,
                ..
            }
            | Op::ChangesRequested {
                doc: Some(Design | TestCases),
                ..
            } => Some(false),
            _ => None,
        })
        .unwrap_or(false)
}

fn allow(ok: bool, by: &By<'_>, action: Action) -> Result<(), RuleError> {
    if ok {
        Ok(())
    } else {
        Err(not_allowed(by, action))
    }
}

fn not_allowed(by: &By<'_>, action: Action) -> RuleError {
    RuleError::ActorNotAllowed {
        role: primary(by.roles),
        action,
    }
}
