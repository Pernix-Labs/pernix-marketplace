//! Assignment records: branch, push, end once, pause, resume, append-only (R12).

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

fn last_op(it: &Item) -> &Op {
    &it.history.as_slice().last().unwrap().op
}

fn branch(s: &str) -> CommandKind {
    CommandKind::RecordBranch { branch: s.into() }
}

fn end(reason: EndReason, cause: Option<&str>) -> CommandKind {
    CommandKind::EndAssignment {
        reason,
        cause: cause.map(Box::from),
    }
}

fn pause() -> CommandKind {
    CommandKind::Pause {
        sha: Some(sha(3)),
        note: Some("wip in scratch".into()),
    }
}

fn setup() -> (Item, VecBoard) {
    let it = fixture(ItemType::Task, Status::InProgress);
    let b = VecBoard::of(&[&it]);
    (it, b)
}

#[test]
fn actor_table() {
    let (it, b) = setup();
    let table: [(CommandKind, &[Role]); 5] = [
        (branch("feat/x"), &[Role::H, Role::FM, Role::AS]),
        (
            CommandKind::RecordPush { sha: sha(3) },
            &[Role::H, Role::FM, Role::AS],
        ),
        (end(EndReason::Done, None), &[Role::H, Role::FM, Role::SYS]),
        (pause(), &[Role::H, Role::FM]),
        (CommandKind::Resume, &[Role::H, Role::FM]),
    ];
    for (k, allowed) in table {
        for (role, a) in role_pool() {
            let mut x = it.clone();
            if k == CommandKind::Resume {
                x.assignments[0].pause = Some(Pause {
                    at: Millis(1),
                    sha: None,
                    note: None,
                });
            }
            let r = run(&mut x, 1, k.clone(), &a, &b);
            if allowed.contains(&role) {
                r.unwrap();
            } else {
                let e = r.unwrap_err();
                assert!(
                    matches!(e, RuleError::ActorNotAllowed { .. }),
                    "{role:?} {e:?}"
                );
            }
        }
    }
}

#[test]
fn branch_and_push() {
    let (mut it, b) = setup();
    run(&mut it, 1, branch("feat/new"), &as_(), &b).unwrap();
    assert_eq!(it.branch.as_deref(), Some("feat/new"));
    assert_eq!(
        *last_op(&it),
        Op::Branch {
            from: Some("feat/fixture".into()),
            to: "feat/new".into()
        }
    );
    let e = run(&mut it, 2, branch("a..b"), &as_(), &b).unwrap_err();
    assert!(matches!(e, RuleError::Text(_)), "{e:?}");

    run(
        &mut it,
        3,
        CommandKind::RecordPush { sha: sha(5) },
        &as_(),
        &b,
    )
    .unwrap();
    assert_eq!(it.head, Some(sha(5)));
    assert_eq!(it.assignments[0].last_pushed, Some(sha(5)));
    assert_eq!(*last_op(&it), Op::Push(sha(5)));
}

#[test]
fn end_once_with_reason() {
    let (it, b) = setup();
    let mut x = it.clone();
    run(&mut x, 1, end(EndReason::Done, Some("ignored")), &fm(), &b).unwrap();
    let rec = &x.assignments[0];
    assert_eq!(
        rec.end,
        Some(AssignmentEnd {
            at: NOW,
            reason: EndReason::Done,
            cause: None
        })
    );
    assert_eq!(
        *last_op(&x),
        Op::AssignmentEnded {
            index: 0,
            reason: EndReason::Done
        }
    );
    assert_eq!(
        run(&mut x, 2, end(EndReason::Dropped, None), &H, &b).unwrap_err(),
        RuleError::NoOpenAssignment {
            action: Action::EndAssignment
        }
    );

    let e = run(&mut it.clone(), 1, end(EndReason::Failed, None), &SYS, &b).unwrap_err();
    assert!(matches!(e, RuleError::Text(_)), "{e:?}");
    let mut f = it.clone();
    run(&mut f, 1, end(EndReason::Failed, Some("oom")), &SYS, &b).unwrap();
    assert_eq!(
        f.assignments[0].end.as_ref().unwrap().cause.as_deref(),
        Some("oom")
    );

    for r in [EndReason::Dropped, EndReason::Superseded] {
        let mut y = it.clone();
        run(&mut y, 1, end(r, None), &H, &b).unwrap();
        assert_eq!(y.assignments[0].end.as_ref().unwrap().reason, r);
    }
}

#[test]
fn records_append_only() {
    let (mut it, b) = setup();
    let before = it.assignments[0].clone();
    run(
        &mut it,
        1,
        CommandKind::RecordPush { sha: sha(5) },
        &as_(),
        &b,
    )
    .unwrap();
    run(&mut it, 2, end(EndReason::Done, None), &fm(), &b).unwrap();
    assert_eq!(it.assignments.len(), 1);
    let after = &it.assignments[0];
    assert_eq!(
        (
            &after.dispatch,
            &after.task,
            &after.worktree,
            after.actor,
            after.started
        ),
        (
            &before.dispatch,
            &before.task,
            &before.worktree,
            before.actor,
            before.started
        )
    );
}

#[test]
fn pause_and_resume() {
    let (mut it, b) = setup();
    run(&mut it, 1, pause(), &fm(), &b).unwrap();
    assert_eq!(
        it.assignments[0].pause,
        Some(Pause {
            at: NOW,
            sha: Some(sha(3)),
            note: Some("wip in scratch".into())
        })
    );
    assert!(matches!(*last_op(&it), Op::Paused { index: 0, .. }));
    assert_eq!(
        run(&mut it, 2, pause(), &H, &b).unwrap_err(),
        RuleError::AlreadyPaused
    );
    run(&mut it, 3, CommandKind::Resume, &H, &b).unwrap();
    assert_eq!(it.assignments[0].pause, None);
    assert_eq!(*last_op(&it), Op::Resumed { index: 0 });
    assert_eq!(
        run(&mut it, 4, CommandKind::Resume, &H, &b).unwrap_err(),
        RuleError::NotPaused
    );
}

#[test]
fn no_open_assignment() {
    let mut it = fixture(ItemType::Task, Status::Planned);
    let b = VecBoard::of(&[&it]);
    for (n, k, action) in [
        (1, branch("feat/x"), Action::RecordBranch),
        (
            2,
            CommandKind::RecordPush { sha: sha(3) },
            Action::RecordPush,
        ),
        (3, end(EndReason::Done, None), Action::EndAssignment),
        (4, pause(), Action::Pause),
        (5, CommandKind::Resume, Action::Resume),
    ] {
        assert_eq!(
            run(&mut it, n, k, &H, &b).unwrap_err(),
            RuleError::NoOpenAssignment { action }
        );
    }
}

/// R17.1: resume clears the pause record, so the pause event carries its sha and note.
#[test]
fn pause_event_carries_sha_and_note() {
    let (mut it, b) = setup();
    run(&mut it, 1, pause(), &fm(), &b).unwrap();
    assert_eq!(
        *last_op(&it),
        Op::Paused {
            index: 0,
            sha: Some(sha(3)),
            note: Some("wip in scratch".into())
        }
    );
    run(&mut it, 2, CommandKind::Resume, &H, &b).unwrap();
    assert_eq!(it.assignments[0].pause, None);
}

fn dispatch(n: u8, actor: AgentActor) -> CommandKind {
    CommandKind::RecordDispatch(AssignmentStart {
        dispatch: text::parse_dispatch_id(&format!("ctx_{n:012}")).unwrap(),
        task: text::parse_task_id(&format!("task_{n:012}")).unwrap(),
        worktree: "/tmp/wt1".into(),
        actor,
        once: None,
    })
}

/// E5: a later dispatch supersedes the open record and opens its own. From AS the assignee stays,
/// from FM without AS the dispatched terminal becomes it; the status stays.
#[test]
fn record_dispatch_supersedes_open_record() {
    let (mut it, b) = setup();
    let before = (it.assignee, it.status);
    let e = run(&mut it, 1, dispatch(5, as_agent()), &ag(), &b).unwrap_err();
    assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    run(&mut it, 2, dispatch(5, as_agent()), &as_(), &b).unwrap();
    assert_eq!(it.assignments.len(), 2);
    let ended = it.assignments[0].end.as_ref().unwrap();
    assert_eq!(ended.reason, EndReason::Superseded);
    assert!(it.assignments[1].end.is_none());
    assert_eq!(it.assignments[1].actor, 0);
    assert_eq!((it.assignee, it.status), before);
    assert_eq!(*last_op(&it), Op::AssignmentStarted { index: 1 });
    // The same dispatch twice is refused.
    let e = run(&mut it, 3, dispatch(5, as_agent()), &fm(), &b).unwrap_err();
    assert!(matches!(e, RuleError::DuplicateDispatch { .. }), "{e:?}");
    // No open record (its terminal went away): the dispatch opens one, nothing ends.
    run(&mut it, 4, end(EndReason::Dropped, None), &SYS, &b).unwrap();
    run(&mut it, 5, dispatch(6, rv_agent()), &fm(), &b).unwrap();
    assert_eq!(it.assignments.len(), 3);
    assert_eq!(
        it.assignments[1].end.as_ref().unwrap().reason,
        EndReason::Dropped
    );
    assert!(it.assignments[2].end.is_none());
    let to = Assignee::Agent(it.assignments[2].actor);
    assert_eq!((it.assignee, it.status), (to, before.1));
    assert_eq!(*last_op(&it), Op::Assignee { from: before.0, to });
    // The assignee already: no second entry.
    run(&mut it, 6, dispatch(7, rv_agent()), &fm(), &b).unwrap();
    assert_eq!(it.assignee, to);
    assert_eq!(*last_op(&it), Op::AssignmentStarted { index: 3 });
    // Outside the working stages.
    for s in [Status::Draft, Status::Planned] {
        let mut x = fixture(ItemType::Task, s);
        let e = run(&mut x, 1, dispatch(7, as_agent()), &H, &b).unwrap_err();
        assert!(matches!(e, RuleError::WrongStage { .. }), "{e:?}");
    }
    let mut done = fixture(ItemType::Task, Status::Done);
    let e = run(&mut done, 1, dispatch(7, as_agent()), &H, &b).unwrap_err();
    assert_eq!(e, RuleError::ItemTerminal);
}

/// A reboot in Code Review: the record ended `dropped`, the session runs in a new terminal. The
/// foreman's record makes that terminal the assignee, so its push and move pass.
#[test]
fn foreman_dispatch_relinks_a_dropped_coordinator() {
    let mut it = fixture(ItemType::Task, Status::CodeReview);
    let b = VecBoard::of(&[&it]);
    let resumed = AgentActor {
        handle: text::parse_handle("term_00000000-0000-4000-8000-0000000000aa").unwrap(),
        ..as_agent()
    };
    let me = Actor::Agent(resumed);
    let push = || CommandKind::RecordPush { sha: sha(7) };
    run(&mut it, 1, end(EndReason::Dropped, None), &SYS, &b).unwrap();
    for k in [push(), mv(Status::Qa)] {
        let e = run(&mut it, 2, k, &me, &b).unwrap_err();
        assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    }
    let keep = |it: &Item| {
        (
            it.status,
            it.review.clone(),
            it.branch.clone(),
            it.head,
            it.pr.clone(),
        )
    };
    let before = keep(&it);
    run(&mut it, 3, dispatch(5, resumed), &fm(), &b).unwrap();
    assert_eq!(keep(&it), before);
    assert!(pernix_rules::roles(&it, &me).contains(Role::AS));
    let mut pushed = it.clone();
    run(&mut pushed, 4, push(), &me, &b).unwrap();
    run(&mut it, 4, mv(Status::Qa), &me, &b).unwrap();
}

/// D1: a just-linked coordinator counts as foreman until the worker list shows its dispatch; the
/// worker it records does not take the item from it.
#[test]
fn assignee_that_also_counts_as_foreman_keeps_the_item() {
    let (mut it, b) = setup();
    let before = it.assignee;
    let both = Actor::Agent(AgentActor {
        foreman: true,
        ..as_agent()
    });
    run(&mut it, 1, dispatch(5, rv_agent()), &both, &b).unwrap();
    assert_eq!(it.assignee, before);
    assert_eq!(*last_op(&it), Op::AssignmentStarted { index: 1 });
}

#[test]
fn dispatch_never_replaces_a_human_assignee() {
    let (mut it, b) = setup();
    it.assignee = Assignee::Human;
    for (n, by) in [(1, fm()), (2, H)] {
        run(&mut it, n, dispatch(4 + n, rv_agent()), &by, &b).unwrap();
        assert_eq!(it.assignee, Assignee::Human);
    }
}

/// E8: the open PR of the pushed branch is linked without a move; the move to PR reuses it.
#[test]
fn record_pr_links_before_the_move() {
    let mut it = fixture(ItemType::Task, Status::Qa);
    let b = VecBoard::of(&[&it]);
    let pr = |n| CommandKind::RecordPr { number: n };
    let e = run(&mut it, 1, pr(9), &ag(), &b).unwrap_err();
    assert!(matches!(e, RuleError::ActorNotAllowed { .. }), "{e:?}");
    run(&mut it, 2, pr(9), &SYS, &b).unwrap();
    let p = it.pr.as_ref().unwrap();
    assert_eq!((p.number, p.head, p.ci), (9, sha(2), Ci::Pending));
    assert_eq!(
        *last_op(&it),
        Op::PrOpened {
            number: 9,
            head: sha(2)
        }
    );
    let e = run(&mut it, 3, pr(10), &as_(), &b).unwrap_err();
    assert!(matches!(e, RuleError::WrongStage { .. }), "{e:?}");
    let mut to_pr = mv(Status::Pr);
    if let CommandKind::Move(a) = &mut to_pr {
        a.pr = None;
    }
    run(&mut it, 4, to_pr, &H, &b).unwrap();
    assert_eq!((it.status, it.pr.as_ref().unwrap().number), (Status::Pr, 9));
    // No branch yet: nothing to link.
    let mut fresh = fixture(ItemType::Task, Status::InProgress);
    fresh.branch = None;
    let e = run(&mut fresh, 5, pr(9), &as_(), &b).unwrap_err();
    assert!(matches!(e, RuleError::WrongStage { .. }), "{e:?}");
}

/// PF13: the reviewer records pushes in Code Review, QA and the case author in QA; AS and FM
/// at any stage. A role outside its own stage is refused.
#[test]
fn stage_workers_record_push_in_own_stage_only() {
    let push = |n| CommandKind::RecordPush { sha: sha(n) };
    let author = || {
        let mut it = fixture(ItemType::Task, Status::Qa);
        it.actors.push(ag_agent());
        it.qa.case_author = Some(ActorRef::Agent(3));
        it
    };
    let mut n = 100; // above the fixture's own shas
    for (status, actor, ok) in [
        (Status::CodeReview, rv(), true),
        (Status::CodeReview, qa(), false),
        (Status::CodeReview, ag(), false),
        (Status::Qa, qa(), true),
        (Status::Qa, ag(), true),
        (Status::Qa, rv(), false),
        (Status::InProgress, rv(), false),
        (Status::InProgress, qa(), false),
        (Status::InProgress, ag(), false),
        (Status::InProgress, as_(), true),
    ] {
        let mut it = author();
        it.status = status;
        let b = VecBoard::of(&[&it]);
        n += 1;
        let r = run(&mut it, 1, push(n), &actor, &b);
        match r {
            Ok(_) => assert!(ok, "{status:?} {actor:?} allowed"),
            Err(RuleError::ActorNotAllowed { .. }) => assert!(!ok, "{status:?} {actor:?} refused"),
            Err(e) => panic!("{status:?} {actor:?}: {e:?}"),
        }
        assert_eq!(it.head == Some(sha(n)), ok);
    }
}
