//! One case per (row, precondition): take the passing fixture, break one fact, expect the
//! named `PreFailure` with exactly that bit in `failed` (R5, R5.7, R20.2). Plus move effects.

mod support;

use pernix_model::*;
use pernix_rules::{Applied, apply, create, flags};
use support::*;

/// Applies `kind` and asserts a precondition failure of `row` with only `pre` failed.
fn expect_pre(
    item: &mut Item,
    actor: &Actor,
    kind: CommandKind,
    board: &VecBoard,
    row: RowId,
    pre: Pre,
    primary: PreFailure,
) {
    let before = item.clone();
    match apply(item, cmd("k1", kind), actor, &ctx(board)) {
        Err(RuleError::Preconditions(r)) => {
            assert_eq!(r.row, row, "{pre:?}");
            assert_eq!(r.failed, PreSet::of(pre), "{pre:?}");
            assert!(r.checked.contains(pre));
            assert_eq!(r.primary, primary, "{pre:?}");
        }
        other => panic!("{row:?} {pre:?}: {other:?}"),
    }
    assert_eq!(*item, before);
}

fn spec(status: Status) -> Item {
    fixture(ItemType::Spec, status)
}
fn one(status: Status) -> Item {
    fixture(ItemType::Task, status)
}
fn start() -> CommandKind {
    CommandKind::Start(start_args())
}
fn no_board() -> VecBoard {
    VecBoard::default()
}
fn bare(to: Status) -> CommandKind {
    CommandKind::Move(MoveArgs {
        to,
        reason: None,
        quote: None,
        superseded_by: None,
        pr: Some(7),
    })
}
fn unapprove(item: &mut Item, doc: DocKind) {
    item.docs.as_mut().unwrap()[doc as usize].gate = DocGate::Draft;
}

fn expect_create(args: CreateItem, actor: &Actor, row: RowId, pre: Pre, primary: PreFailure) {
    match create(args, key("c1"), actor, &ctx(&no_board())) {
        Err(RuleError::Preconditions(r)) => {
            assert_eq!(
                (r.row, r.failed, r.primary),
                (row, PreSet::of(pre), primary)
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn t1_t2_creation() {
    let draft = |f: fn(&mut CreateItem)| {
        let mut a = create_args(ItemType::Task, Status::Draft);
        f(&mut a);
        a
    };
    let planned = |f: fn(&mut CreateItem)| {
        let mut a = create_args(ItemType::Task, Status::Planned);
        f(&mut a);
        a
    };
    expect_create(
        draft(|a| a.title = "   ".into()),
        &H,
        RowId::T1,
        Pre::TitleValid,
        PreFailure::TitleInvalid,
    );
    expect_create(
        planned(|a| a.title = "x".repeat(121).into()),
        &H,
        RowId::T2,
        Pre::TitleValid,
        PreFailure::TitleInvalid,
    );
    expect_create(
        planned(|a| a.description = " ".into()),
        &H,
        RowId::T2,
        Pre::DescriptionSet,
        PreFailure::DescriptionMissing,
    );
    expect_create(
        planned(|a| a.agent = pernix_model::AgentName::new("nope")),
        &H,
        RowId::T2,
        Pre::AgentSet,
        PreFailure::AgentMissing,
    );
    expect_create(
        planned(|a| a.model = None),
        &H,
        RowId::T2,
        Pre::ModelSet,
        PreFailure::ModelMissing,
    );
    expect_create(
        planned(|a| {
            a.quote = None;
            a.category = Some(Category::Bug);
        }),
        &fm(),
        RowId::T2,
        Pre::HumanQuote,
        PreFailure::QuoteRequired,
    );
    // H needs no quote.
    assert!(
        create(
            planned(|a| a.quote = None),
            key("c1"),
            &H,
            &ctx(&no_board())
        )
        .is_ok()
    );
}

#[test]
fn t3_draft_to_planned() {
    let b = no_board();
    let to = Status::Planned;
    let mut i = one(Status::Draft);
    i.title = " ".into();
    expect_pre(
        &mut i,
        &H,
        mv(to),
        &b,
        RowId::T3,
        Pre::TitleValid,
        PreFailure::TitleInvalid,
    );
    let mut i = one(Status::Draft);
    i.description = "".into();
    expect_pre(
        &mut i,
        &H,
        mv(to),
        &b,
        RowId::T3,
        Pre::DescriptionSet,
        PreFailure::DescriptionMissing,
    );
    let mut i = one(Status::Draft);
    i.agent = pernix_model::AgentName::new("nope");
    expect_pre(
        &mut i,
        &H,
        mv(to),
        &b,
        RowId::T3,
        Pre::AgentSet,
        PreFailure::AgentMissing,
    );
    let mut i = one(Status::Draft);
    i.model = None;
    expect_pre(
        &mut i,
        &H,
        mv(to),
        &b,
        RowId::T3,
        Pre::ModelSet,
        PreFailure::ModelMissing,
    );
    let mut i = one(Status::Draft);
    expect_pre(
        &mut i,
        &fm(),
        bare(to),
        &b,
        RowId::T3,
        Pre::HumanQuote,
        PreFailure::QuoteRequired,
    );
    // Human go recorded.
    let mut i = one(Status::Draft);
    i.human_go = false;
    apply(&mut i, cmd("k1", mv(to)), &fm(), &ctx(&b)).unwrap();
    assert!(i.human_go);
}

#[test]
fn t4_t5_start() {
    for (ty, row) in [(ItemType::Spec, RowId::T4), (ItemType::Task, RowId::T5)] {
        let mut b = no_board();
        let to = if ty == ItemType::Spec {
            Status::Specifying
        } else {
            Status::InProgress
        };
        let mut i = fixture(ty, Status::Planned);
        expect_pre(
            &mut i,
            &H,
            mv(to),
            &b,
            row,
            Pre::AssigneeResolved,
            PreFailure::AssigneeRequired,
        );
        let mut i = fixture(ty, Status::Planned);
        i.agent = pernix_model::AgentName::new("nope");
        expect_pre(
            &mut i,
            &H,
            start(),
            &b,
            row,
            Pre::AgentSet,
            PreFailure::AgentMissing,
        );
        let mut i = fixture(ty, Status::Planned);
        i.model = None;
        expect_pre(
            &mut i,
            &H,
            start(),
            &b,
            row,
            Pre::ModelSet,
            PreFailure::ModelMissing,
        );

        let blocker = b.add(5, Status::InProgress);
        let mut i = fixture(ty, Status::Planned);
        i.deps.push(Dependency {
            target: blocker,
            until: Until::Start,
            added_at: Millis(1),
        });
        let fail = PreFailure::DependencyUnresolved {
            target: blocker,
            until: Until::Start,
        };
        expect_pre(&mut i, &H, start(), &b, row, Pre::StartEdges, fail);
        if ty == ItemType::Task {
            let mut i = fixture(ty, Status::Planned);
            i.deps.push(Dependency {
                target: blocker,
                until: Until::Implement,
                added_at: Millis(1),
            });
            let fail = PreFailure::DependencyUnresolved {
                target: blocker,
                until: Until::Implement,
            };
            expect_pre(&mut i, &H, start(), &b, row, Pre::ImplementEdges, fail);
        }

        // Capacity: blocker (5) and a Specifying item fill the cap of 2; Code Review is not
        // counted (R13.3).
        b.add(6, Status::Specifying);
        b.add(7, Status::CodeReview);
        let mut i = fixture(ty, Status::Planned);
        expect_pre(
            &mut i,
            &fm(),
            start(),
            &b,
            row,
            Pre::Capacity,
            PreFailure::CapacityFull { running: 2, cap: 2 },
        );
        // Override with reason by FM: applied and recorded.
        let mut args = start_args();
        args.capacity_override = Some("hotfix".into());
        apply(&mut i, cmd("k2", CommandKind::Start(args)), &fm(), &ctx(&b)).unwrap();
        assert_eq!(i.status, to);
        assert!(i.history.as_slice().iter().any(|e| matches!(
            &e.op,
            Op::Override { of: OverrideOf::Capacity, reason } if &**reason == "hotfix"
        )));
        // Human assignee does not count toward the cap.
        let mut i = fixture(ty, Status::Planned);
        let human = StartArgs {
            assignee: StartAssignee::Human,
            capacity_override: None,
            quote: None,
        };
        apply(&mut i, cmd("k3", CommandKind::Start(human)), &H, &ctx(&b)).unwrap();
        assert_eq!(i.assignee, Assignee::Human);
        assert!(i.assignments.is_empty());
    }
}

#[test]
fn start_records_assignment_and_rejects_open_one() {
    let b = no_board();
    let mut i = one(Status::Planned);
    apply(&mut i, cmd("k1", start()), &fm(), &ctx(&b)).unwrap();
    assert_eq!(i.assignments.len(), 1);
    let rec = &i.assignments[0];
    assert_eq!((rec.started, rec.end.is_none()), (NOW, true));
    assert_eq!(i.actors[usize::from(rec.actor)], as_agent());
    assert_eq!(i.assignee, Assignee::Agent(rec.actor));
    assert!(i.actors.contains(&fm_agent()), "issuer interned");

    let mut i = one(Status::Planned);
    i.assignments
        .push(fixture(ItemType::Task, Status::InProgress).assignments[0].clone());
    let before = i.clone();
    assert_eq!(
        apply(&mut i, cmd("k1", start()), &fm(), &ctx(&b)),
        Err(RuleError::AssignmentOpen)
    );
    assert_eq!(i, before);

    // FM assigns the human only with the human's quote, kept in the status history (T4 "H only
    // for human assignee", R12.2). Another agent is refused with or without one.
    let mut i = one(Status::Planned);
    let before = i.clone();
    let human = StartArgs {
        assignee: StartAssignee::Human,
        capacity_override: None,
        quote: None,
    };
    let got = apply(
        &mut i,
        cmd("k1", CommandKind::Start(human.clone())),
        &fm(),
        &ctx(&b),
    );
    assert_eq!(got, Err(RuleError::HumanWordRequired));
    assert_eq!(i, before);

    let quoted = StartArgs {
        quote: Some("Take it.".into()),
        ..human
    };
    for quote in [None, Some("Take it.".into())] {
        let args = StartArgs {
            quote,
            ..quoted.clone()
        };
        let got = apply(&mut i, cmd("k1", CommandKind::Start(args)), &ag(), &ctx(&b));
        assert!(matches!(
            got,
            Err(RuleError::ActorNotAllowed {
                action: Action::Start,
                ..
            })
        ));
        assert_eq!(i, before);
    }

    apply(
        &mut i,
        cmd("k1", CommandKind::Start(quoted)),
        &fm(),
        &ctx(&b),
    )
    .unwrap();
    assert_eq!(i.assignee, Assignee::Human);
    assert!(i.assignments.is_empty());
    assert!(i.history.as_slice().iter().any(|e| matches!(
        &e.op,
        Op::Status { to: Status::InProgress, quote: Some(q), .. } if &**q == "Take it."
    )));
}

/// The store keys assignment snapshots by dispatch id (P3 store D7), so a reused one is
/// rejected, after idempotency: the same-key retry still replays.
#[test]
fn start_rejects_reused_dispatch_after_replay() {
    let b = no_board();
    let mut i = one(Status::Planned);
    let first = apply(&mut i, cmd("k1", start()), &fm(), &ctx(&b)).unwrap();
    let after = i.clone();
    let again = apply(&mut i, cmd("k1", start()), &fm(), &ctx(&b)).unwrap();
    assert_eq!(
        again,
        Applied {
            replayed: true,
            ..first
        }
    );
    assert_eq!(i, after);

    // A closed record with the same dispatch id, back in Planned: new key, rejected.
    let mut i = one(Status::Planned);
    let mut past = fixture(ItemType::Task, Status::InProgress).assignments[0].clone();
    past.dispatch = start_args_dispatch();
    past.end = Some(AssignmentEnd {
        at: Millis(1),
        reason: EndReason::Done,
        cause: None,
    });
    i.assignments.push(past);
    let before = i.clone();
    assert_eq!(
        apply(&mut i, cmd("k2", start()), &fm(), &ctx(&b)),
        Err(RuleError::DuplicateDispatch {
            dispatch: start_args_dispatch(),
        })
    );
    assert_eq!(i, before);
}

fn start_args_dispatch() -> DispatchId {
    match start_args().assignee {
        StartAssignee::Agent(s) => s.dispatch,
        StartAssignee::Human => unreachable!(),
    }
}

#[test]
fn t6_specifying_to_in_progress() {
    let mut b = no_board();
    let mut i = spec(Status::Specifying);
    unapprove(&mut i, DocKind::Design);
    expect_pre(
        &mut i,
        &as_(),
        mv(Status::InProgress),
        &b,
        RowId::T6,
        Pre::DocsApproved,
        PreFailure::DocNotApproved {
            doc: DocKind::Design,
        },
    );
    let blocker = b.add(5, Status::Abandoned);
    let mut i = spec(Status::Specifying);
    i.deps.push(Dependency {
        target: blocker,
        until: Until::Implement,
        added_at: Millis(1),
    });
    let fail = PreFailure::DependencyUnresolved {
        target: blocker,
        until: Until::Implement,
    };
    expect_pre(
        &mut i,
        &as_(),
        mv(Status::InProgress),
        &b,
        RowId::T6,
        Pre::ImplementEdges,
        fail,
    );
}

#[test]
fn t7_in_progress_to_next_stage() {
    let b = no_board();
    let to = Status::CodeReview;
    let mut i = one(Status::InProgress);
    i.branch = None;
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T7,
        Pre::BranchRecorded,
        PreFailure::BranchMissing,
    );
    let mut i = one(Status::InProgress);
    i.head = None;
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T7,
        Pre::HeadRecorded,
        PreFailure::HeadMissing,
    );
    let mut i = spec(Status::InProgress);
    unapprove(&mut i, DocKind::Tasks);
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T7,
        Pre::DocsApproved,
        PreFailure::DocNotApproved {
            doc: DocKind::Tasks,
        },
    );
    let mut i = one(Status::InProgress);
    i.review.held_since = Some(Millis(1));
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T7,
        Pre::RoundCap,
        PreFailure::RoundCapReached {
            stage: Stage::CodeReview,
        },
    );
    // Skips route the next stage; entering PR needs a PR number.
    let mut i = one(Status::InProgress);
    i.skips = Skips::NONE.with(Stage::CodeReview).with(Stage::Qa);
    expect_pre(
        &mut i,
        &as_(),
        bare(Status::Pr).map_pr(None),
        &b,
        RowId::T7,
        Pre::PrRef,
        PreFailure::PrRefMissing,
    );
    apply(&mut i, cmd("k1", mv(Status::Pr)), &as_(), &ctx(&b)).unwrap();
    let pr = i.pr.as_ref().unwrap();
    assert_eq!(
        (pr.number, pr.head, pr.ci, pr.merged),
        (7, sha(2), Ci::Pending, None)
    );
}

trait MapPr {
    fn map_pr(self, pr: Option<u32>) -> Self;
}
impl MapPr for CommandKind {
    fn map_pr(self, pr: Option<u32>) -> Self {
        match self {
            CommandKind::Move(a) => CommandKind::Move(MoveArgs { pr, ..a }),
            k => k,
        }
    }
}

#[test]
fn t7_t11_open_review_round() {
    let b = no_board();
    let mut i = one(Status::InProgress);
    i.review.last_reviewed = Some(sha(1));
    apply(&mut i, cmd("k1", mv(Status::CodeReview)), &as_(), &ctx(&b)).unwrap();
    let r = i.review.rounds.last().unwrap();
    assert_eq!(
        (r.n, r.from, r.to, r.report),
        (1, Some(sha(1)), sha(2), None)
    );

    let mut i = one(Status::Qa);
    apply(&mut i, cmd("k1", mv(Status::CodeReview)), &as_(), &ctx(&b)).unwrap();
    let r = i.review.rounds.last().unwrap();
    assert_eq!((r.n, r.from, r.to), (2, Some(sha(1)), sha(2)));
}

#[test]
fn t8_code_review_back() {
    let b = no_board();
    let to = Status::InProgress;
    let prep = || {
        let mut i = one(Status::CodeReview);
        changes_requested(&mut i);
        i
    };
    let mut i = prep();
    i.review.rounds.last_mut().unwrap().report = None;
    expect_pre(
        &mut i,
        &rv(),
        mv(to),
        &b,
        RowId::T8,
        Pre::ReportPresent,
        PreFailure::ReportMissing,
    );
    let mut i = one(Status::CodeReview);
    expect_pre(
        &mut i,
        &rv(),
        mv(to),
        &b,
        RowId::T8,
        Pre::VerdictChangesRequested,
        PreFailure::VerdictNotChangesRequested,
    );
    let mut i = prep();
    i.review.held_since = Some(Millis(1));
    i.review.rejections = 3;
    expect_pre(
        &mut i,
        &rv(),
        mv(to),
        &b,
        RowId::T8,
        Pre::RoundCap,
        PreFailure::RoundCapReached {
            stage: Stage::CodeReview,
        },
    );
    // AS may not override; FM override applies the held move and allows one more round.
    let before = i.clone();
    let got = apply(
        &mut i,
        cmd(
            "k2",
            CommandKind::Override {
                reason: "one more".into(),
            },
        ),
        &as_(),
        &ctx(&b),
    );
    assert!(matches!(
        got,
        Err(RuleError::ActorNotAllowed {
            action: Action::Override,
            ..
        })
    ));
    assert_eq!(i, before);
    apply(
        &mut i,
        cmd(
            "k2",
            CommandKind::Override {
                reason: "one more".into(),
            },
        ),
        &fm(),
        &ctx(&b),
    )
    .unwrap();
    assert_eq!(i.status, Status::InProgress);
    assert_eq!((i.review.overrides, i.review.held_since), (1, None));
    let ops: Vec<_> = i.history.as_slice().iter().map(|e| &e.op).collect();
    assert!(matches!(
        ops[0],
        Op::Override {
            of: OverrideOf::RoundCap(Stage::CodeReview),
            ..
        }
    ));
    assert!(matches!(
        ops[1],
        Op::Status {
            from: Status::CodeReview,
            to: Status::InProgress,
            ..
        }
    ));
}

#[test]
fn override_needs_hold_and_reason() {
    let b = no_board();
    let mut i = one(Status::CodeReview);
    let before = i.clone();
    let ov = |r: &str| cmd("k1", CommandKind::Override { reason: r.into() });
    assert_eq!(
        apply(&mut i, ov("x"), &H, &ctx(&b)),
        Err(RuleError::NothingHeld)
    );
    assert_eq!(i, before);
    i.review.held_since = Some(Millis(1));
    let held = i.clone();
    assert!(matches!(
        apply(&mut i, ov(" "), &H, &ctx(&b)),
        Err(RuleError::Text(TextError::TooShort {
            field: TextField::Reason,
            ..
        }))
    ));
    assert_eq!(i, held);
    assert_ne!(held, before);
}

#[test]
fn t9_code_review_forward() {
    let b = no_board();
    let to = Status::Qa;
    let mut i = one(Status::CodeReview);
    i.review.rounds.last_mut().unwrap().report = None;
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T9,
        Pre::ReportPresent,
        PreFailure::ReportMissing,
    );
    let mut i = one(Status::CodeReview);
    changes_requested(&mut i);
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T9,
        Pre::VerdictPass,
        PreFailure::VerdictNotPass,
    );
    let mut i = spec(Status::CodeReview);
    unapprove(&mut i, DocKind::Requirements);
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T9,
        Pre::DocsApproved,
        PreFailure::DocNotApproved {
            doc: DocKind::Requirements,
        },
    );
    // R4-7: the passed round must cover the current head.
    let mut i = one(Status::CodeReview);
    i.head = Some(sha(3));
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T9,
        Pre::ReviewOnHead,
        PreFailure::ReviewNotOnHead,
    );
    // Entering QA starts at phase `cases`.
    let mut i = one(Status::CodeReview);
    i.qa.phase = QaPhase::Execution;
    apply(&mut i, cmd("k1", mv(to)), &as_(), &ctx(&b)).unwrap();
    assert_eq!(i.qa.phase, QaPhase::Cases);
}

#[test]
fn t9_to_done_under_partial_skips_needs_t15_facts() {
    // DD3: QA and PR skipped, so Code Review's next stage is Done.
    let b = no_board();
    let skipped = || {
        let mut i = one(Status::CodeReview);
        i.skips = Skips::NONE.with(Stage::Qa).with(Stage::Pr);
        i
    };
    let mut i = skipped();
    i.assignments[0].end = Some(AssignmentEnd {
        at: Millis(1),
        reason: EndReason::Done,
        cause: None,
    });
    expect_pre(
        &mut i,
        &as_(),
        mv(Status::Done),
        &b,
        RowId::T9,
        Pre::CleanupDone,
        PreFailure::CleanupPending,
    );
    let mut i = skipped();
    i.assignments[0].worktree_fate = Some(WorktreeFate::Removed);
    expect_pre(
        &mut i,
        &as_(),
        mv(Status::Done),
        &b,
        RowId::T9,
        Pre::AssignmentEndedDone,
        PreFailure::AssignmentNotDone,
    );
    i.assignments[0].end = Some(AssignmentEnd {
        at: Millis(1),
        reason: EndReason::Done,
        cause: None,
    });
    apply(&mut i, cmd("k1", mv(Status::Done)), &as_(), &ctx(&b)).unwrap();
    assert_eq!(i.outcome, Some(Outcome::Report));
}

#[test]
fn t10_qa_back() {
    let b = no_board();
    let to = Status::InProgress;
    let mut i = one(Status::Qa);
    expect_pre(
        &mut i,
        &qa(),
        mv(to),
        &b,
        RowId::T10,
        Pre::CodeFail,
        PreFailure::NoCodeFail,
    );
    let mut i = one(Status::Qa);
    code_fail(&mut i);
    i.qa.held_since = Some(Millis(1));
    expect_pre(
        &mut i,
        &qa(),
        mv(to),
        &b,
        RowId::T10,
        Pre::RoundCap,
        PreFailure::RoundCapReached { stage: Stage::Qa },
    );
    apply(
        &mut i,
        cmd(
            "k2",
            CommandKind::Override {
                reason: "again".into(),
            },
        ),
        &H,
        &ctx(&b),
    )
    .unwrap();
    assert_eq!(
        (i.status, i.qa.overrides, i.qa.held_since),
        (Status::InProgress, 1, None)
    );
}

#[test]
fn t11_qa_to_code_review() {
    let b = no_board();
    let to = Status::CodeReview;
    let mut i = one(Status::Qa);
    i.skips = Skips::NONE.with(Stage::CodeReview);
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T11,
        Pre::CodeReviewNotSkipped,
        PreFailure::CodeReviewSkipped,
    );
    let mut i = one(Status::Qa);
    i.review.last_reviewed = i.head;
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T11,
        Pre::HeadChanged,
        PreFailure::HeadUnchanged,
    );
}

#[test]
fn t12_qa_forward() {
    let b = no_board();
    let to = Status::Pr;
    // Q4: a legacy item (recorded cases, test cases not approved) keeps the case review check.
    let mut i = one(Status::Qa);
    i.qa.case_review = None;
    i.docs.as_mut().unwrap()[DocKind::TestCases as usize] = DocState::default();
    expect_pre(
        &mut i,
        &qa(),
        mv(to),
        &b,
        RowId::T12,
        Pre::CasesReviewedPass,
        PreFailure::CasesNotReviewed,
    );
    // R5.5: a new item needs its test cases approved instead.
    let mut i = one(Status::Qa);
    i.qa.cases = None;
    i.qa.case_review = None;
    unapprove(&mut i, DocKind::TestCases);
    expect_pre(
        &mut i,
        &qa(),
        mv(to),
        &b,
        RowId::T12,
        Pre::DocsApproved,
        PreFailure::DocNotApproved {
            doc: DocKind::TestCases,
        },
    );
    let mut i = one(Status::Qa);
    i.qa.runs.last_mut().unwrap().head = sha(1);
    expect_pre(
        &mut i,
        &qa(),
        mv(to),
        &b,
        RowId::T12,
        Pre::RunOnHead,
        PreFailure::RunNotOnHead,
    );
    let mut i = one(Status::Qa);
    i.qa.runs.last_mut().unwrap().cases = Box::new([CaseResult {
        case: "TC1".into(),
        outcome: CaseOutcome::Blocked,
        waiver: None,
    }]);
    expect_pre(
        &mut i,
        &qa(),
        mv(to),
        &b,
        RowId::T12,
        Pre::CasesPassOrWaived,
        PreFailure::CaseNotPassed,
    );
    i.qa.runs.last_mut().unwrap().cases = Box::new([CaseResult {
        case: "TC1".into(),
        outcome: CaseOutcome::Fail(FailClass::Env),
        waiver: Some(Waiver {
            reason: "flaky env".into(),
            follow_up: id(9),
        }),
    }]);
    let mut j = i.clone();
    apply(&mut j, cmd("k1", mv(to)), &qa(), &ctx(&b)).unwrap();
    let mut i = spec(Status::Qa);
    unapprove(&mut i, DocKind::Design);
    expect_pre(
        &mut i,
        &qa(),
        mv(to),
        &b,
        RowId::T12,
        Pre::DocsApproved,
        PreFailure::DocNotApproved {
            doc: DocKind::Design,
        },
    );
}

#[test]
fn t13_pr_back_needs_reason() {
    let b = no_board();
    let mut i = one(Status::Pr);
    expect_pre(
        &mut i,
        &fm(),
        bare(Status::InProgress),
        &b,
        RowId::T13,
        Pre::Reason,
        PreFailure::ReasonRequired,
    );
}

#[test]
fn t14_pr_to_done() {
    let b = no_board();
    let to = Status::Done;
    let mut i = one(Status::Pr);
    i.pr.as_mut().unwrap().merged = None;
    expect_pre(
        &mut i,
        &SYS,
        mv(to),
        &b,
        RowId::T14,
        Pre::MergedRecorded,
        PreFailure::NotMerged,
    );
    let mut i = one(Status::Pr);
    i.pr.as_mut().unwrap().cleanup_done = false;
    expect_pre(
        &mut i,
        &SYS,
        mv(to),
        &b,
        RowId::T14,
        Pre::CleanupDone,
        PreFailure::CleanupPending,
    );
    let mut i = one(Status::Pr);
    i.assignments[0].end = None;
    expect_pre(
        &mut i,
        &SYS,
        mv(to),
        &b,
        RowId::T14,
        Pre::AssignmentEnded,
        PreFailure::AssignmentNotEnded,
    );
    let mut i = spec(Status::Pr);
    unapprove(&mut i, DocKind::Design);
    expect_pre(
        &mut i,
        &SYS,
        mv(to),
        &b,
        RowId::T14,
        Pre::DocsApproved,
        PreFailure::DocNotApproved {
            doc: DocKind::Design,
        },
    );
    let mut i = one(Status::Pr);
    apply(&mut i, cmd("k1", mv(to)), &SYS, &ctx(&b)).unwrap();
    assert_eq!(i.outcome, Some(Outcome::Merged));
}

#[test]
fn t15_spike_done() {
    let b = no_board();
    let to = Status::Done;
    let prep = || {
        let mut i = fixture(ItemType::Spike, Status::InProgress);
        report_only(&mut i);
        i
    };
    let t15 =
        |i: &mut Item, b: &VecBoard, pre, f| expect_pre(i, &as_(), mv(to), b, RowId::T15, pre, f);
    let mut i = prep();
    i.spike = Some(Box::default());
    // Report missing also fails acceptance; the primary is the report.
    match apply(&mut i, cmd("k1", mv(to)), &as_(), &ctx(&b)) {
        Err(RuleError::Preconditions(r)) => {
            assert_eq!(r.primary, PreFailure::SpikeReportMissing);
            assert!(r.failed.contains(Pre::SpikeReport));
        }
        other => panic!("{other:?}"),
    }
    // Report missing alone: the acceptance and its no-follow-up reason stand.
    let mut i = prep();
    let spike = i.spike.as_mut().unwrap();
    spike.report = None;
    assert!(spike.accepted.as_ref().unwrap().no_follow_up.is_some());
    t15(&mut i, &b, Pre::SpikeReport, PreFailure::SpikeReportMissing);
    let mut i = prep();
    i.spike.as_mut().unwrap().accepted = None;
    // Not accepted: the no-follow-up reason went with the acceptance, so link a follow-up.
    let mut linked = VecBoard::default();
    let mut follow = fixture(ItemType::Task, Status::Draft);
    follow.id = id(2);
    follow.relates_to = Box::new([i.id]);
    linked.put(&follow);
    t15(
        &mut i,
        &linked,
        Pre::SpikeAccepted,
        PreFailure::SpikeNotAccepted,
    );
    let mut i = prep();
    i.spike
        .as_mut()
        .unwrap()
        .accepted
        .as_mut()
        .unwrap()
        .no_follow_up = None;
    t15(&mut i, &b, Pre::FollowUp, PreFailure::FollowUpMissing);
    // A follow-up that relates to the Spike satisfies Q1 without a reason.
    let mut ok = i.clone();
    apply(&mut ok, cmd("k1", mv(to)), &as_(), &ctx(&linked)).unwrap();
    assert_eq!(ok.status, Status::Done);
    // A link to another item does not count.
    let mut other = VecBoard::default();
    follow.relates_to = Box::new([id(9)]);
    other.put(&follow);
    t15(&mut i, &other, Pre::FollowUp, PreFailure::FollowUpMissing);
    let mut i = prep();
    i.assignments[0].worktree_fate = None;
    t15(&mut i, &b, Pre::CleanupDone, PreFailure::CleanupPending);
    let mut i = prep();
    i.assignments[0].end.as_mut().unwrap().reason = EndReason::Failed;
    t15(
        &mut i,
        &b,
        Pre::AssignmentEndedDone,
        PreFailure::AssignmentNotDone,
    );
    // The no-follow-up path.
    let mut i = prep();
    apply(&mut i, cmd("k1", mv(to)), &as_(), &ctx(&b)).unwrap();
    assert_eq!(i.outcome, Some(Outcome::Report));
}

#[test]
fn t16_back_to_planned_drops_assignment() {
    let b = no_board();
    let mut i = one(Status::CodeReview);
    apply(&mut i, cmd("k1", bare(Status::Planned)), &fm(), &ctx(&b)).unwrap();
    assert_eq!(i.assignee, Assignee::None);
    let end = i.assignments[0].end.as_ref().unwrap();
    assert_eq!((end.reason, end.at), (EndReason::Dropped, NOW));
    assert_eq!(
        i.branch.as_deref(),
        Some("feat/fixture"),
        "branch untouched"
    );
}

#[test]
fn t17_back_to_draft_needs_reason() {
    let b = no_board();
    let mut i = one(Status::Planned);
    expect_pre(
        &mut i,
        &H,
        bare(Status::Draft),
        &b,
        RowId::T17,
        Pre::Reason,
        PreFailure::ReasonRequired,
    );
    let mut i = one(Status::InProgress);
    apply(&mut i, cmd("k1", mv(Status::Draft)), &H, &ctx(&b)).unwrap();
    assert_eq!(
        i.assignments[0].end.as_ref().unwrap().reason,
        EndReason::Dropped
    );
}

#[test]
fn t18_abandon() {
    let mut b = no_board();
    let to = Status::Abandoned;
    let mut i = one(Status::Planned);
    expect_pre(
        &mut i,
        &H,
        bare(to),
        &b,
        RowId::T18,
        Pre::Reason,
        PreFailure::ReasonRequired,
    );
    let abandon_for = |by: Option<ItemId>| {
        CommandKind::Move(MoveArgs {
            to,
            reason: Some("dup".into()),
            quote: None,
            superseded_by: by,
            pr: None,
        })
    };
    let mut i = one(Status::Planned);
    expect_pre(
        &mut i,
        &H,
        abandon_for(Some(id(1))),
        &b,
        RowId::T18,
        Pre::SupersededBy,
        PreFailure::SupersededByInvalid,
    );
    let mut i = one(Status::Planned);
    expect_pre(
        &mut i,
        &H,
        abandon_for(Some(id(42))),
        &b,
        RowId::T18,
        Pre::SupersededBy,
        PreFailure::SupersededByInvalid,
    );
    let other = b.add(3, Status::Planned);
    let mut i = one(Status::InProgress);
    apply(&mut i, cmd("k1", abandon_for(Some(other))), &H, &ctx(&b)).unwrap();
    assert_eq!(i.outcome, Some(Outcome::Superseded(other)));
    assert_eq!(
        i.assignments[0].end.as_ref().unwrap().reason,
        EndReason::Dropped
    );
}

/// The foreman takes a human-held item back to Planned or Draft only on the human's word (T16,
/// T17), clearing the assignee. An agent-held item moves as before, and a quote goes only with
/// the human's start.
#[test]
fn foreman_takes_a_human_held_item_back_on_the_human_word() {
    let b = no_board();
    for to in [Status::Planned, Status::Draft] {
        let mut i = one(Status::Planned);
        let human = StartArgs {
            assignee: StartAssignee::Human,
            capacity_override: None,
            quote: None,
        };
        apply(&mut i, cmd("k1", CommandKind::Start(human)), &H, &ctx(&b)).unwrap();
        let before = i.clone();
        assert_eq!(
            apply(&mut i, cmd("k2", mv_unquoted(to)), &fm(), &ctx(&b)),
            Err(RuleError::HumanWordRequired)
        );
        assert_eq!(i, before);
        apply(&mut i, cmd("k3", mv(to)), &fm(), &ctx(&b)).unwrap();
        assert_eq!((i.status, i.assignee), (to, Assignee::None));
        assert!(i.history.as_slice().iter().any(|e| matches!(
            &e.op,
            Op::Status { to: s, quote: Some(q), .. } if *s == to && &**q == "go ahead"
        )));

        let mut i = one(Status::Planned);
        apply(&mut i, cmd("k1", start()), &fm(), &ctx(&b)).unwrap();
        let agent = i.assignee;
        apply(&mut i, cmd("k2", mv_unquoted(to)), &fm(), &ctx(&b)).unwrap();
        assert_eq!(i.status, to);
        assert_eq!(
            i.assignee,
            if to == Status::Planned {
                Assignee::None
            } else {
                agent
            }
        );
    }

    let mut i = one(Status::Planned);
    let before = i.clone();
    let quoted = StartArgs {
        quote: Some("Take it.".into()),
        ..start_args()
    };
    assert_eq!(
        apply(
            &mut i,
            cmd("k1", CommandKind::Start(quoted)),
            &fm(),
            &ctx(&b)
        ),
        Err(RuleError::QuoteOnAgentStart)
    );
    assert_eq!(i, before);
}

#[test]
fn t18_fm_without_quote_only_for_own_items_without_human_go() {
    let b = no_board();
    let fm_created = |human_go: bool| {
        let mut i = one(Status::Draft);
        i.actors.push(fm_agent());
        i.created_by = ActorRef::Agent(3);
        i.human_go = human_go;
        i
    };
    let mut i = fm_created(false);
    apply(
        &mut i,
        cmd("k1", mv_unquoted(Status::Abandoned)),
        &fm(),
        &ctx(&b),
    )
    .unwrap();
    assert_eq!(i.outcome, Some(Outcome::Dropped));
    for mut i in [fm_created(true), one(Status::Draft)] {
        let before = i.clone();
        let got = apply(
            &mut i,
            cmd("k1", mv_unquoted(Status::Abandoned)),
            &fm(),
            &ctx(&b),
        );
        assert!(
            matches!(got, Err(RuleError::ActorNotAllowed { role: Role::FM, .. })),
            "{got:?}"
        );
        assert_eq!(i, before);
    }
}

#[test]
fn t18_fm_abandons_with_the_human_quote() {
    let b = no_board();
    for from in [Status::Draft, Status::Planned] {
        let mut i = one(from);
        assert_eq!(i.created_by, ActorRef::Human);
        let before = i.clone();
        let unquoted = cmd("k1", mv_unquoted(Status::Abandoned));
        assert_eq!(
            apply(&mut i, unquoted, &fm(), &ctx(&b)),
            Err(RuleError::ActorNotAllowed {
                role: Role::FM,
                action: Action::Move(Status::Abandoned),
            })
        );
        assert_eq!(i, before);
        apply(&mut i, cmd("k2", mv(Status::Abandoned)), &fm(), &ctx(&b)).unwrap();
        assert_eq!(i.status, Status::Abandoned);
        assert!(i.history.as_slice().iter().any(|e| matches!(
            &e.op,
            Op::Status { to: Status::Abandoned, quote: Some(q), .. } if &**q == "go ahead"
        )));
    }
}

/// A move back to Draft takes the go away and marks the Draft, but without a quote the foreman
/// still cannot abandon what the human approved once, whether by T3 or by creating it Planned (T2).
#[test]
fn t17_clears_the_go_and_t18_stays_closed() {
    let b = no_board();
    for first in [Status::Draft, Status::Planned] {
        let mut args = create_args(ItemType::Task, first);
        args.quote = Some("go".into());
        args.category = Some(Category::Bug);
        let mut i = create(args, key("c1"), &fm(), &ctx(&b)).unwrap();
        if first == Status::Draft {
            apply(&mut i, cmd("k1", mv(Status::Planned)), &fm(), &ctx(&b)).unwrap();
        }
        assert!(i.human_go);
        apply(&mut i, cmd("k2", mv(Status::Draft)), &fm(), &ctx(&b)).unwrap();
        assert!(!i.human_go);
        let f = flags(&i, &b, &Observations::default(), 2, NOW);
        assert!(
            f.iter()
                .any(|f| f.reason == FlagReason::Proposal && f.raised_at == i.status_since)
        );
        let before = i.clone();
        let got = apply(
            &mut i,
            cmd("k3", mv_unquoted(Status::Abandoned)),
            &fm(),
            &ctx(&b),
        );
        assert!(
            matches!(got, Err(RuleError::ActorNotAllowed { role: Role::FM, .. })),
            "{got:?}"
        );
        assert_eq!(i, before);
        // Approved again as any Draft, and the human can still drop it.
        let mut again = i.clone();
        apply(&mut again, cmd("k4", mv(Status::Planned)), &fm(), &ctx(&b)).unwrap();
        assert!(again.human_go);
        apply(&mut i, cmd("k5", mv(Status::Abandoned)), &H, &ctx(&b)).unwrap();
    }
}

/// The human's own Draft waits for no go until it was Planned once and moved back.
#[test]
fn human_draft_is_marked_only_after_a_move_back() {
    let b = no_board();
    let marked_at = |i: &Item| {
        flags(i, &b, &Observations::default(), 2, NOW)
            .iter()
            .find(|f| f.reason == FlagReason::Proposal)
            .map(|f| f.raised_at)
    };
    for first in [Status::Draft, Status::Planned] {
        let args = create_args(ItemType::Task, first);
        let mut i = create(args, key("c1"), &H, &ctx(&b)).unwrap();
        assert_eq!(marked_at(&i), None, "new {first:?}");
        if first == Status::Draft {
            apply(&mut i, cmd("k1", mv(Status::Planned)), &H, &ctx(&b)).unwrap();
            assert_eq!(marked_at(&i), None);
        }
        apply(&mut i, cmd("k2", mv(Status::Draft)), &H, &ctx(&b)).unwrap();
        assert!(!i.human_go);
        assert_eq!(marked_at(&i), Some(i.status_since), "created {first:?}");
        apply(&mut i, cmd("k3", mv(Status::Planned)), &H, &ctx(&b)).unwrap();
        assert_eq!(marked_at(&i), None);
    }
}

#[test]
fn terminal_items_reject_every_actor() {
    let b = no_board();
    for status in [Status::Done, Status::Abandoned] {
        for (_, actor) in role_pool() {
            let mut i = one(status);
            let before = i.clone();
            for kind in [
                mv(Status::Draft),
                start(),
                CommandKind::GrantMerge,
                CommandKind::RecordMerged { sha: sha(3) },
            ] {
                assert_eq!(
                    apply(&mut i, cmd("k1", kind), &actor, &ctx(&b)),
                    Err(RuleError::ItemTerminal)
                );
            }
            assert_eq!(i, before);
        }
    }
}

#[test]
fn several_failures_listed_with_first_as_primary() {
    // Error scenario 2: unresolved start edge and full cap.
    let mut b = no_board();
    let blocker = b.add(5, Status::InProgress);
    b.add(6, Status::InProgress);
    let mut i = one(Status::Planned);
    i.deps.push(Dependency {
        target: blocker,
        until: Until::Start,
        added_at: Millis(1),
    });
    let before = i.clone();
    match apply(&mut i, cmd("k1", start()), &H, &ctx(&b)) {
        Err(RuleError::Preconditions(r)) => {
            assert_eq!(r.failed, PreSet::of(Pre::StartEdges).with(Pre::Capacity));
            assert_eq!(
                r.primary,
                PreFailure::DependencyUnresolved {
                    target: blocker,
                    until: Until::Start
                }
            );
            // T5's six plus the Task's QA declaration.
            assert_eq!(r.checked.len(), 7);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(i, before);
}

#[test]
fn round_cap_hold_survives_back_to_planned() {
    let b = no_board();
    let ov = || CommandKind::Override {
        reason: "one more".into(),
    };
    // Code Review hold, T16, Start: T7 is held, and Override clears it in place.
    let mut i = one(Status::CodeReview);
    i.review.held_since = Some(Millis(1));
    apply(&mut i, cmd("r1", bare(Status::Planned)), &fm(), &ctx(&b)).unwrap();
    apply(&mut i, cmd("r2", start()), &fm(), &ctx(&b)).unwrap();
    expect_pre(
        &mut i,
        &as_(),
        mv(Status::CodeReview),
        &b,
        RowId::T7,
        Pre::RoundCap,
        PreFailure::RoundCapReached {
            stage: Stage::CodeReview,
        },
    );
    apply(&mut i, cmd("r3", ov()), &fm(), &ctx(&b)).unwrap();
    assert_eq!(i.status, Status::InProgress);
    assert_eq!((i.review.overrides, i.review.held_since), (1, None));
    apply(&mut i, cmd("r4", mv(Status::CodeReview)), &as_(), &ctx(&b)).unwrap();
    // QA hold: T9 into QA is held too, and Override from Code Review stays in Code Review.
    let mut i = one(Status::CodeReview);
    i.qa.held_since = Some(Millis(1));
    expect_pre(
        &mut i,
        &as_(),
        mv(Status::Qa),
        &b,
        RowId::T9,
        Pre::RoundCap,
        PreFailure::RoundCapReached { stage: Stage::Qa },
    );
    apply(&mut i, cmd("r1", ov()), &fm(), &ctx(&b)).unwrap();
    assert_eq!(i.status, Status::CodeReview);
    assert_eq!((i.qa.overrides, i.qa.held_since), (1, None));
    apply(&mut i, cmd("r2", mv(Status::Qa)), &as_(), &ctx(&b)).unwrap();
}

#[test]
fn t7_spec_needs_dag_complete() {
    let b = no_board();
    let to = Status::CodeReview;
    let incomplete = |open, total| PreFailure::DagIncomplete { open, total };
    let mut i = spec(Status::InProgress);
    i.dag = None;
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T7,
        Pre::DagComplete,
        incomplete(0, 0),
    );
    let mut i = spec(Status::InProgress);
    i.dag = Some(Box::new(dag(&[
        ("1", true),
        ("2.1", false),
        ("2.10", false),
    ])));
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T7,
        Pre::DagComplete,
        incomplete(2, 3),
    );
    // Removed coords do not count; all others approved passes.
    let mut i = spec(Status::InProgress);
    let mut d = dag(&[("1", true), ("2", false)]);
    d.coords[1].removed = true;
    i.dag = Some(Box::new(d));
    apply(&mut i, cmd("k1", mv(to)), &as_(), &ctx(&b)).unwrap();
    assert_eq!(i.status, to);
    // All removed is not complete.
    let mut i = spec(Status::InProgress);
    let mut d = dag(&[("1", true)]);
    d.coords[0].removed = true;
    i.dag = Some(Box::new(d));
    expect_pre(
        &mut i,
        &as_(),
        mv(to),
        &b,
        RowId::T7,
        Pre::DagComplete,
        incomplete(0, 0),
    );
    // Task: not checked.
    let mut i = one(Status::InProgress);
    i.head = None;
    match apply(&mut i, cmd("k1", mv(to)), &as_(), &ctx(&b)) {
        Err(RuleError::Preconditions(r)) => assert!(!r.checked.contains(Pre::DagComplete)),
        other => panic!("{other:?}"),
    }
}

/// R3.3, R3.4, R3.5, R5.2: `DocsApproved` covers test cases on a Spec unless QA is skipped,
/// and on a Task only with QA declared yes.
#[test]
fn required_docs_per_type_and_qa() {
    let b = no_board();
    let tc = PreFailure::DocNotApproved {
        doc: DocKind::TestCases,
    };
    let mut s = spec(Status::Specifying);
    unapprove(&mut s, DocKind::TestCases);
    expect_pre(
        &mut s.clone(),
        &fm(),
        mv(Status::InProgress),
        &b,
        RowId::T6,
        Pre::DocsApproved,
        tc,
    );
    s.skips = s.skips.with(Stage::Qa);
    apply(&mut s, cmd("k1", mv(Status::InProgress)), &fm(), &ctx(&b)).unwrap();

    for (from, row, actor, to, no_qa) in [
        (
            Status::InProgress,
            RowId::T7,
            as_(),
            Status::CodeReview,
            Status::CodeReview,
        ),
        (Status::CodeReview, RowId::T9, as_(), Status::Qa, Status::Pr),
    ] {
        let mut t = one(from);
        unapprove(&mut t, DocKind::TestCases);
        expect_pre(
            &mut t.clone(),
            &actor,
            mv(to),
            &b,
            row,
            Pre::DocsApproved,
            tc,
        );
        // QA declared no: the Task needs no doc and skips QA.
        t.needs_qa = Some(false);
        t.skips = t.skips.with(Stage::Qa);
        apply(&mut t, cmd("k1", mv(no_qa)), &actor, &ctx(&b)).unwrap();
    }
}
