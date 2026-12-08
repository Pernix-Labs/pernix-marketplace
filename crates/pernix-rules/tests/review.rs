//! Code Review rounds: report per round, independence, round cap and override (R9, R5.2-R5.5).

mod support;

use pernix_model::*;
use pernix_rules::{Applied, Ctx, apply};
use support::*;

/// Applies with entropy `[n; 5]` and key `k<n>`; a reject must leave the item unchanged.
fn run(
    item: &mut Item,
    n: u8,
    kind: CommandKind,
    actor: &Actor,
    b: &VecBoard,
) -> Result<Applied, RuleError> {
    let e = [n; 5];
    let c = Ctx {
        now: NOW,
        entropy: &e,
        board: b,
        cap: CAP,
        channel: Channel::Ui,
    };
    let before = item.clone();
    let r = apply(item, cmd(&format!("k{n}"), kind), actor, &c);
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

fn file() -> NewAttachment {
    NewAttachment {
        name: "report.md".into(),
        media: MediaType::Markdown,
        size: 10,
        hash: ContentHash([1; 32]),
        lines: Some(3),
    }
}

/// A verdict on the fixture round's head `sha(2)`.
fn review(verdict: Verdict) -> CommandKind {
    review_on(verdict, sha(2))
}

fn review_on(verdict: Verdict, head: GitSha) -> CommandKind {
    CommandKind::RecordReview {
        report: file(),
        verdict,
        head: Some(head),
        findings: None,
    }
}

/// Code Review item whose round 1 has no report yet.
fn open_round() -> Item {
    let mut it = fixture(ItemType::Task, Status::CodeReview);
    let r = it.review.rounds.last_mut().unwrap();
    (r.report, r.reviewer, r.verdict) = (None, None, None);
    it
}

#[test]
fn records_report_for_current_round() {
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    run(&mut it, 1, review(Verdict::Pass), &rv(), &b).unwrap();
    let r = it.review.rounds.last().unwrap();
    let a = it.attachments.last().unwrap();
    assert_eq!(&*a.name, "review-1.md");
    assert_eq!(a.kind, AttachmentKind::ReviewReport(1));
    assert_eq!(a.by, ActorRef::Agent(1));
    assert_eq!(r.report, Some(a.id));
    assert_eq!(r.reviewer, Some(ActorRef::Agent(1)));
    assert_eq!(r.verdict, Some(Verdict::Pass));
    assert_eq!(it.review.last_reviewed, Some(r.to));
    assert_eq!(it.review.rejections, 0);
    assert_eq!(
        it.history.as_slice().last().unwrap().op,
        Op::ReviewReport {
            round: 1,
            verdict: Verdict::Pass
        }
    );
    assert_eq!(
        run(&mut it, 2, review(Verdict::Pass), &ag(), &b).unwrap_err(),
        RuleError::ReportExists { round: 1 }
    );
}

#[test]
fn actors_allowed_and_rejected() {
    let it = open_round();
    let b = VecBoard::of(&[&it]);
    for a in [rv(), qa(), ag(), fm()] {
        run(&mut it.clone(), 1, review(Verdict::Pass), &a, &b).unwrap();
    }
    for a in [H, SYS] {
        let e = run(&mut it.clone(), 1, review(Verdict::Pass), &a, &b).unwrap_err();
        assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    }
}

#[test]
fn independence_rejects_current_and_past_assignee() {
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    let implementer = RuleError::NotIndependent {
        role: IndependenceRole::Implementer,
    };
    assert_eq!(
        run(&mut it, 1, review(Verdict::Pass), &as_(), &b).unwrap_err(),
        implementer
    );
    // A past assignee (ended record) is still in the implementer set.
    let mut past = it.assignments[0].clone();
    past.actor = it.actors.len() as u16;
    past.end = Some(AssignmentEnd {
        at: Millis(1),
        reason: EndReason::Dropped,
        cause: None,
    });
    it.actors.push(ag_agent());
    it.assignments.insert(0, past);
    assert_eq!(
        run(&mut it, 2, review(Verdict::Pass), &ag(), &b).unwrap_err(),
        implementer
    );
}

#[test]
fn wrong_stage() {
    let b = VecBoard::default();
    let mut it = fixture(ItemType::Task, Status::InProgress);
    assert_eq!(
        run(&mut it, 1, review(Verdict::Pass), &rv(), &b).unwrap_err(),
        RuleError::WrongStage {
            action: Action::RecordReview,
            status: Status::InProgress
        }
    );
}

#[test]
fn round_cap_holds_at_third_rejection_then_override_allows_fourth_round() {
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    let mut n = 0u8;
    let mut next = || {
        n += 1;
        n
    };
    for round in 1..=3u16 {
        run(
            &mut it,
            next(),
            review(Verdict::ChangesRequested),
            &rv(),
            &b,
        )
        .unwrap();
        assert_eq!(it.review.rounds.last().unwrap().n, round);
        if round < 3 {
            assert_eq!(it.review.held_since, None);
            run(&mut it, next(), mv(Status::InProgress), &H, &b).unwrap();
            run(&mut it, next(), mv(Status::CodeReview), &H, &b).unwrap();
        }
    }
    assert_eq!(it.review.rejections, 3);
    assert_eq!(it.review.held_since, Some(NOW));
    let e = run(&mut it, next(), mv(Status::InProgress), &H, &b).unwrap_err();
    let RuleError::Preconditions(r) = e else {
        panic!("{e:?}")
    };
    assert_eq!(
        r.primary,
        PreFailure::RoundCapReached {
            stage: Stage::CodeReview
        }
    );

    let ov = CommandKind::Override {
        reason: "one more".into(),
    };
    run(&mut it, next(), ov, &H, &b).unwrap();
    assert_eq!(it.status, Status::InProgress);
    assert_eq!((it.review.overrides, it.review.held_since), (1, None));

    run(&mut it, next(), mv(Status::CodeReview), &H, &b).unwrap();
    assert_eq!(it.review.rounds.last().unwrap().n, 4);
    run(
        &mut it,
        next(),
        review(Verdict::ChangesRequested),
        &rv(),
        &b,
    )
    .unwrap();
    assert_eq!(it.review.rejections, 4);
    assert_eq!(it.review.held_since, Some(NOW));
}

/// Reports share the attachment shape rules: markdown needs its line count (R15.3, R16).
#[test]
fn markdown_report_needs_line_count() {
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    let mut report = file();
    report.lines = None;
    let kind = CommandKind::RecordReview {
        report,
        verdict: Verdict::Pass,
        head: Some(sha(2)),
        findings: None,
    };
    assert_eq!(
        run(&mut it, 1, kind, &rv(), &b).unwrap_err(),
        RuleError::LineCountRequired
    );
}

/// R3.3: the finding count is stored and in the fingerprint; a missing count adds nothing.
#[test]
fn record_review_findings_in_fingerprint() {
    let counted = |findings| CommandKind::RecordReview {
        report: file(),
        verdict: Verdict::ChangesRequested,
        head: Some(sha(2)),
        findings,
    };
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    run(&mut it, 1, counted(Some(3)), &rv(), &b).unwrap();
    assert_eq!(it.review.rounds.last().unwrap().findings, Some(3));
    let after = it.clone();
    for other in [counted(Some(4)), counted(None)] {
        let got = run(&mut it, 1, other, &rv(), &b);
        assert_eq!(got, Err(RuleError::IdempotencyConflict));
    }
    assert!(
        run(&mut it, 1, counted(Some(3)), &rv(), &b)
            .unwrap()
            .replayed
    );
    assert_eq!(it, after);
    let mut h = pernix_rules::Fnv::new();
    h.tag(29)
        .put(&file())
        .put(&Verdict::ChangesRequested)
        .tag(1)
        .put(&Some(sha(2)));
    assert_eq!(pernix_rules::fingerprint(&counted(None)), h.finish());
}

/// R4-7: a push in Code Review retargets the open round to the new head; after a report it
/// opens the next round, and the move on needs a passed round on the head.
#[test]
fn push_in_code_review_retargets_or_opens_a_round() {
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    let push = |n: u8| CommandKind::RecordPush { sha: sha(n) };
    run(&mut it, 1, push(3), &as_(), &b).unwrap();
    assert_eq!(it.review.rounds.len(), 1);
    assert_eq!(it.review.rounds[0].to, sha(3));

    run(&mut it, 2, review_on(Verdict::Pass, sha(3)), &rv(), &b).unwrap();
    run(&mut it, 3, push(4), &as_(), &b).unwrap();
    let r = it.review.rounds.last().unwrap();
    assert_eq!((r.n, r.from, r.to), (2, Some(sha(3)), sha(4)));
    assert_eq!((r.report, r.verdict), (None, None));
    assert_eq!(
        it.history.as_slice().last().unwrap().op,
        Op::ReviewOpened { round: 2 }
    );
    match run(&mut it, 4, mv(Status::Qa), &as_(), &b) {
        Err(RuleError::Preconditions(p)) => assert!(p.failed.contains(Pre::ReportPresent)),
        other => panic!("{other:?}"),
    }
    run(&mut it, 5, review_on(Verdict::Pass, sha(4)), &rv(), &b).unwrap();
    run(&mut it, 6, mv(Status::Qa), &as_(), &b).unwrap();
}

/// R4-7: a reviewer that read head 2 cannot record its verdict after a push of head 3.
#[test]
fn verdict_on_an_older_head_is_refused() {
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    run(
        &mut it,
        1,
        CommandKind::RecordPush { sha: sha(3) },
        &as_(),
        &b,
    )
    .unwrap();
    assert_eq!(
        run(&mut it, 2, review(Verdict::Pass), &rv(), &b).unwrap_err(),
        RuleError::StaleHead { head: sha(2) }
    );
    let mut none = review_on(Verdict::Pass, sha(3));
    if let CommandKind::RecordReview { head, .. } = &mut none {
        *head = None;
    }
    assert_eq!(
        run(&mut it, 3, none, &rv(), &b).unwrap_err(),
        RuleError::HeadRequired
    );
    run(&mut it, 4, review_on(Verdict::Pass, sha(3)), &rv(), &b).unwrap();
}

/// R5.2: the round 1 reviewer (RV) pushes in Code Review, which opens round 2 on its own
/// commit: it cannot pass that round; another reviewer can.
#[test]
fn reviewer_cannot_pass_its_own_push() {
    let mut it = fixture(ItemType::Task, Status::CodeReview);
    let b = VecBoard::of(&[&it]);
    run(
        &mut it,
        1,
        CommandKind::RecordPush { sha: sha(3) },
        &rv(),
        &b,
    )
    .unwrap();
    assert_eq!(
        run(&mut it, 2, review_on(Verdict::Pass, sha(3)), &rv(), &b).unwrap_err(),
        RuleError::NotIndependent {
            role: IndependenceRole::Implementer
        }
    );
    run(&mut it, 3, review_on(Verdict::Pass, sha(3)), &ag(), &b).unwrap();
}

/// R5.2: the own-push check compares the terminal handle, not the agent or model string.
#[test]
fn reviewer_cannot_pass_its_own_push_under_another_model() {
    let mut it = fixture(ItemType::Task, Status::CodeReview);
    let b = VecBoard::of(&[&it]);
    let pusher = Actor::Agent(AgentActor {
        model: None,
        ..rv_agent()
    });
    run(
        &mut it,
        1,
        CommandKind::RecordPush { sha: sha(3) },
        &pusher,
        &b,
    )
    .unwrap();
    assert_eq!(
        run(&mut it, 2, review_on(Verdict::Pass, sha(3)), &rv(), &b).unwrap_err(),
        RuleError::NotIndependent {
            role: IndependenceRole::Implementer
        }
    );
}

/// F5: a legacy item whose pass names an older head than the item's: the move on is refused,
/// and recording the push again opens a round on the head.
#[test]
fn legacy_pass_on_older_head_recovers_by_recording_the_push() {
    let mut it = fixture(ItemType::Task, Status::CodeReview);
    it.head = Some(sha(3));
    let b = VecBoard::of(&[&it]);
    match run(&mut it, 1, mv(Status::Qa), &as_(), &b) {
        Err(RuleError::Preconditions(p)) => assert!(p.failed.contains(Pre::ReviewOnHead)),
        other => panic!("{other:?}"),
    }
    run(
        &mut it,
        2,
        CommandKind::RecordPush { sha: sha(3) },
        &fm(),
        &b,
    )
    .unwrap();
    let r = it.review.rounds.last().unwrap();
    assert_eq!((r.n, r.to, r.report), (2, sha(3), None));

    // F2: an open legacy round on an older head is retargeted, not doubled.
    let mut it = fixture(ItemType::Task, Status::CodeReview);
    it.head = Some(sha(3));
    let open = it.review.rounds.last_mut().unwrap();
    (open.report, open.verdict) = (None, None);
    let n = open.n;
    run(
        &mut it,
        1,
        CommandKind::RecordPush { sha: sha(3) },
        &fm(),
        &b,
    )
    .unwrap();
    let r = it.review.rounds.last().unwrap();
    assert_eq!((r.n, r.to), (n, sha(3)));
}

/// R9-1: a `changes-requested` round on an unchanged head reopens without a push. The
/// coordinator cannot leave Code Review (T8: RV, FM, H), the foreman can; from In Progress the
/// coordinator's move (T7, no `HeadChanged`) opens the next round on the same head.
#[test]
fn invalid_round_reopens_on_the_same_head() {
    let plain = |to| {
        CommandKind::Move(MoveArgs {
            to,
            reason: None,
            quote: None,
            superseded_by: None,
            pr: None,
        })
    };
    let mut it = open_round();
    let b = VecBoard::of(&[&it]);
    run(&mut it, 1, review(Verdict::ChangesRequested), &rv(), &b).unwrap();
    assert_eq!(
        run(&mut it, 2, review(Verdict::Pass), &rv(), &b).unwrap_err(),
        RuleError::ReportExists { round: 1 }
    );
    let e = run(&mut it, 3, plain(Status::InProgress), &as_(), &b).unwrap_err();
    assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");

    let mut by_foreman = it.clone();
    run(&mut by_foreman, 4, plain(Status::InProgress), &fm(), &b).unwrap();
    run(&mut by_foreman, 5, plain(Status::CodeReview), &fm(), &b).unwrap();

    run(&mut it, 4, plain(Status::InProgress), &rv(), &b).unwrap();
    run(&mut it, 5, plain(Status::CodeReview), &as_(), &b).unwrap();
    for item in [&it, &by_foreman] {
        let r = item.review.rounds.last().unwrap();
        assert_eq!(
            (item.status, r.n, r.to, r.report),
            (Status::CodeReview, 2, sha(2), None)
        );
    }
}
