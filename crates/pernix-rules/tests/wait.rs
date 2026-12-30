//! `Wait` (quiet-items R5.1, R5.2, R5.10, design C4).

mod support;

use pernix_model::text::check_note_title;
use pernix_model::*;
use pernix_rules::{apply, wait::WAIT_MAX};
use support::*;

const LATEST: Millis = Millis(NOW.0 + WAIT_MAX);

fn wait(item: &mut Item, what: &str, until: Millis, by: &Actor) -> Result<(), RuleError> {
    let kind = CommandKind::Wait {
        what: what.into(),
        until,
    };
    let key = format!("w{}", item.history.len());
    let board = VecBoard::of(&[&*item]);
    apply(item, cmd(&key, kind), by, &ctx(&board)).map(|_| ())
}

#[test]
fn refusals() {
    let long = "é".repeat(61);
    assert!(check_note_title(&long).is_err());
    let field = TextField::Reason;
    let not_allowed = |role| RuleError::ActorNotAllowed {
        role,
        action: Action::Wait,
    };
    let active = Status::Specifying;
    let rows: [(Status, &str, Millis, Actor, RuleError, &str); 10] = [
        (
            active,
            " ",
            LATEST,
            as_(),
            RuleError::WaitForNothing,
            "say who or what you wait for",
        ),
        (
            active,
            "",
            LATEST,
            as_(),
            RuleError::WaitForNothing,
            "say who or what you wait for",
        ),
        (
            active,
            "load\ntest",
            LATEST,
            as_(),
            RuleError::Text(TextError::Shape { field }),
            "",
        ),
        (
            active,
            &long,
            LATEST,
            as_(),
            RuleError::Text(TextError::TooLong { field, max: 120 }),
            "",
        ),
        (
            active,
            "x",
            NOW,
            as_(),
            RuleError::WaitTimePassed,
            "the time has passed",
        ),
        (
            active,
            "x",
            Millis(LATEST.0 + 1),
            as_(),
            RuleError::WaitTooLong { latest: LATEST },
            "at most 4 hours ahead: 04:16 UTC",
        ),
        (
            Status::Planned,
            "x",
            LATEST,
            as_(),
            RuleError::WaitNotActive {
                status: Status::Planned,
            },
            "the item is Planned",
        ),
        (active, "x", LATEST, fm(), not_allowed(Role::FM), ""),
        (active, "x", LATEST, Actor::Human, not_allowed(Role::H), ""),
        (active, "x", LATEST, ag(), not_allowed(Role::AG), ""),
    ];
    for (status, what, until, by, want, text) in rows {
        let mut item = fixture(ItemType::Spec, status);
        item.assignee = Assignee::Agent(0);
        let got = wait(&mut item, what, until, &by).unwrap_err();
        assert_eq!(got, want);
        assert!(got.to_string().starts_with(text), "{got}");
        assert!(item.history.is_empty(), "{got}");
    }
}

/// R5.10: the second wait in a row is marked, no other. A board change starts a new row.
#[test]
fn again_on_the_second_only() {
    let mut item = fixture(ItemType::Spec, Status::InProgress);
    for what in ["load test", "foreman", "x"] {
        wait(&mut item, what, LATEST, &as_()).unwrap();
    }
    let (by, via) = (ActorRef::System, Channel::System);
    item.history.append(NOW, by, via, key("c"), 0, Op::Cleanup);
    for _ in 0..2 {
        wait(&mut item, "y", LATEST, &as_()).unwrap();
    }
    let again: Vec<bool> = item
        .history
        .as_slice()
        .iter()
        .filter_map(|e| match e.op {
            Op::Waits { again, .. } => Some(again),
            _ => None,
        })
        .collect();
    assert_eq!(again, [false, true, false, false, true]);
}

/// Only Pernix writes its own lines.
#[test]
fn system_lines() {
    let nudge = Nudge {
        to: NudgeTo::Coordinator,
        why: NudgeWhy::Quiet,
        step: OpenStep::Implement,
    };
    let why = WaitEnd::LaterTurn;
    for kind in [
        CommandKind::RecordNudge(nudge),
        CommandKind::RecordWaitEnd { why },
    ] {
        let mut item = fixture(ItemType::Spec, Status::InProgress);
        let board = VecBoard::of(&[&item]);
        for by in [as_(), fm(), Actor::Human] {
            let got = apply(&mut item, cmd("n", kind.clone()), &by, &ctx(&board));
            assert!(matches!(got, Err(RuleError::ActorNotAllowed { .. })));
        }
        apply(&mut item, cmd("n", kind), &Actor::System, &ctx(&board)).unwrap();
        assert_eq!(item.history.len(), 1);
    }
}
