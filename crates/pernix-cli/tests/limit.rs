//! `pernix limit [--json]` and `pernix limit set <n>` (assignee-start C16, R13.2, FD14).

mod common;

use common::{WORKER, WORKTREE, claim_env, env_ref, expect, fm_env, start_world};
use pernix_model::wire::InProgressView;

#[test]
fn limit_read_and_set() {
    let (d, fakes, _orca, _) = start_world("cli-limit");
    assert_eq!(expect(&d, &fakes, &[], &["limit"], 0), "in-progress: 0/2\n");
    let out = expect(&d, &fakes, &[], &["--json", "limit"], 0);
    let v = roundtrip!(InProgressView, out);
    assert_eq!(v, serde_json::json!({"count": 0, "limit": 2}));

    // Human (no claim) and the foreman set it at once.
    assert_eq!(
        expect(&d, &fakes, &[], &["limit", "set", "5"], 0),
        "in-progress: 0/5\n"
    );
    let fm = fm_env(&d, None);
    assert_eq!(
        expect(&d, &fakes, &env_ref(&fm), &["limit", "set", "4"], 0),
        "in-progress: 0/4\n"
    );
    let out = expect(
        &d,
        &fakes,
        &env_ref(&fm),
        &["--json", "limit", "set", "3"],
        0,
    );
    roundtrip!(InProgressView, out);

    // Another agent: rule refusal, exit 10; out of range: bad request, exit 15; not a number:
    // usage, exit 2. None of them changes the value.
    let mut ag = claim_env(WORKER);
    // `start_world` moved the worker terminal into Orca worktree `r1::/wt/one`.
    ag[2].1 = format!("r1::{WORKTREE}");
    expect(&d, &fakes, &env_ref(&ag), &["limit", "set", "7"], 10);
    for n in ["0", "100"] {
        expect(&d, &fakes, &[], &["limit", "set", n], 15);
    }
    expect(&d, &fakes, &[], &["limit", "set", "x"], 2);
    assert_eq!(
        expect(&d, &fakes, &env_ref(&ag), &["limit"], 0),
        "in-progress: 0/3\n"
    );
}
