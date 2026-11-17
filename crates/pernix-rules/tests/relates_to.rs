//! `relatesTo` on create: unknown ids rejected (R2.5), follow-ups to terminal items (R18.3).

mod support;

use pernix_model::{ItemType, RuleError, Status};
use pernix_rules::create;
use support::*;

/// R2.5: a `relatesTo` id absent from the board rejects with `UnknownItem`; nothing is created.
#[test]
fn unknown_relates_to_rejected() {
    let mut board = VecBoard::default();
    let known = board.add(1, Status::Planned);
    let before = board.items.clone();
    let mut args = create_args(ItemType::OneOff, Status::Draft);
    args.relates_to = Box::new([known, id(9)]);
    assert_eq!(
        create(args, key("c1"), &H, &ctx(&board)),
        Err(RuleError::UnknownItem(id(9)))
    );
    assert_eq!(board.items, before);
}

/// R18.3: a follow-up item may relate to Done and Abandoned items; they stay unchanged.
#[test]
fn follow_up_relates_to_terminal_items() {
    let mut done = fixture(ItemType::OneOff, Status::Done);
    done.id = id(1);
    let mut abandoned = fixture(ItemType::Spec, Status::Abandoned);
    abandoned.id = id(2);
    let (done_before, abandoned_before) = (done.clone(), abandoned.clone());
    let board = VecBoard::of(&[&done, &abandoned]);
    let board_before = board.items.clone();

    let mut args = create_args(ItemType::OneOff, Status::Draft);
    args.relates_to = Box::new([done.id, abandoned.id]);
    let item = create(args, key("c1"), &H, &ctx(&board)).expect("follow-up accepted");

    assert_eq!(&*item.relates_to, &[done.id, abandoned.id]);
    assert_eq!(done, done_before);
    assert_eq!(abandoned, abandoned_before);
    assert_eq!(board.items, board_before);
}
