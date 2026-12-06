//! Spec doc gates (R8).
//!
//! Commands: UploadDoc, SubmitDoc, ApproveDoc.

use pernix_model::{
    Action, Approval, Approver, AttachmentId, AttachmentKind, CommandKind, DocGate, DocKind,
    DocSet, DocState, Item, ItemType, MediaType, Op, Role, RuleError, Via, text::check_quote,
};

use crate::attachments::check_new;
use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::review::{attach, wrong};
use crate::roles::{By, primary};

pub enum Plan {
    Upload(AttachmentId),
    Submit,
    Approve(Approver),
}

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    if item.ty != ItemType::Spec {
        let action = match kind {
            C::UploadDoc { .. } => Action::UploadDoc,
            C::SubmitDoc { .. } => Action::SubmitDoc,
            _ => Action::ApproveDoc,
        };
        return Err(RuleError::SpecOnly { action });
    }
    let author = by.roles.contains(Role::AS) || by.roles.contains(Role::FM);
    Ok(match kind {
        C::UploadDoc { doc, file } => {
            allow(author, by, Action::UploadDoc)?;
            state(item, *doc, Action::UploadDoc)?;
            check_new(file, false)?;
            if file.media != MediaType::Markdown {
                return Err(RuleError::NotMarkdown);
            }
            Plan::Upload(mint_scoped(item, ctx, 0)?)
        }
        C::SubmitDoc { doc } => {
            allow(author, by, Action::SubmitDoc)?;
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
            Plan::Submit
        }
        C::ApproveDoc {
            doc,
            hash,
            via,
            quote,
        } => {
            let approve = Approve::of(item, ctx.board.auto_approve_default());
            let by = approver(&approve, *doc, *via, quote.as_deref(), by)?;
            let s = state(item, *doc, Action::ApproveDoc)?;
            if s.gate != DocGate::PendingReview {
                return Err(RuleError::DocGateInvalid {
                    doc: *doc,
                    gate: s.gate,
                });
            }
            if let Some(needs) = before(*doc)
                && state(item, needs, Action::ApproveDoc)?.gate != DocGate::Approved
            {
                return Err(RuleError::DocOrder { doc: *doc, needs });
            }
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
        // lib.rs dispatches only the kinds above.
        _ => return Err(RuleError::NothingHeld),
    })
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    use CommandKind as C;
    match (plan, kind) {
        (Plan::Upload(id), C::UploadDoc { doc, file }) => {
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

/// The doc's state on a Spec item. A Task or Spike has no docs.
pub fn state(item: &Item, doc: DocKind, action: Action) -> Result<&DocState, RuleError> {
    item.docs
        .as_ref()
        .and_then(|d| d.get(doc as usize))
        .ok_or_else(|| wrong(action, item))
}

pub fn slot(item: &mut Item, doc: DocKind) -> Option<&mut DocState> {
    item.docs.as_mut().and_then(|d| d.get_mut(doc as usize))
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

/// R8.6: Design needs Requirements, Tasks needs Design.
fn before(doc: DocKind) -> Option<DocKind> {
    match doc {
        DocKind::Requirements => None,
        DocKind::Design => Some(DocKind::Requirements),
        DocKind::Tasks => Some(DocKind::Design),
    }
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
