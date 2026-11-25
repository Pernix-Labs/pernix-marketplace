//! `ci::map::aggregate` per human ruling A3: Q1 (b) zero checks, Q2 (a) every check counts.

use pernix_engine::ci::map::{AggCtx, RawCheck, ZERO_WAIT, aggregate};
use pernix_model::{CheckState, Ci, Millis, RedCause};

use CheckState::{Fail as F, Pass as P, Running as R};

fn check(name: &str, state: CheckState, required: bool) -> RawCheck {
    RawCheck {
        name: name.into(),
        state,
        url: None,
        run: None,
        at: Some(Millis(1_000)),
        required,
    }
}

fn agg(checks: &[(CheckState, bool)]) -> Ci {
    let checks: Vec<_> = checks
        .iter()
        .enumerate()
        .map(|(i, (s, req))| check(&format!("c{i}"), *s, *req))
        .collect();
    let cx = AggCtx {
        now: Millis(5_000),
        zero_since: Millis(0),
    };
    aggregate(&checks, &cx)
}

const RED: Ci = Ci::Red(RedCause::Own);

#[test]
fn aggregate_fail_running_pass_order() {
    assert_eq!(agg(&[(P, true)]), Ci::Green);
    assert_eq!(agg(&[(P, true), (P, true)]), Ci::Green);
    assert_eq!(agg(&[(P, true), (R, true)]), Ci::Pending);
    assert_eq!(agg(&[(R, true), (R, true)]), Ci::Pending);
    assert_eq!(agg(&[(P, true), (F, true)]), RED);
    assert_eq!(agg(&[(R, true), (F, true)]), RED, "fail beats running");
    assert_eq!(agg(&[(F, true), (R, true), (P, true)]), RED);
}

#[test]
fn aggregate_zero_checks() {
    let at = |now: i64| {
        aggregate(
            &[],
            &AggCtx {
                now: Millis(now),
                zero_since: Millis(1_000),
            },
        )
    };
    assert_eq!(at(1_000), Ci::Pending);
    assert_eq!(at(1_000 + ZERO_WAIT - 1), Ci::Pending);
    assert_eq!(at(1_000 + ZERO_WAIT), Ci::Green);
    assert_eq!(at(1_000 + 3 * ZERO_WAIT), Ci::Green);
    assert_eq!(ZERO_WAIT, 10 * 60 * 1_000);
}

#[test]
fn aggregate_counts_per_q2() {
    // A non-required failing check is red.
    assert_eq!(agg(&[(F, false)]), RED);
    assert_eq!(agg(&[(P, true), (F, false)]), RED);
    // Mixed required / non-required: every check counts.
    assert_eq!(agg(&[(P, true), (R, false)]), Ci::Pending);
    assert_eq!(agg(&[(P, false), (P, true)]), Ci::Green);
    assert_eq!(
        agg(&[(P, false)]),
        Ci::Green,
        "only non-required checks still count"
    );
}
