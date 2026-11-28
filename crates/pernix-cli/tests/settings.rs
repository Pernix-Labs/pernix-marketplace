//! `pernix settings auto-merge [on|off]` (auto-merge-default C6, R7.1): reads the default,
//! the human sets it, an agent is refused.

mod common;

use common::{WORKER, WORKTREE, claim_env, env_ref, expect, start_world};
use pernix_model::wire::AutoMergeDefault;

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
