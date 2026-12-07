//! QA runs by approved case id, FAIL routing, legacy case review, waivers, independence
//! (R10, R5, Q4).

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

const CASE: &str = "TC1";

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

/// New-path QA item (case author = qa, no recorded legacy cases) plus a follow-up item 2 on
/// the board.
fn setup() -> (Item, VecBoard) {
    let mut it = fixture(ItemType::Task, Status::Qa);
    it.qa.cases = None;
    let mut b = VecBoard::of(&[&it]);
    b.add(2, Status::Planned);
    (it, b)
}

/// QA run on a legacy item: recorded `qa.cases`, test cases not approved (Q4).
fn legacy(it: &mut Item) {
    it.qa.cases = Some(att(11));
    it.docs.as_mut().unwrap()[DocKind::TestCases as usize] = DocState::default();
}

/// Approved test cases with these ids.
fn approve_cases(it: &mut Item, ids: &[&str]) {
    let s = &mut it.docs.as_mut().unwrap()[DocKind::TestCases as usize];
    s.cases = Some(ids.iter().map(|i| Box::from(*i)).collect());
}

#[test]
fn record_actors() {
    let (mut it, b) = setup();
    for a in [H, SYS] {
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

/// R5.8: whoever uploaded a test-cases version is a case author and may not run QA.
#[test]
fn test_cases_uploader_may_not_run() {
    let (mut it, b) = setup();
    approve_cases(&mut it, &[CASE]);
    it.qa.case_author = None;
    // qa (actor 2) uploaded a test-cases version.
    it.history.append(
        NOW,
        ActorRef::Agent(2),
        Channel::CliTerminal,
        key("up"),
        0,
        Op::DocUploaded {
            doc: DocKind::TestCases,
            attachment: att(12),
        },
    );
    let report = || run_report(vec![result(CaseOutcome::Pass)]);
    assert_eq!(
        run(&mut it.clone(), 1, report(), &qa(), &b).unwrap_err(),
        RuleError::NotIndependent {
            role: IndependenceRole::CaseAuthor
        }
    );
    // Another agent, neither uploader nor implementer, runs.
    run(&mut it, 1, report(), &ag(), &b).unwrap();
}

/// R5.2: a run needs the test cases approved.
#[test]
fn run_needs_approved_test_cases() {
    let (it, b) = setup();
    for gate in [DocGate::PendingReview, DocGate::ChangesRequested] {
        let mut x = it.clone();
        x.docs.as_mut().unwrap()[DocKind::TestCases as usize].gate = gate;
        assert_eq!(
            run(
                &mut x,
                1,
                run_report(vec![result(CaseOutcome::Pass)]),
                &rv(),
                &b
            )
            .unwrap_err(),
            RuleError::DocNotApproved {
                doc: DocKind::TestCases
            }
        );
    }
}

/// R5.3: every approved id once, no other; the refusal names the first bad or missing id.
#[test]
fn run_names_approved_ids_once() {
    let (mut it, b) = setup();
    approve_cases(&mut it, &["TC1", "TC2"]);
    let named = |ids: &[&str]| {
        run_report(
            ids.iter()
                .map(|c| CaseResult {
                    case: (*c).into(),
                    outcome: CaseOutcome::Pass,
                    waiver: None,
                })
                .collect(),
        )
    };
    for (ids, bad) in [
        (&["TC1"][..], "TC2"),
        (&["TC1", "TC2", "TC1"], "TC1"),
        (&["TC1", "TC3", "TC2"], "TC3"),
        (&[], "TC1"),
    ] {
        assert_eq!(
            run(&mut it.clone(), 1, named(ids), &rv(), &b).unwrap_err(),
            RuleError::CaseMismatch { case: bad.into() },
            "{ids:?}"
        );
    }
    run(&mut it, 1, named(&["TC2", "TC1"]), &rv(), &b).unwrap();
    assert_eq!(it.qa.runs.len(), 2);
}

#[test]
fn fail_routing_per_class() {
    let (it, b) = setup();

    let mut code = it.clone();
    let k = run_report(vec![result(CaseOutcome::Fail(FailClass::Code))]);
    run(&mut code, 1, k, &rv(), &b).unwrap();
    assert_eq!(code.qa.rejections, 1);
    assert_eq!(code.qa.runs.len(), 2);
    assert_eq!(code.qa.runs[1].by, ActorRef::Agent(1));
    assert_eq!(
        code.history.as_slice().last().unwrap().op,
        Op::QaRun { index: 1 }
    );
    assert_eq!(code.docs, it.docs, "fail:code keeps the test cases");

    let mut env = it;
    let k = run_report(vec![result(CaseOutcome::Fail(FailClass::Env))]);
    run(&mut env, 1, k, &rv(), &b).unwrap();
    assert_eq!((env.qa.rejections, env.status), (0, Status::Qa));
}

/// R5.4: fail:case sends the test cases back on the current version; the approval moves to
/// history; a new approved version lets QA run again.
#[test]
fn fail_case_resets_test_cases() {
    let (mut it, b) = setup();
    let before = it.docs.as_ref().unwrap()[DocKind::TestCases as usize].clone();
    let k = run_report(vec![result(CaseOutcome::Fail(FailClass::Case))]);
    run(&mut it, 1, k, &rv(), &b).unwrap();
    let s = &it.docs.as_ref().unwrap()[DocKind::TestCases as usize];
    assert_eq!(
        (s.gate, s.changes_on, s.approval.as_ref()),
        (DocGate::ChangesRequested, before.current, None)
    );
    assert_eq!(it.qa.rejections, 0);
    let ops: Vec<_> = it
        .history
        .as_slice()
        .iter()
        .rev()
        .take(2)
        .map(|e| &e.op)
        .collect();
    assert_eq!(
        ops,
        [
            &Op::DocReset {
                doc: DocKind::TestCases,
                previous: Box::new(before.approval.unwrap()),
            },
            &Op::QaRun { index: 1 },
        ]
    );
    // Other docs untouched; the item stays in QA and cannot run until a new version is approved.
    assert_eq!(it.status, Status::Qa);
    assert_eq!(
        run(
            &mut it,
            2,
            run_report(vec![result(CaseOutcome::Pass)]),
            &rv(),
            &b
        )
        .unwrap_err(),
        RuleError::DocNotApproved {
            doc: DocKind::TestCases
        }
    );
    let file2 = NewAttachment {
        hash: ContentHash([9; 32]),
        ..file()
    };
    let upload = CommandKind::UploadDoc {
        doc: DocKind::TestCases,
        file: file2,
        cases: Some(Box::new([CASE.into()])),
    };
    run(&mut it, 3, upload, &as_(), &b).unwrap();
    let submit = CommandKind::SubmitDoc {
        doc: DocKind::TestCases,
    };
    run(&mut it, 4, submit, &as_(), &b).unwrap();
    let approve = CommandKind::ApproveDoc {
        doc: DocKind::TestCases,
        hash: ContentHash([9; 32]),
        via: Via::Ui,
        quote: None,
    };
    run(&mut it, 5, approve, &H, &b).unwrap();
    run(
        &mut it,
        6,
        run_report(vec![result(CaseOutcome::Pass)]),
        &rv(),
        &b,
    )
    .unwrap();
    assert_eq!(it.qa.runs.len(), 3);
}

/// Q4: a legacy item runs under the old checks: phase execution, free case names; fail:case
/// keeps phase execution so the item stays finishable; its test-cases slot stays untouched.
#[test]
fn legacy_item_keeps_old_checks() {
    let (mut it, b) = setup();
    legacy(&mut it);
    let free = |outcome| CaseResult {
        case: "docs/test-cases/feature/a.md".into(),
        outcome,
        waiver: None,
    };
    let mut case = it.clone();
    run(
        &mut case,
        1,
        run_report(vec![
            free(CaseOutcome::Pass),
            free(CaseOutcome::Fail(FailClass::Case)),
        ]),
        &rv(),
        &b,
    )
    .unwrap();
    assert_eq!(
        (case.qa.phase, case.qa.case_review),
        (QaPhase::Execution, it.qa.case_review)
    );
    assert_eq!(case.docs, it.docs);
    // The item stays finishable: the next run records.
    run(
        &mut case,
        2,
        run_report(vec![free(CaseOutcome::Pass)]),
        &rv(),
        &b,
    )
    .unwrap();
    // Outside phase execution a legacy run is refused.
    let mut cases = it.clone();
    cases.qa.phase = QaPhase::Cases;
    assert_eq!(
        run(
            &mut cases,
            2,
            run_report(vec![free(CaseOutcome::Pass)]),
            &rv(),
            &b
        )
        .unwrap_err(),
        RuleError::WrongStage {
            action: Action::RecordRun,
            status: Status::Qa
        }
    );
    // Once its test cases are approved the item leaves the legacy path.
    let mut x = it.clone();
    x.docs = fixture(ItemType::Task, Status::Qa).docs;
    assert_eq!(
        run(
            &mut x,
            1,
            run_report(vec![free(CaseOutcome::Pass)]),
            &rv(),
            &b
        )
        .unwrap_err(),
        RuleError::CaseMismatch {
            case: "docs/test-cases/feature/a.md".into()
        }
    );
}

/// Q4: a legacy item back in QA after a code fail resumes in phase execution and finishes.
#[test]
fn legacy_item_reenters_qa_in_execution() {
    let (mut it, b) = setup();
    legacy(&mut it);
    let free = |outcome| CaseResult {
        case: "docs/test-cases/feature/a.md".into(),
        outcome,
        waiver: None,
    };
    let code = run_report(vec![free(CaseOutcome::Fail(FailClass::Code))]);
    run(&mut it, 1, code, &rv(), &b).unwrap();
    run(&mut it, 2, mv(Status::InProgress), &H, &b).unwrap();
    run(
        &mut it,
        3,
        CommandKind::RecordPush { sha: sha(3) },
        &as_(),
        &b,
    )
    .unwrap();
    run(&mut it, 4, mv(Status::CodeReview), &as_(), &b).unwrap();
    let review = CommandKind::RecordReview {
        report: file(),
        verdict: Verdict::Pass,
        head: Some(sha(3)),
        findings: None,
    };
    run(&mut it, 5, review, &rv(), &b).unwrap();
    run(&mut it, 6, mv(Status::Qa), &as_(), &b).unwrap();
    assert_eq!(
        (it.status, it.qa.phase, it.qa.case_review),
        (
            Status::Qa,
            QaPhase::Execution,
            Some((ActorRef::Agent(2), Verdict::Pass))
        )
    );
    let pass = CommandKind::RecordRun {
        report: file(),
        head: sha(3),
        cases: Box::new([free(CaseOutcome::Pass)]),
    };
    run(&mut it, 7, pass, &rv(), &b).unwrap();
    run(&mut it, 8, mv(Status::Pr), &H, &b).unwrap();
    assert_eq!(it.status, Status::Pr);
}

/// R5.5, Q4: `CasesReviewedPass` gates T12 on a legacy item only; a new item needs approved
/// test cases instead.
#[test]
fn case_review_pass_only_for_legacy() {
    let (mut it, b) = setup();
    it.qa.case_review = None;
    let pres = |it: &Item| match run(&mut it.clone(), 1, mv(Status::Pr), &H, &b) {
        Err(RuleError::Preconditions(r)) => r.failed,
        other => panic!("{other:?}"),
    };
    let mut old = it.clone();
    legacy(&mut old);
    assert!(pres(&old).contains(Pre::CasesReviewedPass));
    assert!(!pres(&old).contains(Pre::DocsApproved));
    let mut new = it;
    new.docs.as_mut().unwrap()[DocKind::TestCases as usize].gate = DocGate::ChangesRequested;
    assert!(!pres(&new).contains(Pre::CasesReviewedPass));
    assert!(pres(&new).contains(Pre::DocsApproved));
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

/// PF23: the current case author, which holds no role (R4), may waive like QA; another
/// plain agent still may not.
#[test]
fn case_author_waives() {
    let (mut it, b) = setup();
    code_fail(&mut it);
    it.actors.push(ag_agent());
    it.qa.case_author = Some(ActorRef::Agent(3));
    let good = waiver("tracked separately", id(2));
    let other = rv();
    let e = run(&mut it.clone(), 2, waive(0, CASE, good.clone()), &other, &b).unwrap_err();
    assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    run(&mut it, 2, waive(0, CASE, good.clone()), &ag(), &b).unwrap();
    assert_eq!(it.qa.runs[0].cases[0].waiver, Some(good));
}
