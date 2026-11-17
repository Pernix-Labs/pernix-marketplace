//! PR sub-states: CI per head, conflict, verdict, merge permission, merged, cleanup (R11).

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
    };
    let before = item.clone();
    let r = apply(item, cmd(&format!("k{n}"), kind), actor, &c);
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

/// PR item not yet merged, permission not granted.
fn pr_item() -> Item {
    let mut it = fixture(ItemType::OneOff, Status::Pr);
    let pr = it.pr.as_mut().unwrap();
    (pr.merged, pr.permission, pr.cleanup_done) = (None, None, false);
    for r in &mut it.assignments {
        r.worktree_fate = None;
    }
    it
}

fn last_op(it: &Item) -> &Op {
    &it.history.as_slice().last().unwrap().op
}

fn not_allowed(e: &RuleError) {
    assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
}

#[test]
fn actor_table() {
    let it = pr_item();
    let b = VecBoard::of(&[&it]);
    use CommandKind as C;
    let ci = C::RecordCi {
        head: sha(2),
        ci: Ci::Green,
    };
    let conflict = C::RecordConflict { conflict: true };
    let merged = C::RecordMerged { sha: sha(2) };
    let verdict = C::RecordVerdict {
        verdict: PrVerdict::Changes,
    };
    let cleanup = C::RecordCleanup {
        fates: Box::new([WorktreeFate::Removed]),
    };
    let table: [(CommandKind, &[Role]); 7] = [
        (ci, &[Role::SYS]),
        (conflict, &[Role::SYS]),
        (merged, &[Role::SYS]),
        (verdict, &[Role::H, Role::FM]),
        (C::GrantMerge, &[Role::H]),
        (C::RevokeMerge, &[Role::H]),
        (cleanup, &[Role::SYS, Role::FM, Role::H]),
    ];
    for (k, allowed) in table {
        for (role, a) in role_pool() {
            let r = run(&mut it.clone(), 1, k.clone(), &a, &b);
            if allowed.contains(&role) {
                r.unwrap();
            } else if matches!(k, C::GrantMerge | C::RevokeMerge) {
                let action = if k == C::GrantMerge {
                    Action::GrantMerge
                } else {
                    Action::RevokeMerge
                };
                assert_eq!(r.unwrap_err(), RuleError::HumanOnly { action }, "{role:?}");
            } else {
                not_allowed(&r.unwrap_err());
            }
        }
    }
}

#[test]
fn facts_recorded() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    run(
        &mut it,
        1,
        CommandKind::RecordConflict { conflict: true },
        &SYS,
        &b,
    )
    .unwrap();
    assert!(it.pr.as_ref().unwrap().conflict);
    assert_eq!(*last_op(&it), Op::PrConflict(true));

    let v = PrVerdict::Approved;
    run(
        &mut it,
        2,
        CommandKind::RecordVerdict { verdict: v },
        &fm(),
        &b,
    )
    .unwrap();
    let pr = it.pr.as_ref().unwrap();
    assert_eq!((pr.verdict, pr.verdict_at), (v, Some(NOW)));

    run(
        &mut it,
        3,
        CommandKind::RecordMerged { sha: sha(2) },
        &SYS,
        &b,
    )
    .unwrap();
    assert_eq!(it.pr.as_ref().unwrap().merged, Some(sha(2)));
    assert_eq!(*last_op(&it), Op::Merged(sha(2)));
    assert_eq!(it.status, Status::Pr);
}

#[test]
fn ci_per_head_and_reset_on_new_head() {
    let mut it = pr_item();
    it.assignments[0].end = None;
    let b = VecBoard::of(&[&it]);
    let green = CommandKind::RecordCi {
        head: sha(2),
        ci: Ci::Green,
    };
    run(&mut it, 1, green, &SYS, &b).unwrap();
    assert_eq!(it.pr.as_ref().unwrap().ci, Ci::Green);

    // A push of a new head resets CI to pending; status stays PR.
    run(
        &mut it,
        2,
        CommandKind::RecordPush { sha: sha(3) },
        &fm(),
        &b,
    )
    .unwrap();
    let pr = it.pr.as_ref().unwrap();
    assert_eq!((pr.head, pr.ci, pr.ci_at), (sha(3), Ci::Pending, NOW));
    assert_eq!(
        *last_op(&it),
        Op::PrCi {
            head: sha(3),
            ci: Ci::Pending
        }
    );
    assert_eq!(it.status, Status::Pr);

    // A late result for the old head is stale and rejected (R11.2).
    let late = CommandKind::RecordCi {
        head: sha(2),
        ci: Ci::Green,
    };
    assert_eq!(
        run(&mut it, 3, late, &SYS, &b).unwrap_err(),
        RuleError::WrongStage {
            action: Action::RecordCi,
            status: Status::Pr
        }
    );

    let red = Ci::Red(RedCause::Own);
    run(
        &mut it,
        4,
        CommandKind::RecordCi {
            head: sha(3),
            ci: red,
        },
        &SYS,
        &b,
    )
    .unwrap();
    let pr = it.pr.as_ref().unwrap();
    assert_eq!((pr.head, pr.ci), (sha(3), red));
    assert_eq!(it.status, Status::Pr);
}

#[test]
fn merge_permission_grant_and_revoke() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    run(&mut it, 1, CommandKind::GrantMerge, &H, &b).unwrap();
    assert_eq!(it.pr.as_ref().unwrap().permission, Some(NOW));
    assert_eq!(*last_op(&it), Op::MergeGranted);
    run(&mut it, 2, CommandKind::RevokeMerge, &H, &b).unwrap();
    assert_eq!(it.pr.as_ref().unwrap().permission, None);
    assert_eq!(*last_op(&it), Op::MergeRevoked);

    run(
        &mut it,
        3,
        CommandKind::RecordMerged { sha: sha(2) },
        &SYS,
        &b,
    )
    .unwrap();
    for (n, k, action) in [
        (4, CommandKind::RevokeMerge, Action::RevokeMerge),
        (5, CommandKind::GrantMerge, Action::GrantMerge),
    ] {
        assert_eq!(
            run(&mut it, n, k, &H, &b).unwrap_err(),
            RuleError::WrongStage {
                action,
                status: Status::Pr
            }
        );
    }
}

#[test]
fn pr_commands_need_pr_stage() {
    let mut it = fixture(ItemType::OneOff, Status::InProgress);
    let b = VecBoard::of(&[&it]);
    for (k, a, action) in [
        (
            CommandKind::RecordCi {
                head: sha(2),
                ci: Ci::Green,
            },
            SYS,
            Action::RecordCi,
        ),
        (
            CommandKind::RecordMerged { sha: sha(2) },
            SYS,
            Action::RecordMerged,
        ),
        (CommandKind::GrantMerge, H, Action::GrantMerge),
    ] {
        assert_eq!(
            run(&mut it, 1, k, &a, &b).unwrap_err(),
            RuleError::WrongStage {
                action,
                status: Status::InProgress
            }
        );
    }
}

#[test]
fn cleanup_records_fate_per_assignment() {
    let mut it = pr_item();
    it.assignments.push(it.assignments[0].clone());
    let b = VecBoard::of(&[&it]);
    let fates = |f: Vec<WorktreeFate>| CommandKind::RecordCleanup { fates: f.into() };
    assert_eq!(
        run(&mut it, 1, fates(vec![WorktreeFate::Removed]), &SYS, &b).unwrap_err(),
        RuleError::WrongStage {
            action: Action::RecordCleanup,
            status: Status::Pr
        }
    );
    let e = run(
        &mut it,
        1,
        fates(vec![WorktreeFate::Removed, WorktreeFate::Kept("".into())]),
        &SYS,
        &b,
    )
    .unwrap_err();
    assert!(matches!(e, RuleError::Text(_)), "{e:?}");

    let kept = WorktreeFate::Kept("has notes".into());
    run(
        &mut it,
        1,
        fates(vec![WorktreeFate::Removed, kept.clone()]),
        &SYS,
        &b,
    )
    .unwrap();
    assert_eq!(it.assignments[0].worktree_fate, Some(WorktreeFate::Removed));
    assert_eq!(it.assignments[1].worktree_fate, Some(kept));
    assert!(it.pr.as_ref().unwrap().cleanup_done);
    assert_eq!(*last_op(&it), Op::Cleanup);

    // A second cleanup would overwrite fates (R12.5).
    let wrong = RuleError::WrongStage {
        action: Action::RecordCleanup,
        status: Status::Pr,
    };
    let again = || fates(vec![WorktreeFate::Removed, WorktreeFate::Removed]);
    assert_eq!(run(&mut it, 3, again(), &SYS, &b).unwrap_err(), wrong);
    // A fate already on a record blocks cleanup even before cleanup_done is set.
    let mut partial = pr_item();
    partial.assignments.push(partial.assignments[0].clone());
    partial.assignments[1].worktree_fate = Some(WorktreeFate::Removed);
    assert_eq!(run(&mut partial, 4, again(), &SYS, &b).unwrap_err(), wrong);

    // Report-only item without a PR (T15).
    let mut ro = fixture(ItemType::OneOff, Status::InProgress);
    report_only(&mut ro);
    ro.assignments[0].worktree_fate = None;
    run(&mut ro, 2, fates(vec![WorktreeFate::Removed]), &fm(), &b).unwrap();
    assert_eq!(ro.assignments[0].worktree_fate, Some(WorktreeFate::Removed));
}
