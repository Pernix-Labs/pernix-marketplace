//! `pernix role start` over the test daemon and a fake `orca`, `claude` and `opencode`: the
//! Coordinator starts a role in its own worktree, and a failed start removes only what it made.
//! A one-start choice goes into the item's history once the start has run.

mod common;

use std::path::{Path, PathBuf};

use common::support::Daemon;
#[cfg(not(unix))]
use common::support::outside_peer;
use common::support::world::{REPO, fixture, handle};
#[cfg(unix)]
use common::support::{Chain, Hop, chain};
use common::{
    FM, WORKER, claim_env, env_ref, expect, fakes, fm_env, pernix, planned_as, planned_in,
    prompt_files, receipt_fixture, role_text, show, start_world_procs, start_world_with, until,
};
#[cfg(unix)]
use pernix_api::peer::{ExecEnv, ProcInfo};
use serde_json::{Value, json};
#[cfg(unix)]
use std::sync::Arc;

/// The role's new terminal.
const ROLE: &str = "02";
/// The dispatch of `worker-start/ready.json`: the key of its one-start record.
const DISPATCH: &str = "ctx_000000000001";
const CLAUDE_QA: &str =
    "claude --agent pernix:pernix-qa --model opus --effort medium --permission-mode auto";
const OPENCODE_QA: &str =
    "OPENCODE_CONFIG_CONTENT='{\"default_agent\":\"pernix-qa\"}' opencode --standalone";
/// `--use-agent claude --use-model sonnet`: a launch line with no quoting, on every OS.
const CLAUDE_QA_SONNET: &str =
    "claude --agent pernix:pernix-qa --model sonnet --permission-mode auto";

type Env = Vec<(&'static str, String)>;

/// Item `A` is a Spec assigned to Coordinator `C` in its own worktree; the fakes answer a role
/// start with `ready.json`, and every role is installed for claude and opencode.
struct Rig {
    d: Daemon,
    bin: PathBuf,
    dir: PathBuf,
    wt: String,
    id: String,
    /// The Coordinator's claim env, from its worktree.
    coordinator: Env,
    /// The foreman's claim env.
    fm: Env,
    brief: PathBuf,
    /// The item repo `r1`.
    repo: PathBuf,
}

/// The Orca project the expert tests serve. Other rigs plan their item in `proj`.
const KEY: &str = "project-1";

fn rig(tag: &str) -> Rig {
    rig_in(tag, "proj")
}

/// [`rig`] with the item in `project`. `KEY` is served from the Orca fixture, so experts can be
/// added to it.
fn rig_in(tag: &str, project: &str) -> Rig {
    let mut own = PathBuf::new();
    let (d, bin, orca, repo) = start_world_with(tag, |d, _| {
        own = d.scratch.root.join("own");
        std::fs::create_dir_all(&own).unwrap();
        worktree_of_c(d, &own);
        enable_opencode(d);
        if project == KEY {
            let mut p = fixture("project.list.json");
            p["projects"][0]["sourceRepoIds"] = json!([REPO]);
            std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).unwrap();
        }
    });
    let dir = orca.parent().unwrap().to_path_buf();
    fakes(&bin, &["claude", "opencode", "agy"]);
    let plugin = d.scratch.root.join("plugin");
    std::fs::create_dir_all(plugin.join("agents")).unwrap();
    for role in ["product", "architect", "teamlead", "qa"] {
        std::fs::write(plugin.join(format!("agents/pernix-{role}.md")), "").unwrap();
    }
    let plugins = json!([{ "id": "pernix@pernix-labs", "enabled": true, "installPath": plugin }]);
    std::fs::write(
        bin.join("claude.script"),
        format!("plugin list --json\t0\t{plugins}\n"),
    )
    .unwrap();
    let rows = json!([
        { "id": "pernix-product", "mode": "primary", "system": role_text("product") },
        { "id": "pernix-architect", "mode": "primary", "system": role_text("architect") },
        { "id": "pernix-teamlead", "mode": "primary", "system": role_text("teamlead") },
        { "id": "pernix-qa", "mode": "primary", "system": role_text("qa") },
    ]);
    std::fs::write(
        bin.join("opencode.script"),
        format!("debug agents --standalone\t0\t{rows}\n"),
    )
    .unwrap();
    let wt = format!("r1::{}", own.display());
    answers(&dir);
    let fm = fm_env(&d, Some(&orca));
    let mut coordinator = claim_env(WORKER);
    coordinator.retain(|(k, _)| *k != "ORCA_WORKTREE_ID");
    coordinator.push(("ORCA_WORKTREE_ID", wt.clone()));
    coordinator.extend(fm.iter().skip(claim_env("00").len()).cloned());
    let id = planned_in(&d, &bin, "spec", "A", "claude", "opus-5.5", "high", project);
    if project == KEY {
        expect(&d, &bin, &[], &["orca", "read-now"], 0);
        until("project served", || {
            pernix(&d, &bin, &["project", "show", "--project", KEY], &[])
                .status
                .code()
                == Some(0)
        });
    }
    let brief = d.scratch.root.join("brief.md");
    std::fs::write(&brief, "Write the spec.\n").unwrap();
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
    let (code, _, err) = run(&d, &bin, &fm, &link);
    assert_eq!(code, 0, "{err}");
    Rig {
        d,
        bin,
        dir,
        wt,
        id,
        coordinator,
        fm,
        brief,
        repo,
    }
}

/// Coordinator `C`'s terminal runs in worktree `own`.
fn worktree_of_c(d: &Daemon, own: &Path) {
    let path = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for row in t["terminals"].as_array_mut().unwrap() {
        if row["handle"] == handle(WORKER).as_str() {
            row["worktreeId"] = json!(format!("r1::{}", own.display()));
        }
    }
    std::fs::write(&path, t.to_string()).unwrap();
}

/// Orca lists opencode and agy as enabled agents, so the matrix knows them as one-start agents.
fn enable_opencode(d: &Daemon) {
    let installed = json!({
        "agents": ["claude", "codex", "opencode", "antigravity"],
        "settings": { "disabledTuiAgents": [], "defaultTuiAgent": "claude" },
        "hostVersion": "x",
    });
    std::fs::write(
        d.fixtures.join("preflight.installedAgents.json"),
        installed.to_string(),
    )
    .unwrap();
}

/// The answers of the fake `orca` to the role's terminal and task calls.
fn answers(dir: &Path) {
    let put = |name: &str, v: Value| std::fs::write(dir.join(name), v.to_string()).unwrap();
    put(
        "term.json",
        json!({"ok": true, "result": {"terminal": {"handle": handle(ROLE)}}}),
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
}

/// `fake-orca.cfg` of one role start with `cmd` in worktree `wt`: its terminal is idle, or not;
/// `worker-start` answers with the file `start` and exit code `start_code`. Clears the log.
fn rules(dir: &Path, wt: &str, from: &str, cmd: &str, idle: bool, start: &Path, start_code: u8) {
    let h = handle(ROLE);
    let wait = if idle { "ok.json\t0" } else { "no.json\t1" };
    let cfg = [
        format!("terminal create --worktree id:{wt} --command {cmd} --keep-open --json\tterm.json\t0"),
        format!("terminal wait --terminal {h} --for tui-idle --timeout-ms 60000 --json\t{wait}"),
        format!("terminal close --terminal {h} --json\tok.json\t0"),
        "orchestration task-create --spec-file @SPEC --json\ttask.json\t0".into(),
        "orchestration task-update --id task_000000000001 --status blocked --json\tok.json\t0".into(),
        format!(
            "orchestration worker-start --task task_000000000001 --terminal {h} --from {from} --timeout-ms 120000 --json\t{}\t{start_code}",
            start.display()
        ),
    ]
    .join("\n");
    std::fs::write(dir.join("fake-orca.cfg"), cfg + "\n").unwrap();
    let _ = std::fs::remove_file(dir.join("fake-orca.log"));
}

/// A `worker-start` answer for dispatch `dispatch`: each start records its own one-start line.
fn receipt_for(dir: &Path, dispatch: &str) -> PathBuf {
    let path = dir.join(format!("ready-{dispatch}.json"));
    let ready = json!({"ok": true, "result": {"dispatchId": dispatch, "taskId": "task_000000000001", "state": "ready", "terminal": "term_00000000-0000-4000-8000-000000000001"}});
    std::fs::write(&path, ready.to_string()).unwrap();
    path
}

/// The calls the fake `orca` logged since the last [`rules`]: the first two words of each.
fn steps(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("fake-orca.log"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect()
}

/// The `--command` of the logged `terminal create`, empty when there is none.
fn command_of(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("fake-orca.log"))
        .unwrap_or_default()
        .lines()
        .find(|l| l.starts_with("terminal create"))
        .and_then(|l| l.split_once(" --command "))
        .map(|(_, rest)| {
            rest.split(" --keep-open")
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .unwrap_or_default()
}

fn run(d: &Daemon, bin: &Path, env: &Env, args: &[&str]) -> (i32, String, String) {
    let o = pernix(d, bin, args, &env_ref(env));
    (
        o.status.code().unwrap(),
        String::from_utf8(o.stdout).unwrap(),
        String::from_utf8(o.stderr).unwrap(),
    )
}

/// `pernix role start <id> <role> --spec-file <brief> <more>` as `env`'s caller.
fn start(r: &Rig, env: &Env, role: &str, more: &[&str]) -> (i32, String, String) {
    let brief = r.brief.to_str().unwrap();
    let args = [&["role", "start", &r.id, role, "--spec-file", brief], more].concat();
    run(&r.d, &r.bin, env, &args)
}

/// The item's one-start history lines: `(role, agent, actor, quote)`, oldest first.
fn once_lines(v: &Value) -> Vec<(String, String, String, Option<String>)> {
    v["history"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"]["role-agent"]["once"] == true)
        .map(|e| {
            let op = &e["op"]["role-agent"];
            (
                op["role"].as_str().unwrap().to_owned(),
                op["to"]["agent"].as_str().unwrap().to_owned(),
                e["actor"].to_string(),
                op["quote"].as_str().map(str::to_owned),
            )
        })
        .collect()
}

/// A role's `roleAgents` entry as `agent model effort level`.
fn role_of(v: &Value, role: &str) -> String {
    let r = v["roleAgents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["role"] == role)
        .unwrap_or_else(|| panic!("no {role}: {v}"));
    format!(
        "{} {} {} {}",
        r["entry"]["agent"].as_str().unwrap(),
        r["entry"]["model"].as_str().unwrap_or("-"),
        r["entry"]["effort"].as_str().unwrap_or("-"),
        r["level"].as_str().unwrap()
    )
}

/// A process of the CLI's ancestry: `image`, holding `handle` in its environment.
#[cfg(unix)]
fn hop(image: &'static str, handle: Option<&str>) -> Hop {
    Hop {
        image,
        env: Some(ExecEnv {
            handle: handle.map(Into::into),
            pane: None,
            launch: false,
        }),
        path: None,
        start: 1,
    }
}

#[test]
fn coordinator_starts_a_role_in_its_own_worktree() {
    let mut own = PathBuf::new();
    #[cfg(unix)]
    let c = chain(vec![hop("pernix", None)]);
    #[cfg(unix)]
    let procs: Arc<dyn ProcInfo + Send + Sync> = Arc::<Chain>::clone(&c);
    #[cfg(not(unix))]
    let procs = outside_peer();
    let (d, bin, orca, _) = start_world_procs("role-start", procs, |d, _| {
        own = d.scratch.root.join("own");
        std::fs::create_dir_all(&own).unwrap();
        worktree_of_c(d, &own);
        enable_opencode(d);
    });
    let dir = orca.parent().unwrap().to_path_buf();
    fakes(&bin, &["claude", "opencode"]);
    let plugin = d.scratch.root.join("plugin");
    std::fs::create_dir_all(plugin.join("agents")).unwrap();
    let plugins = json!([{ "id": "pernix@pernix-labs", "enabled": true, "installPath": plugin }]);
    std::fs::write(
        bin.join("claude.script"),
        format!("plugin list --json\t0\t{plugins}\n"),
    )
    .unwrap();
    std::fs::write(
        bin.join("opencode.script"),
        format!(
            "debug agents --standalone\t0\t{}\n",
            json!([{ "id": "pernix-qa", "mode": "primary", "system": role_text("qa") }])
        ),
    )
    .unwrap();
    let (h, wt) = (handle(ROLE), format!("r1::{}", own.display()));
    answers(&dir);
    let steps = || steps(&dir);
    let run = |env: &Env, args: &[&str]| run(&d, &bin, env, args);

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
    rules(&dir, &wt, &handle(WORKER), CLAUDE_QA, true, &ready, 0);

    // Refused before any Orca call: another item, another caller, a role the Coordinator does
    // not start, a product on a Task, a role that is not installed.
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

    // An agent for one start: opencode runs `pernix-qa`, and the start is recorded. Windows
    // refuses the opencode launch line before any Orca call, so the start is refused there.
    rules(&dir, &wt, &handle(WORKER), OPENCODE_QA, true, &ready, 0);
    let (code, _, err) = start(&id, &["--use-agent", "opencode"]);
    let v = show(&d, &bin, &id);
    if cfg!(windows) {
        assert_eq!(code, 20, "{err}");
        assert!(err.contains("needs shell quoting"), "{err}");
        assert!(steps().is_empty(), "{:?}", steps());
        assert!(once_lines(&v).is_empty(), "{v}");
    } else {
        assert_eq!(code, 0, "{err}");
        assert_eq!(command_of(&dir), OPENCODE_QA);
        assert_eq!(once_lines(&v).len(), 1, "{v}");
    }
    rules(&dir, &wt, &handle(WORKER), CLAUDE_QA, true, &ready, 0);
    let (code, _, err) = start(&id, &[]);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("role pernix-qa is not installed"), "{err}");
    assert_eq!(steps(), [""; 0]);
    std::fs::write(plugin.join("agents/pernix-qa.md"), "").unwrap();

    // Orca may have done it: a handle that does not parse, a `task-create` killed by a signal.
    let cfg = dir.join("fake-orca.cfg");
    rules(&dir, &wt, &handle(WORKER), CLAUDE_QA, true, &ready, 0);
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
    rules(&dir, &wt, &handle(WORKER), CLAUDE_QA, false, &ready, 0);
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
    rules(
        &dir,
        &wt,
        &handle(WORKER),
        CLAUDE_QA,
        true,
        &dir.join("ok.json"),
        0,
    );
    let (code, _, err) = start(&id, &[]);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("nothing removed"), "{err}");
    assert_eq!(steps()[3..], ["orchestration worker-start"]);
    assert!(record.is_file());
    assert_eq!(
        std::fs::read_to_string(&record).unwrap(),
        format!("{id} qa\n")
    );

    // `worker-start` refused: the task must not stay ready in the Coordinator's Run.
    rules(
        &dir,
        &wt,
        &handle(WORKER),
        CLAUDE_QA,
        true,
        &receipt_fixture("failed.json"),
        1,
    );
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
    rules(&dir, &wt, &handle(WORKER), CLAUDE_QA, true, &ready, 0);
    let mut late = coordinator.clone();
    late.push(("PERNIX_TEST_KILL_MS", "0".into()));
    let (code, _, err) = run(&late, &["role", "start", &id, "qa", "--spec-file", brief]);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("worker-start not begun"), "{err}");
    assert!(err.contains("task task_000000000001 blocked"), "{err}");
    assert_eq!(
        steps()[3..],
        ["terminal close", "orchestration task-update"]
    );

    rules(&dir, &wt, &handle(WORKER), CLAUDE_QA, true, &ready, 0);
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

    // The Coordinator's handle changed (Orca restart): its process still holds the old one, its
    // unchanged environment still names it, and the role starts in the same worktree.
    #[cfg(unix)]
    {
        let new = handle("07");
        let old = handle(WORKER);
        c.set(vec![hop("pernix", None), hop("claude", Some(old.as_str()))]);
        d.clock.advance(2_000);
        let (code, _, err) = run(&coordinator, &["item", "list"]);
        assert_eq!(code, 0, "{err}");
        let path = d.fixtures.join("terminal.list.json");
        let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for row in t["terminals"].as_array_mut().unwrap() {
            if row["handle"] == handle(WORKER).as_str() {
                row["handle"] = json!(new);
            }
        }
        std::fs::write(&path, t.to_string()).unwrap();
        rules(&dir, &wt, &new, CLAUDE_QA, true, &ready, 0);
        d.clock.advance(3_000);
        // The miss forces a fresh read, so the new row is current for the start.
        let (code, _, _) = run(&claim_env("99"), &["item", "list"]);
        assert_eq!(code, 13);
        let (code, _, err) = start(&id, &["--json"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            steps(),
            [
                "terminal create",
                "terminal wait",
                "orchestration task-create",
                "orchestration worker-start"
            ]
        );
    }
    assert!(record.is_file());
}

/// The item's agent wins over the global one; one start names another agent; the quote rule.
#[test]
fn one_start_choices_run_and_are_recorded() {
    let r = rig("role-start-once");
    let (d, bin, dir, wt) = (&r.d, &r.bin, &r.dir, r.wt.clone());
    let human: Env = Vec::new();
    let c = r.coordinator.clone();
    let check = |code: i32, err: &str, want: i32| assert_eq!(code, want, "{err}");

    // The global architect entry, then the item's own: the item wins.
    let (code, _, err) = run(
        d,
        bin,
        &human,
        &[
            "settings",
            "role-agent",
            "architect",
            "--agent",
            "opencode",
            "--model",
            "m1",
            "--effort",
            "high",
        ],
    );
    check(code, &err, 0);
    let (code, _, err) = run(
        d,
        bin,
        &r.fm,
        &[
            "item",
            "role-agent",
            &r.id,
            "architect",
            "--agent",
            "claude",
            "--model",
            "sonnet",
            "--effort",
            "low",
        ],
    );
    check(code, &err, 0);
    rules(
        dir,
        &wt,
        &handle(WORKER),
        "claude --agent pernix:pernix-architect --model sonnet --effort low --permission-mode auto",
        true,
        &receipt_for(dir, "ctx_000000000011"),
        0,
    );
    let (code, _, err) = start(&r, &c, "architect", &[]);
    check(code, &err, 0);
    assert!(
        command_of(dir)
            .starts_with("claude --agent pernix:pernix-architect --model sonnet --effort low"),
        "{}",
        command_of(dir)
    );

    // One start with another agent, with no model, effort or quote: teamlead keeps its entry.
    let teamlead =
        "OPENCODE_CONFIG_CONTENT='{\"default_agent\":\"pernix-teamlead\"}' opencode --standalone";
    rules(
        dir,
        &wt,
        &handle(WORKER),
        teamlead,
        true,
        &receipt_for(dir, "ctx_000000000012"),
        0,
    );
    let (code, _, err) = start(&r, &c, "teamlead", &["--use-agent", "opencode"]);
    if cfg!(windows) {
        check(code, &err, 20);
        assert!(err.contains("needs shell quoting"), "{err}");
        assert!(steps(dir).is_empty(), "{:?}", steps(dir));
    } else {
        check(code, &err, 0);
        assert_eq!(command_of(dir), teamlead);
    }

    // The human sets qa; a start with another agent and no quote is refused and starts nothing.
    let (code, _, err) = run(
        d,
        bin,
        &human,
        &["item", "role-agent", &r.id, "qa", "--agent", "opencode"],
    );
    check(code, &err, 0);
    rules(
        dir,
        &wt,
        &handle(WORKER),
        CLAUDE_QA,
        true,
        &receipt_for(dir, "ctx_000000000013"),
        0,
    );
    let (code, _, err) = start(
        &r,
        &c,
        "qa",
        &["--use-agent", "claude", "--use-model", "sonnet"],
    );
    check(code, &err, 10);
    assert!(err.contains("the human set this value"), "{err}");
    assert!(err.contains("--quote"), "{err}");
    assert_eq!(steps(dir), [""; 0]);

    // With the human's words the same start runs, and its line keeps the quote.
    let sonnet = "claude --agent pernix:pernix-qa --model sonnet --permission-mode auto";
    rules(
        dir,
        &wt,
        &handle(WORKER),
        sonnet,
        true,
        &receipt_for(dir, "ctx_000000000013"),
        0,
    );
    let (code, _, err) = start(
        &r,
        &c,
        "qa",
        &[
            "--use-agent",
            "claude",
            "--use-model",
            "sonnet",
            "--quote",
            "use claude for qa",
        ],
    );
    check(code, &err, 0);
    assert!(
        command_of(dir).starts_with("claude --agent pernix:pernix-qa --model sonnet"),
        "{}",
        command_of(dir)
    );
    assert!(!command_of(dir).contains("--effort"), "{}", command_of(dir));

    // The roles keep their entries; each successful one-start choice has one history line. On
    // Windows the refused teamlead start has none, so only the qa line is there.
    let v = show(d, bin, &r.id);
    assert_eq!(role_of(&v, "teamlead"), "claude opus medium built-in");
    assert_eq!(role_of(&v, "qa"), "opencode - - item");
    let lines = once_lines(&v);
    assert_eq!(lines.len(), if cfg!(windows) { 1 } else { 2 }, "{v}");
    let qa = lines.last().unwrap();
    assert_eq!(qa.0, "qa");
    assert_eq!(qa.3.as_deref(), Some("use claude for qa"));
    if !cfg!(windows) {
        assert_eq!(lines[0].0, "teamlead");
        assert_eq!(lines[0].1, "opencode");
        assert!(lines[0].2.contains(&handle(WORKER)), "{}", lines[0].2);
        assert_eq!(lines[0].3, None);
    }
    // The text history line of the qa start: role, agent, model and the quote on one line.
    let (code, text, err) = run(d, bin, &human, &["item", "show", &r.id]);
    check(code, &err, 0);
    assert!(
        text.contains("role-agent  This start's QA agent: claude · sonnet: “use claude for qa”"),
        "{text}"
    );
}

/// it_ffafdcd595: opencode drops the Enter that comes right after its first idle state, and Orca
/// still says `ready` in a concise receipt with no turn information. For opencode the start reads
/// the role's row: still its boot `done` after an idle wait, the task was not sent. It says so,
/// never types again, never says `ready`. A row that shows a turn keeps `ready`.
#[cfg(unix)]
#[test]
fn opencode_role_whose_enter_was_lost_is_not_ready() {
    let r = rig("role-start-not-sent");
    let (dir, mut c) = (&r.dir, r.coordinator.clone());
    // The send time, so the 10 s of the lost rule are past without a wait.
    c.push(("PERNIX_TEST_SENT_AT", "1000".into()));
    let h = handle(ROLE);
    let put = |name: &str, v: Value| std::fs::write(dir.join(name), v.to_string()).unwrap();
    let receipt = |dispatch: &str| {
        let name = format!("concise-{dispatch}.json");
        put(
            &name,
            // The keys of Orca's real concise `worker-start --json` receipt, no more.
            json!({"ok": true, "result": {"dispatchId": dispatch, "taskId": "task_000000000001",
                "runId": "run_000000000001", "state": "ready", "mode": "terminal",
                "terminal": h, "workspace": "r1::/wt/one", "next": "orca orchestration check"}}),
        );
        dir.join(name)
    };
    // A new terminal: its boot `done` comes after the send, with an empty prompt (foreman's
    // OpenCode 2.6.7 rows).
    let row = |state: &str, at: i64, prompt: &str| {
        json!({"ok": true, "result": {"worktrees": [{"agents": [
            {"address": h, "state": state, "stateStartedAt": at, "prompt": prompt,
             "lastAssistantMessage": null}
        ]}]}})
    };
    put("ps-boot.json", row("done", 1100, ""));
    // The real row of a turn that ended: `done` again, its prompt filled.
    put(
        "ps-working.json",
        row("done", 1200, "You are working inside Orca"),
    );
    let ps = |file: &str| {
        let cfg = dir.join("fake-orca.cfg");
        let text = std::fs::read_to_string(&cfg).unwrap();
        std::fs::write(cfg, text + "worktree ps --json\t" + file + "\t0\n").unwrap();
    };
    let one = ["--use-agent", "opencode"];

    rules(
        dir,
        &r.wt,
        &handle(WORKER),
        OPENCODE_QA,
        true,
        &receipt("ctx_000000000021"),
        0,
    );
    ps("ps-boot.json");
    let (code, out, err) = start(&r, &c, "qa", &one);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.contains("task not sent: the agent sits idle and no turn began"),
        "{err}"
    );
    assert!(
        err.contains(&format!(
            "look at terminal {h} (orca terminal read --terminal {h} --screen)"
        )),
        "{err}"
    );
    assert!(err.contains("Do not start it again"), "{err}");
    assert!(
        err.contains("first turn not seen yet (state not_sent)"),
        "{err}"
    );
    assert!(out.contains("started qa"), "{out}");
    assert_eq!(
        steps(dir),
        [
            "terminal create",
            "terminal wait",
            "orchestration task-create",
            "orchestration worker-start",
            "worktree ps",
            "terminal wait",
            "worktree ps"
        ]
    );

    rules(
        dir,
        &r.wt,
        &handle(WORKER),
        OPENCODE_QA,
        true,
        &receipt("ctx_000000000022"),
        0,
    );
    ps("ps-working.json");
    let (code, _, err) = start(&r, &c, "qa", &one);
    assert_eq!(code, 0, "{err}");
    assert!(
        !err.contains("not sent") && !err.contains("not seen"),
        "{err}"
    );
    assert_eq!(steps(dir).last().map(String::as_str), Some("worktree ps"));
}

/// A start that fails leaves no one-start history line.
#[test]
fn failed_start_leaves_no_one_start_line() {
    let r = rig("role-start-failed");
    let ready = receipt_fixture("ready.json");
    let one = ["--use-agent", "claude", "--use-model", "sonnet"];
    rules(
        &r.dir,
        &r.wt,
        &handle(WORKER),
        CLAUDE_QA_SONNET,
        true,
        &receipt_fixture("failed.json"),
        1,
    );
    let (code, _, err) = start(&r, &r.coordinator, "qa", &one);
    assert_eq!(code, 20, "{err}");
    assert!(
        steps(&r.dir).contains(&"orchestration worker-start".to_owned()),
        "{:?}",
        steps(&r.dir)
    );
    assert!(once_lines(&show(&r.d, &r.bin, &r.id)).is_empty());

    // The same start, run again, succeeds and is the only line.
    rules(
        &r.dir,
        &r.wt,
        &handle(WORKER),
        CLAUDE_QA_SONNET,
        true,
        &ready,
        0,
    );
    let (code, _, err) = start(&r, &r.coordinator, "qa", &one);
    assert_eq!(code, 0, "{err}");
    assert_eq!(once_lines(&show(&r.d, &r.bin, &r.id)).len(), 1);
}

/// The role started, but its one-start line is refused: exit 21, nothing else changes.
#[test]
fn started_role_with_refused_history_line_exits_21() {
    let r = rig("role-start-21");
    let ready = receipt_fixture("ready.json");
    // A human write under the start's record key: the record of the start is refused.
    let key = format!("start-{DISPATCH}");
    let (code, _, err) = run(
        &r.d,
        &r.bin,
        &Vec::new(),
        &["--key", &key, "item", "edit", &r.id, "--title", "Renamed"],
    );
    assert_eq!(code, 0, "{err}");
    rules(
        &r.dir,
        &r.wt,
        &handle(WORKER),
        CLAUDE_QA_SONNET,
        true,
        &ready,
        0,
    );
    let one = ["--use-agent", "claude", "--use-model", "sonnet"];
    let (code, _, err) = start(&r, &r.coordinator, "qa", &one);
    assert_eq!(code, 21, "{err}");
    assert!(err.contains("not in the item's history"), "{err}");
    assert_eq!(steps(&r.dir)[3..], ["orchestration worker-start"]);
    assert!(once_lines(&show(&r.d, &r.bin, &r.id)).is_empty());
}

/// A project that replaces the role: refused with exit 20 before any Orca call.
#[test]
fn replaced_role_is_refused_before_anything_starts() {
    let r = rig("role-start-replaced");
    let rows = json!([{ "id": "pernix-qa", "mode": "primary", "system": "The project's QA." }]);
    std::fs::write(
        r.bin.join("opencode.script"),
        format!("debug agents --standalone\t0\t{rows}\n"),
    )
    .unwrap();
    let ready = receipt_fixture("ready.json");
    rules(&r.dir, &r.wt, &handle(WORKER), OPENCODE_QA, true, &ready, 0);
    let (code, _, err) = start(&r, &r.coordinator, "qa", &["--use-agent", "opencode"]);
    assert_eq!(code, 20, "{err}");
    // Windows refuses the opencode launch line before the check.
    if !cfg!(windows) {
        assert!(err.contains("role pernix-qa of opencode"), "{err}");
    }
    assert!(steps(&r.dir).is_empty(), "{:?}", steps(&r.dir));

    let plugin = r.d.scratch.root.join("plugin");
    let plugins = json!([{ "name": "pernix", "enabled": true, "path": plugin }]);
    std::fs::write(
        r.bin.join("agy.script"),
        format!("plugin list --json\t0\t{plugins}\n"),
    )
    .unwrap();
    let own = Path::new(r.wt.strip_prefix("r1::").unwrap()).join(".agents/agents");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("pernix-qa.md"), "The project's QA.\n").unwrap();
    let (code, _, err) = start(&r, &r.coordinator, "qa", &["--use-agent", "antigravity"]);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains(".agents/agents/pernix-qa.md"), "{err}");
    assert!(steps(&r.dir).is_empty(), "{:?}", steps(&r.dir));
}

/// Project expert `name` with `about`; returns its id.
fn add_expert(r: &Rig, name: &str, about: &str) -> String {
    let (code, _, err) = run(
        &r.d,
        &r.bin,
        &r.fm,
        &[
            "expert",
            "add",
            name,
            "--about",
            about,
            "--persona",
            "You are a DBA.",
            "--project",
            KEY,
        ],
    );
    assert_eq!(code, 0, "{err}");
    let shown = ["--json", "expert", "show", name, "--project", KEY];
    let (code, out, err) = run(&r.d, &r.bin, &r.fm, &shown);
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    v["id"].as_str().unwrap().to_owned()
}

/// Assigns expert `expert` to `part` of the rig's item, through the daemon's CLI listener.
fn assign(r: &Rig, expert: &str, part: &str) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let path = format!("/api/items/{}/experts", r.id);
    let body = json!({"op": "assign", "expert": expert, "part": part});
    let reply = rt.block_on(
        r.d.cli()
            .header("idempotency-key", &format!("assign-{part}"))
            .post_json(&path, &body),
    );
    assert_eq!(
        reply.status,
        200,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
}

/// R5.1, R5.2: the product's prompt holds the line of the requirements expert and not the line
/// of the design expert.
#[test]
fn role_prompt_holds_the_line_of_its_part() {
    let r = rig_in("role-expert-lines", KEY);
    let dba = add_expert(&r, "PostgreSQL DBA", "Schema design");
    let mongo = add_expert(&r, "Mongo DBA", "Document models");
    assign(&r, &dba, "requirements");
    assign(&r, &mongo, "design");
    let dir = r.dir.clone();
    let wt = r.wt.clone();
    let ready = receipt_fixture("ready.json");
    let product =
        "claude --agent pernix:pernix-product --model opus --effort medium --permission-mode auto";
    rules(&dir, &wt, &handle(WORKER), product, true, &ready, 0);
    let coordinator = r.coordinator.clone();
    let (code, _, err) = start(&r, &coordinator, "product", &["--json"]);
    assert_eq!(code, 0, "{err}");
    let prompt = std::fs::read_to_string(dir.join("fake-orca.spec")).unwrap();
    let line = format!(
        "Expert \"PostgreSQL DBA\" is assigned to this part. Ask it when it can help. Ask it about: Schema design Run: pernix expert ask \"PostgreSQL DBA\" --item {} \"<question>\"\n",
        r.id
    );
    assert_eq!(prompt, format!("Write the spec.\n{line}"));
    assert!(!prompt.contains("Mongo DBA"), "{prompt}");
}

/// An OpenCode Spike with a model (no role) takes the terminal path: its own agent runs the model,
/// once `opencode models` lists the name. A name not listed fails before any worktree is created.
#[test]
fn opencode_spike_runs_its_model_after_the_list_check() {
    let r = rig("spike-opencode");
    let fm = r.fm.clone();
    expect(&r.d, &r.bin, &[], &["limit", "set", "5"], 0);
    let spike = |title: &str, model: &str| {
        let (code, out, err) = run(
            &r.d,
            &r.bin,
            &Vec::new(),
            &[
                "--json",
                "item",
                "create",
                "--type",
                "spike",
                "--size",
                "small",
                "--category",
                "chore",
                "--title",
                title,
                "--project",
                "proj",
                "--repo",
                "r1",
                "--status",
                "planned",
                "--agent",
                "opencode",
                "--model",
                model,
                "--description-file",
                r.brief.to_str().unwrap(),
            ],
        );
        assert_eq!(code, 0, "{out}{err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        v["item"].as_str().unwrap().to_owned()
    };
    // The worktree the fake orca creates for each start; its terminal and task answers.
    let start_with = |id: &str, model: &str| {
        std::fs::write(
            r.dir.join("wt.json"),
            json!({"ok": true, "result": {"worktree": {"id": "wt-spike"}}}).to_string(),
        )
        .unwrap();
        let cmd = format!(
            "OPENCODE_CONFIG_CONTENT='{{\"agents\":{{\"build\":{{\"model\":\"{model}\"}}}}}}' opencode --standalone"
        );
        let ready = receipt_for(&r.dir, DISPATCH);
        rules(&r.dir, "wt-spike", &handle(FM), &cmd, true, &ready, 0);
        let cfg = r.dir.join("fake-orca.cfg");
        let wt_create = format!(
            "worktree create --repo path:{} --name {id}-1 --no-parent --json\twt.json\t0\n",
            r.repo.display()
        );
        std::fs::write(&cfg, std::fs::read_to_string(&cfg).unwrap() + &wt_create).unwrap();
        run(&r.d, &r.bin, &fm, &["item", "start", id])
    };

    std::fs::write(
        r.bin.join("opencode.script"),
        "models --standalone\t0\topenai/gpt-6-luna\n",
    )
    .unwrap();
    let listed = spike("Listed", "openai/gpt-6-luna");
    let (code, _, err) = start_with(&listed, "openai/gpt-6-luna");
    // Windows has no shell quoting for the launch line: the start is refused before any call (R9).
    if cfg!(windows) {
        assert_eq!(code, 20, "{err}");
        assert!(
            err.contains("opencode with model openai/gpt-6-luna cannot start here: this role launch needs shell quoting, which is not supported on Windows"),
            "{err}"
        );
        assert!(
            !steps(&r.dir).iter().any(|s| s == "worktree create"),
            "{:?}",
            steps(&r.dir)
        );
        return;
    }
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        command_of(&r.dir),
        "OPENCODE_CONFIG_CONTENT='{\"agents\":{\"build\":{\"model\":\"openai/gpt-6-luna\"}}}' opencode --standalone"
    );

    let unlisted = spike("Unlisted", "openai/gpt-6-lunaa");
    let (code, _, err) = start_with(&unlisted, "openai/gpt-6-lunaa");
    assert_ne!(code, 0, "{err}");
    assert!(
        err.contains("OpenCode does not list model openai/gpt-6-lunaa"),
        "{err}"
    );
    assert!(
        !steps(&r.dir).iter().any(|s| s == "worktree create"),
        "{:?}",
        steps(&r.dir)
    );
}
