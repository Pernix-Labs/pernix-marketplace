//! Idempotent replay (R19.2) and pinned fingerprint vectors: any change to the encoding
//! fails here, because a stored fingerprint must keep matching after upgrades.

mod support;

use pernix_model::*;
use pernix_rules::{Applied, apply, fingerprint};
use support::*;

#[test]
fn replay_is_a_no_op() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::OneOff, Status::Planned);
    let c = cmd("start-1", CommandKind::Start(start_args()));
    let first = apply(&mut i, c.clone(), &fm(), &ctx(&b)).unwrap();
    assert_eq!((first.first_seq, first.replayed), (1, false));
    assert!(first.count >= 3, "assignment, assignee, status");
    let after = i.clone();
    let again = apply(&mut i, c, &fm(), &ctx(&b)).unwrap();
    assert_eq!(
        again,
        Applied {
            replayed: true,
            ..first
        }
    );
    assert_eq!(i, after);
}

#[test]
fn replay_finds_older_command() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::OneOff, Status::Draft);
    apply(&mut i, cmd("a", mv(Status::Planned)), &H, &ctx(&b)).unwrap();
    apply(&mut i, cmd("b", mv(Status::Draft)), &H, &ctx(&b)).unwrap();
    let after = i.clone();
    let got = apply(&mut i, cmd("a", mv(Status::Planned)), &H, &ctx(&b)).unwrap();
    assert_eq!(
        got,
        Applied {
            first_seq: 1,
            count: 1,
            replayed: true
        }
    );
    assert_eq!(i, after);
}

#[test]
fn same_key_other_command_conflicts() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::OneOff, Status::Draft);
    apply(&mut i, cmd("k", mv(Status::Planned)), &H, &ctx(&b)).unwrap();
    let after = i.clone();
    let got = apply(&mut i, cmd("k", mv(Status::Abandoned)), &H, &ctx(&b));
    assert_eq!(got, Err(RuleError::IdempotencyConflict));
    assert_eq!(i, after);
}

#[test]
fn events_carry_key_and_fingerprint() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::OneOff, Status::Planned);
    let kind = CommandKind::Start(start_args());
    let fp = fingerprint(&kind);
    apply(&mut i, cmd("s1", kind), &fm(), &ctx(&b)).unwrap();
    assert!(
        i.history
            .as_slice()
            .iter()
            .all(|e| e.key == key("s1") && e.fingerprint == fp && e.at == NOW)
    );
    let seqs: Vec<u32> = i.history.as_slice().iter().map(|e| e.seq).collect();
    assert_eq!(seqs, (1..=seqs.len() as u32).collect::<Vec<_>>());
}

/// Known vectors, computed outside Rust from the encoding in `idem.rs`. Recompute only for a deliberate, migrated encoding change.
#[test]
fn pinned_fingerprints() {
    assert_eq!(fingerprint(&CommandKind::GrantMerge), 0xaf63_c04c_8601_bcf8);
    assert_eq!(
        fingerprint(&CommandKind::AddDependency {
            target: id(2),
            until: Until::Implement
        }),
        PIN_ADD_DEP
    );
    assert_eq!(fingerprint(&mv(Status::Pr)), PIN_MOVE);
}

/// Tag 8, raw id bytes, `Until::Implement` tag 1.
const PIN_ADD_DEP: u64 = 0xa218_2967_4520_397a;
/// Tag 0, `Pr` 6, `Some` + u32-le len + "because", `Some` + "go ahead", `None`, `Some` + 7u32-le.
const PIN_MOVE: u64 = 0x403e_268e_4d40_93c9;
