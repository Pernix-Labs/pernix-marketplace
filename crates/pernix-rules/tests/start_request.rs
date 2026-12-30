//! Start request and cancel (assignee-start R3, design C2).

mod support;

use pernix_model::text::{parse_dispatch_id, parse_task_id};
use pernix_model::*;
use pernix_rules::{Applied, Board, apply, flags};
use support::*;

fn run(
    item: &mut Item,
    k: &str,
    kind: CommandKind,
    actor: &Actor,
    b: &VecBoard,
) -> Result<Applied, RuleError> {
    let before = item.clone();
    let r = apply(item, cmd(k, kind), actor, &ctx(b));
    if r.is_err() {
        assert_eq!(*item, before, "a refused command changed the item");
    }
    r
}

fn request(item: &mut Item, k: &str, actor: &Actor) -> Result<Applied, RuleError> {
    let b = VecBoard::of(&[item]);
    run(item, k, CommandKind::RequestStart, actor, &b)
}

fn cancel(item: &mut Item, k: &str, actor: &Actor) -> Result<Applied, RuleError> {
    let b = VecBoard::of(&[item]);
    let kind = CommandKind::CancelStartRequest {
        reason: Some("not yet".into()),
    };
    run(item, k, kind, actor, &b)
}

fn last_op(item: &Item) -> &Op {
    &item.history.as_slice().last().unwrap().op
}

#[test]
fn request_recorded_with_history() {
    for ty in [ItemType::Spec, ItemType::Task] {
        for who in [H, fm()] {
            let mut item = fixture(ty, Status::Planned);
            request(&mut item, "k1", &who).unwrap();
            let last = item.history.as_slice().last().unwrap();
            assert_eq!(
                item.start_request,
                Some(StartRequest {
                    by: last.actor,
                    at: NOW,
                    restart: false,
                })
            );
            assert_eq!(
                last.op,
                Op::StartRequested {
                    agent: item.agent.unwrap(),
                    model: item.model.unwrap(),
                    restart: false,
                }
            );
            assert_eq!(item.status, Status::Planned);
            assert_eq!(item.assignee, Assignee::None);
        }
    }
}

#[test]
fn request_refusals() {
    // Not Planned.
    let mut draft = fixture(ItemType::Spec, Status::Draft);
    assert!(matches!(
        request(&mut draft, "k1", &H),
        Err(RuleError::InvalidTransition { .. })
    ));

    // Actor outside REQUEST_BY (R-3: only H and FM).
    let mut item = fixture(ItemType::Task, Status::Planned);
    for who in [as_(), rv(), qa(), SYS, ag()] {
        assert!(
            matches!(
                request(&mut item, "k1", &who),
                Err(RuleError::ActorNotAllowed {
                    action: Action::Start,
                    ..
                })
            ),
            "{who:?}"
        );
    }

    // Already pending.
    request(&mut item, "k1", &H).unwrap();
    assert_eq!(
        request(&mut item, "k2", &fm()),
        Err(RuleError::AssignmentOpen)
    );

    // Open assignment.
    let mut open = fixture(ItemType::Spec, Status::Planned);
    open.assignments.push(AssignmentRecord {
        dispatch: parse_dispatch_id("ctx_000000000009").unwrap(),
        task: parse_task_id("task_000000000009").unwrap(),
        worktree: "/tmp/wt9".into(),
        actor: 0,
        started: Millis(10),
        end: None,
        last_pushed: None,
        pause: None,
        worktree_fate: None,
        machine: None,
    });
    assert_eq!(request(&mut open, "k1", &H), Err(RuleError::AssignmentOpen));

    // Failing precondition: the T4/T5 report. No own agent passes (the chosen default,
    // it_59e90fcbf6); an agent outside the matrix fails.
    let mut bare = fixture(ItemType::Spec, Status::Planned);
    bare.agent = pernix_model::AgentName::new("nope");
    match request(&mut bare, "k1", &H) {
        Err(RuleError::Preconditions(r)) => {
            assert_eq!(r.row, RowId::T4);
            assert_eq!(r.primary, PreFailure::AgentMissing);
        }
        other => panic!("expected Preconditions, got {other:?}"),
    }
}

#[test]
fn request_under_full_capacity_recorded() {
    for ty in [ItemType::Spec, ItemType::Task] {
        let mut item = fixture(ty, Status::Planned);
        let mut b = VecBoard::of(&[&item]);
        b.add(2, Status::InProgress);
        b.add(3, Status::InProgress);
        assert!(b.in_progress() >= CAP);
        // Start itself is refused on capacity.
        let start = apply(
            &mut item.clone(),
            cmd("s", CommandKind::Start(start_args())),
            &fm(),
            &ctx(&b),
        );
        assert!(matches!(start, Err(RuleError::Preconditions(_))));

        run(&mut item, "k1", CommandKind::RequestStart, &fm(), &b).unwrap();
        assert!(item.start_request.is_some());
        let set = flags(&item, &b, &Observations::default(), CAP, NOW);
        assert!(
            set.iter()
                .any(|f| f.kind == FlagKind::Blocked && f.reason == FlagReason::Capacity),
            "{set:?}"
        );
    }
}

#[test]
fn cancel_clears_and_refuses_when_none() {
    let mut item = fixture(ItemType::Spec, Status::Planned);
    assert_eq!(cancel(&mut item, "c0", &H), Err(RuleError::NothingHeld));

    for (n, who) in [H, fm()].into_iter().enumerate() {
        request(&mut item, &format!("r{n}"), &H).unwrap();
        for bad in [as_(), rv(), qa(), SYS, ag()] {
            assert!(
                matches!(
                    cancel(&mut item, "c-ag", &bad),
                    Err(RuleError::ActorNotAllowed {
                        action: Action::Start,
                        ..
                    })
                ),
                "{bad:?}"
            );
        }
        cancel(&mut item, &format!("c{n}"), &who).unwrap();
        assert_eq!(item.start_request, None);
        assert_eq!(
            *last_op(&item),
            Op::StartRequestCancelled {
                reason: Some("not yet".into())
            }
        );
    }
}

#[test]
fn start_clears_request() {
    for ty in [ItemType::Spec, ItemType::Task] {
        let mut item = fixture(ty, Status::Planned);
        request(&mut item, "k1", &H).unwrap();
        let b = VecBoard::of(&[&item]);
        run(&mut item, "k2", CommandKind::Start(start_args()), &fm(), &b).unwrap();
        assert_ne!(item.status, Status::Planned);
        assert_eq!(item.start_request, None);
    }
}

#[test]
fn leaving_planned_clears_request() {
    for to in [Status::Draft, Status::Abandoned] {
        let mut item = fixture(ItemType::Task, Status::Planned);
        request(&mut item, "k1", &H).unwrap();
        let b = VecBoard::of(&[&item]);
        run(&mut item, "k2", mv(to), &H, &b).unwrap();
        assert_eq!(item.status, to);
        assert_eq!(item.start_request, None);
    }
}

#[test]
fn request_idempotent() {
    let mut item = fixture(ItemType::Spec, Status::Planned);
    let first = request(&mut item, "k1", &H).unwrap();
    let once = item.clone();
    let again = request(&mut item, "k1", &H).unwrap();
    assert_eq!(
        again,
        Applied {
            replayed: true,
            ..first
        }
    );
    assert_eq!(item, once);

    let first = cancel(&mut item, "c1", &H).unwrap();
    let once = item.clone();
    let again = cancel(&mut item, "c1", &H).unwrap();
    assert_eq!(
        again,
        Applied {
            replayed: true,
            ..first
        }
    );
    assert_eq!(item, once);
}

fn restart_args(dispatch: &str, cause: &str) -> CommandKind {
    CommandKind::Restart(RestartArgs {
        cause: cause.into(),
        start: AssignmentStart {
            dispatch: parse_dispatch_id(dispatch).unwrap(),
            task: parse_task_id("task_000000000002").unwrap(),
            worktree: "/tmp/wt2".into(),
            actor: ag_agent(),
            once: None,
        },
    })
}

fn restart(
    item: &mut Item,
    k: &str,
    kind: CommandKind,
    actor: &Actor,
) -> Result<Applied, RuleError> {
    let b = VecBoard::of(&[item]);
    run(item, k, kind, actor, &b)
}

/// R13.8 (D19): `Restart` of a counted item has no `Capacity` pre: a full limit never blocks it.
#[test]
fn restart_ignores_limit() {
    for (ty, status) in [
        (ItemType::Spec, Status::Specifying),
        (ItemType::Task, Status::InProgress),
    ] {
        let mut item = fixture(ty, status);
        let mut b = VecBoard::of(&[&item]);
        b.add(2, Status::InProgress);
        b.add(3, Status::InProgress);
        assert!(b.in_progress() > CAP);
        let kind = restart_args("ctx_000000000002", "terminal gone");
        run(&mut item, "k1", kind, &fm(), &b).unwrap();
        assert_eq!(item.status, status);
        assert!(item.assignments[1].end.is_none());
    }
}

/// Q7 b1 (R-2): the open record ends `failed` with the cause, a new record starts, the status
/// stays, a pending (restart) request is cleared.
#[test]
fn restart_per_ruling() {
    for (ty, status) in [
        (ItemType::Spec, Status::Specifying),
        (ItemType::Task, Status::InProgress),
    ] {
        for who in [H, fm()] {
            let mut item = fixture(ty, status);
            // Restart request: Specifying / In Progress with an open assignment.
            request(&mut item, "r1", &H).unwrap();
            assert!(item.start_request.unwrap().restart);
            assert!(matches!(
                last_op(&item),
                Op::StartRequested { restart: true, .. }
            ));
            assert_eq!(item.status, status);

            let kind = restart_args("ctx_000000000002", "terminal gone");
            let first = restart(&mut item, "k1", kind.clone(), &who).unwrap();
            assert_eq!(item.status, status);
            assert_eq!(item.start_request, None);
            assert_eq!(item.assignments.len(), 2);
            let old = item.assignments[0].end.as_ref().unwrap();
            assert_eq!(old.reason, EndReason::Failed);
            assert_eq!(old.cause.as_deref(), Some("terminal gone"));
            let new = &item.assignments[1];
            assert!(new.end.is_none());
            assert_eq!(new.dispatch.as_str(), "ctx_000000000002");
            assert_eq!(item.actors[usize::from(new.actor)], ag_agent());
            assert_eq!(item.assignee, Assignee::Agent(new.actor));
            let ops: Vec<&Op> = item.history.as_slice().iter().map(|e| &e.op).collect();
            assert!(ops.contains(&&Op::AssignmentEnded {
                index: 0,
                reason: EndReason::Failed
            }));
            assert!(ops.contains(&&Op::AssignmentStarted { index: 1 }));
            assert!(!ops.iter().any(|o| matches!(o, Op::Status { .. })));

            // Replay with the same key changes nothing.
            let once = item.clone();
            let again = restart(&mut item, "k1", kind, &who).unwrap();
            assert_eq!(
                again,
                Applied {
                    replayed: true,
                    ..first
                }
            );
            assert_eq!(item, once);
        }
    }
}

#[test]
fn restart_refusals() {
    let ok = || restart_args("ctx_000000000002", "terminal gone");
    let mut item = fixture(ItemType::Task, Status::InProgress);
    assert!(matches!(
        restart(&mut item, "k1", ok(), &ag()),
        Err(RuleError::ActorNotAllowed {
            action: Action::Start,
            ..
        })
    ));
    assert!(matches!(
        restart(&mut item, "k1", restart_args("ctx_000000000002", ""), &H),
        Err(RuleError::Text(_))
    ));
    assert!(matches!(
        restart(
            &mut item,
            "k1",
            restart_args("ctx_000000000000", "gone"),
            &H
        ),
        Err(RuleError::DuplicateDispatch { .. })
    ));
    let mut bare = item.clone();
    bare.agent = pernix_model::AgentName::new("nope");
    match restart(&mut bare, "k1", ok(), &H) {
        Err(RuleError::Preconditions(r)) => assert_eq!(r.primary, PreFailure::AgentMissing),
        other => panic!("expected Preconditions, got {other:?}"),
    }

    let mut planned = fixture(ItemType::Task, Status::Planned);
    assert_eq!(
        restart(&mut planned, "k1", ok(), &H),
        Err(RuleError::WrongStage {
            action: Action::Start,
            status: Status::Planned
        })
    );
    let mut review = fixture(ItemType::Task, Status::CodeReview);
    assert!(matches!(
        restart(&mut review, "k1", ok(), &H),
        Err(RuleError::WrongStage { .. })
    ));

    let mut ended = fixture(ItemType::Spec, Status::Specifying);
    ended.assignments.clear();
    assert_eq!(
        restart(&mut ended, "k1", ok(), &H),
        Err(RuleError::NoOpenAssignment {
            action: Action::Start
        })
    );
    // No open record: no restart request either.
    assert_eq!(
        request(&mut ended, "r1", &H),
        Err(RuleError::NoOpenAssignment {
            action: Action::Start
        })
    );
}
