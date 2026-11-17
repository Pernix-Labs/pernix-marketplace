//! Attachments (R15).
//!
//! Commands: AddAttachment. `check_new` and `build` are shared with post images (threads).

use pernix_model::{
    Attachment, AttachmentId, AttachmentKind, CommandKind, FILE_MAX, IMAGE_MAX, ImageReject, Item,
    MediaType, NewAttachment, Op, Origin, RuleError, TextError, TextField, text::check_file_name,
};

use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::roles::By;

pub enum Plan {
    Add(AttachmentId),
}

/// Checks one of this module's commands against `item` without mutating it. Any actor (R15).
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    let _ = by;
    let CommandKind::AddAttachment(a) = kind else {
        // lib.rs dispatches only AddAttachment here.
        return Err(RuleError::NothingHeld);
    };
    check_new(a, false)?;
    Ok(Plan::Add(mint_scoped(item, ctx, 0)?))
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let (Plan::Add(id), CommandKind::AddAttachment(a)) = (plan, kind) else {
        return;
    };
    item.attachments.push(build(id, a, Origin::Item, st));
    st.push(item, Op::AttachmentAdded(id));
}

/// Shape of a new attachment (R15.2, R15.3). `image`: must be an image (post images).
pub fn check_new(a: &NewAttachment, image: bool) -> Result<(), RuleError> {
    check_file_name(&a.name)?;
    let rejected = |reason| RuleError::ImageRejected { reason };
    if image && !a.media.is_image() {
        return Err(rejected(ImageReject::MediaType));
    }
    if a.media.is_image() {
        if a.size > IMAGE_MAX {
            return Err(rejected(ImageReject::TooLarge));
        }
    } else if a.size > FILE_MAX {
        return Err(RuleError::AttachmentTooLarge {
            limit: u32::try_from(FILE_MAX).unwrap_or(u32::MAX),
        });
    }
    // Markdown carries its line count so notes can address lines (R16).
    if a.media == MediaType::Markdown && a.lines.is_none() {
        return Err(RuleError::Text(TextError::Shape {
            field: TextField::FileName,
        }));
    }
    Ok(())
}

/// The stored attachment; kind follows the media type (R15.6).
pub fn build(id: AttachmentId, a: NewAttachment, origin: Origin, st: &Stamp) -> Attachment {
    Attachment {
        id,
        kind: if a.media.is_image() {
            AttachmentKind::Image
        } else {
            AttachmentKind::File
        },
        name: a.name,
        media: a.media,
        size: a.size,
        hash: a.hash,
        lines: a.lines,
        origin,
        by: st.actor,
        at: st.at,
    }
}
