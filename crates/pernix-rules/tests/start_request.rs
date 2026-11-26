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
    for ty in [ItemType::Spec, ItemType::OneOff] {
        for who in [H, fm()] {
            let mut item = fixture(ty, Status::Planned);
            request(&mut item, "k1", &who).unwrap();
            let last = item.history.as_slice().last().unwrap();
            assert_eq!(
                item.start_request,
                Some(StartRequest {
                    by: last.actor,
                    at: NOW
                })
            );
            assert_eq!(
                last.op,
                Op::StartRequested {
                    agent: item.agent.unwrap(),
                    model: item.model.unwrap(),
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

    // Actor outside REQUEST_BY.
    let mut item = fixture(ItemType::OneOff, Status::Planned);
    assert!(matches!(
        request(&mut item, "k1", &ag()),
        Err(RuleError::ActorNotAllowed {
            action: Action::Start,
            ..
        })
    ));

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
    });
    assert_eq!(request(&mut open, "k1", &H), Err(RuleError::AssignmentOpen));

    // Failing precondition: the T4/T5 report.
    let mut bare = fixture(ItemType::Spec, Status::Planned);
    bare.agent = None;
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
    for ty in [ItemType::Spec, ItemType::OneOff] {
        let mut item = fixture(ty, Status::Planned);
        let mut b = VecBoard::of(&[&item]);
        b.add(2, Status::InProgress);
        b.add(3, Status::InProgress);
        assert!(b.running(&item.repo) >= CAP);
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
        assert!(matches!(
            cancel(&mut item, "c-ag", &ag()),
            Err(RuleError::ActorNotAllowed {
                action: Action::Start,
                ..
            })
        ));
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
    for ty in [ItemType::Spec, ItemType::OneOff] {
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
        let mut item = fixture(ItemType::OneOff, Status::Planned);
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
