//! `pernix spec status` (spec-engine C9; R9.1-R9.3), the T7 refusal text (RG2) and lost
//! records as drift (ruling a).

mod common;

use common::{
    SPEC_TASKS, as_env, create_key, env_ref, expect, fm_run, lww_lose, materialized, orca_cfg,
    pernix, receipt, seq, spec_item, start_world,
};
use pernix_model::wire::DagView;

fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(20)
}

/// R9.1: one row per coord in document order, `work remains.` exit 35 until every coord is
/// approved, then the closeout line, exit 0.
#[test]
fn table_and_exit() {
    let (d, fakes, orca, _, id) = materialized("spec-status-table");
    let status = |code| expect(&d, &fakes, &[], &["spec", "status", &id], code);
    assert_eq!(
        status(35),
        "2  awaiting-impl  rework:0  Second\n\
         1  awaiting-impl  rework:0  First\n\
         3  awaiting-impl  rework:0  Third\n\
         work remains.\n"
    );
    let ids: Vec<_> = (0x301..0x304)
        .map(|n| receipt(&d, &format!("task_{n:012x}")))
        .collect();
    orca_cfg(&orca, &seq(&create_key(&[]), &ids));
    let ev = |args: &[&str]| {
        let mut a = vec!["spec", "event", id.as_str()];
        a.extend_from_slice(args);
        let (code, out, err) = fm_run(&d, &fakes, &orca, &a);
        assert!(code == 0, "{args:?}: {out}{err}");
    };
    ev(&["impl-done", "--coord", "1", "--sha", &sha(1)]);
    ev(&["impl-done", "--coord", "3", "--sha", &sha(3)]);
    assert_eq!(
        status(35),
        "2  awaiting-impl  rework:0  Second\n\
         1  verify-round-1:pending  rework:0  First\n\
         3  approved  rework:0  Third\n\
         work remains.\n"
    );
    ev(&["verify-done", "--coord", "1", "--verdict", "approve"]);
    ev(&["impl-done", "--coord", "2", "--sha", &sha(2)]);
    ev(&["verify-done", "--coord", "2", "--verdict", "approve"]);
    assert_eq!(
        status(0),
        "2  approved  rework:0  Second\n\
         1  approved  rework:0  First\n\
         3  approved  rework:0  Third\n\
         all coords approved \u{2014} closeout next.\n"
    );
}

/// R9.2: `--json` decodes to the generated `DagView`.
#[test]
fn json_decodes() {
    let (d, fakes, _, _, id) = materialized("spec-status-json");
    let out = expect(&d, &fakes, &[], &["--json", "spec", "status", &id], 35);
    let v = roundtrip!(DagView, out);
    assert_eq!(
        (v["total"].as_u64(), v["approved"].as_u64()),
        (Some(3), Some(0))
    );
}

/// R9.3: never materialized says so and exits 35 (`null` with `--json`).
#[test]
fn not_materialized() {
    let (d, fakes, _, _) = start_world("spec-status-none");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    assert_eq!(
        expect(&d, &fakes, &[], &["spec", "status", &id], 35),
        format!("{id} has no DAG yet; run pernix spec materialize {id}\nwork remains.\n")
    );
    assert_eq!(
        expect(&d, &fakes, &[], &["--json", "spec", "status", &id], 35),
        "null\n"
    );
}

/// RG2: T7 on a Spec item names the unapproved coords, or says no DAG yet; exit 10.
#[test]
fn t7_refusal_names_coords() {
    let (d, fakes, orca, _) = start_world("spec-status-t7");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    // Branch and head recorded by the assignee: the DAG is T7's only open precondition.
    let a = as_env(&d, &orca);
    expect(
        &d,
        &fakes,
        &env_ref(&a),
        &["item", "branch", &id, "feat/spec"],
        0,
    );
    expect(
        &d,
        &fakes,
        &env_ref(&a),
        &["item", "pushed", &id, &sha(9)],
        0,
    );
    let mv = ["item", "move", id.as_str(), "--to", "code-review"];
    let o = pernix(&d, &fakes, &mv, &[]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(10), "{err}");
    assert!(
        err.starts_with(&format!(
            "rule: {id} cannot move to Code Review: no DAG yet; run pernix spec materialize {id}\n"
        )),
        "{err}"
    );
    assert!(err.contains("  failed: dag-complete"), "{err}");

    orca_cfg(&orca, &common::first_creates());
    let (code, _, e) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{e}");
    let (code, _, e) = fm_run(
        &d,
        &fakes,
        &orca,
        &[
            "spec",
            "event",
            &id,
            "impl-done",
            "--coord",
            "3",
            "--sha",
            &sha(3),
        ],
    );
    assert_eq!(code, 0, "{e}");
    let o = pernix(&d, &fakes, &mv, &[]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(10), "{err}");
    assert!(
        err.starts_with(&format!(
            "rule: {id} cannot move to Code Review: DAG tasks not approved: 2, 1 (2 of 3); see pernix spec status {id}\n"
        )),
        "{err}"
    );
}

/// Ruling (a): a `dag` record lost to last-writer-wins shows as a `lost` row; work remains.
#[test]
fn lww_lost_record_shows_in_status() {
    let (mut d, fakes, _, main, id) = materialized("spec-status-lww");
    let lost = "task_0000000000f1";
    lww_lose(&mut d, &fakes, &main, &id, "task_000000000102", lost);
    let out = expect(&d, &fakes, &[], &["spec", "status", &id], 35);
    assert!(
        out.ends_with(&format!(
            "2  lost: task {lost} (drift; rerun pernix spec materialize {id})\nwork remains.\n"
        )),
        "{out}"
    );
}
