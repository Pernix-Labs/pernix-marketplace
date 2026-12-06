//! Idempotent replay (R19.2) and pinned fingerprint vectors: any change to the encoding
//! fails here, because a stored fingerprint must keep matching after upgrades.

mod support;

use pernix_model::*;
use pernix_rules::{Applied, apply, fingerprint};
use support::*;

#[test]
fn replay_is_a_no_op() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::Planned);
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
    let mut i = fixture(ItemType::Task, Status::Draft);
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
    let mut i = fixture(ItemType::Task, Status::Draft);
    apply(&mut i, cmd("k", mv(Status::Planned)), &H, &ctx(&b)).unwrap();
    let after = i.clone();
    let got = apply(&mut i, cmd("k", mv(Status::Abandoned)), &H, &ctx(&b));
    assert_eq!(got, Err(RuleError::IdempotencyConflict));
    assert_eq!(i, after);
}

#[test]
fn events_carry_key_and_fingerprint() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::Planned);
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
    // Review F1: `Some(b)` keeps the old bool bytes, `None` (Use default) is new tag 2.
    let am = |on| fingerprint(&CommandKind::SetAutoMerge { on });
    assert_eq!(am(Some(true)), PIN_AM_ON);
    assert_eq!(am(Some(false)), PIN_AM_OFF);
    assert_eq!(am(None), PIN_AM_UNSET);
    let create = |auto_merge| {
        fingerprint(&CreateItem {
            auto_merge,
            ..create_args(ItemType::Spec, Status::Draft)
        })
    };
    assert_eq!(create(Some(true)), PIN_CREATE_AM_ON);
    assert_eq!(create(Some(false)), PIN_CREATE_AM_OFF);
    // auto-approve-default C2: `Some(set)` keeps the old set byte, `None` (Use default) is u8::MAX.
    let aa = |set| fingerprint(&CommandKind::SetAutoApprove { set });
    // P2: the pinned set is the three pre-test-cases docs; their bits did not move.
    assert_eq!(aa(Some(DocSet::LEGACY_ALL)), PIN_AA_ALL);
    assert_ne!(aa(Some(DocSet::ALL)), PIN_AA_ALL);
    assert_eq!(aa(Some(DocSet::NONE)), PIN_AA_NONE);
    assert_eq!(aa(None), PIN_AA_UNSET);
}

/// Tag 11, then the old set byte 7 / 0; `None` tag 255.
const PIN_AA_ALL: u64 = 0x0851_2107_b505_7177;
const PIN_AA_NONE: u64 = 0x0851_1e07_b505_6c5e;
const PIN_AA_UNSET: u64 = 0x0851_c907_b506_8eef;

/// Tag 12, then the old bool byte 1 / 0; `None` tag 2.
const PIN_AM_ON: u64 = 0x0840_1f07_b4f6_fade;
const PIN_AM_OFF: u64 = 0x0840_2007_b4f6_fc91;
const PIN_AM_UNSET: u64 = 0x0840_1e07_b4f6_f92b;
/// `create_args(Spec, Draft)` with `autoMerge` as the old bool byte 1 / 0.
const PIN_CREATE_AM_ON: u64 = 0xd7a9_db9d_0528_5e38;
const PIN_CREATE_AM_OFF: u64 = 0x9cae_6a5b_c524_c213;

/// Tag 8, raw id bytes, `Until::Implement` tag 1.
const PIN_ADD_DEP: u64 = 0xa218_2967_4520_397a;
/// Tag 0, `Pr` 6, `Some` + u32-le len + "because", `Some` + "go ahead", `None`, `Some` + 7u32-le.
const PIN_MOVE: u64 = 0x403e_268e_4d40_93c9;

#[test]
fn create_fingerprint_covers_deps_skips_and_reason() {
    let base = create_args(ItemType::Task, Status::Draft);
    let with = |deps: Option<&[NewDependency]>, skips: Option<Skips>, reason: Option<&str>| {
        fingerprint(&CreateItem {
            deps: deps.map(Into::into),
            skips,
            skips_reason: reason.map(Into::into),
            ..base.clone()
        })
    };
    let d = |n: u8, until: Until| NewDependency {
        target: id(n),
        until,
    };
    let qa = Some(Skips::NONE.with(Stage::Qa));
    let first = with(Some(&[d(2, Until::Start)]), qa, Some("r"));
    // Same key, different deps / skips / reason: a different fingerprint, so the replay
    // check in the engine refuses it with `IdempotencyConflict` (R13.4).
    for other in [
        with(Some(&[d(3, Until::Start)]), qa, Some("r")),
        with(Some(&[d(2, Until::Merge)]), qa, Some("r")),
        with(
            Some(&[d(2, Until::Start), d(3, Until::Start)]),
            qa,
            Some("r"),
        ),
        with(Some(&[]), qa, Some("r")),
        with(Some(&[d(2, Until::Start)]), Some(Skips::ALL), Some("r")),
        with(Some(&[d(2, Until::Start)]), qa, Some("s")),
        with(Some(&[d(2, Until::Start)]), qa, None),
    ] {
        assert_ne!(first, other);
    }
    assert_eq!(first, with(Some(&[d(2, Until::Start)]), qa, Some("r")));
}

/// Review 2 F7: `deps: []` and empty skips mean the same as absent, so a retry that sends them
/// after a first try without them replays instead of 409 (R13.3).
#[test]
fn create_fingerprint_treats_empty_deps_and_skips_as_absent() {
    let base = create_args(ItemType::Task, Status::Draft);
    let with = |deps: Option<&[NewDependency]>, skips: Option<Skips>| {
        fingerprint(&CreateItem {
            deps: deps.map(Into::into),
            skips,
            ..base.clone()
        })
    };
    let none = with(None, None);
    assert_eq!(none, fingerprint(&base));
    assert_eq!(with(Some(&[]), None), none);
    assert_eq!(with(None, Some(Skips::NONE)), none);
    assert_eq!(with(Some(&[]), Some(Skips::NONE)), none);
}

/// Commands without the fields added by spec api-gaps keep their stored fingerprints.
#[test]
fn added_fields_absent_keep_old_fingerprints() {
    let mut h = pernix_rules::Fnv::new();
    h.tag(34).put(&sha(2)).put(&Ci::Green);
    let ci = CommandKind::RecordCi {
        head: sha(2),
        ci: Ci::Green,
        checks: None,
        run_url: None,
    };
    assert_eq!(fingerprint(&ci), h.finish());
    assert_ne!(
        fingerprint(&ci),
        fingerprint(&CommandKind::RecordCi {
            head: sha(2),
            ci: Ci::Green,
            checks: None,
            run_url: Some("https://ci.io/1".into()),
        })
    );
}

/// R12.10 (R-3b): `low`, `medium`, `high` keep the fingerprints stored before the open effort set.
#[test]
fn effort_fingerprint_unchanged_for_old_values() {
    let edit = |effort| fingerprint(&CommandKind::EditEffort { effort });
    let old = [
        edit(None),
        edit(Some(Effort::Low)),
        edit(Some(Effort::Medium)),
        edit(Some(Effort::High)),
    ];
    assert_eq!(
        old,
        [
            0x082b_bc07_b4e5_a99b,
            0xc7f6_b618_623c_4f38,
            0xc7f6_b718_623c_50eb,
            0xc7f6_b818_623c_529e,
        ]
    );
    let create = CreateItem {
        effort: Some(Effort::High),
        // Pinned when `autoMerge` was a required bool: `false` keeps its byte (review F1).
        auto_merge: Some(false),
        ..create_args(ItemType::Task, Status::Draft)
    };
    assert_eq!(fingerprint(&create), 0x7701_8bb1_6141_52eb);
    let xhigh = edit(Effort::parse("xhigh"));
    assert!(!old.contains(&xhigh), "{xhigh:x}");
}
