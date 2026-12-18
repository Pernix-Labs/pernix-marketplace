//! `pernix role start` over the test daemon and a fake `orca` and `claude`: the Coordinator
//! starts a role in its own worktree, and a failed start removes only what it made.

mod common;

use std::path::Path;

use common::support::world::handle;
use common::{
    WORKER, claim_env, env_ref, fakes, fm_env, pernix, planned_as, prompt_files, receipt_fixture,
    start_world_with,
};
use serde_json::{Value, json};

/// The role's new terminal.
const ROLE: &str = "02";

#[test]
fn coordinator_starts_a_role_in_its_own_worktree() {
    let mut own = std::path::PathBuf::new();
    let (d, bin, orca, _) = start_world_with("role-start", |d, _| {
        own = d.scratch.root.join("own");
        std::fs::create_dir_all(&own).unwrap();
        let path = d.fixtures.join("terminal.list.json");
        let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for row in t["terminals"].as_array_mut().unwrap() {
            if row["handle"] == handle(WORKER).as_str() {
                row["worktreeId"] = json!(format!("r1::{}", own.display()));
            }
        }
        std::fs::write(&path, t.to_string()).unwrap();
    });
    let dir = orca.parent().unwrap().to_path_buf();
    fakes(&bin, &["claude"]);
    let plugin = d.scratch.root.join("plugin");
    std::fs::create_dir_all(plugin.join("agents")).unwrap();
    let plugins = json!([{ "id": "pernix@pernix-labs", "enabled": true, "installPath": plugin }]);
    std::fs::write(
        bin.join("claude.script"),
        format!("plugin list --json\t0\t{plugins}\n"),
    )
    .unwrap();
    let (h, wt) = (handle(ROLE), format!("r1::{}", own.display()));
    let put = |name: &str, v: Value| std::fs::write(dir.join(name), v.to_string()).unwrap();
    put(
        "term.json",
        json!({"ok": true, "result": {"terminal": {"handle": h}}}),
    );
    put(
        "task.json",
        json!({"ok": true, "result": {"taskId": "task_000000000001"}}),
    );
    put("ok.json", json!({"ok": true, "result": {}}));
    put(
        "no.json",
        json!({"ok": false, "error": {"message": "timed out"}}),
    );
    let rules = |idle: bool, start: &Path, start_code: u8| {
        let cmd = "claude --agent pernix:pernix-qa --model opus --effort medium \
                   --permission-mode auto";
        let wait = if idle { "ok.json\t0" } else { "no.json\t1" };
        let cfg = [
            format!("terminal create --worktree id:{wt} --command {cmd} --keep-open --json\tterm.json\t0"),
            format!("terminal wait --terminal {h} --for tui-idle --timeout-ms 60000 --json\t{wait}"),
            format!("terminal close --terminal {h} --json\tok.json\t0"),
            "orchestration task-create --spec-file @SPEC --json\ttask.json\t0".into(),
            "orchestration task-update --id task_000000000001 --status blocked --json\tok.json\t0".into(),
            format!(
                "orchestration worker-start --task task_000000000001 --terminal {h} --from {} --timeout-ms 120000 --json\t{}\t{start_code}",
                handle(WORKER),
                start.display()
            ),
        ]
        .join("\n");
        std::fs::write(dir.join("fake-orca.cfg"), cfg + "\n").unwrap();
        let _ = std::fs::remove_file(dir.join("fake-orca.log"));
    };
    let steps = || -> Vec<String> {
        std::fs::read_to_string(dir.join("fake-orca.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" "))
            .collect()
    };
    let run = |env: &[(&'static str, String)], args: &[&str]| {
        let o = pernix(&d, &bin, args, &env_ref(env));
        (
            o.status.code().unwrap(),
            String::from_utf8(o.stdout).unwrap(),
            String::from_utf8(o.stderr).unwrap(),
        )
    };
    let fm = fm_env(&d, Some(&orca));
    let mut coordinator = claim_env(WORKER);
    coordinator.retain(|(k, _)| *k != "ORCA_WORKTREE_ID");
    coordinator.push(("ORCA_WORKTREE_ID", wt.clone()));
    coordinator.extend(fm.iter().skip(claim_env("00").len()).cloned());

    let task = |t| planned_as(&d, &bin, "task", t, "claude", "opus-5.5", "high");
    let (id, other) = (task("Own"), task("Other"));
    let link = [
        "item",
        "start",
        &id,
        "--dispatch",
        "ctx_0000000000aa",
        "--task",
        "task_0000000000aa",
        "--worktree",
        own.to_str().unwrap(),
        "--handle",
        &handle(WORKER),
        "--agent",
        "claude",
        "--model",
        "opus-5.5",
    ];
    let (code, _, err) = run(&fm, &link);
    assert_eq!(code, 0, "{err}");
    let brief = d.scratch.root.join("brief.md");
    std::fs::write(&brief, "Write test-cases.md.\n").unwrap();
    let brief = brief.to_str().unwrap();
    let start = |id: &str, more: &[&str]| {
        let args = [&["role", "start", id, "qa", "--spec-file", brief], more].concat();
        run(&coordinator, &args)
    };
    let ready = receipt_fixture("ready.json");
    rules(true, &ready, 0);

    // Refused before any Orca call: another item, another caller, an agent for one start while
    // those writes are off, a role that is not installed.
    let (code, _, err) = start(&other, &[]);
    assert_eq!(code, 10, "{err}");
    let args = ["role", "start", &id, "qa", "--spec-file", brief];
    let (code, _, err) = run(&fm, &args);
    assert_eq!(code, 10, "{err}");
    let args_c = ["role", "start", &id, "coordinator", "--spec-file", brief];
    let (code, _, err) = run(&coordinator, &args_c);
    assert_eq!(code, 2, "{err}");
    for name in [
        "product, architect, teamlead or qa",
        "`pernix item start <id>`",
    ] {
        assert!(err.contains(name), "{err}");
    }
    let args_p = ["role", "start", &id, "product", "--spec-file", brief];
    let (code, _, err) = run(&coordinator, &args_p);
    assert_eq!(code, 10, "{err}");
    assert!(err.contains("a Task holds only test cases"), "{err}");
    let (code, _, err) = start(&id, &["--use-agent", "opencode"]);
    assert_eq!(code, 15, "{err}");
    assert!(err.contains("opens in the next release"), "{err}");
    let (code, _, err) = start(&id, &[]);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("role pernix-qa is not installed"), "{err}");
    assert_eq!(steps(), [""; 0]);
    std::fs::write(plugin.join("agents/pernix-qa.md"), "").unwrap();

    // Orca may have done it: a handle that does not parse, a `task-create` killed by a signal.
    let cfg = dir.join("fake-orca.cfg");
    rules(true, &ready, 0);
    let text = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, text.replace("term.json", "ok.json")).unwrap();
    let (code, _, err) = start(&id, &[]);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("it may exist: orca terminal list"), "{err}");
    #[cfg(unix)]
    {
        let key = "orchestration task-create --spec-file @SPEC --json";
        std::fs::write(&cfg, format!("signal {key}\n{text}")).unwrap();
        let (code, _, err) = start(&id, &[]);
        assert_eq!(code, 20, "{err}");
        assert!(err.contains("it may exist, do not start it"), "{err}");
    }

    // Not idle in time: the terminal is closed, the Coordinator's worktree stays.
    rules(false, &ready, 0);
    let (code, _, err) = start(&id, &[]);
    assert_eq!(code, 20, "{err}");
    assert_eq!(
        steps(),
        [
            "terminal create",
            "terminal wait",
            "terminal read",
            "terminal close"
        ]
    );

    // No answer from `worker-start`: the worker may run, so a later sweep must keep its terminal.
    let record = d.data.join("role-starts").join(&h);
    rules(true, &dir.join("ok.json"), 0);
    let (code, _, err) = start(&id, &[]);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("nothing removed"), "{err}");
    assert_eq!(steps()[3..], ["orchestration worker-start"]);
    assert!(record.is_file());

    // `worker-start` refused: the task must not stay ready in the Coordinator's Run.
    rules(true, &receipt_fixture("failed.json"), 1);
    let (code, _, err) = start(&id, &[]);
    assert_eq!(code, 20, "{err}");
    assert_eq!(
        steps()[3..],
        [
            "orchestration worker-start",
            "terminal close",
            "orchestration task-update"
        ]
    );
    assert!(!record.exists());

    // `worker-start` not begun, no time left: the same cleanup.
    rules(true, &ready, 0);
    let mut late = coordinator.clone();
    late.push(("PERNIX_TEST_KILL_MS", "0".into()));
    let (code, _, err) = run(&late, &args);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("worker-start not begun"), "{err}");
    assert!(err.contains("task task_000000000001 blocked"), "{err}");
    assert_eq!(
        steps()[3..],
        ["terminal close", "orchestration task-update"]
    );

    rules(true, &ready, 0);
    let (code, out, err) = start(&id, &["--json"]);
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["receipt"]["role"], "qa");
    assert_eq!(v["entry"]["model"], "opus");
    assert_eq!(
        steps(),
        [
            "terminal create",
            "terminal wait",
            "orchestration task-create",
            "orchestration worker-start"
        ]
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("fake-orca.spec")).unwrap(),
        "Write test-cases.md.\n"
    );
    assert!(record.is_file());
    assert!(prompt_files(&d).is_empty());
}
