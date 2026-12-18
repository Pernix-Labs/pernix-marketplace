//! Line-anchored notes and request-changes submissions (R16, R8.9, D7).

mod support;

use pernix_model::*;
use pernix_rules::{Ctx, apply};
use support::*;

use DocKind::Requirements as R;

fn spec() -> Item {
    let mut i = fixture(ItemType::Spec, Status::Specifying);
    i.docs = Some(Box::default());
    i.auto_approve = Some(DocSet::NONE);
    i
}

/// Applies with fresh entropy per event; asserts a reject leaves the item untouched.
fn run(item: &mut Item, kind: CommandKind, actor: &Actor) -> Result<(), RuleError> {
    let b = VecBoard::of(&[&*item]);
    let before = item.clone();
    let n = item.history.len() as u8;
    let entropy = [0xA0, n, 0, 0, 0];
    let c = Ctx {
        now: NOW,
        entropy: &entropy,
        board: &b,
        cap: CAP,
        channel: Channel::Ui,
    };
    let r = apply(item, cmd(&format!("k{n}"), kind), actor, &c).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

fn md(h: u8) -> NewAttachment {
    NewAttachment {
        name: "notes.md".into(),
        media: MediaType::Markdown,
        size: 100,
        hash: ContentHash([h; 32]),
        lines: Some(10),
    }
}

/// Adds a custom markdown file and returns its id.
fn file(item: &mut Item, h: u8) -> AttachmentId {
    run(item, CommandKind::AddAttachment(md(h)), &H).unwrap();
    item.attachments.last().unwrap().id
}

/// Uploads Requirements as H and returns the version id.
fn doc(item: &mut Item, h: u8) -> AttachmentId {
    run(
        item,
        CommandKind::UploadDoc {
            doc: R,
            file: md(h),
            cases: None,
        },
        &H,
    )
    .unwrap();
    item.attachments.last().unwrap().id
}

fn note(
    item: &mut Item,
    target: AttachmentId,
    start: u32,
    end: u32,
    actor: &Actor,
) -> Result<(), RuleError> {
    let kind = CommandKind::AddNote {
        target: Some(target),
        lines: LineRange { start, end },
        body: "fix this".into(),
        quote: None,
    };
    run(item, kind, actor)
}

fn request(item: &mut Item, target: AttachmentId, actor: &Actor) -> Result<(), RuleError> {
    run(
        item,
        CommandKind::RequestChanges {
            target: Some(target),
            note: None,
        },
        actor,
    )
}

fn st(item: &Item) -> &DocState {
    &item.docs.as_ref().unwrap()[R as usize]
}

fn last_note(item: &Item) -> &Note {
    item.notes.last().unwrap()
}

#[test]
fn range_bounds() {
    let mut i = spec();
    let f = file(&mut i, 1);
    for (s, e) in [(0, 1), (0, 0), (1, 11), (11, 11), (5, 4)] {
        assert_eq!(note(&mut i, f, s, e, &H), Err(RuleError::LineRangeInvalid));
    }
    note(&mut i, f, 1, 1, &H).unwrap();
    note(&mut i, f, 1, 10, &H).unwrap();
    note(&mut i, f, 10, 10, &H).unwrap();
}

#[test]
fn target_must_be_markdown() {
    let mut i = spec();
    let png = NewAttachment {
        name: "shot.png".into(),
        media: MediaType::Png,
        size: 10,
        hash: ContentHash([1; 32]),
        lines: None,
    };
    run(&mut i, CommandKind::AddAttachment(png), &H).unwrap();
    let img = i.attachments[0].id;
    assert_eq!(note(&mut i, img, 1, 1, &H), Err(RuleError::NotMarkdown));
    assert_eq!(
        note(&mut i, att(77), 1, 1, &H),
        Err(RuleError::UnknownAttachment(att(77)))
    );
}

#[test]
fn draft_fields_and_numbering() {
    let mut i = spec();
    let a = file(&mut i, 1);
    let b = file(&mut i, 2);
    note(&mut i, a, 2, 4, &rv()).unwrap();
    let n = last_note(&i).clone();
    assert_eq!(n.target, Some(a));
    assert_eq!(n.number, 1);
    assert_eq!(n.lines, LineRange { start: 2, end: 4 });
    assert_eq!(&*n.body, "fix this");
    assert_eq!(n.author, ActorRef::Agent(1));
    assert_eq!(n.at, NOW);
    assert_eq!(n.sent, None);
    assert_eq!(i.history.as_slice().last().unwrap().op, Op::NoteAdded(n.id));
    note(&mut i, a, 1, 1, &H).unwrap();
    assert_eq!(last_note(&i).number, 2);
    note(&mut i, b, 1, 1, &H).unwrap();
    assert_eq!(last_note(&i).number, 1);
    // Numbers stay unique after a delete.
    let first = i.notes[0].id;
    run(&mut i, CommandKind::DeleteNote { note: first }, &rv()).unwrap();
    note(&mut i, a, 1, 1, &H).unwrap();
    assert_eq!(last_note(&i).number, 3);
}

#[test]
fn edit_and_delete_by_author_while_draft() {
    let mut i = spec();
    let f = file(&mut i, 1);
    note(&mut i, f, 1, 1, &rv()).unwrap();
    let id = last_note(&i).id;
    let edit = |body: &str| CommandKind::EditNote {
        note: id,
        body: body.into(),
    };
    for actor in [H, fm(), as_(), qa()] {
        assert!(matches!(
            run(&mut i, edit("x"), &actor),
            Err(RuleError::ActorNotAllowed {
                action: Action::EditNote,
                ..
            })
        ));
        assert!(matches!(
            run(&mut i, CommandKind::DeleteNote { note: id }, &actor),
            Err(RuleError::ActorNotAllowed {
                action: Action::DeleteNote,
                ..
            })
        ));
    }
    run(&mut i, edit("better"), &rv()).unwrap();
    assert_eq!(&*last_note(&i).body, "better");
    assert_eq!(
        i.history.as_slice().last().unwrap().op,
        Op::NoteEdited {
            note: id,
            from: "fix this".into(),
            to: "better".into()
        }
    );
    let kept = last_note(&i).clone();
    run(&mut i, CommandKind::DeleteNote { note: id }, &rv()).unwrap();
    assert!(i.notes.is_empty());
    assert_eq!(
        i.history.as_slice().last().unwrap().op,
        Op::NoteDeleted(Box::new(kept))
    );
    assert_eq!(
        run(&mut i, CommandKind::DeleteNote { note: id }, &rv()),
        Err(RuleError::UnknownNote(id))
    );
}

#[test]
fn sent_notes_are_frozen() {
    let mut i = spec();
    let f = file(&mut i, 1);
    note(&mut i, f, 1, 1, &H).unwrap();
    let id = last_note(&i).id;
    request(&mut i, f, &H).unwrap();
    let body = CommandKind::EditNote {
        note: id,
        body: "x".into(),
    };
    assert_eq!(run(&mut i, body, &H), Err(RuleError::NoteSent));
    assert_eq!(
        run(&mut i, CommandKind::DeleteNote { note: id }, &H),
        Err(RuleError::NoteSent)
    );
}

#[test]
fn submission_groups_own_drafts_on_target() {
    let mut i = spec();
    let a = file(&mut i, 1);
    let b = file(&mut i, 2);
    note(&mut i, a, 1, 1, &H).unwrap();
    note(&mut i, a, 2, 3, &H).unwrap();
    note(&mut i, b, 1, 1, &H).unwrap();
    note(&mut i, a, 4, 4, &rv()).unwrap();
    let ids: Vec<NoteId> = i.notes.iter().map(|n| n.id).collect();
    let docs_before = i.docs.clone();

    request(&mut i, a, &H).unwrap();
    let s = i.submissions.last().unwrap().clone();
    assert_eq!(&*s.notes, &[ids[0], ids[1]]);
    assert_eq!((s.by, s.at, s.target), (ActorRef::Human, NOW, Some(a)));
    assert_eq!(i.notes[0].sent, Some(s.id));
    assert_eq!(i.notes[1].sent, Some(s.id));
    assert_eq!(i.notes[2].sent, None);
    assert_eq!(i.notes[3].sent, None);
    // Custom file: no state change.
    assert_eq!(i.docs, docs_before);
    assert_eq!(
        i.history.as_slice().last().unwrap().op,
        Op::ChangesRequested {
            submission: s.id,
            doc: None
        }
    );

    assert_eq!(request(&mut i, a, &H), Err(RuleError::NoNotes));
    assert_eq!(request(&mut i, a, &fm()), Err(RuleError::NoNotes));
    // Any actor on a custom file.
    request(&mut i, a, &rv()).unwrap();
    assert_eq!(&*i.submissions.last().unwrap().notes, &[ids[3]]);
}

#[test]
fn request_changes_on_pending_review_doc() {
    let mut i = spec();
    let v1 = doc(&mut i, 1);
    run(&mut i, CommandKind::SubmitDoc { doc: R }, &H).unwrap();
    note(&mut i, v1, 1, 2, &H).unwrap();
    request(&mut i, v1, &H).unwrap();
    let sub = i.submissions[0].id;
    assert_eq!(st(&i).gate, DocGate::ChangesRequested);
    assert_eq!(st(&i).changes_on, Some(v1));
    assert_eq!(
        i.history.as_slice().last().unwrap().op,
        Op::ChangesRequested {
            submission: sub,
            doc: Some(R)
        }
    );
    // No new version yet: cannot resubmit.
    assert!(matches!(
        run(&mut i, CommandKind::SubmitDoc { doc: R }, &H),
        Err(RuleError::DocGateInvalid {
            gate: DocGate::ChangesRequested,
            ..
        })
    ));
    doc(&mut i, 2);
    run(&mut i, CommandKind::SubmitDoc { doc: R }, &H).unwrap();
    assert_eq!(st(&i).gate, DocGate::PendingReview);
}

#[test]
fn request_changes_on_approved_doc_moves_approval() {
    let mut i = spec();
    let v1 = doc(&mut i, 1);
    run(&mut i, CommandKind::SubmitDoc { doc: R }, &H).unwrap();
    let approve = CommandKind::ApproveDoc {
        doc: R,
        hash: ContentHash([1; 32]),
        via: Via::Cli,
        quote: None,
    };
    run(&mut i, approve, &H).unwrap();
    let previous = st(&i).approval.clone().unwrap();
    note(&mut i, v1, 1, 1, &H).unwrap();
    request(&mut i, v1, &H).unwrap();
    assert_eq!(st(&i).gate, DocGate::ChangesRequested);
    assert_eq!(st(&i).approval, None);
    assert_eq!(
        i.history.as_slice().last().unwrap().op,
        Op::DocReset {
            doc: R,
            previous: Box::new(previous)
        }
    );
    assert_eq!(i.status, Status::Specifying);
}

#[test]
fn request_changes_on_doc_needs_approver() {
    let mut i = spec();
    let v1 = doc(&mut i, 1);
    run(&mut i, CommandKind::SubmitDoc { doc: R }, &H).unwrap();
    note(&mut i, v1, 1, 1, &fm()).unwrap();
    note(&mut i, v1, 1, 1, &as_()).unwrap();
    assert_eq!(
        request(&mut i, v1, &fm()),
        Err(RuleError::HumanOnly {
            action: Action::RequestChanges
        })
    );
    assert!(matches!(
        request(&mut i, v1, &as_()),
        Err(RuleError::ActorNotAllowed {
            action: Action::RequestChanges,
            ..
        })
    ));
    i.auto_approve = Some(DocSet::NONE.with(R));
    request(&mut i, v1, &fm()).unwrap();
    assert_eq!(st(&i).gate, DocGate::ChangesRequested);
}

#[test]
fn draft_doc_request_sends_without_gate_change() {
    let mut i = spec();
    let v1 = doc(&mut i, 1);
    note(&mut i, v1, 1, 1, &H).unwrap();
    request(&mut i, v1, &H).unwrap();
    assert_eq!(st(&i).gate, DocGate::Draft);
    assert!(i.notes[0].sent.is_some());
}

#[test]
fn sent_notes_stay_on_old_version() {
    let mut i = spec();
    let v1 = doc(&mut i, 1);
    run(&mut i, CommandKind::SubmitDoc { doc: R }, &H).unwrap();
    note(&mut i, v1, 3, 5, &H).unwrap();
    request(&mut i, v1, &H).unwrap();
    let sent = i.notes[0].clone();
    let v2 = doc(&mut i, 2);
    assert_ne!(v1, v2);
    assert_eq!(i.notes[0], sent);
    assert_eq!(i.notes[0].target, Some(v1));
    assert!(i.attachments.iter().any(|a| a.id == v1));
    note(&mut i, v2, 1, 1, &H).unwrap();
    assert_eq!((last_note(&i).target, last_note(&i).number), (Some(v2), 1));
}

#[test]
fn description_notes_send_one_then_the_rest() {
    let mut i = spec();
    i.description = "Intro\nthe next run\nend".into();
    let a = file(&mut i, 1);
    let add = |quote: Option<&str>, line| CommandKind::AddNote {
        target: None,
        lines: LineRange {
            start: line,
            end: line,
        },
        body: "why?".into(),
        quote: quote.map(Into::into),
    };
    assert_eq!(
        run(&mut i, add(None, 4), &H),
        Err(RuleError::LineRangeInvalid)
    );
    run(&mut i, add(None, 2), &H).unwrap();
    assert_eq!(last_note(&i).quote.as_deref(), Some("the next run"));
    run(&mut i, add(Some("end"), 3), &H).unwrap();
    let (first, second) = (i.notes[0].id, i.notes[1].id);
    assert_eq!((i.notes[0].target, i.notes[1].number), (None, 2));
    note(&mut i, a, 1, 1, &H).unwrap();
    let on_file = last_note(&i).id;
    let send = |note| CommandKind::RequestChanges { target: None, note };
    assert_eq!(
        run(&mut i, send(Some(on_file)), &H),
        Err(RuleError::UnknownNote(on_file))
    );
    run(&mut i, send(Some(second)), &H).unwrap();
    assert_eq!((i.notes[0].sent, i.notes[1].sent.is_some()), (None, true));
    run(&mut i, send(None), &H).unwrap();
    let s = i.submissions.last().unwrap();
    assert_eq!((s.target, &*s.notes), (None, &[first][..]));
    assert_eq!(i.submissions.len(), 2);
    assert_eq!(i.notes[2].sent, None);
}
