//! Done without a pull request (T19, it_a420aa4cb8): the human moves a Spec or Task to Done with a
//! reason; the foreman needs the human's word; an open linked PR or an open assignment refuses.

mod support;

use pernix_model::{Assignee, ItemType, Op, Outcome, PreFailure, RowId, RuleError, Status};
use pernix_rules::{EdgeState, apply, edge_state};
use support::*;

#[test]
fn done_without_pr_needs_word_and_no_open_pr() {
    let board = VecBoard::default();
    // An ended assignment with its worktree removed, and no PR: the state T19 accepts.
    let mut ready = fixture(ItemType::Spec, Status::InProgress);
    ready.assignee = Assignee::None;
    ready.assignments = fixture(ItemType::Spec, Status::Done).assignments;

    // The foreman without the human's word is refused.
    let got = apply(
        &mut ready.clone(),
        cmd("k0", mv_unquoted(Status::Done)),
        &fm(),
        &ctx(&board),
    );
    assert_eq!(got, Err(RuleError::HumanWordRequired));

    // The human closes it with a reason; the item records the outcome.
    let mut done = ready.clone();
    apply(&mut done, cmd("k1", mv(Status::Done)), &H, &ctx(&board)).unwrap();
    assert_eq!(done.status, Status::Done);
    assert_eq!(done.outcome, Some(Outcome::ClosedWithoutPr));
    assert!(
        done.history
            .as_slice()
            .iter()
            .any(|e| e.op == Op::Outcome(Outcome::ClosedWithoutPr))
    );

    // The foreman with the human's word closes it too.
    apply(
        &mut ready.clone(),
        cmd("k2", mv(Status::Done)),
        &fm(),
        &ctx(&board),
    )
    .unwrap();

    // An open linked PR refuses the move.
    let mut open_pr = ready;
    let mut pr = fixture(ItemType::Spec, Status::Done).pr.unwrap();
    pr.merged = None;
    open_pr.pr = Some(pr);
    let got = apply(&mut open_pr, cmd("k3", mv(Status::Done)), &H, &ctx(&board));
    assert!(matches!(
        got,
        Err(RuleError::Preconditions(r)) if r.primary == PreFailure::PrLinked
    ));

    // A linked PR the CI loop saw closed unmerged does not refuse.
    open_pr.pr.as_mut().unwrap().closed_at = Some(NOW);
    apply(&mut open_pr, cmd("k4", mv(Status::Done)), &H, &ctx(&board)).unwrap();
    assert_eq!(open_pr.status, Status::Done);

    // An open assignment refuses the move.
    let mut running = fixture(ItemType::Spec, Status::InProgress);
    let got = apply(&mut running, cmd("k5", mv(Status::Done)), &H, &ctx(&board));
    assert!(matches!(
        got,
        Err(RuleError::Preconditions(r)) if r.primary == PreFailure::AssignmentNotEnded
    ));

    // In PR, the PR closed unmerged, the assignment open: the refusal is T19's, never T14's.
    let mut closed = fixture(ItemType::Spec, Status::Pr);
    let mut pr = fixture(ItemType::Spec, Status::Done).pr.unwrap();
    pr.merged = None;
    pr.closed_at = Some(NOW);
    closed.pr = Some(pr);
    closed.assignments = fixture(ItemType::Spec, Status::InProgress).assignments;
    let got = apply(&mut closed, cmd("k6", mv(Status::Done)), &H, &ctx(&board));
    assert!(matches!(
        got,
        Err(RuleError::Preconditions(r))
            if r.row == RowId::T19 && r.primary == PreFailure::AssignmentNotEnded
    ));
}

/// An item that waits for a Spec closed without a PR resolves its edge, as after a normal Done.
#[test]
fn waiting_item_resolves_after_done_without_pr() {
    let empty = VecBoard::default();
    let mut target = fixture(ItemType::Spec, Status::InProgress);
    target.assignee = Assignee::None;
    target.assignments = fixture(ItemType::Spec, Status::Done).assignments;
    apply(&mut target, cmd("k0", mv(Status::Done)), &H, &ctx(&empty)).unwrap();
    assert_eq!(target.outcome, Some(Outcome::ClosedWithoutPr));

    let mut board = VecBoard::default();
    board.put(&target);
    assert_eq!(edge_state(&board, target.id), EdgeState::Resolved);
}
