//! Annotation notes and request changes (R16, R8.9).
//!
//! Commands: AddNote, EditNote, DeleteNote, RequestChanges. A note without a target is on the
//! item description.

use pernix_model::{
    Action, AttachmentKind, CommandKind, DocGate, DocKind, Item, MediaType, Note, NoteId, Op,
    RuleError, Submission, SubmissionId,
    note::{excerpt, line_count},
    text::check_body,
};

use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::body_error;
use crate::docs::{Approve, may_approve, send_back};
use crate::roles::{By, primary};

pub enum Plan {
    Add {
        id: NoteId,
        number: u16,
        /// On the description: the given quote, else the lines' text.
        quote: Option<Box<str>>,
    },
    Edit(usize),
    Delete(usize),
    Request(Request),
}

pub struct Request {
    id: SubmissionId,
    notes: Box<[NoteId]>,
    /// Some when the target is a Spec doc.
    doc: Option<DocKind>,
    /// The doc moves to `changes-requested` (R8.9).
    gate: bool,
}

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    Ok(match kind {
        C::AddNote {
            target,
            lines,
            body,
            quote,
        } => {
            let count = match target {
                Some(t) => {
                    let a = item
                        .attachments
                        .iter()
                        .find(|a| a.id == *t)
                        .ok_or(RuleError::UnknownAttachment(*t))?;
                    if a.media != MediaType::Markdown {
                        return Err(RuleError::NotMarkdown);
                    }
                    a.lines.unwrap_or(0)
                }
                None => line_count(item.description.as_bytes()),
            };
            if lines.start == 0 || lines.start > lines.end || lines.end > count {
                return Err(RuleError::LineRangeInvalid);
            }
            check_body(body).map_err(body_error)?;
            let quote = match (quote, target) {
                (Some(q), _) => Some(q.clone()),
                (None, None) => Some(excerpt(&item.description, *lines).into()),
                (None, Some(_)) => None,
            };
            if let Some(q) = &quote {
                check_body(q).map_err(body_error)?;
            }
            // max + 1 keeps numbers unique after a delete.
            let last = item
                .notes
                .iter()
                .filter(|n| n.target == *target)
                .map(|n| n.number)
                .max()
                .unwrap_or(0);
            Plan::Add {
                id: mint_scoped(item, ctx, 0)?,
                number: last.saturating_add(1),
                quote,
            }
        }
        C::EditNote { note, body } => {
            let i = own_draft(item, *note, by, Action::EditNote)?;
            check_body(body).map_err(body_error)?;
            Plan::Edit(i)
        }
        C::DeleteNote { note } => Plan::Delete(own_draft(item, *note, by, Action::DeleteNote)?),
        C::RequestChanges { target, note } => {
            let doc = match target {
                Some(t) => {
                    let a = item
                        .attachments
                        .iter()
                        .find(|a| a.id == *t)
                        .ok_or(RuleError::UnknownAttachment(*t))?;
                    match a.kind {
                        AttachmentKind::SpecDoc(d) => Some(d),
                        _ => None,
                    }
                }
                None => None,
            };
            if let Some(d) = doc {
                let item = &Approve::of(item, ctx.board.auto_approve_default());
                may_approve(item, d, by, Action::RequestChanges)?;
            }
            if let Some(id) = note {
                let i = own_draft(item, *id, by, Action::RequestChanges)?;
                if item.notes.get(i).is_none_or(|n| n.target != *target) {
                    return Err(RuleError::UnknownNote(*id));
                }
            }
            let notes: Box<[NoteId]> = item
                .notes
                .iter()
                .filter(|n| n.target == *target && n.sent.is_none() && Some(n.author) == by.aref)
                .filter(|n| note.is_none_or(|id| n.id == id))
                .map(|n| n.id)
                .collect();
            if notes.is_empty() {
                return Err(RuleError::NoNotes);
            }
            // Only the doc's current version gates it; notes on an old version just send.
            let gate = doc.is_some_and(|d| {
                item.docs
                    .as_ref()
                    .and_then(|s| s.get(d as usize))
                    .is_some_and(|s| {
                        s.current == *target
                            && matches!(s.gate, DocGate::PendingReview | DocGate::Approved)
                    })
            });
            Plan::Request(Request {
                id: mint_scoped(item, ctx, 0)?,
                notes,
                doc,
                gate,
            })
        }
        // lib.rs dispatches only the kinds above.
        _ => return Err(RuleError::NothingHeld),
    })
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    use CommandKind as C;
    match (plan, kind) {
        (
            Plan::Add { id, number, quote },
            C::AddNote {
                target,
                lines,
                body,
                ..
            },
        ) => {
            item.notes.push(Note {
                id,
                target,
                number,
                lines,
                quote,
                body,
                author: st.actor,
                at: st.at,
                sent: None,
            });
            st.push(item, Op::NoteAdded(id));
        }
        (Plan::Edit(i), C::EditNote { note, body }) => {
            if let Some(n) = item.notes.get_mut(i) {
                let from = core::mem::replace(&mut n.body, body.clone());
                st.push(
                    item,
                    Op::NoteEdited {
                        note,
                        from,
                        to: body,
                    },
                );
            }
        }
        (Plan::Delete(i), C::DeleteNote { .. }) => {
            if i < item.notes.len() {
                let n = item.notes.remove(i);
                st.push(item, Op::NoteDeleted(Box::new(n)));
            }
        }
        (Plan::Request(r), C::RequestChanges { target, .. }) => {
            for n in item.notes.iter_mut().filter(|n| r.notes.contains(&n.id)) {
                n.sent = Some(r.id);
            }
            item.submissions.push(Submission {
                id: r.id,
                by: st.actor,
                at: st.at,
                target,
                notes: r.notes,
            });
            st.push(
                item,
                Op::ChangesRequested {
                    submission: r.id,
                    doc: r.doc,
                },
            );
            // D7: an approval moves to history.
            if let Some(d) = r.doc.filter(|_| r.gate) {
                send_back(item, d, target, st);
            }
        }
        _ => {}
    }
}

/// Index of a draft note by the acting actor (R16.4).
fn own_draft(item: &Item, note: NoteId, by: &By<'_>, action: Action) -> Result<usize, RuleError> {
    let i = item
        .notes
        .iter()
        .position(|n| n.id == note)
        .ok_or(RuleError::UnknownNote(note))?;
    let n = item.notes.get(i).ok_or(RuleError::UnknownNote(note))?;
    if by.aref != Some(n.author) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        });
    }
    if n.sent.is_some() {
        return Err(RuleError::NoteSent);
    }
    Ok(i)
}
