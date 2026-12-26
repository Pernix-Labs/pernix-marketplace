//! `pernix spec materialize` (spec-engine C9, C10; R5.2-R5.5, R5.7-R5.10, R13.1, R13.3, R13.4,
//! ruling a) over the test daemon and a fake `orca` reached only through `PERNIX_TEST_ORCA`.

mod common;

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use common::support::Daemon;
use common::{
    LIST_KEY, SPEC_TASKS, as_env, block_key, create_key, dag_fixture, env_ref, first_creates,
    fm_env, fm_run, lww_lose, materialized, orca_calls, orca_cfg, orca_spec, pernix, receipt, rule,
    run_pernix, seq, show, spec_doc, spec_files, spec_item, start_world, task_list,
    while_orca_call_held,
};

const T1: &str = "task_000000000101";
const T2: &str = "task_000000000102";
const T3: &str = "task_000000000103";

/// Coord 1's body changed: its spec drifts, and so do its dependents' dep ids once it is replaced.
const REV_1: &str = "# Tasks\n\n\
- [ ] 2 Second\n  - Deps: 1\n  - Files: b.rs\n  - Isolation: worktree\n  Do b.\n\
- [ ] 1 First\n  - Files: a.rs\n  Do a twice.\n\
- [ ] 3 Third\n  - Deps: 1\n  - Verify: none\n  - Files: c.rs\n  Do c.\n";

/// [`REV_1`] without coord 3.
const REV_1_NO_3: &str = "# Tasks\n\n\
- [ ] 2 Second\n  - Deps: 1\n  - Files: b.rs\n  - Isolation: worktree\n  Do b.\n\
- [ ] 1 First\n  - Files: a.rs\n  Do a twice.\n";

fn history_len(d: &Daemon, fakes: &Path, id: &str) -> usize {
    show(d, fakes, id)["history"].as_array().unwrap().len()
}

/// `(coord, task)` rows of the item's DAG view, document order.
fn dag_tasks(d: &Daemon, fakes: &Path, id: &str) -> Vec<(String, String)> {
    show(d, fakes, id)["dag"]["coords"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .map(|c| {
                    (
                        c["coord"].as_str().unwrap().into(),
                        c["task"].as_str().unwrap().into(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn pending_list(d: &Daemon, rows: &[(&str, &str)]) -> String {
    rule(LIST_KEY, &task_list(d, "list.json", rows), 0)
}

/// R5.3: one `task-create` per coord, deps first then document order, `--deps` = dep task ids,
/// each spec in an owner-only file deleted after its call.
#[test]
fn new_coords_created_in_topo_order() {
    let (d, fakes, orca, _) = start_world("spec-mat-topo");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, &first_creates());
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "create 1 -> {T1}\ncreate 2 -> {T2}\ncreate 3 -> {T3}\n\
             materialize: 3 created, 0 replaced, 0 orphaned, 0 unchanged, 0 warning(s).\n"
        )
    );
    assert_eq!(
        orca_calls(&orca),
        [create_key(&[]), create_key(&[T1]), create_key(&[T1])]
    );
    for (n, line) in [
        (1, "- [ ] 1 First"),
        (2, "- [ ] 2 Second"),
        (3, "- [ ] 3 Third"),
    ] {
        let spec = orca_spec(&orca, n);
        assert!(spec.contains(line), "{n}: {spec}");
        assert!(spec.contains(&format!("Pernix item {id}")), "{spec}");
    }
    #[cfg(unix)]
    {
        let log = std::fs::read_to_string(orca.parent().unwrap().join("fake-orca.log")).unwrap();
        assert!(log.lines().all(|l| l.contains("\tmode=600\t")), "{log}");
    }
    assert!(spec_files(&d).is_empty(), "spec file kept");
    let v = show(&d, &fakes, &id);
    assert_eq!(v["dag"]["total"], 3);
    assert_eq!(
        dag_tasks(&d, &fakes, &id),
        [
            ("2".into(), T2.into()),
            ("1".into(), T1.into()),
            ("3".into(), T3.into())
        ]
    );
    let last = v["history"].as_array().unwrap().last().unwrap().to_string();
    assert!(last.contains("\"created\":3"), "{last}");
}

/// R5.2: a second materialize while the first holds the DAG lease is refused before any Orca
/// call; only the first creates tasks.
#[test]
fn concurrent_materialize_one_writer() {
    let (d, fakes, orca, _) = start_world("spec-mat-race");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, &first_creates());
    let env = fm_env(&d, Some(&orca));
    let home = d.scratch.root.join("home");
    let (data, f, args) = (
        d.data.clone(),
        fakes.clone(),
        ["spec", "materialize", id.as_str()],
    );
    // The second is the assignee, another terminal: the foreman's run holds the lease.
    let (first, o) = while_orca_call_held(
        &orca,
        || run_pernix(&data, &home, &f, &args, &env_ref(&env), b""),
        || pernix(&d, &fakes, &args, &env_ref(&as_env(&d, &orca))),
    );
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    assert_eq!(o.status.code(), Some(10), "not refused: {out}{err}");
    assert!(out.is_empty(), "{out}");
    assert!(
        err.starts_with(&format!(
            "rule: DAG of {id} busy: another pernix spec command holds it (retry after it finishes or after "
        )),
        "{err}"
    );
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    let creates = orca_calls(&orca)
        .iter()
        .filter(|c| c.contains("task-create"))
        .count();
    assert_eq!(creates, 3);
}

/// R5.4: an unchanged rerun reads `task-list` only, writes nothing and changes no item.
#[test]
fn unchanged_rerun_writes_nothing() {
    let (d, fakes, orca, _, id) = materialized("spec-mat-unchanged");
    let before = show(&d, &fakes, &id);
    orca_cfg(
        &orca,
        &pending_list(&d, &[(T1, "pending"), (T2, "pending"), (T3, "pending")]),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "materialize: 0 created, 0 replaced, 0 orphaned, 3 unchanged, 0 warning(s).\n"
    );
    assert_eq!(orca_calls(&orca), [LIST_KEY]);
    assert_eq!(show(&d, &fakes, &id)["history"], before["history"]);
    // The lease was freed: a third run is not busy.
    let (code, _, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{err}");
}

/// R5.5: drift blocks and replaces a not-yet-running task (dependents follow the new dep ids),
/// a removed coord's task is blocked, and a coord that returns gets a fresh task.
#[test]
fn drift_replace_orphan_reintroduce() {
    let (d, fakes, orca, _, id) = materialized("spec-mat-drift");
    spec_doc(&d, &fakes, &id, "tasks", REV_1_NO_3);
    let (n1, n2) = ("task_000000000201", "task_000000000202");
    orca_cfg(
        &orca,
        &(pending_list(&d, &[(T1, "pending"), (T2, "ready"), (T3, "pending")])
            + &rule(&block_key(T1), &dag_fixture("task-update.json"), 0)
            + &rule(&block_key(T2), &dag_fixture("task-update.json"), 0)
            + &rule(&block_key(T3), &dag_fixture("task-update.json"), 0)
            + &seq(&create_key(&[]), &[receipt(&d, n1)])
            + &seq(&create_key(&[n1]), &[receipt(&d, n2)])),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "replace 1: {T1} blocked -> {n1}\nreplace 2: {T2} blocked -> {n2}\norphan 3: {T3} blocked\n\
             materialize: 0 created, 2 replaced, 1 orphaned, 0 unchanged, 0 warning(s).\n"
        )
    );
    assert_eq!(
        orca_calls(&orca),
        [
            LIST_KEY.to_owned(),
            block_key(T1),
            create_key(&[]),
            block_key(T2),
            create_key(&[n1]),
            block_key(T3)
        ]
    );
    let v = show(&d, &fakes, &id);
    assert_eq!(v["dag"]["total"], 2);
    let removed: Vec<_> = v["dag"]["coords"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["removed"] == true)
        .map(|c| c["coord"].as_str().unwrap())
        .collect();
    assert_eq!(removed, ["3"]);

    // Coord 3 returns: a fresh task; 1 and 2 stay as they are.
    spec_doc(&d, &fakes, &id, "tasks", REV_1);
    std::fs::remove_file(orca.parent().unwrap().join("fake-orca.log")).unwrap();
    let n3 = "task_000000000203";
    orca_cfg(
        &orca,
        &(pending_list(&d, &[(n1, "pending"), (n2, "pending")])
            + &seq(&create_key(&[n1]), &[receipt(&d, n3)])),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "reintroduce 3 -> {n3}\n\
             materialize: 1 created, 0 replaced, 0 orphaned, 2 unchanged, 0 warning(s).\n"
        )
    );
    assert_eq!(orca_calls(&orca), [LIST_KEY.to_owned(), create_key(&[n1])]);
    assert_eq!(
        dag_tasks(&d, &fakes, &id),
        [
            ("2".into(), n2.into()),
            ("1".into(), n1.into()),
            ("3".into(), n3.into())
        ]
    );
}

/// R5.7: drift on dispatched work keeps the coord and warns; exit 31, nothing written.
#[test]
fn warnings_exit_code() {
    let (d, fakes, orca, _, id) = materialized("spec-mat-warn");
    spec_doc(&d, &fakes, &id, "tasks", REV_1);
    let before = history_len(&d, &fakes, &id);
    orca_cfg(
        &orca,
        &pending_list(&d, &[(T1, "dispatched"), (T2, "pending"), (T3, "pending")]),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 31, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "WARN: 1 drifted; task {T1} has status dispatched, kept\n\
             materialize: 0 created, 0 replaced, 0 orphaned, 2 unchanged, 1 warning(s).\n"
        )
    );
    assert_eq!(orca_calls(&orca), [LIST_KEY]);
    assert_eq!(history_len(&d, &fakes, &id), before);
}

/// R5.8: a dry run prints the plan, makes no Orca write and changes no item.
#[test]
fn dry_run_writes_nothing() {
    let (d, fakes, orca, _) = start_world("spec-mat-dry");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, "");
    let before = history_len(&d, &fakes, &id);
    let (code, out, err) = fm_run(
        &d,
        &fakes,
        &orca,
        &["spec", "materialize", &id, "--dry-run"],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "would create 1\nwould create 2\nwould create 3\n\
         materialize: 3 created, 0 replaced, 0 orphaned, 0 unchanged, 0 warning(s).\n"
    );
    assert!(orca_calls(&orca).is_empty());
    assert_eq!(history_len(&d, &fakes, &id), before);
    assert!(show(&d, &fakes, &id)["dag"].is_null());
    // A dry run takes no lease: a real run follows at once.
    orca_cfg(&orca, &first_creates());
    let (code, _, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{err}");

    // Drift in a dry run: the read runs, every write is only printed.
    spec_doc(&d, &fakes, &id, "tasks", REV_1);
    std::fs::remove_file(orca.parent().unwrap().join("fake-orca.log")).unwrap();
    orca_cfg(
        &orca,
        &pending_list(&d, &[(T1, "pending"), (T2, "pending"), (T3, "completed")]),
    );
    let before = history_len(&d, &fakes, &id);
    let (code, out, err) = fm_run(
        &d,
        &fakes,
        &orca,
        &["spec", "materialize", &id, "--dry-run"],
    );
    assert_eq!(code, 31, "{err}");
    assert_eq!(
        out,
        format!(
            "would replace 1\nwould replace 2\nWARN: 3 drifted; task {T3} has status completed, kept\n\
             materialize: 0 created, 2 replaced, 0 orphaned, 0 unchanged, 1 warning(s).\n"
        )
    );
    assert_eq!(orca_calls(&orca), [LIST_KEY]);
    assert_eq!(history_len(&d, &fakes, &id), before);
}

/// R5.9: a failed `task-create` stops the run; what succeeded is recorded (exit 32) and a rerun
/// creates only the rest.
#[test]
fn partial_failure_records_created() {
    let (d, fakes, orca, _) = start_world("spec-mat-partial");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(
        &orca,
        &(seq(&create_key(&[]), &[dag_fixture("task-create-1.json")])
            + &rule(
                &create_key(&[T1]),
                &dag_fixture("task-create-failed.json"),
                1,
            )),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 32, "{out}{err}");
    assert_eq!(err, "failed at 2: sample task-create failure\n");
    assert!(out.starts_with(&format!("create 1 -> {T1}\n")), "{out}");
    assert_eq!(dag_tasks(&d, &fakes, &id), [("1".into(), T1.into())]);

    std::fs::remove_file(orca.parent().unwrap().join("fake-orca.log")).unwrap();
    orca_cfg(
        &orca,
        &(pending_list(&d, &[(T1, "pending")])
            + &seq(
                &create_key(&[T1]),
                &[
                    dag_fixture("task-create-2.json"),
                    dag_fixture("task-create-3.json"),
                ],
            )),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "create 2 -> {T2}\ncreate 3 -> {T3}\n\
             materialize: 2 created, 0 replaced, 0 orphaned, 1 unchanged, 0 warning(s).\n"
        )
    );
    assert_eq!(
        orca_calls(&orca),
        [LIST_KEY.to_owned(), create_key(&[T1]), create_key(&[T1])]
    );
}

/// R5.10: the record refused after creates (lease lost to a daemon restart) prints every
/// created coord and task, exit 33.
#[test]
fn created_not_recorded_exit() {
    let (mut d, fakes, orca, _) = start_world("spec-mat-unrecorded");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, &first_creates());
    let env = fm_env(&d, Some(&orca));
    let home = d.scratch.root.join("home");
    let (data, f) = (d.data.clone(), fakes.clone());
    let args = ["spec", "materialize", id.as_str()];
    let (o, ()) = while_orca_call_held(
        &orca,
        || run_pernix(&data, &home, &f, &args, &env_ref(&env), b""),
        || {
            d.stop(); // memory-only leases: the run's lease is gone
            d.start();
        },
    );
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(33), "{err}");
    assert!(
        err.ends_with(&format!(
            "Orca tasks created, not recorded: 1 -> {T1}, 2 -> {T2}, 3 -> {T3}\n\
             block or reuse them; rerun pernix spec materialize {id}\n"
        )),
        "{err}"
    );
    assert!(show(&d, &fakes, &id)["dag"].is_null());
}

/// R13.1: the Orca child gets the caller's env; past the kill bound it is killed, nothing is
/// recorded, the stray-task check is printed, and the lease is freed.
#[test]
fn child_env_inherited_and_timeout() {
    let (d, fakes, orca, _) = start_world("spec-mat-env");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, &format!("sleep-ms 5000\n{}", first_creates()));
    let mut env = fm_env(&d, Some(&orca));
    env.push(("PERNIX_TEST_KILL_MS", "300".into()));
    env.push(("SPEC_MARKER", "1".into()));
    let t = std::time::Instant::now();
    let o = pernix(&d, &fakes, &["spec", "materialize", &id], &env_ref(&env));
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(32), "{err}");
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    assert!(
        err.starts_with(
            "failed at 1: timed out; outcome unknown\ncheck: orca orchestration task-list --json"
        ),
        "{err}"
    );
    assert!(show(&d, &fakes, &id)["dag"].is_null());
    // Env from a run that completes: the killed child may die before it logs (slow spawn).
    orca_cfg(&orca, &first_creates());
    env.retain(|(k, _)| *k != "PERNIX_TEST_KILL_MS");
    let o = pernix(&d, &fakes, &["spec", "materialize", &id], &env_ref(&env));
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "lease kept: {err}");
    let log = std::fs::read_to_string(orca.parent().unwrap().join("fake-orca.log")).unwrap();
    let names = log.lines().last().unwrap().split('\t').nth(1).unwrap();
    for n in [
        "ORCA_TERMINAL_HANDLE",
        "PERNIX_TEST_ORCA",
        "SPEC_MARKER",
        "HOME",
    ] {
        assert!(
            names.split(' ').any(|x| x == n),
            "{n} not inherited: {names}"
        );
    }
}

/// F8: a `task-create` child killed by a signal may have created the task: outcome unknown, the
/// stray-task check is printed, exit 32.
#[cfg(unix)]
#[test]
fn signal_killed_create_outcome_unknown() {
    let (d, fakes, orca, _) = start_world("spec-mat-signal");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, &format!("signal {}\n", create_key(&[])));
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 32, "{out}{err}");
    assert!(
        err.starts_with("failed at 1: ")
            && err.contains("outcome unknown\ncheck: orca orchestration task-list --json"),
        "{err}"
    );
    assert!(show(&d, &fakes, &id)["dag"].is_null());
}

/// R13.3: no resolvable `orca`: the local error names it, no check runs, nothing changes.
#[test]
fn orca_missing_changes_nothing() {
    let (d, fakes, orca, _) = start_world("spec-mat-no-orca");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    let before = history_len(&d, &fakes, &id);
    let env = fm_env(&d, None);
    let o = pernix(&d, &fakes, &["spec", "materialize", &id], &env_ref(&env));
    assert_eq!(o.status.code(), Some(5));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        "orca not found: install Orca or put orca on PATH\n"
    );
    assert_eq!(history_len(&d, &fakes, &id), before);
    // No lease taken.
    orca_cfg(&orca, &first_creates());
    let (code, _, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{err}");
}

/// R13.4: Orca's error text is scrubbed before it is printed.
#[test]
fn orca_text_scrubbed() {
    let (d, fakes, orca, _) = start_world("spec-mat-scrub");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    // Built at runtime: no token-shaped literal in the source.
    let token = "Zx9-".repeat(10);
    let failed = d.scratch.root.join("failed.json");
    std::fs::write(
        &failed,
        format!(r#"{{"ok":false,"error":{{"message":"denied for {token} in ctx_000000000001"}}}}"#),
    )
    .unwrap();
    orca_cfg(&orca, &rule(&create_key(&[]), &failed, 1));
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 32, "{out}{err}");
    assert!(!err.contains(&token) && !out.contains(&token), "{err}");
    assert_eq!(
        err,
        "failed at 1: denied for <redacted> in ctx_000000000001\n"
    );
}

/// Ruling (a) end to end: a `dag` record lost to last-writer-wins offers its task as drift; the
/// next materialize blocks it and the item no longer lists it.
#[test]
fn lww_lost_record_rematerializes_as_drift() {
    let (mut d, fakes, orca, main, id) = materialized("spec-mat-lww");
    let lost = "task_0000000000f1";
    lww_lose(&mut d, &fakes, &main, &id, T2, lost);
    assert_eq!(
        show(&d, &fakes, &id)["dag"]["lost"],
        serde_json::json!([{"coord": "2", "task": lost}])
    );
    orca_cfg(
        &orca,
        &(pending_list(
            &d,
            &[
                (T1, "pending"),
                (T2, "pending"),
                (T3, "pending"),
                (lost, "pending"),
            ],
        ) + &rule(&block_key(lost), &dag_fixture("task-update.json"), 0)),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "orphan 2: {lost} blocked\n\
             materialize: 0 created, 0 replaced, 1 orphaned, 3 unchanged, 0 warning(s).\n"
        )
    );
    assert_eq!(orca_calls(&orca), [LIST_KEY.to_owned(), block_key(lost)]);
    assert_eq!(show(&d, &fakes, &id)["dag"]["lost"], serde_json::json!([]));
}

/// R5-2: Orca's "not bound to a Run" refusal names the two commands that bind one.
#[test]
fn unbound_run_names_run_create_and_run_use() {
    let (d, fakes, orca, _) = start_world("spec-mat-unbound");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    let failed = d.scratch.root.join("unbound.json");
    std::fs::write(
        &failed,
        r#"{"ok":false,"error":{"message":"You work Dispatch ctx_000000000001 in Run run_000000000001 and are not bound to a Run. No effects were applied."}}"#,
    )
    .unwrap();
    orca_cfg(&orca, &rule(&create_key(&[]), &failed, 1));
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 32, "{out}{err}");
    assert!(
        err.ends_with(&format!(
            "run: orca orchestration run-create --objective \"pernix {id}\" --json, then orca orchestration run-use --id <run> --json; then rerun pernix spec materialize {id}\n"
        )),
        "{err}"
    );
}

/// `n` tasks under an `## All tasks` section of about `all` bytes, the repo standards file at
/// `std` bytes; returns the Spec item id.
fn big_plan(d: &Daemon, fakes: &Path, main: &Path, n: usize, all: usize, std: usize) -> String {
    let line = |w: &str| format!("{}\n", w.repeat(99 / w.len()));
    let dir = main.join(".claude").join("orca-spec");
    std::fs::create_dir_all(&dir).unwrap();
    let s = line("std ").repeat(std / 90);
    std::fs::write(dir.join("standards.md"), &s[..std]).unwrap();
    let mut t = format!(
        "# Tasks\n\n## All tasks\n\n{}\n",
        line("rule ").repeat(all / 96)
    );
    for i in 1..=n {
        let _ = writeln!(t, "- [ ] {i} Task {i}\n  - Files: f{i}.rs\n  Do {i}.");
    }
    spec_item(d, fakes, &t)
}

/// it_088b21836c: 40 tasks, a full 64 KiB standards file and a 24 KiB `## All tasks` section
/// (a plan of about 3.6 MB) load.
#[test]
fn large_plan_loads() {
    let (d, fakes, orca, main) = start_world("spec-mat-large");
    let id = big_plan(&d, &fakes, &main, 40, 24 << 10, 64 << 10);
    orca_cfg(&orca, "");
    let (code, out, err) = fm_run(
        &d,
        &fakes,
        &orca,
        &["spec", "materialize", &id, "--dry-run"],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.ends_with(
            "materialize: 40 created, 0 replaced, 0 orphaned, 0 unchanged, 0 warning(s).\n"
        ),
        "{out}"
    );
}

/// it_088b21836c: a plan over the bound is refused before any Orca call, naming its size, the
/// bound and the two parts every task repeats.
#[test]
fn too_large_plan_names_parts() {
    let (d, fakes, orca, main) = start_world("spec-mat-too-large");
    let id = big_plan(&d, &fakes, &main, 40, 300 << 10, 64 << 10);
    orca_cfg(&orca, "");
    let before = history_len(&d, &fakes, &id);
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 17, "{out}{err}");
    assert!(out.is_empty(), "{out}");
    assert!(err.starts_with("too-large: plan of "), "{err}");
    assert!(err.contains(", over the limit of 10485760 bytes"), "{err}");
    assert!(err.contains("`## All tasks` of tasks.md"), "{err}");
    assert!(err.contains("`.claude/orca-spec/standards.md`"), "{err}");
    assert!(orca_calls(&orca).is_empty());
    assert_eq!(history_len(&d, &fakes, &id), before);
    assert!(show(&d, &fakes, &id)["dag"].is_null());
}
