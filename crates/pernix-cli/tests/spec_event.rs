//! `pernix spec event` (spec-engine C9, D7, D8; R8.2, R8.4, R8.6, plus the escalation exit):
//! the daemon checks and records, this process creates the minted task and prints the dispatch.

mod common;

use std::path::Path;
use std::time::Duration;

use common::support::Daemon;
use common::{
    as_env, create_key, env_ref, fm_env, fm_run, materialized, orca_calls, orca_cfg, pernix,
    receipt, run_pernix, seq, show,
};

/// A 40-hex sha of byte `n`.
fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(20)
}

fn history_len(d: &Daemon, fakes: &Path, id: &str) -> usize {
    show(d, fakes, id)["history"].as_array().unwrap().len()
}

fn requests(d: &Daemon, text: &str) -> String {
    let p = d.scratch.root.join("requests.md");
    std::fs::write(&p, text).unwrap();
    p.to_str().unwrap().to_owned()
}

/// R8.2: impl-done again for the same coord and sha changes nothing, makes no Orca call and
/// prints the existing verify task.
#[test]
fn impl_done_replay_noop() {
    let (d, fakes, orca, _, id) = materialized("spec-ev-replay");
    let v1 = "task_000000000301";
    orca_cfg(&orca, &seq(&create_key(&[]), &[receipt(&d, v1)]));
    let s = sha(0xa1);
    let args = [
        "spec",
        "event",
        &id,
        "impl-done",
        "--coord",
        "1",
        "--sha",
        &s,
    ];
    let (code, out, err) = fm_run(&d, &fakes, &orca, &args);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with(&format!("1 verify round 1: task {v1}\n")),
        "{out}"
    );
    assert_eq!(orca_calls(&orca), [create_key(&[])]);
    let before = history_len(&d, &fakes, &id);
    let (code, out, err) = fm_run(&d, &fakes, &orca, &args);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, format!("1 already at this sha: verify task {v1}\n"));
    assert_eq!(orca_calls(&orca).len(), 1, "replay ran orca");
    assert_eq!(history_len(&d, &fakes, &id), before);
}

/// R8.4: a minted task prints the `worker-start` command C runs next: verify and plain rework on
/// `--worktree current`, rework of an `Isolation: worktree` coord on a named new child.
/// `Verify: none` approves with no Orca call; an approve verdict needs none either.
#[test]
fn dispatch_command_printed() {
    let (d, fakes, orca, _, id) = materialized("spec-ev-dispatch");
    let (v1, v2, r2) = (
        "task_000000000301",
        "task_000000000302",
        "task_000000000303",
    );
    orca_cfg(
        &orca,
        &seq(
            &create_key(&[]),
            &[receipt(&d, v1), receipt(&d, v2), receipt(&d, r2)],
        ),
    );
    let ev = |args: &[&str]| {
        let mut a = vec!["spec", "event", id.as_str()];
        a.extend_from_slice(args);
        fm_run(&d, &fakes, &orca, &a)
    };
    let hint = |out: &str| {
        out.lines()
            .find_map(|l| l.strip_prefix("dispatch: "))
            .unwrap_or_default()
            .to_owned()
    };

    let (code, out, err) = ev(&["impl-done", "--coord", "1", "--sha", &sha(1)]);
    assert_eq!(code, 0, "{err}");
    let h = hint(&out);
    assert!(
        h.starts_with(&format!(
            "orca orchestration worker-start --task {v1} --worktree current --agent claude"
        )),
        "{out}"
    );
    assert!(h.ends_with(" --json"), "{h}");

    let (code, out, err) = ev(&["impl-done", "--coord", "2", "--sha", &sha(2)]);
    assert_eq!(code, 0, "{err}");
    assert!(
        hint(&out).contains(&format!("--task {v2} --worktree current ")),
        "{out}"
    );
    let f = requests(&d, "Fix the error path.\n");
    let (code, out, err) = ev(&[
        "verify-done",
        "--coord",
        "2",
        "--verdict",
        "reject",
        "--requests-file",
        &f,
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with(&format!("2 rework 1: task {r2}\n")),
        "{out}"
    );
    assert!(
        hint(&out).starts_with(&format!(
            "orca orchestration worker-start --task {r2} --worktree new-child --name spec-2-rework1 --agent claude"
        )),
        "{out}"
    );
    let rework = std::fs::read_to_string(orca.parent().unwrap().join("fake-orca.spec.3")).unwrap();
    assert!(rework.contains("Fix the error path."), "{rework}");

    let calls = orca_calls(&orca).len();
    let (code, out, err) = ev(&["impl-done", "--coord", "3", "--sha", &sha(3)]);
    assert_eq!((code, out.as_str()), (0, "3 approved\n"), "{err}");
    let (code, out, err) = ev(&["verify-done", "--coord", "1", "--verdict", "approve"]);
    assert_eq!((code, out.as_str()), (0, "1 approved\n"), "{err}");
    assert_eq!(
        orca_calls(&orca).len(),
        calls,
        "no Orca call without a mint"
    );

    // Requests over 16 KiB: too-large, nothing sent.
    let big = requests(&d, &"x".repeat(17 << 10));
    let (code, _, err) = ev(&[
        "verify-done",
        "--coord",
        "2",
        "--verdict",
        "reject",
        "--requests-file",
        &big,
    ]);
    assert_eq!(code, 17, "{err}");
}

/// R8.5 at the CLI: the third reject escalates, exit 34 with the foreman's command; the
/// override grants one round and names the resend.
#[test]
fn third_reject_exits_escalated() {
    let (d, fakes, orca, _, id) = materialized("spec-ev-escalate");
    let ids: Vec<_> = (0x301..0x306)
        .map(|n| receipt(&d, &format!("task_{n:012x}")))
        .collect();
    orca_cfg(&orca, &seq(&create_key(&[]), &ids));
    let ev = |args: &[&str]| {
        let mut a = vec!["spec", "event", id.as_str()];
        a.extend_from_slice(args);
        fm_run(&d, &fakes, &orca, &a)
    };
    let f = requests(&d, "Again.\n");
    let reject = [
        "verify-done",
        "--coord",
        "1",
        "--verdict",
        "reject",
        "--requests-file",
        f.as_str(),
    ];
    for n in 1..=2u8 {
        let (code, _, err) = ev(&["impl-done", "--coord", "1", "--sha", &sha(n)]);
        assert_eq!(code, 0, "{err}");
        let (code, _, err) = ev(&reject);
        assert_eq!(code, 0, "{err}");
    }
    let (code, _, err) = ev(&["impl-done", "--coord", "1", "--sha", &sha(3)]);
    assert_eq!(code, 0, "{err}");
    let (code, out, err) = ev(&reject);
    assert_eq!(code, 34, "{out}{err}");
    let decide = format!("pernix spec event {id} override --coord 1 --reason \"<text>\"");
    assert_eq!(
        out,
        format!("1 escalated after 3 rejects; the foreman decides: {decide}\n")
    );
    // Further events refused until the override.
    let (code, _, err) = ev(&["impl-done", "--coord", "1", "--sha", &sha(4)]);
    assert_eq!(code, 10);
    assert_eq!(
        err,
        format!("rule: coord 1 of {id} is escalated; the foreman decides: {decide}\n")
    );
    let (code, out, err) = ev(&["override", "--coord", "1", "--reason", "one more try"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.ends_with(&format!(
            "next: pernix spec event {id} verify-done --coord 1 --verdict reject --requests-file <file>\n"
        )),
        "{out}"
    );
}

/// R8.6: two impl-done calls for one coord round racing from two terminals, and a replay
/// after, create one verify task.
#[test]
fn one_task_per_round_under_race() {
    let (d, fakes, orca, _, id) = materialized("spec-ev-race");
    orca_cfg(
        &orca,
        &format!(
            "sleep-ms 700\n{}",
            seq(
                &create_key(&[]),
                &[
                    receipt(&d, "task_000000000301"),
                    receipt(&d, "task_000000000302")
                ]
            )
        ),
    );
    let s = sha(0xb2);
    let args = [
        "spec",
        "event",
        id.as_str(),
        "impl-done",
        "--coord",
        "1",
        "--sha",
        s.as_str(),
    ];
    let env = fm_env(&d, Some(&orca));
    let home = d.scratch.root.join("home");
    let (data, f) = (d.data.clone(), fakes.clone());
    let (first, second) = std::thread::scope(|sc| {
        let h = sc.spawn(|| run_pernix(&data, &home, &f, &args, &env_ref(&env), b""));
        std::thread::sleep(Duration::from_millis(400));
        let o = pernix(&d, &fakes, &args, &env_ref(&as_env(&d, &orca)));
        (h.join().unwrap(), o)
    });
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    assert_eq!(second.status.code(), Some(10), "{second:?}");
    assert!(
        String::from_utf8_lossy(&second.stderr).contains("busy"),
        "{second:?}"
    );
    // A replay (lost response) mints nothing more.
    let (code, out, err) = fm_run(&d, &fakes, &orca, &args);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "1 already at this sha: verify task task_000000000301\n"
    );
    assert_eq!(orca_calls(&orca), [create_key(&[])]);
    let rounds = show(&d, &fakes, &id)["dag"]["coords"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["coord"] == "1")
        .unwrap()["round"]
        .clone();
    assert_eq!(rounds, 1);
}

/// F2 (R8.6): the same caller's two concurrent impl-done runs on different coords: the second
/// is refused busy while the first holds the DAG lease, so Orca gets one create only.
#[test]
fn same_holder_impl_done_race_one_create() {
    let (d, fakes, orca, _, id) = materialized("spec-ev-self-race");
    orca_cfg(
        &orca,
        &format!(
            "sleep-ms 700\n{}",
            seq(
                &create_key(&[]),
                &[
                    receipt(&d, "task_000000000301"),
                    receipt(&d, "task_000000000302")
                ]
            )
        ),
    );
    let (s1, s2) = (sha(0xc1), sha(0xc2));
    let one = [
        "spec",
        "event",
        &id,
        "impl-done",
        "--coord",
        "1",
        "--sha",
        &s1,
    ];
    let two = [
        "spec",
        "event",
        &id,
        "impl-done",
        "--coord",
        "2",
        "--sha",
        &s2,
    ];
    let env = fm_env(&d, Some(&orca));
    let home = d.scratch.root.join("home");
    let (data, f) = (d.data.clone(), fakes.clone());
    let (first, second) = std::thread::scope(|sc| {
        let h = sc.spawn(|| run_pernix(&data, &home, &f, &one, &env_ref(&env), b""));
        std::thread::sleep(Duration::from_millis(400));
        let o = pernix(&d, &fakes, &two, &env_ref(&env));
        (h.join().unwrap(), o)
    });
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    assert_eq!(second.status.code(), Some(10), "{second:?}");
    assert!(
        String::from_utf8_lossy(&second.stderr).contains("busy"),
        "{second:?}"
    );
    assert_eq!(orca_calls(&orca), [create_key(&[])]);
}

/// G3: Ctrl-C (SIGINT to the whole process group) during an event's `task-create`: pernix
/// outlives the killed child, prints the unknown outcome and the stray-task check, and aborts
/// the lease so a rerun mints at once.
#[cfg(unix)]
#[test]
fn ctrl_c_during_create_outcome_unknown() {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::Instant;
    let (d, fakes, orca, _, id) = materialized("spec-ev-ctrl-c");
    orca_cfg(
        &orca,
        &format!(
            "sleep-ms 5000\n{}",
            seq(&create_key(&[]), &[receipt(&d, "task_000000000301")])
        ),
    );
    let s = sha(0xd1);
    let args = [
        "spec",
        "event",
        &id,
        "impl-done",
        "--coord",
        "1",
        "--sha",
        &s,
    ];
    let env = fm_env(&d, Some(&orca));
    let home = d.scratch.root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_pernix"))
        .arg("--data-dir")
        .arg(&d.data)
        .args(args)
        .env_clear()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", &fakes)
        .envs(env_ref(&env))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    // `--` before the negative pgid: procps-ng kill (Linux) rejects it otherwise.
    let pgid = format!("-{}", child.id());
    let kill_group = |sig: &str| {
        Command::new("/bin/kill")
            .args([sig, "--", &pgid])
            .status()
            .unwrap()
    };
    let log = orca.parent().unwrap().join("fake-orca.log");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !std::fs::read_to_string(&log)
        .unwrap_or_default()
        .contains("task-create")
    {
        if Instant::now() >= deadline {
            kill_group("-KILL");
            panic!("task-create never started within 60 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(kill_group("-INT").success());
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            kill_group("-KILL");
            panic!("pernix still running 30 s after SIGINT");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let o = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(32), "{o:?}");
    assert!(
        err.contains("outcome unknown\ncheck: orca orchestration task-list --json"),
        "{err}"
    );
    orca_cfg(
        &orca,
        &seq(&create_key(&[]), &[receipt(&d, "task_000000000302")]),
    );
    let (code, out, err) = fm_run(&d, &fakes, &orca, &args);
    assert_eq!(code, 0, "lease kept: {out}{err}");
}
