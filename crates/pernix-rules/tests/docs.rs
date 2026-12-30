//! Doc gates: upload, submit, ordered hash-bound approval, reset on edit (R8); test cases on a
//! Spec and a Task (R3).

mod support;

use pernix_model::docs::Outdated;
use pernix_model::*;
use pernix_rules::{Ctx, Inputs, MoveVerdict, apply, moves};
use support::*;

use DocKind::{Design as D, Requirements as R, Tasks as T, TestCases as TC};

/// Spec item in Specifying with four missing docs and an empty Auto Approve set.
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
    let cases = (doc == DocKind::TestCases).then(|| Box::from([Box::from("TC1")]));
    run(
        item,
        CommandKind::UploadDoc {
            doc,
            file: md(h),
            cases,
        },
        actor,
    )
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
    pass(&mut i, DocKind::TestCases, 4);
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
    // The R4-2 test-cases gate has its own test (`tasks_wait_for_test_cases`).
    i.docs.as_mut().unwrap()[TC as usize].gate = DocGate::Approved;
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

/// R4-2: on a Spec that runs QA, `tasks` is submitted and approved only after `test-cases`.
#[test]
fn tasks_wait_for_test_cases() {
    let mut i = spec();
    pass(&mut i, R, 1);
    pass(&mut i, D, 2);
    upload(&mut i, T, 3, &as_()).unwrap();
    let wait = Err(RuleError::DocOrder { doc: T, needs: TC });
    assert_eq!(submit(&mut i, T, &as_()), wait);
    upload(&mut i, TC, 4, &as_()).unwrap();
    submit(&mut i, TC, &as_()).unwrap();
    assert_eq!(submit(&mut i, T, &as_()), wait);
    approve(&mut i, TC, 4).unwrap();
    submit(&mut i, T, &as_()).unwrap();
    // Approval holds the same gate: test cases sent back after the submit.
    i.docs.as_mut().unwrap()[TC as usize].gate = DocGate::ChangesRequested;
    assert_eq!(approve(&mut i, T, 3), wait);
    i.docs.as_mut().unwrap()[TC as usize].gate = DocGate::Approved;
    approve(&mut i, T, 3).unwrap();

    // QA skipped: no test-cases doc, tasks go on after design.
    let mut s = spec();
    s.skips = Skips::NONE.with(Stage::Qa);
    pass(&mut s, R, 1);
    pass(&mut s, D, 2);
    pass(&mut s, T, 3);
}

/// Notes on `doc`'s current version, then request changes, as H (R8.9).
fn send_back(item: &mut Item, doc: DocKind) {
    let target = st(item, doc).current.unwrap();
    let kind = CommandKind::AddNote {
        target: Some(target),
        lines: LineRange { start: 1, end: 1 },
        body: "fix this".into(),
        quote: None,
    };
    run(item, kind, &H).unwrap();
    run(
        item,
        CommandKind::RequestChanges {
            target: Some(target),
            note: None,
        },
        &H,
    )
    .unwrap();
}

/// F4: after a QA `fail:case` a new tasks version goes through while test cases are redone.
/// F3: a design or test-cases send-back outside QA gates tasks on test cases again.
#[test]
fn tasks_skip_the_gate_only_after_a_qa_fail_case() {
    let wait = Err(RuleError::DocOrder { doc: T, needs: TC });
    let approved = || {
        let mut i = spec();
        pass(&mut i, R, 1);
        pass(&mut i, D, 2);
        pass(&mut i, TC, 4);
        pass(&mut i, T, 3);
        i
    };

    // Test cases sent back outside QA.
    let mut i = approved();
    send_back(&mut i, TC);
    upload(&mut i, T, 5, &as_()).unwrap();
    assert_eq!(submit(&mut i, T, &as_()), wait);

    // QA fail:case sends the test cases back: tasks go on.
    let mut q = approved();
    q.status = Status::Qa;
    let b = VecBoard::of(&[&q]);
    let kind = CommandKind::RecordRun {
        report: md(9),
        head: sha(2),
        cases: Box::from([CaseResult {
            case: "TC1".into(),
            outcome: CaseOutcome::Fail(FailClass::Case),
            waiver: None,
        }]),
    };
    let c = Ctx {
        now: NOW,
        entropy: &[0xB0; 5],
        board: &b,
        cap: CAP,
        channel: Channel::Ui,
    };
    apply(&mut q, cmd("qa", kind), &qa(), &c).unwrap();
    assert_eq!(st(&q, TC).gate, DocGate::ChangesRequested);
    upload(&mut q, T, 5, &as_()).unwrap();
    submit(&mut q, T, &as_()).unwrap();

    // Design sent back after that, outside QA: tasks wait again.
    send_back(&mut q, D);
    upload(&mut q, T, 6, &as_()).unwrap();
    assert_eq!(submit(&mut q, T, &as_()), wait);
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
        run(
            &mut i,
            CommandKind::UploadDoc {
                doc: R,
                file: f,
                cases: None
            },
            &H
        ),
        Err(RuleError::NotMarkdown)
    );
}

/// R3.1, R3.4, R3.5: which docs a type holds, for every actor, before the actor rules (R19.5).
/// Spec: all four, test cases only with QA; Task: test cases only, only with QA declared yes;
/// Spike: none.
#[test]
fn allowed_matrix() {
    let spec_only = |action| Err(RuleError::SpecOnly { action });
    let none = Err(RuleError::NoTestCases);
    for (_, actor) in role_pool() {
        for (ty, needs_qa, skip_qa) in [
            (ItemType::Task, Some(true), false),
            (ItemType::Task, Some(false), true),
            (ItemType::Task, None, false),
            (ItemType::Spec, None, true),
            (ItemType::Spike, None, true),
        ] {
            let mut i = fixture(ty, Status::InProgress);
            i.needs_qa = needs_qa;
            if skip_qa {
                i.skips = i.skips.with(Stage::Qa);
            }
            for doc in DocKind::ALL {
                let want = match (ty, doc) {
                    (ItemType::Spike, _) | (ItemType::Task, R | D | T) => {
                        spec_only(Action::UploadDoc)
                    }
                    (_, TC) if skip_qa || ty == ItemType::Task && needs_qa != Some(true) => {
                        none.clone()
                    }
                    // Allowed: the actor rules decide.
                    _ => continue,
                };
                assert_eq!(upload(&mut i, doc, 1, &actor), want, "{ty:?} {doc:?}");
                let sub = want.map_err(|e| match e {
                    RuleError::SpecOnly { .. } => RuleError::SpecOnly {
                        action: Action::SubmitDoc,
                    },
                    e => e,
                });
                assert_eq!(submit(&mut i, doc, &actor), sub, "{ty:?} {doc:?}");
            }
        }
    }
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let r = approve_via(&mut i, R, 1, Via::Ui, None, &H);
    assert_eq!(r, spec_only(Action::ApproveDoc));
}

/// R3.3: a Spec's test cases need Design approved; a Task's need nothing.
#[test]
fn test_cases_order() {
    let mut i = spec();
    for (d, h) in [(R, 1), (D, 2), (TC, 4)] {
        upload(&mut i, d, h, &H).unwrap();
        submit(&mut i, d, &H).unwrap();
    }
    approve(&mut i, R, 1).unwrap();
    assert_eq!(
        approve(&mut i, TC, 4),
        Err(RuleError::DocOrder { doc: TC, needs: D })
    );
    approve(&mut i, D, 2).unwrap();
    approve(&mut i, TC, 4).unwrap();
    assert_eq!(st(&i, TC).cases.as_deref(), Some(&[Box::from("TC1")][..]));

    // A Task gets its slot on first upload and approves it on its own.
    let mut t = fixture(ItemType::Task, Status::InProgress);
    t.docs = None;
    pass(&mut t, TC, 4);
    let docs = t.docs.as_deref().unwrap();
    assert_eq!(docs[TC as usize].gate, DocGate::Approved);
    assert!(
        [R, D, T]
            .iter()
            .all(|d| docs[*d as usize] == DocState::default())
    );
}

/// R5.1: a test-cases upload carries the ids the engine parsed; a new version replaces them.
#[test]
fn test_cases_upload_needs_ids() {
    let mut i = spec();
    for cases in [None, Some(Box::from([]))] {
        let k = CommandKind::UploadDoc {
            doc: TC,
            file: md(1),
            cases,
        };
        assert_eq!(run(&mut i, k, &H), Err(RuleError::CasesInvalid { line: 1 }));
    }
    let k = CommandKind::UploadDoc {
        doc: TC,
        file: md(2),
        cases: Some(Box::from([Box::from("TC1"), Box::from("TC2")])),
    };
    run(&mut i, k, &H).unwrap();
    assert_eq!(st(&i, TC).cases.as_ref().map(|c| c.len()), Some(2));
    upload(&mut i, TC, 3, &H).unwrap();
    assert_eq!(st(&i, TC).cases.as_ref().map(|c| c.len()), Some(1));
    // Other docs never store ids.
    let k = CommandKind::UploadDoc {
        doc: R,
        file: md(4),
        cases: Some(Box::from([Box::from("TC1")])),
    };
    run(&mut i, k, &H).unwrap();
    assert_eq!(st(&i, R).cases, None);
}

/// R3.6: a Task's resolved Auto Approve is its test cases or none; FM approves them when it
/// holds them.
#[test]
fn task_auto_approve_test_cases() {
    for (own, default, ok) in [
        (None, true, true),
        (None, false, false),
        (Some(DocSet::NONE.with(TC)), false, true),
        (Some(DocSet::NONE), true, false),
    ] {
        let mut t = fixture(ItemType::Task, Status::InProgress);
        t.docs = None;
        t.auto_approve = own;
        upload(&mut t, TC, 1, &H).unwrap();
        submit(&mut t, TC, &H).unwrap();
        let k = CommandKind::ApproveDoc {
            doc: TC,
            hash: ContentHash([1; 32]),
            via: Via::AutoApprove,
            quote: None,
        };
        let got = run_default(&mut t, k, &fm(), default);
        let want = if ok {
            Ok(())
        } else {
            Err(RuleError::HumanOnly {
                action: Action::ApproveDoc,
            })
        };
        assert_eq!(got, want, "{own:?} {default}");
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
            target: Some(v1),
            lines: LineRange { start: 1, end: 1 },
            body: "fix this".into(),
            quote: None,
        };
        run_default(&mut i, note, &fm(), default).unwrap();
        let request = CommandKind::RequestChanges {
            target: Some(v1),
            note: None,
        };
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

/// R7.1: a new version of an earlier doc sends a waiting later doc back to draft.
#[test]
fn new_requirements_send_waiting_design_back() {
    let mut i = spec();
    pass(&mut i, R, 1);
    upload(&mut i, D, 2, &as_()).unwrap();
    submit(&mut i, D, &as_()).unwrap();
    assert_eq!(st(&i, D).gate, DocGate::PendingReview);
    upload(&mut i, R, 3, &as_()).unwrap();
    assert_eq!(st(&i, D).gate, DocGate::Draft);
}

/// Requirements and design approved, then new requirements: the design asks for one decision.
fn asking() -> Item {
    let mut i = spec();
    pass(&mut i, R, 1);
    pass(&mut i, D, 2);
    upload(&mut i, R, 3, &as_()).unwrap();
    i
}

fn decide(
    item: &mut Item,
    doc: DocKind,
    fits: bool,
    reason: &str,
    actor: &Actor,
) -> Result<(), RuleError> {
    run(
        item,
        CommandKind::DecideDoc {
            doc,
            fits,
            reason: reason.into(),
        },
        actor,
    )
}

fn held(doc: DocKind, by: DocKind) -> RuleError {
    RuleError::DocDecisionOpen {
        item: id(1),
        doc,
        by,
    }
}

/// R7.2: a new version of an approved doc's earlier doc keeps the approval and asks once.
#[test]
fn approved_later_doc_asks_once() {
    let i = asking();
    assert_eq!(st(&i, D).gate, DocGate::Approved);
    assert_eq!(st(&i, D).outdated, Some(Outdated { by: R, at: NOW }));
    assert_eq!(
        *last_op(&i),
        Op::DocOutdated {
            doc: D,
            by: R,
            asked: true
        }
    );
    // The changed doc has no decision of its own.
    assert_eq!(st(&i, R).outdated, None);
}

/// R7.6: while the decision is open, the later doc is refused; the change of the earlier doc is
/// never refused (R7.6, uploads are not held).
#[test]
fn open_decision_holds_later_submit_and_move() {
    let mut i = asking();
    upload(&mut i, TC, 4, &as_()).unwrap();
    assert_eq!(submit(&mut i, TC, &as_()), Err(held(D, R)));
    upload(&mut i, R, 5, &as_()).unwrap();
    assert_eq!(st(&i, D).outdated, Some(Outdated { by: R, at: NOW }));

    let mut i = asking();
    assert_eq!(
        run(&mut i, mv_unquoted(Status::InProgress), &as_()),
        Err(held(D, R))
    );
    // The human's move is not held (R7.6).
    let r = run(&mut i, mv(Status::InProgress), &H);
    assert!(
        !matches!(r, Err(RuleError::DocDecisionOpen { .. })),
        "{r:?}"
    );
}

/// R7.4, R7.9: "still fits" keeps the approval and clears the decision; the answer is in history.
#[test]
fn decision_fits_keeps_approval() {
    let mut i = asking();
    decide(&mut i, D, true, "still fits", &as_()).unwrap();
    assert_eq!(st(&i, D).outdated, None);
    assert_eq!(st(&i, D).gate, DocGate::Approved);
    assert_eq!(
        *last_op(&i),
        Op::DocDecided {
            doc: D,
            fits: true,
            reason: "still fits".into()
        }
    );
    // The decision is gone: no later doc is held any more.
    upload(&mut i, TC, 4, &as_()).unwrap();
    submit(&mut i, TC, &as_()).unwrap();
}

/// R7.8: "it matters" puts the doc back to draft; `DocDecided` comes before its `DocReset`.
#[test]
fn decision_matters_resets_the_doc() {
    let mut i = asking();
    let current = st(&i, D).current;
    decide(&mut i, D, false, "changed the design", &as_()).unwrap();
    let s = st(&i, D);
    assert_eq!(
        (s.gate, s.approval.clone(), s.outdated),
        (DocGate::Draft, None, None)
    );
    assert_eq!(s.current, current);
    let h = i.history.as_slice();
    let n = h.len();
    assert!(matches!(
        h[n - 2].op,
        Op::DocDecided {
            doc: D,
            fits: false,
            ..
        }
    ));
    assert!(matches!(h[n - 1].op, Op::DocReset { doc: D, .. }));
    // The same version may be submitted again.
    submit(&mut i, D, &as_()).unwrap();
    assert_eq!(st(&i, D).gate, DocGate::PendingReview);
}

/// R7.5: a blank reason, the human, and a doc with no open decision are refused.
#[test]
fn decision_refusals() {
    let mut i = asking();
    assert!(decide(&mut i, D, true, "  ", &as_()).is_err());
    assert_eq!(
        decide(&mut i, D, true, "why", &H),
        Err(RuleError::ActorNotAllowed {
            role: Role::H,
            action: Action::DecideDoc,
        })
    );
    assert_eq!(
        decide(&mut i, R, true, "why", &as_()),
        Err(RuleError::NoDocDecision { doc: R })
    );
    decide(&mut i, D, true, "why", &as_()).unwrap();
    assert_eq!(
        decide(&mut i, D, true, "why", &as_()),
        Err(RuleError::NoDocDecision { doc: D })
    );
}

/// R7.10: a second change of the earlier doc while the decision is open leaves one decision,
/// for the newest version.
#[test]
fn newer_change_replaces_the_open_decision() {
    let mut i = asking();
    upload(&mut i, R, 6, &as_()).unwrap();
    assert_eq!(st(&i, D).outdated, Some(Outdated { by: R, at: NOW }));
    assert_eq!(
        *last_op(&i),
        Op::DocOutdated {
            doc: D,
            by: R,
            asked: true
        }
    );
}

/// R7.11: the coordinator replaced while the decision is open: the new one answers, and it
/// counts.
#[test]
fn replaced_coordinator_answers_the_decision() {
    let mut i = asking();
    let mut new = as_agent();
    new.handle = pernix_model::text::parse_handle("term_e0").unwrap();
    i.actors.push(new);
    i.assignee = Assignee::Agent(u16::try_from(i.actors.len() - 1).unwrap());
    decide(&mut i, D, true, "fits", &Actor::Agent(new)).unwrap();
    assert_eq!(st(&i, D).outdated, None);
}

/// R7.12: an item from before this rule: requirements newer than the approved design and no
/// `outdated` field. Tasks go on, and no decision can be given.
#[test]
fn old_items_have_no_decision() {
    let mut i = spec();
    pass(&mut i, R, 1);
    pass(&mut i, D, 2);
    upload(&mut i, R, 3, &as_()).unwrap();
    i.docs.as_mut().unwrap()[D as usize].outdated = None;
    upload(&mut i, TC, 4, &as_()).unwrap();
    submit(&mut i, TC, &as_()).unwrap();
    assert_eq!(
        decide(&mut i, D, true, "why", &as_()),
        Err(RuleError::NoDocDecision { doc: D })
    );
}

/// R7.1, R7.2 after a QA `fail:case`: new test cases sent for review, then new requirements.
/// The test cases go back to draft, and `tasks` stays refused (F4 and the qa rule of C5).
#[test]
fn tasks_refused_after_qa_fail_case_and_new_requirements() {
    let approved = || {
        let mut i = spec();
        pass(&mut i, R, 1);
        pass(&mut i, D, 2);
        pass(&mut i, TC, 4);
        pass(&mut i, T, 3);
        i.status = Status::Qa;
        i
    };
    let mut q = approved();
    let fail = CommandKind::RecordRun {
        report: md(9),
        head: sha(2),
        cases: Box::from([CaseResult {
            case: "TC1".into(),
            outcome: CaseOutcome::Fail(FailClass::Case),
            waiver: None,
        }]),
    };
    run(&mut q, fail, &qa()).unwrap();
    upload(&mut q, TC, 5, &as_()).unwrap();
    submit(&mut q, TC, &as_()).unwrap();
    upload(&mut q, R, 6, &as_()).unwrap();
    assert_eq!(st(&q, TC).gate, DocGate::Draft);
    assert_eq!(
        *last_op(&q),
        Op::DocOutdated {
            doc: T,
            by: R,
            asked: true
        }
    );
    upload(&mut q, T, 7, &as_()).unwrap();
    assert_eq!(
        submit(&mut q, T, &as_()),
        Err(RuleError::DocOrder { doc: T, needs: TC })
    );
}

/// R7.8: `--matters` on test cases right after a QA run does not read as a QA reset: `tasks`
/// stays gated on test cases.
#[test]
fn matters_after_qa_run_does_not_pass_tasks() {
    let mut i = spec();
    pass(&mut i, R, 1);
    pass(&mut i, D, 2);
    pass(&mut i, TC, 4);
    pass(&mut i, T, 3);
    i.status = Status::Qa;
    upload(&mut i, R, 6, &as_()).unwrap();
    let pass_run = CommandKind::RecordRun {
        report: md(9),
        head: sha(2),
        cases: Box::from([CaseResult {
            case: "TC1".into(),
            outcome: CaseOutcome::Pass,
            waiver: None,
        }]),
    };
    run(&mut i, pass_run, &qa()).unwrap();
    decide(&mut i, TC, false, "changed the cases", &as_()).unwrap();
    upload(&mut i, T, 7, &as_()).unwrap();
    assert_eq!(
        submit(&mut i, T, &as_()),
        Err(RuleError::DocOrder { doc: T, needs: TC })
    );
}

/// R7.6: the human's word is never held: a verbal approval and a move with the quote pass the
/// open decision; the same move without the quote is held.
#[test]
fn quoted_move_and_verbal_approval_are_not_held() {
    let mut i = asking();
    assert_eq!(
        run(&mut i, mv_unquoted(Status::InProgress), &as_()),
        Err(held(D, R))
    );
    assert_eq!(
        approve_via(&mut i, TC, 4, Via::Verbal, Some("ship it"), &fm()),
        Err(RuleError::DocGateInvalid {
            doc: TC,
            gate: DocGate::Missing,
        })
    );
    // Past the hold, the move stops at its preconditions: requirements are a new draft.
    let r = run(&mut i, mv(Status::InProgress), &as_());
    assert!(
        !matches!(r, Err(RuleError::DocDecisionOpen { .. })),
        "{r:?}"
    );
    // `moves` offers that same move with the quote as an input.
    let b = VecBoard::of(&[&i]);
    let all = moves(&i, &as_(), &b, CAP);
    let m = all.iter().find(|m| m.to == Status::InProgress).unwrap();
    assert!(
        matches!(
            &m.verdict,
            MoveVerdict::Rejected { error: RuleError::Preconditions(_), needs }
                if needs.contains(Inputs::QUOTE)
        ),
        "{m:?}"
    );
}

/// R7.11: an open decision does not hold the start to Specifying: the new coordinator answers it.
#[test]
fn open_decision_does_not_hold_the_start_to_specifying() {
    let mut i = asking();
    i.status = Status::Planned;
    i.assignee = Assignee::None;
    i.assignments.clear();
    run(&mut i, CommandKind::Start(start_args()), &fm()).unwrap();
    assert_eq!(i.status, Status::Specifying);
    assert_eq!(st(&i, D).outdated, Some(Outdated { by: R, at: NOW }));
}

/// R7.6: with QA skipped the item holds no test cases, so they ask for no decision and hold
/// nothing, whether QA is skipped before or after the new requirements.
#[test]
fn skipped_test_cases_hold_nothing() {
    for skip_first in [true, false] {
        let mut i = spec();
        pass(&mut i, R, 1);
        pass(&mut i, D, 2);
        pass(&mut i, TC, 4);
        if skip_first {
            i.skips = Skips::NONE.with(Stage::Qa);
        }
        upload(&mut i, R, 5, &as_()).unwrap();
        i.skips = Skips::NONE.with(Stage::Qa);
        assert_eq!(st(&i, TC).outdated.is_none(), skip_first);
        decide(&mut i, D, true, "fits", &as_()).unwrap();
        let r = run(&mut i, mv_unquoted(Status::InProgress), &as_());
        assert!(matches!(r, Err(RuleError::Preconditions(_))), "{r:?}");
    }
}

/// R7.13: a new version of the doc itself, or changes requested on it, ends its open decision.
#[test]
fn new_version_of_the_doc_ends_its_decision() {
    let mut i = asking();
    upload(&mut i, D, 7, &as_()).unwrap();
    assert_eq!((st(&i, D).gate, st(&i, D).outdated), (DocGate::Draft, None));
    // So do changes requested on it.
    let mut i = asking();
    send_back(&mut i, D);
    assert_eq!(
        (st(&i, D).gate, st(&i, D).outdated),
        (DocGate::ChangesRequested, None)
    );
}
