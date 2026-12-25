//! `pernix expert` through the binary (experts D7, D7a, D9, D14, Appendix B): the foreman's
//! writes read back across a restart, the refusals, the list text with a can't-run line, the
//! instructions hidden from other agents, and the expert-run guard.

mod common;

use std::path::{Path, PathBuf};

use common::support::Daemon;
use common::support::serve_catalog;
use common::support::world::{REPO, fixture};
use common::{
    WORKER, WORKTREE, agents_until, claim_env, env_ref, expect, fm_env, pernix, start_world_with,
    until,
};
use serde_json::{Value, json};

const KEY: &str = "project-1";

/// `REPO` in Orca project `KEY`.
fn in_project(d: &Daemon) {
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
}

/// Waits until the daemon serves `KEY` (Orca projects read).
fn served(d: &Daemon, fakes: &Path) {
    expect(d, fakes, &[], &["orca", "read-now"], 0);
    until("project served", || {
        pernix(d, fakes, &["project", "show", "--project", KEY], &[])
            .status
            .code()
            == Some(0)
    });
}

/// A started daemon serving `KEY`, with Orca's agent matrix read.
fn world(tag: &str) -> (Daemon, PathBuf) {
    let (d, fakes, _orca, _main) = start_world_with(tag, |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    (d, fakes)
}

/// The foreman's claim env.
fn foreman_env(d: &Daemon) -> Vec<(&'static str, String)> {
    fm_env(d, None)
}

/// A plain agent's claim env: a worker terminal in its Orca worktree.
fn worker() -> Vec<(&'static str, String)> {
    let mut e = claim_env(WORKER);
    e[2].1 = format!("r1::{WORKTREE}");
    e
}

/// `args` with `--project KEY` last.
fn ex<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut v = args.to_vec();
    v.extend(["--project", KEY]);
    v
}

/// The run must fail with `code`; returns its stderr.
fn refused(d: &Daemon, fakes: &Path, env: &[(&str, &str)], args: &[&str], code: i32) -> String {
    let o = pernix(d, fakes, args, env);
    assert_eq!(
        o.status.code(),
        Some(code),
        "pernix {args:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stderr).expect("utf-8 stderr")
}

/// Sets the agents Orca reports as installed, and waits until `pernix agents` shows them.
/// The daemon restarts on the new list: a read on a running daemon keeps the boot list.
fn install(d: &mut Daemon, fakes: &Path, agents: &[&str]) {
    serve_catalog(
        &d.fixtures,
        agents,
        &[
            ("opus-5.5", &["low", "medium", "high"][..]),
            ("sonnet-5.5", &["low", "medium", "high"][..]),
        ],
    );
    d.stop();
    d.start();
    served(d, fakes);
    until("installed agents read", || {
        let v: Value =
            serde_json::from_str(&expect(d, fakes, &[], &["--json", "agents"], 0)).expect("json");
        v["source"] == "orca" && v["agents"].as_array().map_or(0, Vec::len) == agents.len()
    });
}

/// Foreman adds, shows, edits and removes an expert; the record reads back after a restart.
#[test]
fn foreman_round_trip_survives_a_restart() {
    let (mut d, fakes) = world("expert-round-trip");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let added = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "PostgreSQL DBA",
            "--about",
            "Schema design",
            "--persona",
            "You are a DBA.",
            "--agent",
            "claude",
            "--model",
            "sonnet-5.5",
            "--effort",
            "low",
            "--reason",
            "for the spec",
        ]),
        0,
    );
    assert_eq!(added, "Saved.\n");
    // The default unit: no agent flag, so claude, opus, medium (D12).
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Mongo DBA",
            "--about",
            "Documents",
            "--persona",
            "You know Mongo.",
        ]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "edit",
            "PostgreSQL DBA",
            "--about",
            "Schema and plans",
            "--effort",
            "high",
            "--reason",
            "more depth",
        ]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "rm", "Mongo DBA", "--reason", "not needed"]),
        0,
    );

    let before = expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    );
    let v: Value = serde_json::from_str(&before).expect("json");
    assert_eq!(v["name"], "PostgreSQL DBA");
    assert_eq!(v["description"], "Schema and plans");
    assert_eq!(v["instructions"], "You are a DBA.");
    assert_eq!(v["instructionsHidden"], false);
    assert_eq!(v["agent"], "claude");
    assert_eq!(v["model"], "sonnet-5.5", "edit keeps the model");
    assert_eq!(v["effort"], "high");
    assert_eq!(v["reason"], "more depth");
    assert!(v["by"].is_object(), "{v}");

    let text = expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "show", "postgresql dba"]),
        0,
    );
    assert!(text.contains("Instructions:\n  You are a DBA.\n"), "{text}");

    let list = expect(&d, &fakes, &env, &ex(&["--json", "expert", "list"]), 0);
    let rows: Value = serde_json::from_str(&list).expect("json");
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");

    d.stop();
    d.start();
    served(&d, &fakes);
    let after = expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    );
    assert_eq!(
        serde_json::from_str::<Value>(&after).expect("json"),
        v,
        "the record is the same after a restart"
    );
}

/// Name clash, unsupported agent, unknown model and a non-foreman writer are refused.
#[test]
fn refusals_name_the_reason() {
    let (d, fakes) = world("expert-refusals");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "PostgreSQL DBA",
            "--about",
            "a",
            "--persona",
            "b",
        ]),
        0,
    );

    let clash = refused(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "postgresql dba",
            "--about",
            "a",
            "--persona",
            "b",
        ]),
        15,
    );
    assert!(
        clash.ends_with("Another expert already has this name.\n"),
        "{clash}"
    );

    let codex = refused(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Codex helper",
            "--about",
            "a",
            "--persona",
            "b",
            "--agent",
            "codex",
        ]),
        2,
    );
    assert_eq!(codex, "Experts can't run on codex yet. Use claude.\n");

    let model = refused(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Model helper",
            "--about",
            "a",
            "--persona",
            "b",
            "--model",
            "nope",
        ]),
        2,
    );
    assert_eq!(
        model,
        "claude has no model nope on this computer. Tell the human.\n"
    );

    let w = worker();
    let w = env_ref(&w);
    let other = refused(
        &d,
        &fakes,
        &w,
        &ex(&[
            "expert",
            "add",
            "Mongo DBA",
            "--about",
            "a",
            "--persona",
            "b",
        ]),
        10,
    );
    assert!(
        other.ends_with("Only the human or the foreman can change experts. Ask the foreman.\n"),
        "{other}"
    );
}

/// `list` names an expert whose agent is not installed, and says so on its line.
#[test]
fn list_marks_an_expert_that_cannot_run() {
    let (mut d, fakes) = world("expert-list");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "PostgreSQL DBA",
            "--about",
            "Schema design",
            "--persona",
            "b",
        ]),
        0,
    );
    install(&mut d, &fakes, &[]);
    let text = expect(
        &d,
        &fakes,
        &[],
        &ex(&["expert", "list", "--item", "it_0123456789"]),
        0,
    );
    assert_eq!(
        text,
        "Experts for it_0123456789. Ask with: pernix expert ask \"<name>\" --item it_0123456789 \"<question>\"\n\
         Others:\n  PostgreSQL DBA (can't run: claude is not installed): Schema design\n"
    );
}

/// An agent that is not the foreman reads the expert without its instructions (D7a).
#[test]
fn other_agents_do_not_see_instructions() {
    let (d, fakes) = world("expert-hidden");
    let fm = foreman_env(&d);
    expect(
        &d,
        &fakes,
        &env_ref(&fm),
        &ex(&[
            "expert",
            "add",
            "PostgreSQL DBA",
            "--about",
            "Schema design",
            "--persona",
            "You are a DBA.",
        ]),
        0,
    );
    let w = worker();
    let w = env_ref(&w);
    let v: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &w,
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    ))
    .expect("json");
    assert_eq!(v["instructions"], Value::Null);
    assert_eq!(v["instructionsHidden"], true);
    let text = expect(
        &d,
        &fakes,
        &w,
        &ex(&["expert", "show", "PostgreSQL DBA"]),
        0,
    );
    assert!(
        text.contains("Instructions: shown only to the human and the foreman.\n"),
        "{text}"
    );
    assert!(!text.contains("You are a DBA."), "{text}");
}

/// Under `PERNIX_EXPERT_RUN` every write is refused before it is sent; reads and the three
/// read-only POSTs still work.
#[test]
fn expert_run_refuses_writes_and_keeps_reads() {
    let (d, fakes) = world("expert-guard");
    let fm = foreman_env(&d);
    let mut env = env_ref(&fm);
    env.push(("PERNIX_EXPERT_RUN", "cs_0123456789"));
    let text = "An expert can't change the board. Read commands still work.\n";
    assert_eq!(
        refused(
            &d,
            &fakes,
            &env,
            &ex(&[
                "expert",
                "add",
                "PostgreSQL DBA",
                "--about",
                "a",
                "--persona",
                "b"
            ]),
            10,
        ),
        text
    );
    assert_eq!(
        refused(
            &d,
            &fakes,
            &env,
            &[
                "project",
                "ruling",
                "add",
                "--quote",
                "Ship small",
                "--project",
                KEY
            ],
            10,
        ),
        text,
        "a refused project write prints only the refusal"
    );
    expect(&d, &fakes, &env, &ex(&["expert", "list"]), 0);
    expect(&d, &fakes, &env, &["orca", "read-now"], 0);
}

/// Posts one consultation line as the human on the CLI listener (experts D11); the reply.
fn post_line(d: &Daemon, item: &str, key: &str, line: &Value) -> Value {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let path = format!("/api/items/{item}/consultations");
    let r = rt.block_on(
        d.cli()
            .header("idempotency-key", key)
            .post_json(&path, line),
    );
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    r.json()
}

/// One answered session on `item` by expert `pe`: started, sent and ended. Returns its id.
fn seed_session(d: &Daemon, item: &str, pe: &str, answer: &str) -> String {
    let handle = common::support::world::handle(WORKER);
    let started = post_line(
        d,
        item,
        "seed-started-1",
        &json!({
            "line": "started", "id": "cs_3f9a12bc04", "turn": 1, "at": 1_767_225_600_100u64,
            "expert": {"project": pe}, "terminal": handle, "q": "Which index?", "files": [],
        }),
    );
    let cs = started["id"].as_str().expect("session id").to_owned();
    post_line(
        d,
        item,
        "seed-sent-1",
        &json!({"line": "sent", "id": cs, "turn": 1, "sentAt": 1_767_225_600_200u64, "git": null}),
    );
    post_line(
        d,
        item,
        "seed-ended-1",
        &json!({
            "line": "ended", "id": cs, "turn": 1, "at": 1_767_225_600_900u64,
            "outcome": {"answered": {"a": answer, "cut": false}},
            "ms": 700, "changedWhileWorking": null, "wholeWait": true,
        }),
    );
    cs
}

const ANSWER: &str = "Use a partial index on (project, status) WHERE status <> 'done'.";

/// A started world with an expert, one item and one answered session; returns the session id.
fn seeded(tag: &str) -> (Daemon, PathBuf, String, String) {
    let (d, fakes) = world(tag);
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "PostgreSQL DBA",
            "--about",
            "Schema design",
            "--persona",
            "You are a DBA.",
        ]),
        0,
    );
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    ))
    .expect("json");
    let pe = shown["id"].as_str().expect("expert id").to_owned();
    // The expert's project: pernixd records only an expert of the item's project.
    let item = common::planned_in(
        &d,
        &fakes,
        "spike",
        "Index plan",
        "claude",
        "opus-5.5",
        "high",
        KEY,
    );
    let cs = seed_session(&d, &item, &pe, ANSWER);
    (d, fakes, item, cs)
}

/// `log --json` is the API's body: the same messages (experts R14.3, F8).
#[test]
fn log_json_equals_the_api_body() {
    let (d, fakes, item, cs) = seeded("expert-log");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let api = rt.block_on(d.cli().get(&format!("/api/items/{item}/consultations")));
    assert_eq!(api.status, 200);
    let cli = expect(
        &d,
        &fakes,
        &[],
        &["--json", "expert", "log", "--item", &item],
        0,
    );
    assert_eq!(
        cli,
        format!("{}\n", String::from_utf8(api.body.to_vec()).expect("utf-8")),
        "log --json prints the API body"
    );
    let text = expect(&d, &fakes, &[], &["expert", "log", "--item", &item], 0);
    assert!(text.contains(&format!("{cs}  PostgreSQL DBA")), "{text}");
    assert!(
        text.contains(&format!("  #1 Which index?\n     {ANSWER}\n")),
        "{text}"
    );
    let one = expect(
        &d,
        &fakes,
        &[],
        &["--json", "expert", "log", "--item", &item, "--session", &cs],
        0,
    );
    let one: Value = serde_json::from_str(&one).expect("json");
    assert_eq!(one.as_array().map(Vec::len), Some(1), "{one}");
    let unknown = refused(
        &d,
        &fakes,
        &[],
        &[
            "expert",
            "log",
            "--item",
            &item,
            "--session",
            "cs_0123456789",
        ],
        2,
    );
    assert_eq!(
        unknown,
        format!("No chat cs_0123456789 on {item}. Leave out --session to start a new one.\n")
    );
}

/// `verify` names each quote: exact, pieces split on `…`, a changed word, an unknown turn and a
/// wrong expert. It fails unless every quote holds, then passes on the first two.
#[test]
fn verify_names_each_quote() {
    let (d, fakes, item, cs) = seeded("expert-verify");
    let doc = |quotes: &[String]| quotes.join("\n\n");
    let q = |head: &str, text: &str| format!("> **Consulted** {head}\n> {text}");
    let exact = q(
        &format!("PostgreSQL DBA, `{cs}#1`"),
        "Use a partial index on (project, status)",
    );
    let pieces = q(
        &format!("PostgreSQL DBA, `{cs}#1`"),
        "Use a partial … WHERE status <> 'done'.",
    );
    let changed = q(
        &format!("PostgreSQL DBA, `{cs}#1`"),
        "Use a full index on (project, status)",
    );
    let unknown = q(&format!("PostgreSQL DBA, `{cs}#9`"), "Use a partial index");
    let wrong = q(&format!("Mongo DBA, `{cs}#1`"), "Use a partial index");
    let all = doc(&[exact.clone(), pieces.clone(), changed, unknown, wrong]);
    let file = d.scratch.root.join("all.md");
    std::fs::write(&file, all).expect("doc");
    let stdout = expect(
        &d,
        &fakes,
        &[],
        &[
            "expert",
            "verify",
            "--item",
            &item,
            file.to_str().expect("utf-8"),
        ],
        13,
    );
    assert_eq!(
        stdout,
        format!(
            "ok: matches {cs}#1\n\
             ok: matches {cs}#1\n\
             changed: the quote does not match the answer in {cs}#1\n\
             unknown: no answer {cs}#9 on this item\n\
             wrong name: {cs}#1 was answered by PostgreSQL DBA\n"
        )
    );
    let ok = d.scratch.root.join("ok.md");
    std::fs::write(&ok, doc(&[exact, pieces])).expect("doc");
    let stdout = expect(
        &d,
        &fakes,
        &[],
        &[
            "expert",
            "verify",
            "--item",
            &item,
            ok.to_str().expect("utf-8"),
        ],
        0,
    );
    assert_eq!(stdout, format!("ok: matches {cs}#1\nok: matches {cs}#1\n"));
}
