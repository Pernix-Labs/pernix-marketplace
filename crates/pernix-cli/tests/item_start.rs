//! `pernix item start` start flow (assignee-start C10, R4, R5) over the test daemon and a fake
//! `orca` reached only through `PERNIX_TEST_ORCA` (D7). Never the real `orca`.

mod common;

use std::path::{Path, PathBuf};

use common::support::Daemon;
use common::support::world::handle;
use common::support::{fake_orca, serve_catalog};
use common::{
    FM, TEST_CASES, WORKER, WORKTREE, agents_until, as_env, claim_env, env_ref, expect, fm_env,
    orca_rule, orca_starts, pernix, planned, planned_as, planned_with, prompt_files, race,
    receipt_fixture, refuse_catalog, show, spec_doc, start_world, start_world_with,
    while_orca_call_held, worker_argv, worker_argv_with,
};
use pernix_cli::start::Started;
use serde_json::Value;

const CTX: &str = "ctx_000000000001";
const TASK: &str = "task_000000000001";

fn ready(orca: &Path, id: &str, title: &str, repo: &Path) {
    orca_rule(
        orca,
        &worker_argv(id, title, repo, 1),
        &receipt_fixture("ready.json"),
        0,
        "",
    );
}

fn run(
    d: &Daemon,
    fakes: &Path,
    env: &[(&'static str, String)],
    args: &[&str],
) -> (i32, String, String) {
    let o = pernix(d, fakes, args, &env_ref(env));
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn status(d: &Daemon, fakes: &Path, id: &str) -> (String, usize) {
    let v = show(d, fakes, id);
    (
        v["status"].as_str().expect("status").to_owned(),
        v["assignments"].as_array().map_or(0, Vec::len),
    )
}

/// R4.1: receipt flags record through the commands route only; nothing runs `orca`.
#[test]
fn receipt_flags_keep_record_only() {
    let (d, fakes, orca, _) = start_world("start-receipt-flags");
    let id = planned(&d, &fakes, "Flags");
    let w = handle(WORKER);
    let env = fm_env(&d, Some(&orca));
    let (code, _, err) = run(
        &d,
        &fakes,
        &env,
        &[
            "item",
            "start",
            &id,
            "--dispatch",
            CTX,
            "--task",
            TASK,
            "--worktree",
            WORKTREE,
            "--handle",
            &w,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(status(&d, &fakes, &id), ("in-progress".into(), 1));
    assert!(orca_starts(&orca).is_empty());
    // A partial receipt is a usage error, still without `orca`.
    let (code, _, _) = run(&d, &fakes, &env, &["item", "start", &id, "--dispatch", CTX]);
    assert_eq!(code, 2);
    assert!(orca_starts(&orca).is_empty());
}

/// R4.3: a check refusal prints as a rule refusal, exit 10, spawns nothing, writes no file.
/// Covers `pernix_rules::start::check_ready` refusing (wrong status) through the start route.
#[test]
fn precheck_refusal_spawns_nothing() {
    let (d, fakes, orca, main) = start_world("start-precheck");
    let id = planned(&d, &fakes, "Precheck");
    ready(&orca, &id, "Precheck", &main);
    expect(
        &d,
        &fakes,
        &[],
        &["item", "move", &id, "--to", "draft", "--reason", "later"],
        0,
    );
    let (code, out, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 10, "{err}");
    assert!(out.is_empty(), "{out}");
    assert!(err.starts_with("rule: "), "{err}");
    assert!(orca_starts(&orca).is_empty());
    assert!(prompt_files(&d).is_empty());
    // A caller with no claim is no foreman: refused before any spawn too.
    let tmp = fm_env(&d, Some(&orca)).split_off(5);
    let (code, _, _) = run(&d, &fakes, &tmp, &["item", "start", &id]);
    assert_ne!(code, 0);
    assert!(orca_starts(&orca).is_empty());
    assert_eq!(status(&d, &fakes, &id), ("draft".into(), 0));
}

/// R4.4: one `worker-start` with the matrix's `--model`/`--effort`, `--from` = caller handle,
/// prompt by an owner-only file deleted after the call. Covers `check_ready` passing.
#[test]
fn worker_start_argv_from_matrix() {
    let (d, fakes, orca, main) = start_world("start-argv");
    let id = planned(&d, &fakes, "Argv check");
    ready(&orca, &id, "Argv check", &main);
    let (code, _, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 0, "{err}");
    let starts = orca_starts(&orca);
    assert_eq!(starts.len(), 1, "{starts:?}");
    let (argv, _, rest) = &starts[0];
    let spec = argv
        .split(' ')
        .skip_while(|a| *a != "--spec-file")
        .nth(1)
        .expect("--spec-file");
    assert_eq!(
        argv.replace(spec, "@SPEC"),
        worker_argv(&id, "Argv check", &main, 1)
    );
    let tmp = d.scratch.root.join("tmp");
    assert!(Path::new(spec).starts_with(&tmp), "{spec}");
    #[cfg(unix)]
    assert_eq!(rest.split('\t').next(), Some("mode=600"), "{rest}");
    let _ = rest;
    let prompt = std::fs::read_to_string(orca.parent().unwrap().join("fake-orca.spec")).unwrap();
    assert!(
        prompt.starts_with(&format!(
            "You are the assignee of Pernix item {id} (spike): Argv check\n"
        )),
        "{prompt}"
    );
    assert!(
        prompt.contains("PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5"),
        "{prompt}"
    );
    assert!(prompt_files(&d).is_empty(), "prompt file kept");
}

/// R4.5: the child inherits the caller's env; past the kill bound it is killed, exit 20,
/// nothing recorded, the lease released.
#[test]
fn child_env_inherited_and_timeout() {
    let (d, fakes, orca, main) = start_world("start-env");
    let id = planned(&d, &fakes, "Env");
    let fixture = receipt_fixture("ready.json");
    let argv = worker_argv(&id, "Env", &main, 1);
    orca_rule(&orca, &argv, &fixture, 0, "sleep-ms 5000\n");
    let mut env = fm_env(&d, Some(&orca));
    env.push(("PERNIX_TEST_KILL_MS", "300".into()));
    let (code, out, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 20, "{out}{err}");
    assert!(err.contains("worker-start timed out"), "{err}");
    assert!(err.contains("orca orchestration worker-list"), "{err}");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    assert!(prompt_files(&d).is_empty());
    // Lease released by the abort: the next start runs at once. The env check rides on this
    // run, with its own fake and log: the killed child may die before, or while, it logs.
    let orca = fake_orca(&d.scratch.root.join("worker2"));
    orca_rule(&orca, &argv, &fixture, 0, "");
    let mut env = fm_env(&d, Some(&orca));
    env.push(("PERNIX_INHERIT_MARK", "1".into()));
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "{err}");
    let starts = orca_starts(&orca);
    assert_eq!(starts.len(), 1, "{starts:?}");
    let names: Vec<&str> = starts[0].1.split(' ').collect();
    for n in [
        "PERNIX_INHERIT_MARK",
        "ORCA_TERMINAL_HANDLE",
        "ORCA_PANE_KEY",
        "ORCA_WORKTREE_ID",
        "PERNIX_TEST_ORCA",
        "HOME",
    ] {
        assert!(names.contains(&n), "{n} not inherited: {names:?}");
    }
}

/// R4.2: only the foreman spawns. A human and a plain agent are refused (exit 10) with the
/// request-start hint, and `orca` never runs.
#[test]
fn caller_not_allowed_no_spawn() {
    let (d, fakes, orca, main) = start_world("start-not-allowed");
    let id = planned(&d, &fakes, "Nope");
    ready(&orca, &id, "Nope", &main);
    let tail = fm_env(&d, Some(&orca)).split_off(claim_env(FM).len());
    let mut plain = claim_env(WORKER);
    // `start_world` moved the worker into Orca worktree `r1::/wt/one`.
    plain[2].1 = format!("r1::{WORKTREE}");
    plain.extend(tail.clone());
    for (who, env) in [("human", tail), ("agent", plain)] {
        let (code, out, err) = run(&d, &fakes, &env, &["item", "start", &id]);
        assert_eq!(code, 10, "{who}: {out}{err}");
        assert!(err.starts_with("rule: "), "{who}: {err}");
        assert!(
            err.ends_with(&format!("pernix item request-start {id}\n")),
            "{who}: {err}"
        );
    }
    let log = orca.parent().expect("orca dir").join("fake-orca.log");
    assert!(!log.exists(), "orca ran");
    assert!(prompt_files(&d).is_empty());
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
}

/// R4.6: the receipt is posted as `Start` (dispatch, task, worktree, worker handle, item agent
/// and model) under key `start-<ctx>`.
#[test]
fn receipt_posted_as_start() {
    let (d, fakes, orca, main) = start_world("start-receipt");
    let id = planned(&d, &fakes, "Receipt");
    ready(&orca, &id, "Receipt", &main);
    let out = expect(
        &d,
        &fakes,
        &env_ref(&fm_env(&d, Some(&orca))),
        &["--json", "item", "start", &id],
        0,
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    let keys: Vec<&str> = v["applied"]["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"]["key"].as_str().unwrap())
        .collect();
    assert!(
        !keys.is_empty() && keys.iter().all(|k| *k == format!("start-{CTX}")),
        "{keys:?}"
    );
    let item = show(&d, &fakes, &id);
    let a = &item["assignments"][0];
    assert_eq!(a["dispatch"], CTX);
    assert_eq!(a["task"], TASK);
    assert_eq!(a["worktree"], WORKTREE);
    let actor = &a["actor"]["agent"];
    assert_eq!(actor["handle"], handle(WORKER));
    assert_eq!(actor["agent"], "claude");
    assert_eq!(actor["model"], "opus-5.5");
}

/// R4.8: one plain line; `--json` = applied result plus receipt as one typed object.
#[test]
fn success_output_plain_and_json() {
    let (d, fakes, orca, main) = start_world("start-output");
    let env = fm_env(&d, Some(&orca));
    let id = planned(&d, &fakes, "Plain");
    ready(&orca, &id, "Plain", &main);
    let out = expect(&d, &fakes, &env_ref(&env), &["item", "start", &id], 0);
    assert_eq!(
        out,
        format!(
            "started {id}: claude opus-5.5 worker {} dispatch {CTX}\n",
            handle(WORKER)
        )
    );
    let id = planned(&d, &fakes, "Json");
    ready(&orca, &id, "Json", &main);
    let out = expect(
        &d,
        &fakes,
        &env_ref(&env),
        &["--json", "item", "start", &id],
        0,
    );
    let v = roundtrip!(Started<'_>, out);
    assert_eq!(v["receipt"]["dispatch"], CTX);
    assert_eq!(v["receipt"]["task"], TASK);
    assert_eq!(v["receipt"]["terminal"], handle(WORKER));
    assert_eq!(v["receipt"]["state"], "ready");
    assert_eq!(v["applied"]["item"], id.as_str());
    assert_eq!(v["applied"]["replayed"], false);
}

/// R4.9: the record retried with the same key (the printed retry form) replays: success, one
/// assignment.
#[test]
fn post_retry_same_key_replays() {
    let (d, fakes, orca, main) = start_world("start-replay");
    let env = fm_env(&d, Some(&orca));
    let id = planned(&d, &fakes, "Replay");
    ready(&orca, &id, "Replay", &main);
    expect(&d, &fakes, &env_ref(&env), &["item", "start", &id], 0);
    let w = handle(WORKER);
    let retry = [
        "--json",
        "item",
        "start",
        &id,
        "--dispatch",
        CTX,
        "--task",
        TASK,
        "--handle",
        &w,
    ];
    let out = expect(&d, &fakes, &env_ref(&env), &retry, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["replayed"], true, "{v}");
    assert_eq!(status(&d, &fakes, &id), ("in-progress".into(), 1));
    assert_eq!(orca_starts(&orca).len(), 1);
}

/// R4.10: no `orca` (no injection in a fake build): exit 5 naming `orca`, nothing changed,
/// the lease released.
#[test]
fn orca_missing_changes_nothing() {
    let (d, fakes, orca, main) = start_world("start-no-orca");
    let id = planned(&d, &fakes, "Missing");
    let (code, out, err) = run(&d, &fakes, &fm_env(&d, None), &["item", "start", &id]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(err.contains("orca not found"), "{err}");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    assert!(prompt_files(&d).is_empty());
    ready(&orca, &id, "Missing", &main);
    let (code, _, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 0, "{err}");
}

/// R5.1: `ok:false` / non-zero exit: Orca's error fields printed, exit 20, nothing recorded.
#[test]
fn worker_start_failure_records_nothing() {
    let (d, fakes, orca, main) = start_world("start-failed");
    let id = planned(&d, &fakes, "Fails");
    let argv = worker_argv(&id, "Fails", &main, 1);
    orca_rule(&orca, &argv, &receipt_fixture("failed.json"), 1, "");
    let (code, out, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 20, "{out}{err}");
    for want in [
        "worker-start failed at sample-stage: sample error message",
        "residual: terminal term_00000000-0000-4000-8000-000000000001",
    ] {
        assert!(err.contains(want), "{want}: {err}");
    }
    assert!(!err.contains("nextCommands"), "raw JSON printed: {err}");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    assert_eq!(orca_starts(&orca).len(), 1);
}

/// R5.2: exit 0 but a receipt failing the shape check: raw receipt printed token-scrubbed,
/// exit 20, nothing recorded.
#[test]
fn bad_receipt_records_nothing() {
    let (d, fakes, orca, main) = start_world("start-bad-receipt");
    let id = planned(&d, &fakes, "Bad");
    // Built at runtime: no token-shaped literal in the source.
    let token = "ab".repeat(32);
    let raw = format!(r#"{{"ok":true,"result":{{"dispatchId":"task_1","auth":"{token}"}}}}"#);
    let fixture = d.scratch.root.join("bad-receipt.json");
    std::fs::write(&fixture, &raw).unwrap();
    orca_rule(&orca, &worker_argv(&id, "Bad", &main, 1), &fixture, 0, "");
    let (code, out, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 20, "{out}{err}");
    assert!(err.contains("receipt not understood"), "{err}");
    assert!(err.contains(r#""dispatchId":"task_1""#), "{err}");
    assert!(
        !err.contains(&token) && !out.contains(&token),
        "token printed: {err}"
    );
    assert!(err.contains("<redacted>"), "{err}");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
}

/// The words of one POSIX shell line of bare words and single-quoted strings, as
/// `line::quote` writes them.
fn shell_words(line: &str) -> Vec<String> {
    let (mut words, mut word, mut in_word) = (Vec::new(), String::new(), false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' if !in_word => {}
            ' ' => {
                words.push(std::mem::take(&mut word));
                in_word = false;
            }
            '\'' => {
                in_word = true;
                word.extend(chars.by_ref().take_while(|&x| x != '\''));
            }
            '\\' => {
                in_word = true;
                word.extend(chars.next());
            }
            x => {
                in_word = true;
                word.push(x);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    words
}

/// R5.3: a worker started but its record failed (worktree unresolved): exit 21, receipt and
/// the retry commands printed. Both record the one-start choice alike (it_0c94d99892), also a
/// choice without a model.
#[test]
fn started_not_recorded_exit() {
    let (d, fakes, orca, main) = start_world("start-not-recorded");
    // The start runs the one-start choice: its model and effort, not the item's.
    let (model, effort) = (Some("sonnet-5.5"), Some("low"));
    retry_lines_record(&d, &fakes, &orca, &main, "claude", model, effort);
    // Orca lists no models for opencode: the choice needs none.
    let (d, fakes, orca, main) = start_world_with("start-not-recorded-no-model", |d, _| {
        serve_catalog(&d.fixtures, &["claude", "opencode"], &[]);
        // The fake then answers per agent, and has no list for opencode.
        std::fs::remove_file(d.fixtures.join("agentSession.modelCatalog.json")).unwrap();
    });
    retry_lines_record(&d, &fakes, &orca, &main, "opencode", None, None);
}

/// Two lost starts with a one-start choice: one recorded by the first printed line, one by the
/// second.
fn retry_lines_record(
    d: &Daemon,
    fakes: &Path,
    orca: &Path,
    main: &Path,
    agent: &str,
    model: Option<&str>,
    effort: Option<&str>,
) {
    let env = fm_env(d, Some(orca));
    let quote = "- claude's words for this start";
    let quoted = format!("--quote={quote}");
    let mut choice = vec!["--use-agent", agent];
    choice.extend(model.iter().flat_map(|m| ["--use-model", m]));
    choice.extend(effort.iter().flat_map(|e| ["--use-effort", e]));
    choice.push(&quoted);
    // Starts a new item whose worker Orca does not show; its id and the two lines' words.
    let lose = |title: &str, n: &str| {
        let id = planned(d, fakes, title);
        let ghost = handle(n);
        let fixture = d.scratch.root.join("ghost.json");
        let receipt = format!(
            r#"{{"ok":true,"result":{{"dispatchId":"ctx_0000000000{n}","taskId":"task_0000000000{n}","state":"ready","terminal":"{ghost}"}}}}"#
        );
        std::fs::write(&fixture, receipt).unwrap();
        let argv = worker_argv_with(&id, title, main, 1, model, effort)
            .replace("--agent claude", &format!("--agent {agent}"));
        orca_rule(orca, &argv, &fixture, 0, "");
        let args = [&["item", "start", id.as_str()], &choice[..]].concat();
        let (code, out, err) = run(d, fakes, &env, &args);
        assert_eq!(code, 21, "{out}{err}");
        assert!(err.contains("worker started, not recorded"), "{err}");
        assert_eq!(status(d, fakes, &id), ("planned".into(), 0));
        let words = |prefix: &str| {
            let line = err.lines().find_map(|l| l.strip_prefix(prefix));
            shell_words(line.unwrap_or_else(|| panic!("no {prefix}: {err}")))
        };
        let record = words("record it with: ");
        let worktree = words("or, while Orca does not show its worktree: ");
        let (ctx, task) = (format!("ctx_0000000000{n}"), format!("task_0000000000{n}"));
        let head = [
            "pernix",
            "item",
            "start",
            &id,
            "--dispatch",
            &ctx,
            "--task",
            &task,
            "--handle",
            &ghost,
        ];
        assert_eq!(record, [&head[..], &choice[..]].concat());
        let tail = ["--worktree", "<path>", "--agent", agent, "--model"];
        let stored = [model.unwrap_or("default")];
        assert_eq!(
            worktree,
            [&head[..], &choice[..], &tail[..], &stored[..]].concat()
        );
        (id, record, worktree)
    };
    let (first, record, _) = lose("Lost", "99");
    let (second, _, worktree) = lose("Lost too", "98");
    // Each line run as printed: its arguments follow `pernix`.
    let retry = |id: &str, words: &[String]| {
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let (code, _, err) = run(d, fakes, &env, &args);
        assert_eq!(code, 0, "{err}");
        let v = show(d, fakes, id);
        assert_eq!(v["status"], "in-progress", "{v}");
        let lines = v["history"].as_array().unwrap().iter();
        let once: Vec<Value> = lines
            .map(|e| e["op"]["role-agent"].clone())
            .filter(|r| r["once"] == true)
            .collect();
        assert_eq!(once.len(), 1, "{v}");
        assert_eq!(once[0]["quote"], quote);
        assert_eq!(v["assignments"].as_array().unwrap().len(), 1, "{v}");
        let a = &v["assignments"][0];
        let actor = &a["actor"]["agent"];
        assert_eq!(actor["agent"], agent, "{v}");
        assert_eq!(actor["model"], model.unwrap_or("default"), "{v}");
        (once, a["worktree"].clone())
    };
    // Orca still shows neither worker: only the path is the user's.
    let path = |w: &String| w.replace("<path>", "/wt/ghost");
    let by_path = retry(&second, &worktree.iter().map(path).collect::<Vec<_>>());
    // Orca now shows the first worker's terminal.
    let list = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
    let mut row = t["terminals"][0].clone();
    row["handle"] = handle("99").into();
    row["worktreeId"] = "r1::/wt/ghost".into();
    row["tabId"] = "tab-99".into();
    row["leafId"] = "leaf-99".into();
    row["ptyId"] = "wt-99@@0".into();
    t["terminals"].as_array_mut().unwrap().push(row);
    std::fs::write(&list, t.to_string()).unwrap();
    // Past the 2 s `read_now` rate limit of the failed record (injected monotonic clock).
    d.clock.advance(3_000);
    assert_eq!(retry(&first, &record), by_path);
    assert_eq!(orca_starts(orca).len(), 2);
}

/// R5.4: two concurrent starts: one `worker-start`; the other refused at check, exit 10.
#[test]
fn concurrent_starts_one_worker_start() {
    let (d, fakes, orca, main) = start_world("start-race");
    let id = planned(&d, &fakes, "Race");
    let argv = worker_argv(&id, "Race", &main, 1);
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let env = fm_env(&d, Some(&orca));
    // The winner waits in `worker-start`, so the first to end is the refused one.
    let (a, b) = race(
        &orca,
        || run(&d, &fakes, &env, &["item", "start", &id]),
        || run(&d, &fakes, &env, &["item", "start", &id]),
    );
    let mut codes = [a.0, b.0];
    codes.sort_unstable();
    assert_eq!(codes, [0, 10], "no refusal: {a:?} {b:?}");
    let loser = if a.0 == 10 { &a } else { &b };
    assert!(
        loser
            .2
            .contains(&format!("Start already in progress for {id}")),
        "{loser:?}"
    );
    assert_eq!(orca_starts(&orca).len(), 1);
    assert_eq!(status(&d, &fakes, &id), ("in-progress".into(), 1));
    // Once assigned, the refusal says so.
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 10);
    assert!(!err.contains("already in progress"), "{err}");
}

/// C10: a check refused for an open assignment (no lease) says the item is already assigned.
#[test]
fn assigned_refusal_says_assigned() {
    let (d, fakes, orca, main) = start_world("start-assigned");
    let id = planned(&d, &fakes, "Assigned");
    ready(&orca, &id, "Assigned", &main);
    let env = fm_env(&d, Some(&orca));
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "{err}");
    // Planned with the assignment still open, a state no command reaches (a move back ends
    // it): edited on disk while the daemon is down. The check then refuses `AssignmentOpen`.
    let mut d = d;
    d.stop();
    let md = main.join(format!(".pernix/alice/items/{id}/item.md"));
    let raw = std::fs::read_to_string(&md).expect("item.md");
    assert!(raw.contains("\nstatus: in-progress\n"), "{raw}");
    let raw = raw.replace("\nstatus: in-progress\n", "\nstatus: planned\n");
    std::fs::write(&md, raw).expect("item.md");
    d.scratch
        .ok(&main.join(".pernix"), &["commit", "-qam", "replan"]);
    d.start();
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 1));
    let (code, out, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 10, "{err}");
    assert!(out.is_empty(), "{out}");
    assert_eq!(err, format!("rule: {id} is already assigned\n"));
    assert_eq!(orca_starts(&orca).len(), 1);
}

/// The next step of a refusal that linking a session fixes, and only of those: no open
/// assignment (a push, a branch, a restart), and a start past In Progress.
#[test]
fn unlinked_refusals_name_item_dispatched() {
    let (d, fakes, orca, _) = start_world("start-unlinked");
    let env = fm_env(&d, Some(&orca));
    let w = handle(WORKER);
    let sha = "1".repeat(40);
    let check = |args: &[&str], code: i32, next: Option<&str>| {
        let (got, out, err) = run(&d, &fakes, &env, args);
        assert_eq!(got, code, "{args:?}: {out}{err}");
        let want = next.map(|id| {
            format!("next step: link the resumed or new session with pernix item dispatched {id}")
        });
        let line = err.lines().find(|l| l.contains("item dispatched"));
        assert_eq!(line, want.as_deref(), "{args:?}: {err}");
    };
    let restart = |id| ["item", "start", id, "--restart", "--cause", "gone"];

    let task = |t| planned_as(&d, &fakes, "task", t, "claude", "opus-5.5", "high");
    let id = &*task("Unlinked");
    check(&["item", "pushed", id, &sha], 10, None); // Planned: start it instead
    check(&["item", "resume", id], 10, None);
    check(&record_only(id, CTX, &w), 0, None);
    check(&["item", "branch", id, "feat/x"], 0, None);
    check(&["item", "pushed", id, &sha], 0, None);
    check(&["item", "start", id], 10, None); // assigned
    check(&["item", "end", id, "--reason", "dropped"], 0, None);
    check(&["item", "pushed", id, &sha], 10, Some(id));
    check(&["item", "branch", id, "feat/y"], 10, Some(id));
    check(&restart(id), 10, Some(id));
    check(&["item", "start", id], 10, Some(id));
    check(&["item", "end", id, "--reason", "dropped"], 10, None); // nothing to end
    check(&["item", "pause", id], 10, None); // nothing to pause
    check(&["item", "resume", id], 10, Some(id));
    // The wire body is as before.
    let args = [&["--json"][..], &restart(id)].concat();
    let (code, out, err) = run(&d, &fakes, &env, &args);
    assert_eq!((code, &*err), (10, ""), "{out}");
    let v: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["message"], "Start needs an open assignment");

    // Code Review: every start form.
    spec_doc(&d, &fakes, id, "test-cases", TEST_CASES);
    check(&["item", "move", id, "--to", "code-review"], 0, None);
    check(&["item", "pushed", id, &sha], 10, Some(id));
    check(&restart(id), 10, Some(id));
    check(&["item", "start", id], 10, Some(id));
    check(&record_only(id, "ctx_000000000002", &w), 10, Some(id));

    // The human holds it: there is no session to link.
    let held = &*task("Held");
    expect(&d, &fakes, &[], &["item", "start", held, "--human"], 0);
    check(&["item", "pushed", held, &sha], 10, None);
    check(&restart(held), 10, None);
    check(&["item", "resume", held], 10, None);
    assert!(orca_starts(&orca).is_empty());
}

/// R5.7: a failed start reports to the daemon, which frees the lease at once.
#[test]
fn failure_report_releases_lease() {
    let (d, fakes, orca, main) = start_world("start-abort");
    let id = planned(&d, &fakes, "Abort");
    let argv = worker_argv(&id, "Abort", &main, 1);
    orca_rule(&orca, &argv, &receipt_fixture("bad-shape.json"), 0, "");
    let env = fm_env(&d, Some(&orca));
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 20, "{err}");
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "lease still held: {err}");
    assert_eq!(orca_starts(&orca).len(), 2);
    let _ = FM;
}

/// R4.6 (D3, R-3c): `starting` and `outcome_unknown` receipts are recorded as started with the
/// warning lines; `worker-start` runs once each, never retried.
#[test]
fn unconfirmed_states_recorded_with_warning() {
    let (d, fakes, orca, main) = start_world("start-unconfirmed");
    let env = fm_env(&d, Some(&orca));
    let unknown = "worker start outcome unknown: the worker may not exist; \
                   check orca orchestration worker-list before starting again";
    for (title, fixture, state) in [
        ("Starting", "starting.json", "starting"),
        ("Unknown", "turn-unobserved.json", "outcome_unknown"),
    ] {
        let id = planned(&d, &fakes, title);
        let log = orca.parent().unwrap().join("fake-orca.log");
        let _ = std::fs::remove_file(&log);
        let argv = worker_argv(&id, title, &main, 1);
        orca_rule(&orca, &argv, &receipt_fixture(fixture), 0, "");
        let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
        assert_eq!(code, 0, "{fixture}: {err}");
        assert!(
            err.contains(&format!(
                "worker started, first turn not seen yet (state {state})"
            )),
            "{fixture}: {err}"
        );
        assert_eq!(err.contains(unknown), state == "outcome_unknown", "{err}");
        assert_eq!(status(&d, &fakes, &id), ("in-progress".into(), 1));
        assert_eq!(orca_starts(&orca).len(), 1, "{fixture}");
    }
}

/// R4.4 (D2, probe d): a caller in a child worktree of the item's repo; `--repo` is the
/// registered root, never the worktree path.
/// Orca rows: `main` the repo's main worktree on `main`, the foreman in `<main>-child`.
fn child_prep(d: &Daemon, main: &Path) {
    use serde_json::json;
    let child = format!("{}-child", main.display());
    let p = d.fixtures.join("worktree.ps.json");
    let mut ps: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    let row = |path: &str, is_main: bool| {
        json!({"worktreeId": format!("r1::{path}"), "repoId": "r1", "path": path,
                   "branch": "refs/heads/main", "isMainWorktree": is_main, "agents": []})
    };
    ps["worktrees"] = json!([row(main.to_str().unwrap(), true), row(&child, false)]);
    std::fs::write(&p, ps.to_string()).unwrap();
    let p = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    for r in t["terminals"].as_array_mut().unwrap() {
        if r["handle"] == handle(FM).as_str() {
            r["worktreeId"] = json!(format!("r1::{child}"));
        }
    }
    std::fs::write(&p, t.to_string()).unwrap();
}

#[test]
fn repo_is_registered_root_from_worktree() {
    let (d, fakes, orca, main) = start_world_with("start-repo-root", child_prep);
    let child = format!("{}-child", main.display());
    let id = planned(&d, &fakes, "Root");
    let argv = worker_argv(&id, "Root", &main, 1).replace(
        "--worktree new-top-level",
        "--worktree new-child --base-branch main",
    );
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let mut env = fm_env(&d, Some(&orca));
    for (k, v) in &mut env {
        if *k == "ORCA_WORKTREE_ID" {
            *v = format!("r1::{child}");
        }
    }
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "{err}");
    let starts = orca_starts(&orca);
    assert_eq!(starts.len(), 1, "{starts:?}");
    let got = &starts[0].0;
    assert!(
        got.contains(&format!("--repo path:{} ", main.display())),
        "{got}"
    );
    assert!(!got.contains(&child), "worktree path sent: {got}");
}

/// R2-3 (assignee-start R4.4): the start fetches origin and bases the child worktree on
/// `origin/main`, not the repo checkout's stale local `main`.
#[test]
fn new_child_base_is_fetched_remote_head() {
    let (d, fakes, orca, main) = start_world_with("start-remote-base", child_prep);
    // Someone else pushes to origin/main; the checkout's local main is now behind.
    let bare = d.scratch.root.join("remote.git");
    let other = d.scratch.root.join("other");
    let (src, dst) = (bare.to_str().unwrap(), other.to_str().unwrap());
    d.scratch.ok(&d.scratch.root, &["clone", "-q", src, dst]);
    let who = ["-c", "user.name=o", "-c", "user.email=o@example.invalid"];
    let commit = ["commit", "-q", "--allow-empty", "-m", "ahead"];
    d.scratch.ok(&other, &[&who[..], &commit[..]].concat());
    d.scratch.ok(&other, &["push", "-q", "origin", "main"]);
    let head = d.scratch.ok(&other, &["rev-parse", "HEAD"]);
    // An unpushed local commit on main: left out of the base, with a warning (review F5).
    // Its own message: same parent, author and second would give the remote commit's SHA.
    let local = ["commit", "-q", "--allow-empty", "-m", "local only"];
    d.scratch.ok(&main, &[&who[..], &local[..]].concat());
    let child = format!("{}-child", main.display());
    let id = planned(&d, &fakes, "Fresh");
    let argv = worker_argv(&id, "Fresh", &main, 1).replace(
        "--worktree new-top-level",
        "--worktree new-child --base-branch origin/main",
    );
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let mut env = fm_env(&d, Some(&orca));
    for (k, v) in &mut env {
        if *k == "ORCA_WORKTREE_ID" {
            *v = format!("r1::{child}");
        }
    }
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .find(|p| {
            p.join(format!("git{}", std::env::consts::EXE_SUFFIX))
                .is_file()
        })
        .expect("git on the test PATH");
    let path = std::env::join_paths([fakes.clone(), git]).unwrap();
    env.push(("PATH", path.to_str().unwrap().to_owned()));
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "{err}");
    let starts = orca_starts(&orca);
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert!(
        starts[0].0.contains("--base-branch origin/main "),
        "{}",
        starts[0].0
    );
    let fetched = d.scratch.ok(&main, &["rev-parse", "origin/main"]);
    assert_eq!(fetched, head);
    assert!(
        err.contains("local main has 1 commit(s) not on origin/main: the worktree starts at origin/main without them"),
        "{err}"
    );
}

fn orca_log(orca: &Path) -> String {
    std::fs::read_to_string(orca.parent().unwrap().join("fake-orca.log")).unwrap_or_default()
}

fn restart_with(d: &mut Daemon, fakes: &Path, models: &[(&str, &[&str])]) {
    d.stop();
    serve_catalog(&d.fixtures, &["claude"], models);
    d.start();
    let v = agents_until(d, fakes, "orca");
    assert_eq!(v["agents"][0]["models"][0]["id"], models[0].0, "{v}");
}

#[test]
fn fallback_start_agent_only() {
    let (d, fakes, orca, main) = start_world_with("start-fallback", |d, _| refuse_catalog(d));
    let v = agents_until(&d, &fakes, "agents-only");
    assert_eq!(v["agents"][0]["models"], serde_json::json!([]), "{v}");
    let id = planned(&d, &fakes, "Fallback");
    let argv = worker_argv_with(&id, "Fallback", &main, 1, None, None);
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let (code, _, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        err.contains("effort high not passed: claude offers no model/effort choice"),
        "{err}"
    );
    // it_2bee73ab1e point 3: the model is not passed, and the start says so.
    assert!(
        err.contains("model opus-5.5 not passed: claude offers no model choice\n"),
        "{err}"
    );
    let starts = orca_starts(&orca);
    assert_eq!(starts.len(), 1, "{starts:?}");
    let spec = starts[0]
        .0
        .split(' ')
        .skip_while(|a| *a != "--spec-file")
        .nth(1)
        .unwrap();
    assert_eq!(starts[0].0.replace(spec, "@SPEC"), argv);
    let item = show(&d, &fakes, &id);
    assert_eq!(
        item["assignments"][0]["actor"]["agent"]["model"],
        "opus-5.5"
    );
}

#[test]
fn unlisted_model_prints_fix() {
    let (mut d, fakes, orca, _) = start_world("start-unlisted-model");
    let id = planned(&d, &fakes, "Unlisted");
    let lmh: &[&str] = &["low", "medium", "high"];
    restart_with(&mut d, &fakes, &[("sonnet-5.5", lmh), ("haiku-5-5", &[])]);
    let (code, out, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 10, "{out}{err}");
    assert!(err.starts_with("rule: "), "{err}");
    assert!(
        err.contains("\nmodels Orca lists for claude: sonnet-5.5 haiku-5-5\n"),
        "{err}"
    );
    assert!(
        err.ends_with(&format!("fix: pernix item edit {id} --model sonnet-5.5\n")),
        "{err}"
    );
    assert!(orca_log(&orca).is_empty(), "nothing ran");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
}

/// it_2bee73ab1e point 7: a refused item entry without a model prints the models Orca lists and
/// the fix line, as `item start` does, for `item role-agent` and `item edit`. The `item
/// role-agent` fix repeats every flag of the refused call, the listed value in place of the
/// changed one, so the printed line runs as it is. The `item edit` fix names only the model to add
/// or change, so no other flag of the call is lost. For an effort it prints the efforts and no fix.
#[test]
fn item_entry_model_refusal_prints_fix() {
    let (mut d, fakes, orca, _) = start_world("item-entry-model-fix");
    let id = planned(&d, &fakes, "Entry");
    let edit = planned(&d, &fakes, "Entry edit");
    let lmh: &[&str] = &["low", "medium", "high"];
    restart_with(
        &mut d,
        &fakes,
        &[("sonnet-5.5", lmh), ("haiku-5-5", &["low"])],
    );
    let env = fm_env(&d, Some(&orca));
    let (code, out, err) = run(
        &d,
        &fakes,
        &env,
        &[
            "item",
            "role-agent",
            &id,
            "coordinator",
            "--agent",
            "claude",
            "--quote",
            "use-claude",
        ],
    );
    assert_eq!(code, 10, "{out}{err}");
    assert!(
        err.contains("\nmodels Orca lists for claude: sonnet-5.5 haiku-5-5\n"),
        "{err}"
    );
    assert!(
        err.ends_with(&format!(
            "fix: pernix item role-agent {id} coordinator --agent claude --model sonnet-5.5 --quote use-claude\n"
        )),
        "{err}"
    );
    // An unlisted effort: the printed line keeps the model and the quote, and runs.
    let (code, out, err) = run(
        &d,
        &fakes,
        &env,
        &[
            "item",
            "role-agent",
            &id,
            "coordinator",
            "--agent",
            "claude",
            "--model",
            "sonnet-5.5",
            "--effort",
            "max",
            "--quote",
            "use-claude",
        ],
    );
    assert_eq!(code, 10, "{out}{err}");
    let fix = err.lines().last().unwrap().strip_prefix("fix: ").unwrap();
    assert_eq!(
        fix,
        format!(
            "pernix item role-agent {id} coordinator --agent claude --model sonnet-5.5 --effort low --quote use-claude"
        )
    );
    let argv: Vec<&str> = fix.split(' ').skip(1).collect();
    let (code, out, err) = run(&d, &fakes, &env, &argv);
    assert_eq!(code, 0, "{out}{err}");
    // An item edit with --agent and no model, then with an unlisted model: the fix names only
    // the model, so the refused call's --effort is kept when it is run again.
    for (args, fix) in [
        (&["--agent", "claude", "--effort", "low"][..], "add"),
        (&["--agent", "claude", "--model", "nope"], "change to"),
    ] {
        let argv = [&["item", "edit", &edit][..], args].concat();
        let (code, out, err) = run(&d, &fakes, &[], &argv);
        assert_eq!(code, 10, "{out}{err}");
        assert!(
            err.ends_with(&format!(
                "\nmodels Orca lists for claude: sonnet-5.5 haiku-5-5\nfix: {fix} --model sonnet-5.5\n"
            )),
            "{err}"
        );
    }
    // A stored effort the new model does not list, and no --effort in the call: refused, and no
    // fix line is printed for the effort.
    let argv = [
        "item",
        "edit",
        &edit,
        "--agent",
        "claude",
        "--model",
        "sonnet-5.5",
        "--effort",
        "high",
    ];
    let (code, out, err) = run(&d, &fakes, &[], &argv);
    assert_eq!(code, 0, "{out}{err}");
    let argv = [
        "item",
        "edit",
        &edit,
        "--agent",
        "claude",
        "--model",
        "haiku-5-5",
    ];
    let (code, out, err) = run(&d, &fakes, &[], &argv);
    assert_eq!(code, 10, "{out}{err}");
    assert!(
        err.ends_with("\nefforts Orca lists for haiku-5-5: low\n"),
        "{err}"
    );
    // Named with its own effort, the same change is one check, and it is written (it_20abe2c9ab).
    let argv = [
        "item",
        "edit",
        &edit,
        "--agent",
        "claude",
        "--model",
        "haiku-5-5",
        "--effort",
        "low",
    ];
    let (code, out, err) = run(&d, &fakes, &[], &argv);
    assert_eq!(code, 0, "{out}{err}");
    assert!(orca_log(&orca).is_empty(), "nothing ran");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
}

/// A one-start choice that fails ModelMissing: the fix names the flag to change in the refused
/// call, so its other flags stay, and the call with that change starts.
#[test]
fn unlisted_one_start_model_prints_fix() {
    let (mut d, fakes, orca, main) = start_world("start-unlisted-one-start");
    let id = planned(&d, &fakes, "Unlisted once");
    let lmh: &[&str] = &["low", "medium", "high"];
    restart_with(&mut d, &fakes, &[("sonnet-5.5", lmh), ("haiku-5-5", &[])]);
    let env = fm_env(&d, Some(&orca));
    let start = |choice: &[&str]| {
        let head = [
            "item",
            "start",
            &id,
            "--quote",
            "q",
            "--use-agent",
            "claude",
        ];
        run(&d, &fakes, &env, &[&head[..], choice].concat())
    };
    let models = "models Orca lists for claude: sonnet-5.5 haiku-5-5";
    for (choice, listed, fix) in [
        (
            &["--use-effort", "low"][..],
            models,
            "add --use-model sonnet-5.5",
        ),
        (
            &["--use-model", "opus-5.5"],
            models,
            "change to --use-model sonnet-5.5",
        ),
        (
            &["--use-model", "sonnet-5.5", "--use-effort", "xhigh"],
            "efforts Orca lists for sonnet-5.5: low medium high",
            "change to --use-effort low",
        ),
        (
            &["--use-model", "haiku-5-5", "--use-effort", "low"],
            "efforts Orca lists for haiku-5-5: none",
            "drop --use-effort",
        ),
    ] {
        let (code, out, err) = start(choice);
        assert_eq!(code, 10, "{out}{err}");
        assert!(err.ends_with(&format!("\n{listed}\nfix: {fix}\n")), "{err}");
    }
    assert!(orca_log(&orca).is_empty(), "nothing ran");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    let (model, effort) = (Some("sonnet-5.5"), Some("low"));
    let argv = worker_argv_with(&id, "Unlisted once", &main, 1, model, effort);
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let (code, _, err) = start(&["--use-effort", "low", "--use-model", "sonnet-5.5"]);
    assert_eq!(code, 0, "{err}");
}

/// The `--worktree` record form refuses an `--agent` or `--model` that is not the one-start
/// choice: the record and its history line would name two workers.
#[test]
fn record_contradicting_one_start_choice_is_usage_error() {
    let (d, fakes, orca, _) = start_world("start-record-contradiction");
    let id = planned(&d, &fakes, "Contradiction");
    let w = handle(WORKER);
    let env = fm_env(&d, Some(&orca));
    // `--agent claude --model opus-5.5`.
    let record = record_only(&id, CTX, &w);
    for (choice, want) in [
        (
            &["--use-agent", "claude", "--use-model", "sonnet-5.5"][..],
            "--model opus-5.5 contradicts the --use-agent choice: expected --model sonnet-5.5",
        ),
        (
            &["--use-agent", "claude"],
            "--model opus-5.5 contradicts the --use-agent choice: expected --model default",
        ),
        (
            &["--use-agent", "codex", "--use-model", "opus-5.5"],
            "--agent claude contradicts the --use-agent choice: expected --agent codex",
        ),
    ] {
        let (code, _, err) = run(&d, &fakes, &env, &[&record[..], choice].concat());
        assert_eq!(code, 2, "{err}");
        assert!(err.contains(want), "{err}");
    }
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    let same = [
        "--use-agent",
        "claude",
        "--use-model",
        "opus-5.5",
        "--quote",
        "q",
    ];
    let (code, _, err) = run(&d, &fakes, &env, &[&record[..], &same].concat());
    assert_eq!(code, 0, "{err}");
}

#[test]
fn unlisted_effort_prints_fix() {
    let (mut d, fakes, orca, _) = start_world("start-unlisted-effort");
    let a = planned(&d, &fakes, "Effort A");
    let b = planned_with(&d, &fakes, "Effort B", "sonnet-5.5", "high");
    restart_with(
        &mut d,
        &fakes,
        &[("opus-5.5", &["low", "xhigh"]), ("sonnet-5.5", &[])],
    );
    let env = fm_env(&d, Some(&orca));
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &a]);
    assert_eq!(code, 10, "{err}");
    assert!(
        err.contains("\nefforts Orca lists for opus-5.5: low xhigh\n"),
        "{err}"
    );
    assert!(
        err.ends_with(&format!("fix: pernix item edit {a} --effort low\n")),
        "{err}"
    );
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &b]);
    assert_eq!(code, 10, "{err}");
    assert!(
        err.contains("\nefforts Orca lists for sonnet-5.5: none\n"),
        "{err}"
    );
    assert!(
        err.ends_with(&format!("fix: pernix item edit {b} --effort none\n")),
        "{err}"
    );
    assert!(orca_log(&orca).is_empty(), "nothing ran");
}

#[test]
fn stale_effort_passed_or_omitted() {
    use pernix_orca::Method;
    use pernix_orca::fake::Script;
    let (d, fakes, orca, main) = start_world_with("start-effort-fallback", |d, _| {
        let lmh: &[&str] = &["low", "medium", "high"];
        serve_catalog(&d.fixtures, &["claude", "codex"], &[("opus-5.5", lmh)]);
        for _ in 0..16 {
            let own = "agentSession.modelCatalog.json".into();
            d.fake.script(Method::ModelCatalog, Script::Fixture(own));
            d.fake.script(
                Method::ModelCatalog,
                Script::Error {
                    code: "fake_capability_denied".into(),
                    message: "savedOnly is not supported by this host".into(),
                },
            );
        }
    });
    let v = agents_until(&d, &fakes, "agents-only");
    assert_eq!(v["source"], "agents-only", "{v}");
    let env = fm_env(&d, Some(&orca));
    let listed = planned(&d, &fakes, "Listed");
    let argv = worker_argv(&listed, "Listed", &main, 1);
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &listed]);
    assert_eq!(code, 0, "{err}");
    assert!(!err.contains("not passed"), "{err}");

    let other = planned_with(&d, &fakes, "Other", "opus-5.5", "xhigh");
    let argv = worker_argv_with(&other, "Other", &main, 1, Some("opus-5.5"), None);
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &other]);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.contains("effort xhigh not passed: not in the last Orca list for opus-5.5\n"),
        "{err}"
    );
    let starts = orca_starts(&orca);
    assert_eq!(starts.len(), 2, "{starts:?}");
    for ((a, _, _), want) in starts
        .iter()
        .zip([worker_argv(&listed, "Listed", &main, 1), argv])
    {
        let spec = a
            .split(' ')
            .skip_while(|x| *x != "--spec-file")
            .nth(1)
            .unwrap();
        assert_eq!(a.replace(spec, "@SPEC"), want);
    }
}

/// it_20abe2c9ab: one `item edit` with a new model and effort is checked as one change. The
/// stored effort, high, is not listed for sonnet-5.5, so it must not refuse the call.
#[test]
fn item_edit_new_model_and_effort_in_one_call() {
    let (mut d, fakes, orca, _) = start_world("edit-model-effort");
    let env = fm_env(&d, Some(&orca));
    // The foreman creates the item: a human create would make its agent a human-set value.
    let desc = d.scratch.root.join("desc.md");
    std::fs::write(&desc, "Do the work.\n").expect("description");
    let (code, out, err) = run(
        &d,
        &fakes,
        &env,
        &[
            "--json",
            "item",
            "create",
            "--type",
            "spike",
            "--title",
            "Edit both",
            "--project",
            "proj",
            "--repo",
            "r1",
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
            "--effort",
            "high",
            "--category",
            "feature",
            "--size",
            "small",
            "--description-file",
            desc.to_str().expect("utf-8"),
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let a = serde_json::from_str::<serde_json::Value>(&out).expect("json")["item"]
        .as_str()
        .expect("item id")
        .to_owned();
    restart_with(
        &mut d,
        &fakes,
        &[("opus-5.5", &["high"]), ("sonnet-5.5", &["low", "medium"])],
    );
    let (code, out, err) = run(
        &d,
        &fakes,
        &env,
        &[
            "item",
            "edit",
            &a,
            "--agent",
            "claude",
            "--model",
            "sonnet-5.5",
            "--effort",
            "low",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (_, out, _) = run(&d, &fakes, &env, &["item", "show", &a, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).expect("item json");
    assert_eq!(v["model"], "sonnet-5.5", "{out}");
    assert_eq!(v["effort"], "low", "{out}");

    // An effort the new model does not list is still refused, with the efforts it lists.
    let (code, _, err) = run(
        &d,
        &fakes,
        &env,
        &[
            "item", "edit", &a, "--agent", "claude", "--model", "opus-5.5", "--effort", "low",
        ],
    );
    assert_eq!(code, 10, "{err}");
    assert!(
        err.contains("efforts Orca lists for opus-5.5: high\n"),
        "{err}"
    );
}

/// it_59e90fcbf6: an item without its own agent starts on the built-in default. Orca does not
/// list the alias `opus`; model and effort go to the call as given.
#[test]
fn builtin_default_passes_model_and_effort() {
    let (d, fakes, orca, main) = start_world("start-builtin");
    let env = fm_env(&d, Some(&orca));
    let desc = d.scratch.root.join("desc.md");
    std::fs::write(&desc, "Do the work.\n").unwrap();
    let args = "--json item create --type spike --title Default --project proj --repo r1 \
                --status planned --description-file";
    let args: Vec<&str> = args
        .split_whitespace()
        .chain([desc.to_str().unwrap()])
        .collect();
    let (code, out, err) = run(&d, &fakes, &[], &args);
    assert_eq!(code, 0, "{out}{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    let id = v["item"].as_str().expect("item id").to_owned();
    let argv = worker_argv_with(&id, "Default", &main, 1, Some("opus"), Some("medium"));
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "{err}");
    assert!(!err.contains("not passed"), "{err}");
    assert_eq!(orca_starts(&orca).len(), 1);
}

const LIMIT_RULE: &str =
    "Use --force only on clear human instruction, an urgent request or a blocker.";

/// Record-only receipt start of `id` on the worker terminal (no `orca`).
fn record_only<'a>(id: &'a str, dispatch: &'a str, w: &'a str) -> Vec<&'a str> {
    vec![
        "item",
        "start",
        id,
        "--dispatch",
        dispatch,
        "--task",
        TASK,
        "--worktree",
        WORKTREE,
        "--handle",
        w,
        "--agent",
        "claude",
        "--model",
        "opus-5.5",
    ]
}

/// Limit 1 filled by a record-only start of a first item (no `orca` run).
fn full_world(tag: &str) -> (Daemon, PathBuf, PathBuf, PathBuf) {
    let (d, fakes, orca, main) = start_world(tag);
    let first = planned(&d, &fakes, "Full");
    expect(&d, &fakes, &[], &["limit", "set", "1"], 0);
    let w = handle(WORKER);
    let env = fm_env(&d, Some(&orca));
    let (code, _, err) = run(&d, &fakes, &env, &record_only(&first, CTX, &w));
    assert_eq!(code, 0, "{err}");
    assert_eq!(expect(&d, &fakes, &[], &["limit"], 0), "in-progress: 1/1\n");
    (d, fakes, orca, main)
}

/// R13.4, D17: at the limit the start flow and the record-only form exit 22 with the limit
/// line; nothing spawned, no prompt file, no lease kept, the item unchanged.
#[test]
fn limit_reached_warns_exit_22() {
    let (d, fakes, orca, main) = full_world("start-limit");
    let id = planned(&d, &fakes, "Over");
    ready(&orca, &id, "Over", &main);
    let env = fm_env(&d, Some(&orca));
    let (code, out, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 22, "{out}{err}");
    assert!(out.is_empty(), "{out}");
    assert_eq!(
        err,
        format!("In-progress item limit reached (1/1): {id} not started. {LIMIT_RULE}\n")
    );
    assert!(orca_log(&orca).is_empty(), "nothing ran");
    assert!(prompt_files(&d).is_empty());
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    assert_eq!(expect(&d, &fakes, &[], &["limit"], 0), "in-progress: 1/1\n");

    let (code, out, _) = run(&d, &fakes, &env, &["--json", "item", "start", &id]);
    assert_eq!(code, 22, "{out}");
    assert!(out.contains("capacity-full"), "{out}");

    let w = handle(WORKER);
    let (code, _, err) = run(&d, &fakes, &env, &record_only(&id, "ctx_000000000002", &w));
    assert_eq!(code, 22, "{err}");
    assert!(
        err.contains("In-progress item limit reached (1/1)"),
        "{err}"
    );
    assert!(orca_log(&orca).is_empty(), "nothing ran");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
}

/// R13.5: `--force` starts above the limit; history records `override` of `capacity` with the
/// caller as event actor and the default or given reason.
#[test]
fn force_starts_and_records_override() {
    let (d, fakes, orca, main) = full_world("start-force");
    let env = fm_env(&d, Some(&orca));
    let fm = handle(FM);
    for (title, extra, reason) in [
        ("Forced", &[][..], "in-progress limit overridden (--force)"),
        ("Urgent", &["--reason", "urgent fix"][..], "urgent fix"),
    ] {
        let id = planned(&d, &fakes, title);
        ready(&orca, &id, title, &main);
        let mut args = vec!["item", "start", &id, "--force"];
        args.extend_from_slice(extra);
        let (code, _, err) = run(&d, &fakes, &env, &args);
        assert_eq!(code, 0, "{err}");
        assert_eq!(status(&d, &fakes, &id), ("in-progress".into(), 1));
        let v = show(&d, &fakes, &id);
        let ev = v["history"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["op"]["override"]["of"] == "capacity")
            .unwrap_or_else(|| panic!("no override event: {v}"));
        assert_eq!(ev["op"]["override"]["reason"], reason, "{ev}");
        assert!(ev["actor"].to_string().contains(&fm), "{ev}");
    }
    assert_eq!(orca_starts(&orca).len(), 2);
    assert_eq!(expect(&d, &fakes, &[], &["limit"], 0), "in-progress: 3/1\n");
    // `--force` and `--capacity-override` are one concept: given together, a usage error.
    let (code, _, _) = run(
        &d,
        &fakes,
        &env,
        &[
            "item",
            "start",
            "it_0123456789",
            "--force",
            "--capacity-override",
            "r",
        ],
    );
    assert_eq!(code, 2);
}

/// R13.6: the `--force` help text.
#[test]
fn force_help_text() {
    let (d, fakes, _, _) = start_world("start-force-help");
    let out = expect(&d, &fakes, &[], &["item", "start", "--help"], 0);
    assert!(
        out.contains(
            "Start even when the in-progress item limit is reached. Use only on clear human \
             instruction, an urgent request or a blocker. Recorded in the item history with you \
             as the actor."
        ),
        "{out}"
    );
}

/// R13.9: two starts of different items at one below the limit: exactly one `worker-start`,
/// the other exits 22 at the check.
#[test]
fn concurrent_starts_respect_limit() {
    let (d, fakes, orca, main) = start_world("start-limit-race");
    expect(&d, &fakes, &[], &["limit", "set", "1"], 0);
    let (a, b) = (planned(&d, &fakes, "One"), planned(&d, &fakes, "Two"));
    let fixture = receipt_fixture("ready.json");
    let cfg = format!(
        "{}\t{f}\t0\n{}\t{f}\t0\n",
        worker_argv(&a, "One", &main, 1),
        worker_argv(&b, "Two", &main, 1),
        f = fixture.display()
    );
    std::fs::write(orca.parent().unwrap().join("fake-orca.cfg"), cfg).unwrap();
    let env = fm_env(&d, Some(&orca));
    // The winner waits in `worker-start`, so the first to end is the refused one.
    let (x, y) = race(
        &orca,
        || run(&d, &fakes, &env, &["item", "start", &a]),
        || run(&d, &fakes, &env, &["item", "start", &b]),
    );
    let mut codes = [x.0, y.0];
    codes.sort_unstable();
    assert_eq!(codes, [0, 22], "no refusal: {x:?} {y:?}");
    let loser = if x.0 == 22 { &x } else { &y };
    assert!(
        loser.2.contains("In-progress item limit reached (1/1)"),
        "{loser:?}"
    );
    assert_eq!(orca_starts(&orca).len(), 1);
}

/// D17, R5.6: the check passed and `worker-start` ran, then the limit was lowered: the record
/// phase is refused `CapacityFull`, exit 21, and the retry line carries `--force`. The refused
/// record keeps no lease (the count is the other item only) and the item is unchanged. The line,
/// with the one-start choice, then records the start.
#[test]
fn record_phase_capacity_full_exits_21_with_force_hint() {
    let (d, fakes, orca, main) = start_world("start-record-full");
    let first = planned(&d, &fakes, "Full");
    expect(&d, &fakes, &[], &["limit", "set", "2"], 0);
    let env = fm_env(&d, Some(&orca));
    let (code, _, err) = run(&d, &fakes, &env, &record_only(&first, CTX, &handle(WORKER)));
    assert_eq!(code, 0, "{err}");
    let id = planned(&d, &fakes, "Late");
    let cfg = format!(
        "{}\t{}\t0\n",
        worker_argv_with(&id, "Late", &main, 1, Some("sonnet-5.5"), None),
        receipt_fixture("ready.json").display()
    );
    std::fs::write(orca.parent().unwrap().join("fake-orca.cfg"), cfg).unwrap();
    // The check passed once `worker-start` runs: its lease counts, then the limit drops.
    let ((code, out, err), ()) = while_orca_call_held(
        &orca,
        || {
            let choice = [
                "--use-agent",
                "claude",
                "--use-model",
                "sonnet-5.5",
                "--quote=q",
            ];
            run(
                &d,
                &fakes,
                &env,
                &[&["item", "start", &id], &choice[..]].concat(),
            )
        },
        || {
            let limit = expect(&d, &fakes, &[], &["limit"], 0);
            assert_eq!(limit, "in-progress: 2/2\n");
            expect(&d, &fakes, &[], &["limit", "set", "1"], 0);
        },
    );
    assert_eq!(code, 21, "{out}{err}");
    assert_eq!(orca_starts(&orca).len(), 1);
    let rec: Value =
        serde_json::from_slice(&std::fs::read(receipt_fixture("ready.json")).unwrap()).unwrap();
    let r = &rec["result"];
    let retry = format!(
        "pernix item start {id} --dispatch {} --task {} --handle {} --use-agent claude --use-model sonnet-5.5 --quote=q --force",
        r["dispatchId"].as_str().unwrap(),
        r["taskId"].as_str().unwrap(),
        r["terminal"].as_str().unwrap()
    );
    assert!(err.contains("worker started, not recorded"), "{err}");
    assert!(err.contains(&format!("record it with: {retry}\n")), "{err}");
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    assert_eq!(expect(&d, &fakes, &[], &["limit"], 0), "in-progress: 1/1\n");
    let args: Vec<&str> = retry.split(' ').skip(1).collect();
    let (code, _, err) = run(&d, &fakes, &env, &args);
    assert_eq!(code, 0, "{err}");
    let v = show(&d, &fakes, &id);
    let model = &v["assignments"][0]["actor"]["agent"]["model"];
    assert_eq!(model, "sonnet-5.5", "{v}");
}

/// it_2bee73ab1e point 1: a lost `--force` start at the limit prints a retry line that keeps
/// `--force --reason`, and that line runs as printed.
#[test]
fn printed_retry_keeps_force_and_reason() {
    let (d, fakes, orca, main) = full_world("start-retry-force");
    let id = planned(&d, &fakes, "Forced");
    let ghost = handle("97");
    let fixture = d.scratch.root.join("ghost-force.json");
    let receipt = format!(
        r#"{{"ok":true,"result":{{"dispatchId":"ctx_000000000097","taskId":"task_000000000097","state":"ready","terminal":"{ghost}"}}}}"#
    );
    std::fs::write(&fixture, receipt).unwrap();
    orca_rule(
        &orca,
        &worker_argv_with(&id, "Forced", &main, 1, Some("opus-5.5"), Some("high")),
        &fixture,
        0,
        "",
    );
    let env = fm_env(&d, Some(&orca));
    let args = ["item", "start", &id, "--force", "--reason", "urgent"];
    let (code, _, err) = run(&d, &fakes, &env, &args);
    assert_eq!(code, 21, "{err}");
    let retry = err
        .lines()
        .find_map(|l| l.strip_prefix("record it with: "))
        .unwrap_or_else(|| panic!("no retry line: {err}"));
    assert!(retry.ends_with(" --force --reason=urgent"), "{retry}");
    // Orca now shows the worker's terminal: the printed line records it.
    let list = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
    let mut row = t["terminals"][0].clone();
    row["handle"] = ghost.into();
    row["worktreeId"] = "r1::/wt/ghost".into();
    row["tabId"] = "tab-97".into();
    row["leafId"] = "leaf-97".into();
    row["ptyId"] = "wt-97@@0".into();
    t["terminals"].as_array_mut().unwrap().push(row);
    std::fs::write(&list, t.to_string()).unwrap();
    d.clock.advance(3_000);
    let words = shell_words(retry);
    let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, _, err) = run(&d, &fakes, &env, &args);
    assert_eq!(code, 0, "{err}");
    assert_eq!(status(&d, &fakes, &id), ("in-progress".into(), 1));
}

/// it_2bee73ab1e point 2: a restart cause with `$` and backticks is shell-quoted in the printed
/// retry line, as one word.
#[test]
fn printed_restart_cause_is_shell_quoted() {
    let (d, fakes, orca, main) = start_world("start-restart-cause");
    let id = planned(&d, &fakes, "Restarted");
    let first = worker_argv_with(&id, "Restarted", &main, 1, Some("opus-5.5"), Some("high"));
    orca_rule(&orca, &first, &receipt_fixture("ready.json"), 0, "");
    let env = fm_env(&d, Some(&orca));
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "{err}");
    let ghost = handle("96");
    let fixture = d.scratch.root.join("ghost-restart.json");
    let receipt = format!(
        r#"{{"ok":true,"result":{{"dispatchId":"ctx_000000000096","taskId":"task_000000000096","state":"ready","terminal":"{ghost}"}}}}"#
    );
    std::fs::write(&fixture, receipt).unwrap();
    // The second assignment's worker: its record fails, Orca does not list its terminal.
    orca_rule(
        &orca,
        &worker_argv_with(&id, "Restarted", &main, 2, Some("opus-5.5"), Some("high")),
        &fixture,
        0,
        "",
    );
    let cause = "$HOME `id`";
    let args = ["item", "start", &id, "--restart", "--cause", cause];
    let (code, _, err) = run(&d, &fakes, &env, &args);
    assert_eq!(code, 21, "{err}");
    let retry = err
        .lines()
        .find_map(|l| l.strip_prefix("record it with: "))
        .unwrap_or_else(|| panic!("no retry line: {err}"));
    let words = shell_words(retry);
    assert!(
        words.contains(&format!("--cause={cause}")),
        "cause not one shell word: {retry}"
    );
}

/// R7.3: the start prompt ends with the repo's standards, folded per R6.5.
#[test]
fn start_prompt_folds_standards() {
    let (d, fakes, orca, main) = start_world("start-standards");
    let dir = main.join(".claude").join("orca-spec");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("standards.md"), "- keep commits small\n").unwrap();
    let id = planned(&d, &fakes, "Standards");
    ready(&orca, &id, "Standards", &main);
    let (code, _, err) = run(
        &d,
        &fakes,
        &fm_env(&d, Some(&orca)),
        &["item", "start", &id],
    );
    assert_eq!(code, 0, "{err}");
    let prompt = std::fs::read_to_string(orca.parent().unwrap().join("fake-orca.spec")).unwrap();
    assert!(
        prompt.ends_with("\nSTANDARDS (human feedback \u{2014} binding):\n- keep commits small\n"),
        "{prompt}"
    );
}

/// A Task's Coordinator starts with its role in two steps (spike it_577f0dd62a section 3), and
/// each failure removes only what the start made, never with `--force`.
#[test]
fn coordinator_starts_with_its_role() {
    let lmh: &[&str] = &["low", "medium", "high"];
    let (mut d, fakes, orca, main) = start_world_with("start-role", |d, _| {
        serve_catalog(
            &d.fixtures,
            &["claude", "codex", "opencode"],
            &[("opus-5.5", lmh)],
        );
    });
    let dir = orca.parent().unwrap().to_path_buf();
    common::fakes(&fakes, &["claude"]);
    let plugin = d.scratch.root.join("plugin");
    std::fs::create_dir_all(plugin.join("agents")).unwrap();
    let plugins = serde_json::json!([
        { "id": "pernix@pernix-labs", "enabled": true, "installPath": plugin }
    ]);
    std::fs::write(
        fakes.join("claude.script"),
        format!("plugin list --json\t0\t{plugins}\n"),
    )
    .unwrap();
    let env = fm_env(&d, Some(&orca));
    let (h, wt) = (handle(WORKER), "r1::/wt/one");
    let put = |name: &str, json: &str| std::fs::write(dir.join(name), json).unwrap();
    put(
        "wt.json",
        &format!(r#"{{"ok":true,"result":{{"worktree":{{"id":"{wt}"}}}}}}"#),
    );
    put(
        "term.json",
        &format!(r#"{{"ok":true,"result":{{"terminal":{{"handle":"{h}"}}}}}}"#),
    );
    put(
        "idle-blocked.json",
        r#"{"ok":true,"result":{"wait":{"handle":"term_1","condition":"tui-idle","satisfied":false,"status":"running","exitCode":null,"blockedReason":"agent-trust-workspace"}}}"#,
    );
    put(
        "idle-timeout.json",
        r#"{"ok":false,"error":{"code":"timeout","message":"timed out"}}"#,
    );
    put(
        "screen.json",
        r#"{"ok":true,"result":{"screen":"Is this a project you trust?"}}"#,
    );
    put(
        "task.json",
        r#"{"ok":true,"result":{"taskId":"task_000000000001"}}"#,
    );
    put("ok.json", r#"{"ok":true,"result":{}}"#);
    let rules_cmd = |id: &str, wait: &str, start: &Path, cmd: &str| {
        let lines = [
            (
                format!(
                    "worktree create --repo path:{} --name {id}-1 --no-parent --json",
                    main.display()
                ),
                "wt.json".into(),
                0,
            ),
            (
                format!("terminal create --worktree id:{wt} --command {cmd} --keep-open --json"),
                "term.json".into(),
                0,
            ),
            (
                format!("terminal wait --terminal {h} --for tui-idle --timeout-ms 60000 --json"),
                wait.into(),
                1,
            ),
            (
                format!("terminal read --terminal {h} --screen --json"),
                "screen.json".into(),
                0,
            ),
            (
                format!("terminal close --terminal {h} --json"),
                "ok.json".into(),
                0,
            ),
            (
                format!("worktree rm --worktree id:{wt} --json"),
                "ok.json".into(),
                0,
            ),
            (
                "orchestration task-create --spec-file @SPEC --json".into(),
                "task.json".into(),
                0,
            ),
            (
                format!(
                    "orchestration worker-start --task task_000000000001 --terminal {h} --from {} --timeout-ms 120000 --json",
                    handle(FM)
                ),
                start.display().to_string(),
                0,
            ),
        ];
        let cfg = lines
            .iter()
            .map(|(a, f, c)| format!("{a}\t{f}\t{c}"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        std::fs::write(dir.join("fake-orca.cfg"), cfg).unwrap();
        let _ = std::fs::remove_file(dir.join("fake-orca.log"));
    };
    let rules = |id: &str, wait: &str, start: &Path| {
        let cmd = "claude --agent pernix:pernix-coordinator --model opus-5.5 --effort high \
                   --permission-mode auto";
        rules_cmd(id, wait, start, cmd);
    };
    let task = |t| planned_as(&d, &fakes, "task", t, "claude", "opus-5.5", "high");
    let start = |id: &str| run(&d, &fakes, &env, &["--json", "item", "start", id]);

    // Row 1: the role is missing, Orca never runs.
    let id = task("No role");
    rules(&id, "idle-blocked.json", &receipt_fixture("ready.json"));
    let (code, _, err) = start(&id);
    assert_eq!(code, 20, "{err}");
    assert!(
        err.contains("role pernix-coordinator is not installed for claude"),
        "{err}"
    );
    assert_eq!(orca_log(&orca), "");
    std::fs::write(plugin.join("agents/pernix-coordinator.md"), "").unwrap();

    // Row 4: not idle in time: the screen in the error, terminal closed, worktree removed.
    rules(&id, "idle-timeout.json", &receipt_fixture("ready.json"));
    let (code, _, err) = start(&id);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("Is this a project you trust?"), "{err}");
    assert!(err.contains(&format!("worktree {wt} removed")), "{err}");
    let log = orca_log(&orca);
    assert!(
        log.contains("terminal close") && !log.contains("task-create"),
        "{log}"
    );
    assert!(!log.contains("--force"), "{log}");

    // Row 6 without an answer: nothing removed.
    rules(&id, "idle-blocked.json", &receipt_fixture("bad-shape.json"));
    let (code, _, err) = start(&id);
    assert_eq!(code, 20, "{err}");
    assert!(err.contains("nothing removed"), "{err}");
    let log = orca_log(&orca);
    assert!(
        !log.contains("terminal close") && !log.contains("worktree rm"),
        "{log}"
    );
    assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    // The same when worker-start dies by a signal before it answers.
    if cfg!(unix) {
        rules(&id, "idle-blocked.json", &receipt_fixture("ready.json"));
        let cfg = dir.join("fake-orca.cfg");
        let rules = std::fs::read_to_string(&cfg).unwrap();
        let start_key = format!(
            "orchestration worker-start --task task_000000000001 --terminal {h} --from {} --timeout-ms 120000 --json",
            handle(FM)
        );
        std::fs::write(&cfg, format!("signal {start_key}\n{rules}")).unwrap();
        let (code, _, err) = start(&id);
        assert_ne!(code, 0, "{err}");
        for part in [
            format!("nothing removed: worktree {wt} terminal {h} task task_000000000001"),
            "orca orchestration worker-list".into(),
        ] {
            assert!(err.contains(&part), "{err}");
        }
        let log = orca_log(&orca);
        assert!(
            !log.contains("terminal close") && !log.contains("worktree rm"),
            "{log}"
        );
        assert_eq!(status(&d, &fakes, &id), ("planned".into(), 0));
    }

    // API-3: Orca's failed start names no terminal, so the start-blocked line names the start's own.
    put(
        "blocked.json",
        r#"{"ok":false,"result":{"state":"failed","failedStage":"worker-start","lastError":"agent waits","blockedReason":"agent-trust-workspace"}}"#,
    );
    rules(&id, "idle-blocked.json", &dir.join("blocked.json"));
    let (code, _, err) = start(&id);
    assert_eq!(code, 20, "{err}");
    let (_, out, _) = run(&d, &fakes, &env, &["--json", "item", "show", &id]);
    let v: Value = serde_json::from_str(&out).expect("json");
    let lines: Vec<&Value> = v["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["op"]["start-blocked"])
        .filter(|op| op.is_object())
        .collect();
    assert_eq!(lines.len(), 1, "{v}");
    assert_eq!(lines[0]["terminal"], h);
    assert_eq!(lines[0]["reason"], "agent-trust-workspace");

    // An agent without a role launch keeps the single call (foreman ruling).
    let codex = planned_as(&d, &fakes, "task", "Codex", "codex", "opus-5.5", "high");
    rules(&codex, "idle-blocked.json", &receipt_fixture("ready.json"));
    let (_, _, err) = start(&codex);
    assert!(err.contains("codex starts without its role"), "{err}");
    assert!(orca_log(&orca).starts_with("orchestration worker-start --spec-file"));

    // A prompt blocks the agent: the start goes on and is recorded with role and worktree.
    rules(&id, "idle-blocked.json", &receipt_fixture("ready.json"));
    let (code, out, err) = start(&id);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.contains(&format!(
            "agent waits on a prompt in terminal {h} (agent-trust-workspace): a person answers it there"
        )),
        "{err}"
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["receipt"]["role"], "coordinator");
    assert_eq!(v["receipt"]["createdWorktree"], wt);
    let dispatch = v["receipt"]["dispatch"].as_str().unwrap();
    let record = d.data.join("created-worktrees").join(dispatch);
    assert_eq!(std::fs::read_to_string(record).unwrap(), wt);
    let steps: Vec<String> = orca_log(&orca)
        .lines()
        .map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        steps,
        [
            "worktree create",
            "terminal create",
            "terminal wait",
            "orchestration task-create",
            "orchestration worker-start"
        ]
    );
    assert_eq!(status(&d, &fakes, &id), ("in-progress".into(), 1));
    assert!(prompt_files(&d).is_empty());

    // No Orca model list: the role launch still passes the item's model and effort (rules).
    let bare = task("Bare");
    // OpenCode takes no effort (K1): the item carries its model alone.
    let lost = {
        let desc = d.scratch.root.join("desc.md");
        std::fs::write(&desc, "Do the work.\n").unwrap();
        let out = expect(
            &d,
            &fakes,
            &[],
            &[
                "--json",
                "item",
                "create",
                "--type",
                "task",
                "--title",
                "Lost",
                "--project",
                "proj",
                "--repo",
                "r1",
                "--status",
                "planned",
                "--agent",
                "opencode",
                "--model",
                "openai/gpt-6-luna",
                "--description-file",
                desc.to_str().unwrap(),
                "--qa",
                "yes",
            ],
            0,
        );
        let v: Value = serde_json::from_str(&out).unwrap();
        v["item"].as_str().unwrap().to_owned()
    };
    d.stop();
    refuse_catalog(&d);
    d.start();
    agents_until(&d, &fakes, "agents-only");
    rules(&bare, "idle-blocked.json", &receipt_fixture("ready.json"));
    let (code, _, err) = run(&d, &fakes, &env, &["--json", "item", "start", &bare]);
    assert_eq!(code, 0, "{err}");
    assert!(!err.contains("not passed"), "{err}");

    // it_ffafdcd595: opencode drops the Enter that comes right after its first idle state, and
    // Orca still says `ready` in a concise receipt with no turn information. For opencode the
    // start reads the row: still its boot `done` with an empty prompt after an idle wait (the boot
    // comes after the send: a new terminal), so it is recorded as `not_sent`, never typed again.
    common::fakes(&fakes, &["claude", "opencode"]);
    let rows = serde_json::json!([
        { "id": "pernix-coordinator", "mode": "primary", "system": common::role_text("coordinator") },
    ]);
    std::fs::write(
        fakes.join("opencode.script"),
        format!(
            "debug agents --standalone\t0\t{rows}\nmodels --standalone\t0\topenai/gpt-6-luna\n"
        ),
    )
    .unwrap();
    put(
        "concise.json",
        &serde_json::json!({"ok": true, "result": {"dispatchId": "ctx_000000000001",
            "taskId": "task_000000000001", "runId": "run_000000000001", "state": "ready",
            "mode": "terminal", "terminal": h, "workspace": wt,
            "next": "orca orchestration check"}})
        .to_string(),
    );
    rules_cmd(
        &lost,
        "idle-blocked.json",
        &dir.join("concise.json"),
        r#"OPENCODE_CONFIG_CONTENT='{"agents":{"pernix-coordinator":{"model":"openai/gpt-6-luna"}},"default_agent":"pernix-coordinator"}' opencode --standalone"#,
    );
    put(
        "ps-boot.json",
        &serde_json::json!({"ok": true, "result": {"worktrees": [{"agents": [
            {"address": h, "state": "done", "stateStartedAt": 1100, "prompt": "",
             "lastAssistantMessage": null}
        ]}]}})
        .to_string(),
    );
    let cfg = dir.join("fake-orca.cfg");
    // Windows has no shell quoting for the role launch, so the start refuses the opencode model
    // there before any call (checked below).
    let single = worker_argv(&lost, "Lost", &main, 1)
        .replace("--agent claude", "--agent opencode")
        .replace("--model opus-5.5", "--model openai/gpt-6-luna");
    let more = format!(
        "terminal wait --terminal {h} --for tui-idle --timeout-ms 60000 --json\tok.json\t0\n\
         worktree ps --json\tps-boot.json\t0\n\
         {single}\t{}\t0\n",
        dir.join("concise.json").display()
    );
    std::fs::write(&cfg, std::fs::read_to_string(&cfg).unwrap() + &more).unwrap();
    // The send time, so the 10 s of the lost rule are past without a wait.
    let mut env_lost = env.clone();
    env_lost.push(("PERNIX_TEST_SENT_AT", "1000".into()));
    let args = [
        "--json",
        "item",
        "start",
        &lost,
        "--capacity-override",
        "test",
    ];
    let (code, out, err) = run(&d, &fakes, &env_lost, &args);
    if cfg!(windows) {
        assert_ne!(code, 0, "{out}{err}");
        assert!(
            err.contains("opencode with model openai/gpt-6-luna cannot start here"),
            "{err}"
        );
        let log = orca_log(&orca);
        assert!(!log.contains("worker-start"), "{log}");
        return;
    }
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        err.contains("task not sent: the agent sits idle and no turn began"),
        "{err}"
    );
    assert!(err.contains("Do not start it again"), "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["receipt"]["state"], "not_sent");
    let log = orca_log(&orca);
    assert_eq!(
        log.matches("orchestration worker-start").count(),
        1,
        "{log}"
    );
    assert!(!log.contains("terminal send"), "{log}");
}

/// R1.1, R1.6 (K5): a foreman whose handle changed starts an item from its current terminal.
/// `--from` is the new handle, and the child worktree comes from its new row.
#[cfg(unix)]
#[test]
fn changed_foreman_starts_from_its_current_terminal() {
    use common::start_world_procs;
    use common::support::{Chain, Hop, chain};
    use pernix_api::peer::ExecEnv;
    use serde_json::json;

    const NEW: &str = "07";
    let hop = |image: &'static str, env: Option<ExecEnv>| Hop {
        image,
        env,
        path: None,
        start: 1,
    };
    let foreman = |n: &str| {
        vec![
            hop("pernix", Some(ExecEnv::default())),
            hop(
                "claude",
                Some(ExecEnv {
                    handle: Some(handle(n).into()),
                    pane: None,
                    launch: false,
                }),
            ),
        ]
    };
    let c = chain(vec![hop("pernix", Some(ExecEnv::default()))]);
    let (d, fakes, orca, main) = start_world_procs(
        "start-changed-fm",
        std::sync::Arc::<Chain>::clone(&c),
        child_prep,
    );
    let child = format!("{}-child", main.display());
    let id = planned(&d, &fakes, "Changed");
    let mut env = fm_env(&d, Some(&orca));
    for (k, v) in &mut env {
        if *k == "ORCA_WORKTREE_ID" {
            *v = format!("r1::{child}");
        }
    }

    // The foreman's terminal is still `handle(FM)`: one command reads its row.
    c.set(foreman(FM));
    d.clock.advance(2_000);
    let (code, _, err) = run(&d, &fakes, &env, &["item", "list"]);
    assert_eq!(code, 0, "{err}");

    // Orca gives the foreman's terminal and the run's coordinator a new handle.
    for (file, key) in [
        ("terminal.list.json", "terminals"),
        ("orchestration.runList.json", "runs"),
    ] {
        let p = d.fixtures.join(file);
        let mut v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        for r in v[key].as_array_mut().unwrap() {
            for field in ["handle", "coordinator_handle"] {
                if r[field] == handle(FM).as_str() {
                    r[field] = json!(handle(NEW));
                }
            }
        }
        std::fs::write(&p, v.to_string()).unwrap();
    }
    d.clock.advance(3_000);
    // The miss forces a fresh read, so the new row is current for the start.
    let (code, _, _) = run(&d, &fakes, &claim_env("99"), &["item", "list"]);
    assert_eq!(code, 13);

    let argv = worker_argv(&id, "Changed", &main, 1)
        .replace(
            "--worktree new-top-level",
            "--worktree new-child --base-branch main",
        )
        .replace(
            &format!("--from {}", handle(FM)),
            &format!("--from {}", handle(NEW)),
        );
    orca_rule(&orca, &argv, &receipt_fixture("ready.json"), 0, "");
    let (code, _, err) = run(&d, &fakes, &env, &["item", "start", &id]);
    assert_eq!(code, 0, "{err}");
    let starts = orca_starts(&orca);
    assert_eq!(starts.len(), 1, "{starts:?}");
    let got = &starts[0].0;
    assert!(got.contains(&format!("--from {}", handle(NEW))), "{got}");
    assert!(
        got.contains("--worktree new-child --base-branch main"),
        "{got}"
    );
}

/// The foreman assigns a Planned item to the human only with the human's quote (R12.2): without
/// it the start is refused, another agent gets refused, and the history keeps the quote.
#[test]
fn foreman_assigns_human_with_quote() {
    let (d, fakes, orca, _) = start_world("start-fm-human");
    let id = planned(&d, &fakes, "For the human");
    let fm = fm_env(&d, Some(&orca));
    let (code, _, err) = run(&d, &fakes, &fm, &["item", "start", &id, "--human"]);
    assert_eq!(code, 10, "{err}");
    assert!(err.contains("--quote"), "{err}");

    let args = ["item", "start", &id, "--human", "--quote", "Take it."];
    let (code, _, err) = run(&d, &fakes, &as_env(&d, &orca), &args);
    assert_eq!(code, 10, "{err}");
    assert!(err.starts_with("rule: "), "{err}");

    let (code, _, err) = run(&d, &fakes, &fm, &args);
    assert_eq!(code, 0, "{err}");
    let v = show(&d, &fakes, &id);
    assert_eq!(v["status"], "in-progress", "{v}");
    assert_eq!(v["assignee"], "human", "{v}");
    assert!(v["history"].to_string().contains("Take it."), "{v}");
}
