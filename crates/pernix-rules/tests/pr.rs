//! PR sub-states: CI per head, conflict, verdict, merge permission, merged, cleanup (R11).

mod support;

use pernix_model::*;
use pernix_rules::{Applied, Ctx, apply, flags};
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

/// PR item not yet merged, permission not granted.
fn pr_item() -> Item {
    let mut it = fixture(ItemType::Task, Status::Pr);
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
        checks: None,
        run_url: None,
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
    let green = ci_with(
        Some(vec![check("build", None)]),
        Some("https://github.com/o/r/actions/runs/7"),
    );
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
    assert_eq!((pr.checks.as_ref(), pr.run_url.as_ref()), (None, None));
    assert_eq!(
        *last_op(&it),
        Op::PrCi {
            head: sha(3),
            ci: Ci::Pending,
            checks: None,
            run_url: None,
        }
    );
    assert_eq!(it.status, Status::Pr);

    // A late result for the old head is stale and rejected (R11.2).
    let late = CommandKind::RecordCi {
        head: sha(2),
        ci: Ci::Green,
        checks: None,
        run_url: None,
    };
    assert_eq!(
        run(&mut it, 3, late, &SYS, &b).unwrap_err(),
        RuleError::StaleHead { head: sha(2) }
    );

    let red = Ci::Red(RedCause::Own);
    run(
        &mut it,
        4,
        CommandKind::RecordCi {
            head: sha(3),
            ci: red,
            checks: None,
            run_url: None,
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
            RuleError::AlreadyMerged { action }
        );
    }
}

#[test]
fn pr_commands_need_pr_stage() {
    let mut it = fixture(ItemType::Task, Status::InProgress);
    let b = VecBoard::of(&[&it]);
    for (k, a, action) in [
        (
            CommandKind::RecordCi {
                head: sha(2),
                ci: Ci::Green,
                checks: None,
                run_url: None,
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
        RuleError::FatesMismatch {
            expected: 2,
            got: 1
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
    assert_eq!(it.assignments[1].worktree_fate, Some(kept.clone()));
    assert!(it.pr.as_ref().unwrap().cleanup_done);
    assert_eq!(*last_op(&it), Op::Cleanup);

    // A second cleanup would overwrite fates (R12.5).
    let wrong = RuleError::CleanupRecorded;
    let again = || fates(vec![WorktreeFate::Removed, WorktreeFate::Removed]);
    assert_eq!(run(&mut it, 3, again(), &SYS, &b).unwrap_err(), wrong);
    // Before cleanup_done is set, only records without a fate take one; old fates stay.
    let mut partial = pr_item();
    partial.assignments.push(partial.assignments[0].clone());
    partial.assignments[1].worktree_fate = Some(WorktreeFate::Removed);
    assert_eq!(
        run(&mut partial, 4, again(), &SYS, &b).unwrap_err(),
        RuleError::FatesMismatch {
            expected: 1,
            got: 2
        }
    );
    run(&mut partial, 5, fates(vec![kept.clone()]), &SYS, &b).unwrap();
    assert_eq!(partial.assignments[0].worktree_fate, Some(kept));
    assert_eq!(
        partial.assignments[1].worktree_fate,
        Some(WorktreeFate::Removed)
    );

    // Report-only item without a PR (T15).
    let mut ro = fixture(ItemType::Task, Status::InProgress);
    report_only(&mut ro);
    ro.assignments[0].worktree_fate = None;
    run(&mut ro, 2, fates(vec![WorktreeFate::Removed]), &fm(), &b).unwrap();
    assert_eq!(ro.assignments[0].worktree_fate, Some(WorktreeFate::Removed));
}

#[test]
fn cleanup_after_rework_reaches_done() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    let fates = |f: Vec<WorktreeFate>| CommandKind::RecordCleanup { fates: f.into() };
    run(&mut it, 1, fates(vec![WorktreeFate::Removed]), &SYS, &b).unwrap();
    // T13 rework, T16 replan, a second assignment, then back to PR (fresh PR state).
    let back = CommandKind::Move(MoveArgs {
        to: Status::InProgress,
        reason: Some("rework".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    run(&mut it, 2, back, &fm(), &b).unwrap();
    run(&mut it, 9, support::mv(Status::Planned), &fm(), &b).unwrap();
    run(&mut it, 7, CommandKind::Start(start_args()), &fm(), &b).unwrap();
    let end = CommandKind::EndAssignment {
        reason: EndReason::Done,
        cause: None,
    };
    run(&mut it, 8, end, &fm(), &b).unwrap();
    it.skips = Skips::NONE.with(Stage::CodeReview).with(Stage::Qa);
    run(&mut it, 3, support::mv(Status::Pr), &fm(), &b).unwrap();
    assert!(!it.pr.as_ref().unwrap().cleanup_done);
    // Only the new record takes a fate; the old one stays (R12.5).
    run(
        &mut it,
        4,
        fates(vec![WorktreeFate::Kept("notes".into())]),
        &SYS,
        &b,
    )
    .unwrap();
    assert_eq!(it.assignments[0].worktree_fate, Some(WorktreeFate::Removed));
    assert_eq!(
        it.assignments[1].worktree_fate,
        Some(WorktreeFate::Kept("notes".into()))
    );
    run(
        &mut it,
        5,
        CommandKind::RecordMerged { sha: sha(2) },
        &SYS,
        &b,
    )
    .unwrap();
    run(&mut it, 6, support::mv(Status::Done), &SYS, &b).unwrap();
    assert_eq!(it.status, Status::Done);
}

#[test]
fn cleanup_after_replan_reaches_done() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    let fates = |f: Vec<WorktreeFate>| CommandKind::RecordCleanup { fates: f.into() };
    run(&mut it, 1, fates(vec![WorktreeFate::Removed]), &SYS, &b).unwrap();
    // T16 back to Planned, then a restart as a Spike in a new worktree.
    run(&mut it, 2, support::mv(Status::Planned), &fm(), &b).unwrap();
    let spike = CommandKind::EditType {
        size: None,
        ty: ItemType::Spike,
    };
    run(&mut it, 3, spike, &fm(), &b).unwrap();
    run(&mut it, 4, CommandKind::Start(start_args()), &fm(), &b).unwrap();
    let report = CommandKind::RecordSpikeReport {
        report: NewAttachment {
            name: "report.md".into(),
            media: MediaType::Markdown,
            size: 1,
            hash: ContentHash([1; 32]),
            lines: Some(1),
        },
    };
    run(&mut it, 8, report, &fm(), &b).unwrap();
    let accept = CommandKind::AcceptSpike {
        no_follow_up: Some("nothing found".into()),
    };
    run(&mut it, 9, accept, &fm(), &b).unwrap();
    let end = CommandKind::EndAssignment {
        reason: EndReason::Done,
        cause: None,
    };
    run(&mut it, 5, end, &fm(), &b).unwrap();
    // The old PR's cleanup flag must not stand in for the new worktree (R11.7).
    run(&mut it, 6, fates(vec![WorktreeFate::Removed]), &SYS, &b).unwrap();
    run(&mut it, 7, support::mv(Status::Done), &fm(), &b).unwrap();
    assert_eq!(it.status, Status::Done);
    assert!(it.assignments.iter().all(|r| r.worktree_fate.is_some()));
}

#[test]
fn rework_drops_pr_flags() {
    let mut it = pr_item();
    let pr = it.pr.as_mut().unwrap();
    (pr.ci, pr.verdict, pr.verdict_at) = (Ci::Green, PrVerdict::Pending, None);
    let b = VecBoard::of(&[&it]);
    let back = CommandKind::Move(MoveArgs {
        to: Status::InProgress,
        reason: Some("rework".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    run(&mut it, 1, back, &fm(), &b).unwrap();
    let obs = Observations {
        last_heartbeat: Some(NOW),
        ..Observations::default()
    };
    let f = flags(&it, &b, &obs, CAP, NOW).get(FlagKind::WaitingForeman);
    assert_ne!(f.map(|f| f.reason), Some(FlagReason::PrVerdict));
}

fn check(name: &str, url: Option<&str>) -> Check {
    Check {
        name: name.into(),
        state: CheckState::Pass,
        url: url.map(Into::into),
        at: Millis(5),
    }
}

fn ci_with(checks: Option<Vec<Check>>, run_url: Option<&str>) -> CommandKind {
    CommandKind::RecordCi {
        head: sha(2),
        ci: Ci::Green,
        checks: checks.map(Vec::into_boxed_slice),
        run_url: run_url.map(Into::into),
    }
}

#[test]
fn record_ci_validation_table() {
    let shape = RuleError::Text(TextError::Shape {
        field: TextField::Body,
    });
    let long_url = format!("https://h.io/{}", "a".repeat(2048 - 13 + 1));
    let max_url = format!("https://h.io/{}", "a".repeat(2048 - 13));
    let title_long = "x".repeat(121);
    let ok = |c: CommandKind| {
        let mut it = pr_item();
        let b = VecBoard::of(&[&it]);
        run(&mut it, 1, c, &SYS, &b)
    };
    // Run URL.
    for (url, want) in [
        ("https://github.com/o/r/actions/runs/1", None),
        ("https://ci.example-1.io:8443/x?y=1#z", None),
        ("https://h", None),
        (max_url.as_str(), None),
        ("http://github.com/x", Some(shape.clone())),
        ("https://", Some(shape.clone())),
        ("https:///path", Some(shape.clone())),
        ("https://user@host/x", Some(shape.clone())),
        ("https://host:/x", Some(shape.clone())),
        ("https://host:0/x", Some(shape.clone())),
        ("https://host:99999/x", Some(shape.clone())),
        ("https://h:+80/", Some(shape.clone())),
        ("https://host/a b", Some(shape.clone())),
        ("https://host/a\u{7}", Some(shape.clone())),
        ("ftp://host/x", Some(shape)),
        (
            long_url.as_str(),
            Some(RuleError::Text(TextError::TooLong {
                field: TextField::Body,
                max: 2048,
            })),
        ),
    ] {
        let got = ok(ci_with(None, Some(url)));
        assert_eq!(got.err(), want, "run url {url:?}");
        // Same rule for a check's own URL.
        let got = ok(ci_with(Some(vec![check("build", Some(url))]), None));
        assert_eq!(got.err(), want, "check url {url:?}");
    }
    // Check names: `check_title` rule.
    for (name, want) in [
        ("build", None),
        ("  lint  ", None),
        (
            "",
            Some(RuleError::Text(TextError::TooShort {
                field: TextField::Title,
                min: 1,
            })),
        ),
        (
            "   ",
            Some(RuleError::Text(TextError::TooShort {
                field: TextField::Title,
                min: 1,
            })),
        ),
        (
            title_long.as_str(),
            Some(RuleError::Text(TextError::TooLong {
                field: TextField::Title,
                max: 120,
            })),
        ),
    ] {
        let got = ok(ci_with(Some(vec![check(name, None)]), None));
        assert_eq!(got.err(), want, "name {name:?}");
    }
    // Count: 64 fits, 65 refused.
    let n = |k: usize| Some((0..k).map(|i| check(&format!("job-{i}"), None)).collect());
    assert_eq!(ok(ci_with(n(64), None)).err(), None);
    assert_eq!(
        ok(ci_with(n(65), None)).err(),
        Some(RuleError::Text(TextError::TooLong {
            field: TextField::Body,
            max: 64,
        }))
    );
}

#[test]
fn record_ci_replaces_checks_and_run_url_on_head() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    let first = vec![check("build", None), check("test", Some("https://ci.io/1"))];
    let run_url = "https://github.com/o/r/actions/runs/7";
    run(
        &mut it,
        1,
        ci_with(Some(first.clone()), Some(run_url)),
        &SYS,
        &b,
    )
    .unwrap();
    let pr = it.pr.as_ref().unwrap();
    assert_eq!(pr.checks.as_deref(), Some(first.as_slice()));
    assert_eq!(pr.run_url.as_deref(), Some(run_url));
    assert_eq!(
        *last_op(&it),
        Op::PrCi {
            head: sha(2),
            ci: Ci::Green,
            checks: Some(Box::new(first)),
            run_url: Some(Box::new(run_url.into())),
        }
    );

    // A second record replaces the list.
    let second = vec![check("lint", None)];
    run(&mut it, 2, ci_with(Some(second.clone()), None), &SYS, &b).unwrap();
    let pr = it.pr.as_ref().unwrap();
    assert_eq!(pr.checks.as_deref(), Some(second.as_slice()));
    assert_eq!(pr.run_url, None);

    // No checks and no run URL: today's single CI state, nothing kept (R3.4).
    run(&mut it, 3, ci_with(None, None), &SYS, &b).unwrap();
    let pr = it.pr.as_ref().unwrap();
    assert_eq!((pr.checks.as_ref(), pr.run_url.as_ref()), (None, None));
    assert_eq!(
        *last_op(&it),
        Op::PrCi {
            head: sha(2),
            ci: Ci::Green,
            checks: None,
            run_url: None,
        }
    );
}

#[test]
fn record_ci_fingerprint_covers_checks_and_run_url() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    let c = Ctx {
        now: NOW,
        entropy: &[1; 5],
        board: &b,
        cap: CAP,
        channel: Channel::Ui,
    };
    let first = ci_with(Some(vec![check("build", None)]), Some("https://ci.io/1"));
    apply(&mut it, cmd("ci", first.clone()), &SYS, &c).unwrap();
    let after = it.clone();
    // Same key, same body: replay.
    assert!(apply(&mut it, cmd("ci", first), &SYS, &c).unwrap().replayed);
    // Same key, other checks or other run URL: conflict, nothing changes (R3.6).
    for other in [
        ci_with(Some(vec![check("test", None)]), Some("https://ci.io/1")),
        ci_with(Some(vec![check("build", None)]), Some("https://ci.io/2")),
        ci_with(None, None),
    ] {
        let got = apply(&mut it, cmd("ci", other), &SYS, &c);
        assert_eq!(got, Err(RuleError::IdempotencyConflict));
        assert_eq!(it, after);
    }
}

fn refused(head: GitSha, message: &str) -> CommandKind {
    CommandKind::RecordMergeRefused {
        head,
        message: message.into(),
    }
}

/// P3 Q7: AS or FM (H holds FM) request the merge; SYS records refusals.
#[test]
fn merge_request_actor_table() {
    let it = pr_item();
    let b = VecBoard::of(&[&it]);
    let table: [(CommandKind, &[Role]); 2] = [
        (CommandKind::RequestMerge, &[Role::H, Role::FM, Role::AS]),
        (refused(sha(2), "protected"), &[Role::SYS]),
    ];
    for (k, allowed) in table {
        for (role, a) in role_pool() {
            let r = run(&mut it.clone(), 1, k.clone(), &a, &b);
            if allowed.contains(&role) {
                r.unwrap();
            } else {
                not_allowed(&r.unwrap_err());
            }
        }
    }
}

#[test]
fn merge_request_states() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    it.pr.as_mut().unwrap().merge_request = None;
    run(&mut it, 1, CommandKind::RequestMerge, &as_(), &b).unwrap();
    let req = it.pr.as_ref().unwrap().merge_request.unwrap();
    assert_eq!(req.at, NOW);
    assert!(matches!(req.by, ActorRef::Agent(_)));
    assert_eq!(*last_op(&it), Op::MergeRequested);

    run(
        &mut it,
        2,
        CommandKind::RecordMerged { sha: sha(2) },
        &SYS,
        &b,
    )
    .unwrap();
    assert_eq!(
        run(&mut it, 3, CommandKind::RequestMerge, &fm(), &b).unwrap_err(),
        RuleError::AlreadyMerged {
            action: Action::RequestMerge
        }
    );

    let mut early = fixture(ItemType::Task, Status::InProgress);
    for (k, a, action) in [
        (CommandKind::RequestMerge, fm(), Action::RequestMerge),
        (refused(sha(2), "x"), SYS, Action::RecordMergeRefused),
    ] {
        assert_eq!(
            run(&mut early, 4, k, &a, &b).unwrap_err(),
            RuleError::WrongStage {
                action,
                status: Status::InProgress
            }
        );
    }
    assert!(matches!(
        run(&mut pr_item(), 5, refused(sha(2), ""), &SYS, &b).unwrap_err(),
        RuleError::Text(_)
    ));
}

#[test]
fn verdict_records_head() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    let pr = it.pr.as_mut().unwrap();
    pr.verdict_head = None;
    // R2-12: approval needs CI green on the current head.
    (pr.head, pr.ci) = (sha(4), Ci::Green);
    it.head = Some(sha(4));
    let v = CommandKind::RecordVerdict {
        verdict: PrVerdict::Approved,
    };
    run(&mut it, 1, v, &fm(), &b).unwrap();
    assert_eq!(it.pr.as_ref().unwrap().verdict_head, Some(sha(4)));
}

/// R8.7: a refusal stands until an input to R8.4 changes.
#[test]
fn every_merge_input_clears_refusal() {
    let mut base = pr_item();
    base.assignments[0].end = None;
    let b = VecBoard::of(&[&base]);
    run(&mut base, 1, refused(sha(2), "protected"), &SYS, &b).unwrap();
    let r = base.pr.as_ref().unwrap().merge_refused.clone().unwrap();
    assert_eq!((r.at, r.head, &*r.message), (NOW, sha(2), "protected"));
    assert_eq!(*last_op(&base), Op::MergeRefused(r));

    let inputs: [(CommandKind, Actor); 7] = [
        (CommandKind::RecordPush { sha: sha(3) }, fm()),
        (
            CommandKind::RecordCi {
                head: sha(2),
                ci: Ci::Green,
                checks: None,
                run_url: None,
            },
            SYS,
        ),
        (
            CommandKind::RecordVerdict {
                verdict: PrVerdict::Approved,
            },
            fm(),
        ),
        (CommandKind::GrantMerge, H),
        (CommandKind::RevokeMerge, H),
        (CommandKind::RequestMerge, as_()),
        (CommandKind::RecordConflict { conflict: false }, SYS),
    ];
    for (k, a) in inputs {
        let mut it = base.clone();
        run(&mut it, 2, k.clone(), &a, &b).unwrap();
        assert_eq!(it.pr.as_ref().unwrap().merge_refused, None, "{k:?}");
    }
}

/// R4-11: entering PR keeps the linked PR's CI when its head is the item head; a new head
/// resets it.
#[test]
fn move_to_pr_keeps_ci_on_unchanged_head() {
    let mut it = fixture(ItemType::Task, Status::Qa);
    let mut pr = pr_item().pr.unwrap();
    (pr.ci, pr.verdict, pr.verdict_at) = (Ci::Green, PrVerdict::Pending, None);
    it.pr = Some(pr);
    let b = VecBoard::of(&[&it]);
    let to_pr = || mv(Status::Pr);
    let mut same = it.clone();
    run(&mut same, 1, to_pr(), &as_(), &b).unwrap();
    let pr = same.pr.as_ref().unwrap();
    assert_eq!(
        (same.status, pr.ci, pr.ci_at),
        (Status::Pr, Ci::Green, Millis(60))
    );

    let mut moved = it;
    moved.head = Some(sha(3));
    moved.qa.runs.last_mut().unwrap().head = sha(3);
    run(&mut moved, 1, to_pr(), &as_(), &b).unwrap();
    let pr = moved.pr.as_ref().unwrap();
    assert_eq!((pr.head, pr.ci), (sha(3), Ci::Pending));
}

/// `kind` by SYS at time `now`.
fn sys_at(item: &mut Item, n: u8, kind: CommandKind, now: Millis) {
    let b = VecBoard::of(&[&*item]);
    let e = [n; 5];
    let c = Ctx {
        now,
        entropy: &e,
        board: &b,
        cap: CAP,
        channel: Channel::Ui,
    };
    apply(item, cmd(&format!("k{n}"), kind), &SYS, &c).unwrap();
}

/// R7-1: the conflict flag is raised when the conflict was first recorded, not when the
/// item entered PR. A repeat record keeps that time; a clear and a new conflict start over.
#[test]
fn conflict_flag_raised_at_first_record() {
    let mut it = pr_item();
    let b = VecBoard::of(&[&it]);
    let conflict = |c| CommandKind::RecordConflict { conflict: c };
    let at = |it: &Item| {
        flags(it, &b, &Observations::default(), CAP, Millis(5_000_000))
            .get(FlagKind::Attention)
            .map(|f| (f.reason, f.raised_at))
    };
    sys_at(&mut it, 1, conflict(true), Millis(2_000));
    assert!(it.status_since < Millis(2_000));
    assert_eq!(at(&it), Some((FlagReason::PrConflict, Millis(2_000))));
    sys_at(&mut it, 2, conflict(true), Millis(3_000));
    assert_eq!(at(&it), Some((FlagReason::PrConflict, Millis(2_000))));
    sys_at(&mut it, 3, conflict(false), Millis(4_000));
    assert_eq!(at(&it), None);
    sys_at(&mut it, 4, conflict(true), Millis(4_500));
    assert_eq!(at(&it), Some((FlagReason::PrConflict, Millis(4_500))));
}

/// R7-2 (p119 R8.3, design "Push after verdict"): a push in PR resets the verdict to
/// pending, so once CI is green on the new head the foreman is asked for a fresh verdict.
#[test]
fn push_in_pr_resets_verdict_and_waits_on_foreman() {
    let mut it = pr_item();
    it.head = Some(sha(2));
    it.assignments[0].end = None;
    let b = VecBoard::of(&[&it]);
    run(
        &mut it,
        1,
        CommandKind::RecordPush { sha: sha(3) },
        &as_(),
        &b,
    )
    .unwrap();
    let pr = it.pr.as_ref().unwrap();
    assert_eq!((pr.verdict, pr.verdict_at), (PrVerdict::Pending, None));
    sys_at(
        &mut it,
        2,
        CommandKind::RecordCi {
            head: sha(3),
            ci: Ci::Green,
            checks: None,
            run_url: None,
        },
        Millis(2_000),
    );
    let f = flags(&it, &b, &Observations::default(), CAP, Millis(5_000_000));
    assert_eq!(
        f.get(FlagKind::WaitingForeman)
            .map(|f| (f.reason, f.raised_at)),
        Some((FlagReason::PrVerdict, Millis(2_000)))
    );
}

/// R8-2: the reset is an op, so the foreman gets a watch line for it; R8-3: no verdict is
/// asked while the PR conflicts, and the ask is dated when the conflict clears.
#[test]
fn verdict_reset_recorded_and_not_asked_while_conflicting() {
    let mut it = pr_item();
    it.head = Some(sha(2));
    it.assignments[0].end = None;
    let b = VecBoard::of(&[&it]);
    let before = it.history.len();
    run(
        &mut it,
        1,
        CommandKind::RecordPush { sha: sha(3) },
        &as_(),
        &b,
    )
    .unwrap();
    assert!(
        it.history.as_slice()[before..]
            .iter()
            .any(|e| e.op == Op::PrVerdict(PrVerdict::Pending)),
        "{:?}",
        it.history
    );
    let ci = CommandKind::RecordCi {
        head: sha(3),
        ci: Ci::Green,
        checks: None,
        run_url: None,
    };
    sys_at(&mut it, 2, ci, Millis(2_000));
    let conflict = |c| CommandKind::RecordConflict { conflict: c };
    sys_at(&mut it, 3, conflict(true), Millis(3_000));
    let at = Millis(5_000_000);
    let f = flags(&it, &b, &Observations::default(), CAP, at);
    assert_eq!(f.get(FlagKind::WaitingForeman).map(|f| f.reason), None);
    sys_at(&mut it, 4, conflict(false), Millis(4_000));
    let f = flags(&it, &b, &Observations::default(), CAP, at);
    assert_eq!(
        f.get(FlagKind::WaitingForeman)
            .map(|f| (f.reason, f.raised_at)),
        Some((FlagReason::PrVerdict, Millis(4_000)))
    );
}

/// R7-7: the move to PR on the PR already linked records the move only; `pr #N opened`
/// stays the one line from when the PR was linked.
#[test]
fn move_to_linked_pr_records_no_second_open() {
    let mut it = fixture(ItemType::Task, Status::Qa);
    let mut pr = pr_item().pr.unwrap();
    (pr.verdict, pr.verdict_at) = (PrVerdict::Pending, None);
    it.pr = Some(pr);
    let b = VecBoard::of(&[&it]);
    let before = it.history.len();
    run(&mut it, 1, mv(Status::Pr), &as_(), &b).unwrap();
    let ops: Vec<&Op> = it.history.as_slice()[before..]
        .iter()
        .map(|e| &e.op)
        .collect();
    assert!(
        !ops.iter().any(|o| matches!(o, Op::PrOpened { .. })),
        "{ops:?}"
    );
    assert!(
        ops.iter()
            .any(|o| matches!(o, Op::Status { to: Status::Pr, .. })),
        "{ops:?}"
    );
}

/// Review F2: entering PR on the linked PR with a new head resets `conflict`; a conflict
/// recorded after that move is dated by its own record, not by one before the move.
#[test]
fn conflict_after_move_with_new_head_dated_by_new_record() {
    let mut it = fixture(ItemType::Task, Status::Qa);
    let mut pr = pr_item().pr.unwrap();
    // The PR was linked on an older head; the item's head (QA ran on it) is newer.
    (pr.verdict, pr.verdict_at, pr.head) = (PrVerdict::Pending, None, sha(1));
    it.pr = Some(pr);
    sys_at(
        &mut it,
        1,
        CommandKind::RecordConflict { conflict: true },
        Millis(500),
    );
    let b = VecBoard::of(&[&it]);
    run(&mut it, 2, mv(Status::Pr), &as_(), &b).unwrap();
    assert!(!it.pr.as_ref().unwrap().conflict);
    sys_at(
        &mut it,
        3,
        CommandKind::RecordConflict { conflict: true },
        Millis(3_000_000),
    );
    let obs = Observations {
        last_heartbeat: Some(Millis(4_000_000)),
        ..Observations::default()
    };
    let f = flags(&it, &b, &obs, CAP, Millis(5_000_000));
    assert_eq!(
        f.get(FlagKind::Attention).map(|f| (f.reason, f.raised_at)),
        Some((FlagReason::PrConflict, Millis(3_000_000)))
    );
}

/// Review F3: a legacy `approved` on an older head counts as pending for flags, as for
/// `VerdictOnHead`: the foreman is asked again, not the human for merge permission.
#[test]
fn approved_on_older_head_waits_on_foreman() {
    let mut it = pr_item();
    let pr = it.pr.as_mut().unwrap();
    (pr.verdict, pr.verdict_head, pr.head, pr.ci) =
        (PrVerdict::Approved, Some(sha(2)), sha(3), Ci::Green);
    it.head = Some(sha(3));
    let b = VecBoard::of(&[&it]);
    let f = flags(&it, &b, &Observations::default(), CAP, Millis(5_000_000));
    assert_eq!(
        f.get(FlagKind::WaitingForeman).map(|f| f.reason),
        Some(FlagReason::PrVerdict)
    );
    assert_eq!(f.get(FlagKind::WaitingHuman).map(|f| f.reason), None);
}
