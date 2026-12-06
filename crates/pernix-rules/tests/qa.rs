//! QA phases: cases, case review, runs, FAIL routing, waivers, independence (R10, R5.2-R5.4).

mod support;

use pernix_model::*;
use pernix_rules::{Applied, Ctx, apply};
use support::*;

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
        name: "qa.md".into(),
        media: MediaType::Markdown,
        size: 10,
        hash: ContentHash([1; 32]),
        lines: Some(3),
    }
}

const CASE: &str = "docs/test-cases/feature/a.md";

fn cases(paths: &[&str]) -> CommandKind {
    CommandKind::RecordQaCases {
        file: file(),
        paths: paths.iter().map(|p| Box::from(*p)).collect(),
    }
}

fn case_review(verdict: Verdict) -> CommandKind {
    CommandKind::RecordCaseReview {
        report: file(),
        verdict,
        cases: None,
    }
}

fn result(outcome: CaseOutcome) -> CaseResult {
    CaseResult {
        case: CASE.into(),
        outcome,
        waiver: None,
    }
}

fn run_report(results: Vec<CaseResult>) -> CommandKind {
    CommandKind::RecordRun {
        report: file(),
        head: sha(2),
        cases: results.into(),
    }
}

fn waiver(reason: &str, follow_up: ItemId) -> Waiver {
    Waiver {
        reason: reason.into(),
        follow_up,
    }
}

fn waive(run: u16, case: &str, w: Waiver) -> CommandKind {
    CommandKind::WaiveCase {
        run,
        case: case.into(),
        waiver: w,
    }
}

/// QA item (case author = qa) plus a follow-up item 2 on the board.
fn setup() -> (Item, VecBoard) {
    let it = fixture(ItemType::OneOff, Status::Qa);
    let mut b = VecBoard::of(&[&it]);
    b.add(2, Status::Planned);
    (it, b)
}

#[test]
fn cases_then_review_moves_to_execution() {
    let (mut it, b) = setup();
    run(
        &mut it,
        1,
        cases(&[CASE, "docs/test-cases/product/b.md"]),
        &ag(),
        &b,
    )
    .unwrap();
    let a = it.attachments.last().unwrap();
    assert_eq!(a.kind, AttachmentKind::QaCases);
    assert_eq!(it.qa.cases, Some(a.id));
    let ag_ref = ActorRef::Agent(3);
    assert_eq!(it.qa.case_author, Some(ag_ref));
    assert_eq!((it.qa.phase, it.qa.case_review), (QaPhase::Cases, None));

    // Case author may not review its own cases; implementer may not either.
    assert_eq!(
        run(&mut it, 2, case_review(Verdict::Pass), &ag(), &b).unwrap_err(),
        RuleError::NotIndependent {
            role: IndependenceRole::CaseAuthor
        }
    );
    assert_eq!(
        run(&mut it, 2, case_review(Verdict::Pass), &as_(), &b).unwrap_err(),
        RuleError::NotIndependent {
            role: IndependenceRole::Implementer
        }
    );
    run(
        &mut it,
        2,
        case_review(Verdict::ChangesRequested),
        &rv(),
        &b,
    )
    .unwrap();
    assert_eq!(it.qa.phase, QaPhase::Cases);
    run(&mut it, 3, case_review(Verdict::Pass), &rv(), &b).unwrap();
    assert_eq!(it.qa.phase, QaPhase::Execution);
    assert_eq!(it.qa.case_review, Some((ActorRef::Agent(1), Verdict::Pass)));
    assert_eq!(
        run(&mut it, 4, case_review(Verdict::Pass), &rv(), &b).unwrap_err(),
        RuleError::WrongStage {
            action: Action::RecordCaseReview,
            status: Status::Qa
        }
    );
}

#[test]
fn case_paths_validated() {
    let (it, b) = setup();
    for bad in [
        &[][..],
        &["docs/other/a.md"],
        &["docs/test-cases/feature/../x.md"],
        &[CASE, "/abs/a.md"],
    ] {
        assert_eq!(
            run(&mut it.clone(), 1, cases(bad), &ag(), &b).unwrap_err(),
            RuleError::CasePathInvalid
        );
    }
}

#[test]
fn cases_need_design_approved_or_in_progress() {
    let b = VecBoard::default();
    let mut spec = fixture(ItemType::Spec, Status::InProgress);
    spec.docs.as_mut().unwrap()[DocKind::Design as usize].gate = DocGate::Draft;
    assert_eq!(
        run(&mut spec, 1, cases(&[CASE]), &ag(), &b).unwrap_err(),
        RuleError::DocNotApproved {
            doc: DocKind::Design
        }
    );
    let mut spec = fixture(ItemType::Spec, Status::Specifying);
    run(&mut spec, 1, cases(&[CASE]), &ag(), &b).unwrap();

    let mut one = fixture(ItemType::OneOff, Status::Planned);
    assert_eq!(
        run(&mut one, 1, cases(&[CASE]), &ag(), &b).unwrap_err(),
        RuleError::WrongStage {
            action: Action::RecordQaCases,
            status: Status::Planned
        }
    );
    for s in [Status::InProgress, Status::CodeReview, Status::Qa] {
        run(
            &mut fixture(ItemType::OneOff, s),
            1,
            cases(&[CASE]),
            &ag(),
            &b,
        )
        .unwrap();
    }
}

#[test]
fn record_actors() {
    let (mut it, b) = setup();
    for a in [H, SYS] {
        let e = run(&mut it.clone(), 1, cases(&[CASE]), &a, &b).unwrap_err();
        assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
        let e = run(
            &mut it.clone(),
            1,
            run_report(vec![result(CaseOutcome::Pass)]),
            &a,
            &b,
        )
        .unwrap_err();
        assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    }
    assert_eq!(
        run(&mut it.clone(), 1, cases(&[CASE]), &as_(), &b).unwrap_err(),
        RuleError::NotIndependent {
            role: IndependenceRole::Implementer
        }
    );
    // Executor may not be the case author (qa).
    assert_eq!(
        run(
            &mut it,
            1,
            run_report(vec![result(CaseOutcome::Pass)]),
            &qa(),
            &b
        )
        .unwrap_err(),
        RuleError::NotIndependent {
            role: IndependenceRole::CaseAuthor
        }
    );
}

#[test]
fn fail_routing_per_class() {
    let (it, b) = setup();
    let pass = result(CaseOutcome::Pass);

    let mut code = it.clone();
    let k = run_report(vec![
        result(CaseOutcome::Fail(FailClass::Code)),
        result(CaseOutcome::Fail(FailClass::Case)),
    ]);
    run(&mut code, 1, k, &rv(), &b).unwrap();
    assert_eq!((code.qa.phase, code.qa.rejections), (QaPhase::Execution, 1));
    assert_eq!(code.qa.runs.len(), 2);
    assert_eq!(code.qa.runs[1].by, ActorRef::Agent(1));
    assert_eq!(
        code.history.as_slice().last().unwrap().op,
        Op::QaRun { index: 1 }
    );

    let mut case = it.clone();
    let k = run_report(vec![
        pass.clone(),
        result(CaseOutcome::Fail(FailClass::Case)),
    ]);
    run(&mut case, 1, k, &rv(), &b).unwrap();
    assert_eq!((case.qa.phase, case.qa.rejections), (QaPhase::Cases, 0));
    assert_eq!(case.qa.case_review, None);

    let mut env = it;
    let k = run_report(vec![pass, result(CaseOutcome::Fail(FailClass::Env))]);
    run(&mut env, 1, k, &rv(), &b).unwrap();
    assert_eq!((env.qa.phase, env.qa.rejections), (QaPhase::Execution, 0));
    assert_eq!(env.status, Status::Qa);

    // A run needs phase execution.
    assert_eq!(
        run(&mut case, 2, run_report(vec![]), &rv(), &b).unwrap_err(),
        RuleError::WrongStage {
            action: Action::RecordRun,
            status: Status::Qa
        }
    );
}

#[test]
fn qa_round_cap_holds_at_third_code_fail() {
    let (mut it, b) = setup();
    for n in 1..=3u8 {
        let k = run_report(vec![result(CaseOutcome::Fail(FailClass::Code))]);
        run(&mut it, n, k, &rv(), &b).unwrap();
        assert_eq!(it.qa.held_since.is_some(), n == 3);
    }
    let e = run(&mut it, 4, mv(Status::InProgress), &H, &b).unwrap_err();
    let RuleError::Preconditions(r) = e else {
        panic!("{e:?}")
    };
    assert_eq!(r.primary, PreFailure::RoundCapReached { stage: Stage::Qa });
}

#[test]
fn waiver_rules() {
    let (mut it, b) = setup();
    code_fail(&mut it);
    let good = || waiver("tracked separately", id(2));
    for a in [H, fm(), qa()] {
        let mut x = it.clone();
        run(&mut x, 1, waive(0, CASE, good()), &a, &b).unwrap();
        assert_eq!(x.qa.runs[0].cases[0].waiver, Some(good()));
        assert_eq!(
            x.history.as_slice().last().unwrap().op,
            Op::Waiver {
                run: 0,
                case: 0,
                previous: None
            }
        );
    }
    for a in [as_(), rv(), ag(), SYS] {
        let e = run(&mut it.clone(), 1, waive(0, CASE, good()), &a, &b).unwrap_err();
        assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    }
    for k in [
        waive(0, CASE, waiver("", id(2))),
        waive(0, CASE, waiver("  ", id(2))),
        waive(0, CASE, waiver("r", id(9))),
        waive(0, CASE, waiver("r", it.id)),
    ] {
        assert_eq!(
            run(&mut it.clone(), 1, k, &H, &b).unwrap_err(),
            RuleError::WaiverInvalid
        );
    }
    for k in [
        waive(0, "docs/test-cases/feature/zz.md", good()),
        waive(5, CASE, good()),
    ] {
        assert_eq!(
            run(&mut it.clone(), 1, k, &H, &b).unwrap_err(),
            RuleError::UnknownCase
        );
    }
    // A passed case cannot be waived.
    let (mut passed, _) = setup();
    assert_eq!(
        run(&mut passed, 1, waive(0, CASE, good()), &H, &b).unwrap_err(),
        RuleError::CasePassed
    );
    // A waiver inside a run report follows the same rules.
    let mut bad = result(CaseOutcome::Fail(FailClass::Code));
    bad.waiver = Some(waiver("r", id(9)));
    assert_eq!(
        run(&mut it.clone(), 1, run_report(vec![bad]), &rv(), &b).unwrap_err(),
        RuleError::WaiverInvalid
    );
}

/// R17.1: a second waiver replaces the first, so its event carries the old one.
#[test]
fn rewaive_event_carries_previous_waiver() {
    let (mut it, b) = setup();
    code_fail(&mut it);
    let first = waiver("tracked separately", id(2));
    let second = waiver("tracked elsewhere", id(2));
    run(&mut it, 1, waive(0, CASE, first.clone()), &qa(), &b).unwrap();
    run(&mut it, 2, waive(0, CASE, second.clone()), &qa(), &b).unwrap();
    assert_eq!(it.qa.runs[0].cases[0].waiver, Some(second));
    assert_eq!(
        it.history.as_slice().last().unwrap().op,
        Op::Waiver {
            run: 0,
            case: 0,
            previous: Some(Box::new(first))
        }
    );
}

/// QA reports share the attachment shape rules: markdown needs its line count (R15.3, R16).
#[test]
fn markdown_qa_report_needs_line_count() {
    let (mut it, b) = setup();
    let mut f = file();
    f.lines = None;
    let kind = CommandKind::RecordQaCases {
        file: f,
        paths: Box::new([CASE.into()]),
    };
    assert_eq!(
        run(&mut it, 1, kind, &qa(), &b).unwrap_err(),
        RuleError::LineCountRequired
    );
}

#[test]
fn cases_event_carries_paths() {
    let (mut it, b) = setup();
    let paths = [CASE, "docs/test-cases/product/b.md"];
    run(&mut it, 1, cases(&paths), &ag(), &b).unwrap();
    let attachment = it.qa.cases.unwrap();
    let ev = it.history.as_slice().last().unwrap();
    let expected = Op::QaCases {
        attachment,
        paths: paths.iter().map(|p| Box::from(*p)).collect(),
    };
    assert_eq!(ev.op, expected);
}

fn per_case(verdict: Verdict, list: Option<Vec<CaseReview>>) -> CommandKind {
    CommandKind::RecordCaseReview {
        report: file(),
        verdict,
        cases: list.map(Into::into),
    }
}

fn verdict_for(case: &str, verdict: Verdict, note: Option<&str>) -> CaseReview {
    CaseReview {
        case: case.into(),
        verdict,
        note: note.map(Into::into),
    }
}

const B_CASE: &str = "docs/test-cases/product/b.md";

/// QA item with a fresh case set (`CASE`, `B_CASE`) recorded by the case author.
fn with_cases() -> (Item, VecBoard) {
    let (mut it, b) = setup();
    run(&mut it, 1, cases(&[CASE, B_CASE]), &ag(), &b).unwrap();
    (it, b)
}

/// R5.2: no per-case data (absent or empty) stores none and keeps today's case verdict; a
/// main-era item (built without per-case data) has none either.
#[test]
fn no_case_reviews_keeps_case_verdict() {
    let (main_era, _) = setup();
    assert!(main_era.qa.case_reviews.is_empty());
    for list in [None, Some(vec![])] {
        let (mut it, b) = with_cases();
        let k = per_case(Verdict::ChangesRequested, list);
        run(&mut it, 2, k, &rv(), &b).unwrap();
        assert!(it.qa.case_reviews.is_empty());
        let verdict = (ActorRef::Agent(1), Verdict::ChangesRequested);
        assert_eq!(it.qa.case_review, Some(verdict));
        assert_eq!(it.qa.phase, QaPhase::Cases);
    }
}

/// R5.6, DD4: a new case set and a run with a case FAIL clear the per-case verdicts.
#[test]
fn new_case_set_clears_case_reviews() {
    let (mut it, b) = with_cases();
    let rejected = vec![verdict_for(
        CASE,
        Verdict::ChangesRequested,
        Some("no step 3"),
    )];
    run(
        &mut it,
        2,
        per_case(Verdict::ChangesRequested, Some(rejected.clone())),
        &rv(),
        &b,
    )
    .unwrap();
    assert_eq!(it.qa.case_reviews, rejected);
    run(&mut it, 3, cases(&[CASE]), &ag(), &b).unwrap();
    assert!(it.qa.case_reviews.is_empty());

    let passed = vec![verdict_for(CASE, Verdict::Pass, None)];
    run(
        &mut it,
        4,
        per_case(Verdict::Pass, Some(passed.clone())),
        &rv(),
        &b,
    )
    .unwrap();
    assert_eq!(
        (it.qa.phase, &it.qa.case_reviews),
        (QaPhase::Execution, &passed)
    );
    let k = run_report(vec![result(CaseOutcome::Fail(FailClass::Case))]);
    run(&mut it, 5, k, &rv(), &b).unwrap();
    assert!(it.qa.case_reviews.is_empty());
}

/// R5.7: the per-case verdicts are in the fingerprint; none adds nothing to today's.
#[test]
fn case_reviews_in_fingerprint() {
    let (mut it, b) = with_cases();
    let one = |v| Some(vec![verdict_for(CASE, v, None)]);
    run(
        &mut it,
        2,
        per_case(Verdict::ChangesRequested, one(Verdict::Pass)),
        &rv(),
        &b,
    )
    .unwrap();
    let after = it.clone();
    for other in [
        one(Verdict::ChangesRequested),
        None,
        Some(vec![verdict_for(CASE, Verdict::Pass, Some("ok"))]),
    ] {
        let got = run(
            &mut it,
            2,
            per_case(Verdict::ChangesRequested, other),
            &rv(),
            &b,
        );
        assert_eq!(got, Err(RuleError::IdempotencyConflict));
    }
    let k = per_case(Verdict::ChangesRequested, one(Verdict::Pass));
    assert!(run(&mut it, 2, k, &rv(), &b).unwrap().replayed);
    assert_eq!(it, after);
    let mut h = pernix_rules::Fnv::new();
    h.tag(31).put(&file()).put(&Verdict::Pass);
    assert_eq!(
        pernix_rules::fingerprint(&per_case(Verdict::Pass, None)),
        h.finish()
    );
}

/// R5.2: an empty `cases` list and an absent one are the same request under one key; both keep
/// the fingerprint a key recorded before per-case verdicts has.
#[test]
fn empty_cases_replay_as_absent() {
    let mut h = pernix_rules::Fnv::new();
    h.tag(31).put(&file()).put(&Verdict::Pass);
    let before = h.finish();
    for (first, again) in [(Some(vec![]), None), (None, Some(vec![]))] {
        assert_eq!(
            pernix_rules::fingerprint(&per_case(Verdict::Pass, first.clone())),
            before
        );
        let (mut it, b) = with_cases();
        run(&mut it, 2, per_case(Verdict::Pass, first), &rv(), &b).unwrap();
        let after = it.clone();
        let got = run(&mut it, 2, per_case(Verdict::Pass, again), &rv(), &b).unwrap();
        assert!(got.replayed);
        assert_eq!(it, after);
    }
}

/// R5.10: without per-case data any overall verdict is accepted.
#[test]
fn no_case_data_any_verdict() {
    for verdict in [Verdict::Pass, Verdict::ChangesRequested] {
        for list in [None, Some(vec![])] {
            let (mut it, b) = with_cases();
            run(&mut it, 2, per_case(verdict, list), &rv(), &b).unwrap();
            assert_eq!(it.qa.case_review, Some((ActorRef::Agent(1), verdict)));
        }
    }
}

/// PF23: the current case author, which holds no role (R4), may waive like QA; another
/// plain agent still may not.
#[test]
fn case_author_waives() {
    let (mut it, b) = setup();
    code_fail(&mut it);
    run(&mut it, 1, cases(&[CASE]), &ag(), &b).unwrap();
    let good = waiver("tracked separately", id(2));
    let other = rv();
    let e = run(&mut it.clone(), 2, waive(0, CASE, good.clone()), &other, &b).unwrap_err();
    assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    run(&mut it, 2, waive(0, CASE, good.clone()), &ag(), &b).unwrap();
    assert_eq!(it.qa.runs[0].cases[0].waiver, Some(good));
}
