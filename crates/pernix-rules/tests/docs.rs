//! Spec doc gates: upload, submit, ordered hash-bound approval, reset on edit (R8).

mod support;

use pernix_model::*;
use pernix_rules::{Ctx, apply};
use support::*;

use DocKind::{Design as D, Requirements as R, Tasks as T};

/// Spec item in Specifying with three missing docs and an empty Auto Approve set.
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
        name: "doc.md".into(),
        media: MediaType::Markdown,
        size: 100,
        hash: ContentHash([h; 32]),
        lines: Some(10),
    }
}

fn upload(item: &mut Item, doc: DocKind, h: u8, actor: &Actor) -> Result<(), RuleError> {
    run(item, CommandKind::UploadDoc { doc, file: md(h) }, actor)
}

fn submit(item: &mut Item, doc: DocKind, actor: &Actor) -> Result<(), RuleError> {
    run(item, CommandKind::SubmitDoc { doc }, actor)
}

fn approve_via(
    item: &mut Item,
    doc: DocKind,
    h: u8,
    via: Via,
    quote: Option<&str>,
    actor: &Actor,
) -> Result<(), RuleError> {
    let kind = CommandKind::ApproveDoc {
        doc,
        hash: ContentHash([h; 32]),
        via,
        quote: quote.map(Into::into),
    };
    run(item, kind, actor)
}

fn approve(item: &mut Item, doc: DocKind, h: u8) -> Result<(), RuleError> {
    approve_via(item, doc, h, Via::Ui, None, &H)
}

fn st(item: &Item, doc: DocKind) -> &DocState {
    &item.docs.as_ref().unwrap()[doc as usize]
}

fn last_op(item: &Item) -> &Op {
    &item.history.as_slice().last().unwrap().op
}

/// Uploads, submits and approves `doc` (hash byte `h`) as H.
fn pass(item: &mut Item, doc: DocKind, h: u8) {
    upload(item, doc, h, &H).unwrap();
    submit(item, doc, &H).unwrap();
    approve(item, doc, h).unwrap();
}

fn bad_gate(gate: DocGate) -> Result<(), RuleError> {
    Err(RuleError::DocGateInvalid { doc: R, gate })
}

#[test]
fn full_state_machine() {
    let mut i = spec();
    assert_eq!(st(&i, R).gate, DocGate::Missing);

    upload(&mut i, R, 1, &as_()).unwrap();
    let a = i.attachments.last().unwrap().clone();
    assert_eq!(a.kind, AttachmentKind::SpecDoc(R));
    assert_eq!((a.origin, a.by), (Origin::Item, ActorRef::Agent(0)));
    assert_eq!(st(&i, R).gate, DocGate::Draft);
    assert_eq!(st(&i, R).current, Some(a.id));
    assert_eq!(
        *last_op(&i),
        Op::DocUploaded {
            doc: R,
            attachment: a.id
        }
    );

    submit(&mut i, R, &fm()).unwrap();
    assert_eq!(st(&i, R).gate, DocGate::PendingReview);
    assert_eq!(st(&i, R).submitted_at, Some(NOW));
    assert_eq!(*last_op(&i), Op::DocSubmitted(R));

    approve(&mut i, R, 1).unwrap();
    let want = Approval {
        by: Approver::Human,
        via: Via::Ui,
        quote: None,
        at: NOW,
        hash: ContentHash([1; 32]),
    };
    assert_eq!(st(&i, R).gate, DocGate::Approved);
    assert_eq!(st(&i, R).approval, Some(want.clone()));
    assert_eq!(
        *last_op(&i),
        Op::DocApproved {
            doc: R,
            approval: Box::new(want)
        }
    );

    pass(&mut i, D, 2);
    pass(&mut i, T, 3);
    assert!(
        DocKind::ALL
            .iter()
            .all(|d| st(&i, *d).gate == DocGate::Approved)
    );
    assert_eq!(i.status, Status::Specifying);
}

#[test]
fn submit_needs_draft_or_new_version() {
    let mut i = spec();
    assert_eq!(submit(&mut i, R, &H), bad_gate(DocGate::Missing));
    upload(&mut i, R, 1, &H).unwrap();
    submit(&mut i, R, &H).unwrap();
    assert_eq!(submit(&mut i, R, &H), bad_gate(DocGate::PendingReview));
    approve(&mut i, R, 1).unwrap();
    assert_eq!(submit(&mut i, R, &H), bad_gate(DocGate::Approved));
    // changes-requested on the current version: no new version yet.
    let s = &mut i.docs.as_mut().unwrap()[R as usize];
    s.gate = DocGate::ChangesRequested;
    s.changes_on = s.current;
    assert_eq!(submit(&mut i, R, &H), bad_gate(DocGate::ChangesRequested));
    // A version newer than the request may be submitted.
    i.docs.as_mut().unwrap()[R as usize].changes_on = Some(att(99));
    submit(&mut i, R, &H).unwrap();
    assert_eq!(st(&i, R).gate, DocGate::PendingReview);
}

#[test]
fn approve_needs_pending_review() {
    let mut i = spec();
    assert_eq!(approve(&mut i, R, 1), bad_gate(DocGate::Missing));
    upload(&mut i, R, 1, &H).unwrap();
    assert_eq!(approve(&mut i, R, 1), bad_gate(DocGate::Draft));
}

#[test]
fn order_r_then_d_then_t() {
    let mut i = spec();
    for (d, h) in [(R, 1), (D, 2), (T, 3)] {
        upload(&mut i, d, h, &H).unwrap();
        submit(&mut i, d, &H).unwrap();
    }
    assert_eq!(
        approve(&mut i, D, 2),
        Err(RuleError::DocOrder { doc: D, needs: R })
    );
    assert_eq!(
        approve(&mut i, T, 3),
        Err(RuleError::DocOrder { doc: T, needs: D })
    );
    approve(&mut i, R, 1).unwrap();
    assert_eq!(
        approve(&mut i, T, 3),
        Err(RuleError::DocOrder { doc: T, needs: D })
    );
    approve(&mut i, D, 2).unwrap();
    approve(&mut i, T, 3).unwrap();
}

#[test]
fn hash_must_match_current() {
    let mut i = spec();
    upload(&mut i, R, 1, &H).unwrap();
    submit(&mut i, R, &H).unwrap();
    assert_eq!(
        approve(&mut i, R, 2),
        Err(RuleError::DocHashMismatch { doc: R })
    );
    approve(&mut i, R, 1).unwrap();
}

#[test]
fn foreman_approves_auto_approve_docs_only() {
    let mut i = spec();
    upload(&mut i, R, 1, &fm()).unwrap();
    submit(&mut i, R, &fm()).unwrap();
    let human_only = Err(RuleError::HumanOnly {
        action: Action::ApproveDoc,
    });
    assert_eq!(
        approve_via(&mut i, R, 1, Via::AutoApprove, None, &fm()),
        human_only
    );
    for via in [Via::Ui, Via::Cli, Via::Migrated] {
        assert_eq!(approve_via(&mut i, R, 1, via, None, &fm()), human_only);
    }
    assert_eq!(
        approve_via(&mut i, R, 1, Via::Verbal, None, &fm()),
        Err(RuleError::QuoteRequired)
    );
    i.auto_approve = Some(DocSet::NONE.with(R));
    approve_via(&mut i, R, 1, Via::AutoApprove, None, &fm()).unwrap();
    let a = st(&i, R).approval.clone().unwrap();
    assert_eq!(
        (a.by, a.via, a.quote),
        (Approver::Foreman, Via::AutoApprove, None)
    );
}

#[test]
fn verbal_approval_records_quote() {
    let mut i = spec();
    upload(&mut i, R, 1, &H).unwrap();
    submit(&mut i, R, &H).unwrap();
    approve_via(&mut i, R, 1, Via::Verbal, Some("ship it"), &fm()).unwrap();
    let a = st(&i, R).approval.clone().unwrap();
    assert_eq!((a.by, a.via), (Approver::Human, Via::Verbal));
    assert_eq!(a.quote.as_deref(), Some("ship it"));
    assert_eq!(a.hash, ContentHash([1; 32]));
}

#[test]
fn human_vias_and_other_actors() {
    let mut i = spec();
    for actor in [as_(), rv(), qa(), ag(), SYS] {
        assert!(matches!(
            approve(&mut i, R, 1),
            Err(RuleError::DocGateInvalid { .. })
        ));
        upload(&mut i, R, 1, &H).unwrap();
        submit(&mut i, R, &H).unwrap();
        assert!(matches!(
            approve_via(&mut i, R, 1, Via::Ui, None, &actor),
            Err(RuleError::ActorNotAllowed {
                action: Action::ApproveDoc,
                ..
            })
        ));
        // Reset R for the next actor.
        i = spec();
    }
    for (via, quote) in [
        (Via::Ui, None),
        (Via::Cli, None),
        (Via::Verbal, Some("ship it")),
    ] {
        let mut i = spec();
        upload(&mut i, R, 1, &H).unwrap();
        submit(&mut i, R, &H).unwrap();
        approve_via(&mut i, R, 1, via, quote, &H).unwrap();
        assert_eq!(st(&i, R).approval.as_ref().unwrap().via, via);
    }
    let mut i = spec();
    upload(&mut i, R, 1, &H).unwrap();
    submit(&mut i, R, &H).unwrap();
    // R8.7: verbal needs the quote, auto-approve takes none.
    assert_eq!(
        approve_via(&mut i, R, 1, Via::Verbal, None, &H),
        Err(RuleError::QuoteRequired)
    );
    i.auto_approve = Some(DocSet::NONE.with(R));
    assert_eq!(
        approve_via(&mut i, R, 1, Via::AutoApprove, Some("ok"), &fm()),
        Err(RuleError::QuoteNotAllowed)
    );
    assert!(matches!(
        approve_via(&mut i, R, 1, Via::AutoApprove, None, &H),
        Err(RuleError::ActorNotAllowed { .. })
    ));
    // migrate D1: `migrated` is written only by the migrate route.
    assert!(matches!(
        approve_via(&mut i, R, 1, Via::Migrated, None, &H),
        Err(RuleError::ActorNotAllowed { .. })
    ));
}

#[test]
fn upload_and_submit_actors() {
    let mut i = spec();
    for actor in [rv(), qa(), ag(), SYS] {
        assert!(matches!(
            upload(&mut i, R, 1, &actor),
            Err(RuleError::ActorNotAllowed {
                action: Action::UploadDoc,
                ..
            })
        ));
    }
    upload(&mut i, R, 1, &as_()).unwrap();
    assert!(matches!(
        submit(&mut i, R, &rv()),
        Err(RuleError::ActorNotAllowed {
            action: Action::SubmitDoc,
            ..
        })
    ));
}

#[test]
fn upload_shape() {
    let mut i = spec();
    let mut f = md(1);
    f.media = MediaType::Other("text/plain".into());
    f.lines = None;
    assert_eq!(
        run(&mut i, CommandKind::UploadDoc { doc: R, file: f }, &H),
        Err(RuleError::NotMarkdown)
    );
}

/// Doc commands are Spec-only for every actor, before the actor rules (R2.1, R19.5).
#[test]
fn doc_commands_are_spec_only() {
    for (_, actor) in role_pool() {
        let mut one_off = fixture(ItemType::OneOff, Status::InProgress);
        let only = |action| Err(RuleError::SpecOnly { action });
        assert_eq!(upload(&mut one_off, R, 1, &actor), only(Action::UploadDoc));
        assert_eq!(submit(&mut one_off, R, &actor), only(Action::SubmitDoc));
        let r = approve_via(&mut one_off, R, 1, Via::Ui, None, &actor);
        assert_eq!(r, only(Action::ApproveDoc));
    }
}

#[test]
fn edit_after_approval_resets() {
    let mut i = spec();
    pass(&mut i, R, 1);
    let old = st(&i, R).current.unwrap();
    let previous = st(&i, R).approval.clone().unwrap();
    upload(&mut i, R, 2, &as_()).unwrap();
    let s = st(&i, R);
    assert_eq!(s.gate, DocGate::Draft);
    assert_eq!(s.approval, None);
    assert_ne!(s.current, Some(old));
    assert_eq!(
        *last_op(&i),
        Op::DocReset {
            doc: R,
            previous: Box::new(previous)
        }
    );
    assert_eq!(i.status, Status::Specifying);
    // Both versions stay as attachments.
    assert_eq!(i.attachments.len(), 2);
    // Old hash no longer approves.
    submit(&mut i, R, &H).unwrap();
    assert_eq!(
        approve(&mut i, R, 1),
        Err(RuleError::DocHashMismatch { doc: R })
    );
    approve(&mut i, R, 2).unwrap();
}

#[test]
fn invalid_tasks_refused_at_submit() {
    use pernix_rules::tasks::plan_check;
    let invalid = |r: Result<(), DagRefusal>| match r {
        Err(DagRefusal::TasksInvalid { errors, first }) => (errors, first),
        other => panic!("{other:?}"),
    };
    // Structure errors (R2.1) are listed; agent hints are not checked at submit.
    let (errors, first) = invalid(plan_check(
        b"- [ ] 1 a\n  - Deps: 2\n- [ ] 1 b\n  - Agent: nobody\n",
    ));
    assert_eq!(errors, 2);
    let msgs: Vec<&str> = first.iter().map(|i| &*i.message).collect();
    assert_eq!(msgs, ["duplicate coord 1", "task 1: unknown dep 2"]);
    assert!(first.iter().all(|i| i.level == IssueLevel::Error));
    // Shared files without a dep path (R2.2).
    let (errors, _) = invalid(plan_check(
        b"- [ ] 1 a\n  - Files: f\n- [ ] 2 b\n  - Files: f\n",
    ));
    assert_eq!(errors, 1);
    // Invalid UTF-8 and an empty plan.
    assert_eq!(invalid(plan_check(&[0xff])).0, 1);
    assert_eq!(invalid(plan_check(b"# Tasks\n")).0, 1);
    // Warnings pass: a chain deeper than 10, an unknown agent (no matrix at submit).
    let deep: String = (2..=12)
        .map(|i| format!("- [ ] {i} t\n  - Deps: {}\n", i - 1))
        .fold("- [ ] 1 t\n  - Agent: nobody\n".to_string(), |s, t| s + &t);
    assert_eq!(plan_check(deep.as_bytes()), Ok(()));
    // At most 20 issues travel; the count is exact.
    let many: String = (0..30).map(|_| "- [ ] 1 dup\n").collect();
    let (errors, first) = invalid(plan_check(many.as_bytes()));
    assert_eq!((errors, first.len()), (29, 20));
}

fn run_default(
    item: &mut Item,
    kind: CommandKind,
    actor: &Actor,
    default: bool,
) -> Result<(), RuleError> {
    let mut b = VecBoard::of(&[&*item]);
    b.auto_approve_default = default;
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

/// auto-approve-default R3.4, R4.3: FM `ApproveDoc --via auto-approve` and `RequestChanges`
/// follow the resolved set: own set, else the default.
#[test]
fn fm_approve_follows_resolved() {
    let human_only = |action| Err(RuleError::HumanOnly { action });
    // (own, default, FM may approve Requirements)
    for (own, default, ok) in [
        (None, true, true),
        (None, false, false),
        (Some(DocSet::ALL), false, true),
        (Some(DocSet::NONE), true, false),
        (Some(DocSet::NONE.with(R)), false, true),
        (Some(DocSet::NONE.with(D)), true, false),
    ] {
        let label = format!("{own:?} {default}");
        let mut i = spec();
        i.auto_approve = own;
        upload(&mut i, R, 1, &H).unwrap();
        submit(&mut i, R, &H).unwrap();
        let approve = CommandKind::ApproveDoc {
            doc: R,
            hash: ContentHash([1; 32]),
            via: Via::AutoApprove,
            quote: None,
        };
        let v1 = i.attachments.last().unwrap().id;
        let note = CommandKind::AddNote {
            target: v1,
            lines: LineRange { start: 1, end: 1 },
            body: "fix this".into(),
        };
        run_default(&mut i, note, &fm(), default).unwrap();
        let request = CommandKind::RequestChanges { target: v1 };
        if ok {
            let mut j = i.clone();
            run_default(&mut j, request, &fm(), default).unwrap();
            assert_eq!(st(&j, R).gate, DocGate::ChangesRequested, "{label}");
            run_default(&mut i, approve, &fm(), default).unwrap();
            let a = st(&i, R).approval.clone().unwrap();
            assert_eq!(
                (a.by, a.via),
                (Approver::Foreman, Via::AutoApprove),
                "{label}"
            );
        } else {
            assert_eq!(
                run_default(&mut i, request, &fm(), default),
                human_only(Action::RequestChanges),
                "{label}"
            );
            assert_eq!(
                run_default(&mut i, approve, &fm(), default),
                human_only(Action::ApproveDoc),
                "{label}"
            );
        }
    }
}
