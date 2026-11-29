//! `pernix settings auto-merge [on|off]` (auto-merge-default C6, R7.1): reads the default,
//! the human sets it, an agent is refused. The same for `pernix settings auto-approve
//! [on|off]` (auto-approve-default C6, R8.1).

mod common;

use common::{WORKER, WORKTREE, claim_env, env_ref, expect, start_world};
use pernix_model::wire::{AutoApproveDefault, AutoMergeDefault};

#[test]
fn settings_auto_merge_read_and_set() {
    let (d, fakes, _orca, _) = start_world("cli-amd");
    let read = ["settings", "auto-merge"];
    assert_eq!(
        expect(&d, &fakes, &[], &read, 0),
        "Auto Merge default: off\n"
    );
    let out = expect(&d, &fakes, &[], &["--json", "settings", "auto-merge"], 0);
    let v = roundtrip!(AutoMergeDefault, out);
    assert_eq!(v, serde_json::json!({"on": false}));

    // Human (no claim) sets it; the text names the CLI as where it changed.
    let on = expect(&d, &fakes, &[], &["settings", "auto-merge", "on"], 0);
    assert!(on.starts_with("Auto Merge default: on (changed "), "{on}");
    assert!(on.ends_with(" from the CLI)\n"), "{on}");
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--json", "settings", "auto-merge", "off"],
        0,
    );
    let v = roundtrip!(AutoMergeDefault, out);
    assert_eq!(
        (&v["on"], &v["changedBy"]),
        (&false.into(), &"cli-human".into())
    );

    // Another agent: human-only refusal, exit 10; not on|off: usage, exit 2. Neither changes it.
    let mut ag = claim_env(WORKER);
    // `start_world` moved the worker terminal into Orca worktree `r1::/wt/one`.
    ag[2].1 = format!("r1::{WORKTREE}");
    expect(
        &d,
        &fakes,
        &env_ref(&ag),
        &["settings", "auto-merge", "on"],
        10,
    );
    expect(&d, &fakes, &[], &["settings", "auto-merge", "yes"], 2);
    let off = expect(&d, &fakes, &env_ref(&ag), &read, 0);
    assert!(
        off.starts_with("Auto Merge default: off (changed "),
        "{off}"
    );
}

#[test]
fn settings_auto_approve_read_and_set() {
    let (d, fakes, _orca, _) = start_world("cli-aad");
    let read = ["settings", "auto-approve"];
    assert_eq!(
        expect(&d, &fakes, &[], &read, 0),
        "Auto Approve default: on\n"
    );
    let out = expect(&d, &fakes, &[], &["--json", "settings", "auto-approve"], 0);
    let v = roundtrip!(AutoApproveDefault, out);
    assert_eq!(v, serde_json::json!({"on": true}));

    let off = expect(&d, &fakes, &[], &["settings", "auto-approve", "off"], 0);
    assert!(
        off.starts_with("Auto Approve default: off (changed "),
        "{off}"
    );
    assert!(off.ends_with(" from the CLI)\n"), "{off}");
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--json", "settings", "auto-approve", "on"],
        0,
    );
    let v = roundtrip!(AutoApproveDefault, out);
    assert_eq!(
        (&v["on"], &v["changedBy"]),
        (&true.into(), &"cli-human".into())
    );

    let mut ag = claim_env(WORKER);
    ag[2].1 = format!("r1::{WORKTREE}");
    expect(
        &d,
        &fakes,
        &env_ref(&ag),
        &["settings", "auto-approve", "off"],
        10,
    );
    expect(&d, &fakes, &[], &["settings", "auto-approve", "yes"], 2);
    let on = expect(&d, &fakes, &env_ref(&ag), &read, 0);
    assert!(on.starts_with("Auto Approve default: on (changed "), "{on}");
    let merge = expect(&d, &fakes, &[], &["settings", "auto-merge"], 0);
    assert_eq!(merge, "Auto Merge default: off\n", "Auto Merge untouched");
}
