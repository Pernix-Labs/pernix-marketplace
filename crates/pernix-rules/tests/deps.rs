//! Dependencies: add/remove, cycle check, gates per `until`, locks, abandoned targets (R7).

mod support;

use pernix_model::*;
use pernix_rules::{EdgeState, apply, edge_state, merge_ready};
use support::*;

fn add(target: ItemId, until: Until) -> CommandKind {
    CommandKind::AddDependency { target, until }
}

/// Board holding `items`; returns the board with `item` (id 1) on it.
/// `(id, status, edges as (target id, until))`.
type Other<'a> = (u8, Status, &'a [(u8, Until)]);

fn board_with(item: &Item, others: &[Other<'_>]) -> VecBoard {
    let mut b = VecBoard::of(&[item]);
    for (n, status, edges) in others {
        let mut it = fixture(ItemType::Task, *status);
        it.id = id(*n);
        it.deps = edges
            .iter()
            .map(|(t, until)| Dependency {
                target: id(*t),
                until: *until,
                added_at: Millis(1),
            })
            .collect();
        b.put(&it);
    }
    b
}

fn reject(item: &mut Item, kind: CommandKind, actor: &Actor, b: &VecBoard) -> RuleError {
    let before = item.clone();
    let err = apply(item, cmd("k1", kind), actor, &ctx(b)).unwrap_err();
    assert_eq!(*item, before);
    err
}

#[test]
fn add_and_remove() {
    let mut i = fixture(ItemType::Task, Status::Draft);
    let b = board_with(&i, &[(2, Status::Planned, &[])]);
    apply(&mut i, cmd("k1", add(id(2), Until::Start)), &fm(), &ctx(&b)).unwrap();
    assert_eq!(
        i.deps,
        [Dependency {
            target: id(2),
            until: Until::Start,
            added_at: NOW
        }]
    );
    // Same target again replaces the edge.
    apply(&mut i, cmd("k2", add(id(2), Until::Merge)), &H, &ctx(&b)).unwrap();
    assert_eq!(i.deps.len(), 1);
    assert_eq!(i.deps[0].until, Until::Merge);
    apply(
        &mut i,
        cmd("k3", CommandKind::RemoveDependency { target: id(2) }),
        &H,
        &ctx(&b),
    )
    .unwrap();
    assert!(i.deps.is_empty());
    assert_eq!(i.history.len(), 4, "added, removed + added, removed");
}

#[test]
fn actor_rules() {
    let mut i = fixture(ItemType::Task, Status::Draft);
    let b = board_with(&i, &[(2, Status::Planned, &[])]);
    for actor in [ag(), SYS] {
        let err = reject(&mut i, add(id(2), Until::Start), &actor, &b);
        assert!(
            matches!(
                err,
                RuleError::ActorNotAllowed {
                    action: Action::AddDependency,
                    ..
                }
            ),
            "{err:?}"
        );
    }
}

#[test]
fn self_edge_and_unknown_target() {
    let mut i = fixture(ItemType::Task, Status::Draft);
    let b = board_with(&i, &[]);
    assert_eq!(
        reject(&mut i, add(id(1), Until::Start), &H, &b),
        RuleError::DependencyCycle {
            path: Box::new([id(1), id(1)])
        }
    );
    assert_eq!(
        reject(&mut i, add(id(9), Until::Start), &H, &b),
        RuleError::UnknownItem(id(9))
    );
    assert_eq!(
        reject(
            &mut i,
            CommandKind::RemoveDependency { target: id(9) },
            &H,
            &b
        ),
        RuleError::UnknownDependency(id(9))
    );
}

#[test]
fn two_and_three_cycles_name_the_path() {
    // 2 -> 1 exists: adding 1 -> 2 closes a 2-cycle.
    let mut i = fixture(ItemType::Task, Status::Draft);
    let b = board_with(&i, &[(2, Status::Planned, &[(1, Until::Start)])]);
    assert_eq!(
        reject(&mut i, add(id(2), Until::Start), &H, &b),
        RuleError::DependencyCycle {
            path: Box::new([id(1), id(2), id(1)])
        }
    );
    // 2 -> 3 -> 1 exists (plus a side branch 2 -> 4): adding 1 -> 2 closes a 3-cycle.
    let b = board_with(
        &i,
        &[
            (2, Status::Planned, &[(4, Until::Start), (3, Until::Merge)]),
            (3, Status::Planned, &[(1, Until::Implement)]),
            (4, Status::Planned, &[]),
        ],
    );
    assert_eq!(
        reject(&mut i, add(id(2), Until::Start), &H, &b),
        RuleError::DependencyCycle {
            path: Box::new([id(1), id(2), id(3), id(1)])
        }
    );
}

#[test]
fn acyclic_add_succeeds() {
    let mut i = fixture(ItemType::Task, Status::Draft);
    let b = board_with(
        &i,
        &[
            (2, Status::Planned, &[(3, Until::Start)]),
            (3, Status::Planned, &[]),
        ],
    );
    apply(&mut i, cmd("k1", add(id(2), Until::Start)), &H, &ctx(&b)).unwrap();
    apply(&mut i, cmd("k2", add(id(3), Until::Start)), &H, &ctx(&b)).unwrap();
    assert_eq!(i.deps.len(), 2);
}

#[test]
fn gate_per_until() {
    let start = || CommandKind::Start(start_args());
    for (until, blocks_start) in [
        (Until::Start, true),
        (Until::Implement, true),
        (Until::Merge, false),
    ] {
        let mut i = fixture(ItemType::Task, Status::Planned);
        i.deps.push(Dependency {
            target: id(2),
            until,
            added_at: Millis(1),
        });
        let b = board_with(&i, &[(2, Status::InProgress, &[])]);
        let mut probe = i.clone();
        let got = apply(&mut probe, cmd("k1", start()), &H, &ctx(&b));
        assert_eq!(got.is_err(), blocks_start, "{until:?}");
        if blocks_start {
            assert_eq!(probe, i, "{until:?}");
        }
        // Spec start waits only on `start` edges; `implement` gates T6.
        let mut s = fixture(ItemType::Spec, Status::Planned);
        s.deps = i.deps.clone();
        let s_before = s.clone();
        let got = apply(&mut s, cmd("k1", start()), &H, &ctx(&b));
        assert_eq!(got.is_err(), until == Until::Start, "spec {until:?}");
        if got.is_err() {
            assert_eq!(s, s_before, "spec {until:?}");
        }
        // Resolved once the target is Done.
        let b = board_with(&i, &[(2, Status::Done, &[])]);
        apply(&mut i, cmd("k1", start()), &H, &ctx(&b)).unwrap();
    }
    let mut s = fixture(ItemType::Spec, Status::Specifying);
    s.deps.push(Dependency {
        target: id(2),
        until: Until::Implement,
        added_at: Millis(1),
    });
    let b = board_with(&s, &[(2, Status::Qa, &[])]);
    assert!(matches!(
        reject(&mut s, mv(Status::InProgress), &H, &b),
        RuleError::Preconditions(r) if r.failed == PreSet::of(Pre::ImplementEdges)
    ));
}

#[test]
fn lock_after_gate_point() {
    let b0 = |i: &Item| board_with(i, &[(2, Status::Planned, &[])]);
    // Start gate passed once the item left Planned.
    let mut i = fixture(ItemType::Task, Status::InProgress);
    i.deps.push(Dependency {
        target: id(2),
        until: Until::Start,
        added_at: Millis(1),
    });
    let b = b0(&i);
    let locked = RuleError::FieldLocked {
        field: Field::Dependency,
        status: Status::InProgress,
    };
    assert_eq!(
        reject(
            &mut i,
            CommandKind::RemoveDependency { target: id(2) },
            &H,
            &b
        ),
        locked
    );
    assert_eq!(
        reject(&mut i, add(id(2), Until::Merge), &H, &b),
        locked,
        "replacing a locked edge"
    );
    assert_eq!(
        reject(&mut i, add(id(3), Until::Implement), &fm(), &b),
        locked
    );
    // A merge edge is still editable In Progress.
    let mut j = fixture(ItemType::Task, Status::InProgress);
    let b = b0(&j);
    apply(&mut j, cmd("k1", add(id(2), Until::Merge)), &H, &ctx(&b)).unwrap();
    // Specifying has passed start but not implement.
    let mut s = fixture(ItemType::Spec, Status::Specifying);
    let b = b0(&s);
    apply(
        &mut s,
        cmd("k1", add(id(2), Until::Implement)),
        &H,
        &ctx(&b),
    )
    .unwrap();
    // Locks win over actors (DD1).
    let mut k = fixture(ItemType::Task, Status::Qa);
    let b = b0(&k);
    let err = reject(&mut k, add(id(2), Until::Start), &ag(), &b);
    assert!(matches!(err, RuleError::FieldLocked { .. }));
}

#[test]
fn abandoned_target_stays_unresolved_and_named() {
    let mut i = fixture(ItemType::Task, Status::Planned);
    i.deps.push(Dependency {
        target: id(2),
        until: Until::Start,
        added_at: Millis(1),
    });
    let b = board_with(&i, &[(2, Status::Abandoned, &[])]);
    assert_eq!(edge_state(&b, id(2)), EdgeState::Abandoned);
    assert_eq!(edge_state(&b, id(7)), EdgeState::Missing);
    let err = reject(&mut i, CommandKind::Start(start_args()), &H, &b);
    assert!(matches!(
        err,
        RuleError::Preconditions(r)
            if r.primary == PreFailure::DependencyUnresolved { target: id(2), until: Until::Start }
    ));
}

#[test]
fn merge_readiness() {
    let mut i = fixture(ItemType::Task, Status::Pr);
    i.pr.as_mut().unwrap().merged = None;
    let b = board_with(&i, &[(2, Status::InProgress, &[])]);
    assert_eq!(merge_ready(&i, &b, true), Ok(()));
    i.deps.push(Dependency {
        target: id(2),
        until: Until::Merge,
        added_at: Millis(1),
    });
    let r = merge_ready(&i, &b, true).unwrap_err();
    assert_eq!(r.failed, PreSet::of(Pre::MergeEdges));
    assert_eq!(r.checked.len(), 7);
    assert_eq!(
        r.primary,
        PreFailure::DependencyUnresolved {
            target: id(2),
            until: Until::Merge
        }
    );
    let pr = i.pr.as_mut().unwrap();
    pr.ci = Ci::Red(RedCause::Own);
    pr.conflict = true;
    pr.verdict = PrVerdict::Pending;
    pr.permission = None;
    let r = merge_ready(&i, &b, true).unwrap_err();
    assert_eq!(r.failed.len(), 5);
    assert_eq!(r.primary, PreFailure::CiNotGreen);
    // Auto Merge implies permission (R8.10), for every type (R9.2).
    i.auto_merge = Some(true);
    assert!(
        !merge_ready(&i, &b, true)
            .unwrap_err()
            .failed
            .contains(Pre::MergePermission)
    );
}

/// it_80e0f27af1: a green without checks, also one stored before the fix, merges only in a repo
/// known to have no CI; a green with checks always.
#[test]
fn merge_ready_green_without_checks_needs_no_ci() {
    let mut i = fixture(ItemType::Task, Status::Pr);
    i.pr.as_mut().unwrap().merged = None;
    let b = board_with(&i, &[]);
    let r = merge_ready(&i, &b, false).unwrap_err();
    assert_eq!((r.failed.len(), r.primary), (1, PreFailure::CiNotGreen));
    let pass = Check {
        name: "build".into(),
        state: CheckState::Pass,
        url: None,
        at: Millis(1),
    };
    i.pr.as_mut().unwrap().checks = Some(Box::new([pass]));
    assert_eq!(merge_ready(&i, &b, false), Ok(()));
}

/// R8.3, R8.4: the verdict must be on the current head and a merge requested; each pre alone.
#[test]
fn merge_ready_needs_verdict_on_head_and_request() {
    let mut i = fixture(ItemType::Task, Status::Pr);
    i.pr.as_mut().unwrap().merged = None;
    let b = board_with(&i, &[]);
    assert_eq!(merge_ready(&i, &b, true), Ok(()));
    let only = |i: &Item| {
        let r = merge_ready(i, &b, true).unwrap_err();
        assert_eq!(r.failed.len(), 1, "{r:?}");
        r.primary
    };

    // A push after the verdict: the item and PR head move on, the verdict does not.
    let mut stale = i.clone();
    stale.head = Some(sha(3));
    stale.pr.as_mut().unwrap().head = sha(3);
    assert_eq!(only(&stale), PreFailure::VerdictStale);
    let mut none = i.clone();
    none.pr.as_mut().unwrap().verdict_head = None;
    assert_eq!(only(&none), PreFailure::VerdictStale);
    // PR head recorded but the item head moved past it.
    let mut ahead = i.clone();
    ahead.head = Some(sha(3));
    assert_eq!(only(&ahead), PreFailure::VerdictStale);

    let mut unrequested = i.clone();
    unrequested.pr.as_mut().unwrap().merge_request = None;
    assert_eq!(only(&unrequested), PreFailure::MergeNotRequested);
}

/// R3.4, R4.1-R4.3, R9.2: T14 `MergePermission` follows `own ?? default` for both types; no other
/// precondition moves.
#[test]
fn t14_follows_resolved_only() {
    for ty in [ItemType::Spec, ItemType::Task] {
        for own in [None, Some(false), Some(true)] {
            for default in [false, true] {
                let mut i = fixture(ty, Status::Pr);
                let pr = i.pr.as_mut().unwrap();
                pr.merged = None;
                pr.permission = None;
                pr.ci = Ci::Red(RedCause::Own);
                i.auto_merge = own;
                let mut b = board_with(&i, &[]);
                b.auto_merge_default = default;
                let failed = merge_ready(&i, &b, true).unwrap_err().failed;
                let resolved = own.unwrap_or(default);
                let mut want = PreSet::of(Pre::CiGreen);
                if !resolved {
                    want = want.with(Pre::MergePermission);
                }
                assert_eq!(failed, want, "{ty:?} {own:?} {default}");
            }
        }
    }
}
