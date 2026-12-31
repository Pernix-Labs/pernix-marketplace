//! `pernix expert` through the binary (experts D7, D7a, D9, D14, Appendix B): the foreman's
//! writes read back across a restart, the refusals, the list text with a can't-run line, the
//! instructions hidden from other agents, and the expert-run guard.

mod common;

use std::path::{Path, PathBuf};

#[cfg(unix)]
use common::pernix_stdin;
use common::support::Daemon;
use common::support::serve_catalog;
use common::support::world::{REPO, fixture};
use common::{
    WORKER, WORKTREE, agents_until, claim_env, env_ref, expect, fm_env, pernix, start_world_with,
    until, web_add_global,
};
#[cfg(unix)]
use pernix_api::assist::Hook;
use pernix_model::ProjectEventId;
#[cfg(unix)]
use pernix_store::assist::{Agent, CLAUDE, CODEX, Spec};
use serde_json::{Value, json};

const KEY: &str = "project-1";

/// `REPO` in Orca project `KEY`.
fn in_project(d: &Daemon) {
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
}

/// Waits until the daemon serves `KEY` (Orca projects read), with the fake Claude signed in.
fn served(d: &Daemon, fakes: &Path) {
    expect(d, fakes, &[], &["orca", "read-now"], 0);
    until("project served", || {
        pernix(d, fakes, &["project", "show", "--project", KEY], &[])
            .status
            .code()
            == Some(0)
    });
    fake_claude(d, true);
}

/// The reply of a finished run that is signed in (expert-settings D3, D7).
#[cfg(unix)]
const GOOD_REPLY: &str = r#"{"type":"result","is_error":false,"structured_output":{"name":"PostgreSQL DBA","description":"Postgres tuning and queries","instructions":"You are a PostgreSQL DBA.","agent":"claude"}}"#;

/// A reply whose instructions have line breaks, as JSON escapes (one output line).
#[cfg(unix)]
const LINES_REPLY: &str = r#"{"type":"result","is_error":false,"structured_output":{"name":"PostgreSQL DBA","description":"Postgres tuning and queries","instructions":"You are a PostgreSQL DBA.\n\nAnswer with SQL.\n  Keep it short.","agent":"claude"}}"#;

/// Claude's fake: `auth status` answers `signed_in`, a run prints `run` and exits 0 when signed in.
#[cfg(unix)]
fn claude_script(signed_in: bool, run: &str) -> String {
    let code = i32::from(!signed_in);
    format!(
        "#!/bin/sh\n\
         if [ \"$1\" = auth ]; then printf '%s\\n' '{{\"loggedIn\": {signed_in}}}'; exit 0; fi\n\
         cat >/dev/null\n\
         printf '%s\\n' '{run}'\n\
         exit {code}\n"
    )
}

/// Codex's fake: `login status` answers `signed_in`, a run prints `run` and exits `code`.
#[cfg(unix)]
fn codex_script(signed_in: bool, run: &str, code: i32) -> String {
    format!(
        "#!/bin/sh\n\
         if [ \"$1\" = login ]; then\n\
         if [ \"{signed_in}\" = true ]; then exit 0; fi\n\
         echo 'Not logged in'; exit 1\n\
         fi\n\
         cat >/dev/null\n\
         printf '%s\\n' '{run}'\n\
         exit {code}\n"
    )
}

/// Pernixd's fake agents as the daemon's test hook (expert-settings D2, assist-agent D8): one
/// script each, the agents `agents` names and no others.
#[cfg(unix)]
fn fake_agents(d: &Daemon, agents: &[(&'static Spec, String)]) {
    use std::os::unix::fs::PermissionsExt;
    let mut hooked = Vec::new();
    for (spec, script) in agents {
        let dir = d.scratch.root.join(spec.name);
        std::fs::create_dir_all(&dir).expect("agent dir");
        let exe = dir.join(spec.name);
        std::fs::write(&exe, script).expect("fake agent");
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).expect("mode");
        hooked.push(Agent {
            spec,
            exe,
            env: Vec::new(),
        });
    }
    let (done, _) = std::sync::mpsc::channel();
    d.running.as_ref().expect("running").assist_hook(Hook {
        agents: hooked,
        limit: None,
        done,
    });
}

/// Claude signed in or out, codex signed out. [`fake_claude_reply`] with the run's reply `run`.
#[cfg(unix)]
fn fake_claude(d: &Daemon, signed_in: bool) {
    let run = if signed_in {
        GOOD_REPLY
    } else {
        r#"{"type":"result","is_error":true}"#
    };
    fake_claude_reply(d, signed_in, run);
}

/// [`fake_claude`] with the run's reply line `run` (a JSON line, exit 0 when signed in).
#[cfg(unix)]
fn fake_claude_reply(d: &Daemon, signed_in: bool, run: &str) {
    fake_agents(
        d,
        &[
            (&CLAUDE, claude_script(signed_in, run)),
            (&CODEX, codex_script(false, "", 1)),
        ],
    );
}

/// Claude signed in with its good reply, and codex with `run` and exit `code`.
#[cfg(unix)]
fn fake_codex(d: &Daemon, signed_in: bool, code: i32, run: &str) {
    fake_agents(
        d,
        &[
            (&CLAUDE, claude_script(true, GOOD_REPLY)),
            (&CODEX, codex_script(signed_in, run, code)),
        ],
    );
}

#[cfg(not(unix))]
fn fake_claude(_: &Daemon, _: bool) {}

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
    assert_eq!(
        added,
        "project-1: added\nThe expert itself is stored only on this computer. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of project-1.\n"
    );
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
        10,
    );
    let id = id_in_key(&d, &fakes, &env, "PostgreSQL DBA");
    let want = format!(
        "Another expert is already named \"PostgreSQL DBA\" in project-1 (id {id}). Nothing was saved.\n"
    );
    assert!(clash.ends_with(&want), "{clash}");

    let other = refused(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Cursor helper",
            "--about",
            "a",
            "--persona",
            "b",
            "--agent",
            "cursor",
        ]),
        2,
    );
    assert_eq!(
        other,
        "Experts can't run on cursor. Use claude, codex, opencode or antigravity.\n"
    );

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
    // `list --item` reads the item's record, so the item must exist (global-experts D8).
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
    install(&mut d, &fakes, &[]);
    let text = expect(&d, &fakes, &[], &["expert", "list", "--item", &item], 0);
    assert_eq!(
        text,
        format!(
            "Experts for {item}. Ask with: pernix expert ask \"<name>\" --item {item} \"<question>\"\n\
             Others:\n  PostgreSQL DBA (can't run: claude is not installed): Schema design\n"
        )
    );
}

/// Foreman assigns, changes and unassigns an expert on an item; `list --item` shows the rows, a
/// suggestion and a removed expert, as text and as JSON (it_6ecb454421 R6.1-R6.5, Appendix B).
#[test]
fn item_experts_assign_change_unassign_and_list() {
    let (d, fakes) = world("item-experts");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    for (name, about) in [("PostgreSQL DBA", "Schema design"), ("Index DBA", "Tuning")] {
        expect(
            &d,
            &fakes,
            &env,
            &ex(&[
                "expert",
                "add",
                name,
                "--about",
                about,
                "--persona",
                "b",
                "--git",
                "on",
            ]),
            0,
        );
    }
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
    let header = format!(
        "Experts for {item}. Ask with: pernix expert ask \"<name>\" --item {item} \"<question>\"\n"
    );
    // The harness clock does not advance: lines of one item at one time fold in key order (D2),
    // so each write gets a key larger than the one before it.
    let assign = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "assign",
            "PostgreSQL DBA",
            "--item",
            &item,
            "--key",
            "t01",
        ]),
        0,
    );
    assert_eq!(
        assign,
        format!("Assigned \"PostgreSQL DBA\" to whole item on {item}\n")
    );
    let list = expect(&d, &fakes, &env, &["expert", "list", "--item", &item], 0);
    assert_eq!(
        list,
        format!(
            "{header}Assigned:\n  PostgreSQL DBA (whole item): Schema design\n\
             Others:\n  Index DBA (suggested: the title mentions Index): Tuning\n"
        )
    );
    assert!(!list.contains("(pe_"), "list --item shows no id: {list}");
    let shown_item = expect(
        &d,
        &fakes,
        &env,
        &["expert", "show", "PostgreSQL DBA", "--item", &item],
        0,
    );
    assert!(
        !shown_item.lines().any(|l| l.starts_with("Id: ")),
        "show --item shows no id: {shown_item}"
    );
    let change = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "change",
            "PostgreSQL DBA",
            "--item",
            &item,
            "--to",
            "Index DBA",
            "--key",
            "t02",
        ]),
        0,
    );
    assert_eq!(
        change,
        format!("Changed \"PostgreSQL DBA\" to \"Index DBA\" for whole item on {item}\n")
    );
    let list = expect(&d, &fakes, &env, &["expert", "list", "--item", &item], 0);
    assert_eq!(
        list,
        format!(
            "{header}Assigned:\n  Index DBA (whole item): Tuning\n\
             Others:\n  PostgreSQL DBA: Schema design\n"
        )
    );
    let un = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "unassign",
            "Index DBA",
            "--item",
            &item,
            "--key",
            "t03",
        ]),
        0,
    );
    assert_eq!(un, format!("Unassigned \"Index DBA\" from {item}\n"));

    // A removed assigned expert keeps its own JSON entry; the live one keeps its suggestion.
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "assign",
            "PostgreSQL DBA",
            "--item",
            &item,
            "--key",
            "t04",
        ]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "rm", "PostgreSQL DBA"]),
        0,
    );
    let text = expect(&d, &fakes, &env, &["expert", "list", "--item", &item], 0);
    assert_eq!(
        text,
        format!(
            "{header}Assigned:\n  PostgreSQL DBA (whole item, removed from the project)\n\
             Others:\n  Index DBA (suggested: the title mentions Index): Tuning\n"
        )
    );
    let json: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--item", &item],
        0,
    ))
    .expect("json");
    let rows = json.as_array().expect("array");
    assert_eq!(rows.len(), 2, "{json}");
    let removed = rows
        .iter()
        .find(|r| r["name"] == "PostgreSQL DBA")
        .expect("removed row");
    assert_eq!(removed["assignment"]["state"], "removed-project");
    assert_eq!(removed["assignment"]["part"], "whole");
    assert!(removed.get("availability").is_none(), "{removed}");
    let live = rows
        .iter()
        .find(|r| r["name"] == "Index DBA")
        .expect("live row");
    assert_eq!(live["suggested"], json!({"word": "Index", "in": "title"}));
    assert!(live.get("assignment").is_none(), "{live}");
}

/// The required mark (required-consult R1.6, CLI task 3): `assign --required yes` sets it, text
/// and `--json` show it, and `change --required no` clears it.
#[test]
fn item_expert_required_mark_assign_change_and_list() {
    let (d, fakes) = world("item-required");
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
            "--git",
            "on",
        ]),
        0,
    );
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
    let header = format!(
        "Experts for {item}. Ask with: pernix expert ask \"<name>\" --item {item} \"<question>\"\n"
    );
    let assign = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "assign",
            "PostgreSQL DBA",
            "--item",
            &item,
            "--required",
            "yes",
            "--key",
            "r01",
        ]),
        0,
    );
    assert_eq!(
        assign,
        format!("Assigned \"PostgreSQL DBA\" to whole item on {item}\n")
    );
    let text = expect(&d, &fakes, &env, &["expert", "list", "--item", &item], 0);
    assert_eq!(
        text,
        format!("{header}Assigned:\n  PostgreSQL DBA (whole item, required): Schema design\n")
    );
    let assignment = |d: &Daemon, fakes: &Path, env: &[(&str, &str)]| -> Value {
        let out = expect(
            d,
            fakes,
            env,
            &["--json", "expert", "list", "--item", &item],
            0,
        );
        serde_json::from_str::<Value>(&out).expect("json")[0]["assignment"].clone()
    };
    assert_eq!(assignment(&d, &fakes, &env)["required"], true);
    let change = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "change",
            "PostgreSQL DBA",
            "--item",
            &item,
            "--required",
            "no",
            "--key",
            "r02",
        ]),
        0,
    );
    assert_eq!(
        change,
        format!("Changed \"PostgreSQL DBA\" to \"PostgreSQL DBA\" for whole item on {item}\n")
    );
    let text = expect(&d, &fakes, &env, &["expert", "list", "--item", &item], 0);
    assert_eq!(
        text,
        format!("{header}Assigned:\n  PostgreSQL DBA (whole item): Schema design\n")
    );
    assert_eq!(assignment(&d, &fakes, &env)["required"], false);
}

/// `doc submit` with a required expert who has no answer: exit 0, then one missing line after
/// today's output (required-consult R3.5).
#[test]
fn doc_submit_prints_the_missing_required_expert() {
    let (d, fakes) = world("doc-submit-missing");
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
    let item = common::planned_in(
        &d,
        &fakes,
        "spec",
        "Spec with a required expert",
        "claude",
        "opus-5.5",
        "high",
        KEY,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "assign",
            "PostgreSQL DBA",
            "--item",
            &item,
            "--part",
            "design",
            "--required",
            "yes",
            "--key",
            "r03",
        ]),
        0,
    );
    let file = d.scratch.root.join("design.md");
    std::fs::write(&file, "# D\n").expect("design doc");
    let file = file.to_str().expect("utf-8 path");
    expect(
        &d,
        &fakes,
        &[],
        &["doc", "upload", &item, "design", file],
        0,
    );
    let out = expect(&d, &fakes, &[], &["doc", "submit", &item, "design"], 0);
    assert_eq!(
        out.lines().last(),
        Some(
            format!(
                "No answer from \"PostgreSQL DBA\" yet. It is required for the design. Run: pernix expert ask \"PostgreSQL DBA\" --item {item} \"<question>\""
            )
            .as_str()
        ),
        "{out}"
    );
}

/// Refusals name the reason: a part the item lacks, an assigned expert, a change with no
/// `--to` or `--part`, another agent, and the expert-run guard (it_6ecb454421 R1.2-R1.7, R6.5).
#[test]
fn item_expert_refusals_name_the_reason() {
    let (d, fakes) = world("item-expert-refusals");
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
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "assign", "PostgreSQL DBA", "--item", &item]),
        0,
    );
    let no_part = refused(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "change",
            "PostgreSQL DBA",
            "--item",
            &item,
            "--part",
            "design",
        ]),
        10,
    );
    assert!(
        no_part.ends_with("This item has no such part. Pick another one.\n"),
        "{no_part}"
    );
    let usage = refused(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "change", "PostgreSQL DBA", "--item", &item]),
        2,
    );
    assert!(
        usage.contains("change needs --to, --part or --required"),
        "{usage}"
    );
    let again = refused(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "assign", "PostgreSQL DBA", "--item", &item]),
        10,
    );
    assert!(
        again
            .ends_with("\"PostgreSQL DBA\" is already assigned to this item. Change it instead.\n"),
        "{again}"
    );
    let missing = refused(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "unassign", "Mongo DBA", "--item", &item]),
        10,
    );
    assert_eq!(
        missing,
        "\"Mongo DBA\" is not assigned to this item any more.\n"
    );

    let w = worker();
    let w = env_ref(&w);
    let other = refused(
        &d,
        &fakes,
        &w,
        &ex(&["expert", "assign", "PostgreSQL DBA", "--item", &item]),
        10,
    );
    assert!(
        other.ends_with("Only the human or the foreman can assign experts. Ask the foreman.\n"),
        "{other}"
    );

    let mut guard = env.clone();
    guard.push(("PERNIX_EXPERT_RUN", "cs_0123456789"));
    assert_eq!(
        refused(
            &d,
            &fakes,
            &guard,
            &ex(&["expert", "unassign", "PostgreSQL DBA", "--item", &item]),
            10,
        ),
        "An expert can't change the board. Read commands still work.\n"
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

/// One answered session on `item` by the expert `expert` names (the `expert` and `rev` fields
/// of the started line): started, sent and ended. Returns its id.
fn seed_session(d: &Daemon, item: &str, expert: &Value, answer: &str) -> String {
    let handle = common::support::world::handle(WORKER);
    let mut line = json!({
        "line": "started", "id": "cs_3f9a12bc04", "turn": 1, "at": 1_767_225_600_100u64,
        "terminal": handle, "q": "Which index?", "files": [],
    });
    for (k, v) in expert.as_object().expect("expert fields") {
        line[k] = v.clone();
    }
    let started = post_line(d, item, "seed-started-1", &line);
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
    let cs = seed_session(&d, &item, &json!({"expert": {"project": pe}}), ANSWER);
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

/// `--agent agy` is stored and shown as Orca's id `antigravity` (experts D4).
#[test]
fn agy_is_stored_as_antigravity() {
    let (mut d, fakes) = world("expert-agy-name");
    install(&mut d, &fakes, &["claude", "antigravity"]);
    let fm = foreman_env(&d);
    expect(
        &d,
        &fakes,
        &env_ref(&fm),
        &ex(&[
            "expert",
            "add",
            "Antigravity helper",
            "--about",
            "a",
            "--persona",
            "b",
            "--agent",
            "agy",
        ]),
        0,
    );
    let show = expect(
        &d,
        &fakes,
        &[],
        &ex(&["expert", "show", "Antigravity helper"]),
        0,
    );
    assert!(show.contains("Agent: antigravity\n"), "{show}");
    assert!(!show.contains("agy"), "{show}");
}

/// Adds the expert every availability test lists.
fn add_postgres(d: &Daemon, fakes: &Path) {
    let fm = foreman_env(d);
    expect(
        d,
        fakes,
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
}

/// `edit --name` renames the expert: the new name reads back, the creator and the description
/// stay, and the old name is gone.
#[test]
fn edit_renames_and_keeps_the_creator() {
    let (d, fakes) = world("expert-rename");
    add_postgres(&d, &fakes);
    // The fold orders events by time, then id: the edit must come after the add.
    d.clock.advance(1_000);
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let before: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    ))
    .expect("json");
    assert_eq!(
        expect(
            &d,
            &fakes,
            &env,
            &ex(&[
                "expert",
                "edit",
                "PostgreSQL DBA",
                "--name",
                "PostgreSQL expert"
            ]),
            0,
        ),
        "project-1: saved\n"
    );
    let after: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "PostgreSQL expert"]),
        0,
    ))
    .expect("json");
    assert_eq!(after["name"], "PostgreSQL expert");
    assert_eq!(after["description"], before["description"]);
    assert_eq!(after["added"], before["added"], "the creator stays");
    refused(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "show", "PostgreSQL DBA"]),
        2,
    );
}

/// TC3: Settings' Edit sends the agent each time. An edit that keeps the stored agent passes
/// when that agent is no longer installed; a changed agent that is not installed is refused.
#[test]
fn edit_keeps_an_agent_that_is_no_longer_installed() {
    let (mut d, fakes) = world("expert-edit-gone");
    add_postgres(&d, &fakes);
    d.clock.advance(1_000);
    let x: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    ))
    .expect("json");
    install(&mut d, &fakes, &["codex"]);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let edit = |key: &str, agent: &str, model: Value, effort: Value| {
        let body = json!({"kind": "edit-expert", "expert": x["id"], "description": "Indexes",
            "agent": {"agent": agent, "model": model, "effort": effort}});
        rt.block_on(
            d.cli()
                .header("idempotency-key", key)
                .post_json(&format!("/api/project/commands?project={KEY}"), &body),
        )
    };
    let r = edit(
        "tc3-keep",
        "claude",
        x["model"].clone(),
        x["effort"].clone(),
    );
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let r = edit(
        "tc3-change",
        "opencode",
        json!("openai/gpt-6-luna"),
        Value::Null,
    );
    assert_eq!(r.status, 400, "{}", String::from_utf8_lossy(&r.body));
}

/// `draft` prints the fields as text and as `--json`, from the prompt argument and from stdin,
/// and saves no expert.
#[cfg(unix)]
#[test]
fn draft_text_and_json_save_nothing() {
    let (d, fakes) = world("expert-draft");
    let text = expect(
        &d,
        &fakes,
        &[],
        &["expert", "draft", "A DBA for Postgres tuning"],
        0,
    );
    assert_eq!(
        text,
        "Name: PostgreSQL DBA\n\
         Ask it about: Postgres tuning and queries\n\
         Agent: claude\n\
         Instructions: You are a PostgreSQL DBA.\n"
    );
    let out = pernix_stdin(
        &d,
        &fakes,
        &["--json", "expert", "draft", "-"],
        &[],
        b"A DBA\n\n",
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(
        v,
        json!({
            "name": "PostgreSQL DBA",
            "description": "Postgres tuning and queries",
            "instructions": "You are a PostgreSQL DBA.",
            "agent": "claude",
        })
    );
    // Instructions keep their line breaks in text; they are the last field.
    fake_claude_reply(&d, true, LINES_REPLY);
    let text = expect(&d, &fakes, &[], &["expert", "draft", "A DBA"], 0);
    assert_eq!(
        text,
        "Name: PostgreSQL DBA\n\
         Ask it about: Postgres tuning and queries\n\
         Agent: claude\n\
         Instructions: You are a PostgreSQL DBA.\n\
         \n\
         Answer with SQL.\n\
         \x20 Keep it short.\n"
    );
    let list = expect(&d, &fakes, &[], &ex(&["--json", "expert", "list"]), 0);
    assert_eq!(list, "[]\n", "draft saves nothing");
}

/// The reply of an edit run that changes the instructions only: every other field null (draft D18).
#[cfg(unix)]
const EDIT_REPLY: &str = r#"{"type":"result","is_error":false,"structured_output":{"name":null,"description":null,"instructions":"You are a PostgreSQL DBA. Answer with SQL.","agent":null,"model":null,"effort":null}}"#;

/// The reply of an edit run that changes nothing.
#[cfg(unix)]
const SAME_REPLY: &str = r#"{"type":"result","is_error":false,"structured_output":{"name":null,"description":null,"instructions":null,"agent":null,"model":null,"effort":null}}"#;

/// `draft --expert` shows the changed fields as text and as `--json`, says so when nothing changed,
/// and saves nothing: the expert reads the same after each call. An unknown name is refused
/// before any run.
#[cfg(unix)]
#[test]
fn draft_expert_changes_and_saves_nothing() {
    let (d, fakes) = world("expert-draft-edit");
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
            "Postgres tuning and queries",
            "--persona",
            "You are a DBA.",
            "--agent",
            "claude",
        ]),
        0,
    );
    let before = expect(&d, &fakes, &env, &ex(&["--json", "expert", "list"]), 0);
    fake_claude_reply(&d, true, EDIT_REPLY);
    let text = expect(
        &d,
        &fakes,
        &[],
        &ex(&[
            "expert",
            "draft",
            "--expert",
            "PostgreSQL DBA",
            "Answer with SQL too",
        ]),
        0,
    );
    assert_eq!(
        text,
        "Changed: Instructions\n\
         Name: PostgreSQL DBA\n\
         Ask it about: Postgres tuning and queries\n\
         Agent: claude\n\
         Instructions: You are a PostgreSQL DBA. Answer with SQL.\n"
    );
    let json = expect(
        &d,
        &fakes,
        &[],
        &ex(&[
            "--json",
            "expert",
            "draft",
            "--expert",
            "PostgreSQL DBA",
            "Answer with SQL too",
        ]),
        0,
    );
    let v: Value = serde_json::from_str(&json).expect("json");
    assert_eq!(
        v,
        json!({
            "name": "PostgreSQL DBA",
            "description": "Postgres tuning and queries",
            "instructions": "You are a PostgreSQL DBA. Answer with SQL.",
            "agent": "claude",
            "changed": ["instructions"],
        })
    );
    fake_claude_reply(&d, true, SAME_REPLY);
    let text = expect(
        &d,
        &fakes,
        &[],
        &ex(&[
            "expert",
            "draft",
            "--expert",
            "PostgreSQL DBA",
            "Say nothing new",
        ]),
        0,
    );
    assert_eq!(
        text,
        "Nothing changed.\n\
         Name: PostgreSQL DBA\n\
         Ask it about: Postgres tuning and queries\n\
         Agent: claude\n\
         Instructions: You are a DBA.\n"
    );
    let refusal = refused(
        &d,
        &fakes,
        &[],
        &ex(&["expert", "draft", "--expert", "Nobody", "x"]),
        2,
    );
    assert_eq!(
        refusal,
        "No expert named \"Nobody\" in this project. Run pernix expert list --item <id>.\n"
    );
    let after = expect(&d, &fakes, &env, &ex(&["--json", "expert", "list"]), 0);
    assert_eq!(after, before, "draft --expert saves nothing");
}

/// A signed-out Claude refuses the draft with its approved line and exit 12.
#[cfg(unix)]
#[test]
fn draft_signed_out_names_the_sign_in() {
    let (d, fakes) = world("expert-draft-out");
    fake_claude(&d, false);
    assert_eq!(
        refused(&d, &fakes, &[], &["expert", "draft", "x"], 12),
        "Claude is signed out on this computer. Sign in and try again.\n"
    );
}

/// The setting picks the agent: codex runs the draft, its last agent message read as the form.
#[cfg(unix)]
#[test]
fn draft_with_codex_setting_runs_codex() {
    let (d, fakes) = world("expert-draft-codex");
    fake_codex(&d, true, 0, &codex_line(GOOD_DRAFT));
    expect(
        &d,
        &fakes,
        &[],
        &["settings", "ai-help", "--agent", "codex"],
        0,
    );
    let text = expect(&d, &fakes, &[], &["expert", "draft", "A DBA"], 0);
    assert!(text.starts_with("Name: PostgreSQL DBA\n"), "{text}");
}

/// Each draft error names the agent that ran, codex here (assist-agent R6.1-R6.4). Signed out
/// keeps exit 12, the others exit 18.
#[cfg(unix)]
#[test]
fn draft_errors_name_codex() {
    let (d, fakes) = world("expert-draft-codex-errors");
    expect(
        &d,
        &fakes,
        &[],
        &["settings", "ai-help", "--agent", "codex"],
        0,
    );
    let cases = [
        (
            false,
            1,
            String::new(),
            12,
            "Codex is signed out on this computer. Sign in and try again.\n",
        ),
        (
            true,
            2,
            String::new(),
            18,
            "Codex is too old for AI help. Update Codex and try again.\n",
        ),
        (
            true,
            1,
            String::new(),
            18,
            "Codex couldn't fill in the form. Try again or check `pernix settings ai-help`.\n",
        ),
        (
            true,
            0,
            "not a reply".into(),
            18,
            "Codex's reply didn't fit the form. Try again or fill it in yourself.\n",
        ),
    ];
    for (signed_in, code, run, want, text) in cases {
        fake_codex(&d, signed_in, code, &run);
        assert_eq!(
            refused(&d, &fakes, &[], &["expert", "draft", "x"], want),
            text
        );
    }
    // Offered but not found: codex's fake is not hooked.
    fake_agents(&d, &[(&CLAUDE, claude_script(true, GOOD_REPLY))]);
    assert_eq!(
        refused(&d, &fakes, &[], &["expert", "draft", "x"], 18),
        "Pernix can't find Codex. If it is installed, run `pernix daemon install` again.\n"
    );
}

/// A reply line of codex's `--json` output: its last agent message is `draft`.
#[cfg(unix)]
fn codex_line(draft: &str) -> String {
    json!({"type": "item.completed", "item": {"type": "agent_message", "text": draft}}).to_string()
}

#[cfg(unix)]
const GOOD_DRAFT: &str = r#"{"name":"PostgreSQL DBA","description":"Postgres tuning and queries","instructions":"You are a PostgreSQL DBA.","agent":"claude"}"#;

/// A worker's draft is refused by the daemon with the approved line (expert-settings D6).
#[test]
fn draft_refuses_an_agent() {
    let (d, fakes) = world("expert-draft-agent");
    let w = worker();
    let w = env_ref(&w);
    let err = refused(&d, &fakes, &w, &["expert", "draft", "x"], 10);
    assert!(
        err.ends_with("Only the human or the foreman can change experts. Ask the foreman.\n"),
        "{err}"
    );
}

/// A signed-out Claude marks the expert in `list` and `show`, text and `--json`.
#[cfg(unix)]
#[test]
fn list_and_show_mark_a_signed_out_expert() {
    let (d, fakes) = world("expert-signed-out");
    add_postgres(&d, &fakes);
    fake_claude(&d, false);
    let shown_id: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    ))
    .expect("json");
    let id = shown_id["id"].as_str().expect("id").to_owned();
    let list = expect(&d, &fakes, &[], &ex(&["expert", "list"]), 0);
    assert!(
        list.ends_with(&format!(
            "  PostgreSQL DBA ({id}) (can't run: claude is signed out): Schema design\n    project-1: only on this computer\n"
        )),
        "{list}"
    );
    let show = expect(
        &d,
        &fakes,
        &[],
        &ex(&["expert", "show", "PostgreSQL DBA"]),
        0,
    );
    assert!(
        show.starts_with("PostgreSQL DBA (can't run: claude is signed out)\n"),
        "{show}"
    );
    let v: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &ex(&["--json", "expert", "show", "PostgreSQL DBA"]),
        0,
    ))
    .expect("json");
    assert_eq!(
        v["availability"],
        json!({"state": "signed-out", "reason": "claude is signed out"})
    );
    fake_claude(&d, true);
    let v: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    assert_eq!(
        v[0]["availability"],
        json!({"state": "ok", "reason": null}),
        "{v}"
    );
}

/// `--global` works on add, edit, rm, list and show with no repo and no project (R6.2). A name
/// only global is changed with the flag, and the refusal names it (R6.3).
#[test]
fn global_verbs_need_no_project() {
    let (d, fakes) = world("expert-global-verbs");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    web_add_global(
        &d,
        "g1",
        "Files",
        "Files.",
        "You know files.",
        &json!({"reason": "first one"}),
    );
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "show", "Files", "--global"],
        0,
    ))
    .expect("json");
    assert_eq!(shown["scope"], "global");
    assert_eq!(shown["name"], "Files");
    let text = expect(
        &d,
        &fakes,
        &env,
        &["expert", "show", "Files", "--global"],
        0,
    );
    assert!(
        text.contains("For: all projects on this computer\n"),
        "{text}"
    );
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--global"],
        0,
    ))
    .expect("json");
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
    assert_eq!(rows[0]["scope"], "global");
    assert_eq!(
        refused(
            &d,
            &fakes,
            &env,
            &ex(&["expert", "edit", "Files", "--about", "x"]),
            2
        ),
        "\"Files\" is for all projects on this computer. Add --global to change it.\n"
    );
    assert_eq!(
        expect(
            &d,
            &fakes,
            &env,
            &[
                "expert",
                "edit",
                "Files",
                "--global",
                "--about",
                "All files."
            ],
            0,
        ),
        "Saved.\n"
    );
    assert_eq!(
        expect(&d, &fakes, &env, &["expert", "rm", "Files", "--global"], 0),
        "Saved.\n"
    );
    let empty = expect(&d, &fakes, &env, &["expert", "list", "--global"], 0);
    assert!(
        empty.ends_with(
            "No experts for all projects on this computer. New experts belong to projects. Choose them with --add-project <project>.\n"
        ),
        "{empty}"
    );
}

/// `--global` with `--project` is a usage error, exit 2, for list and add alike.
#[test]
fn global_with_project_is_refused() {
    let (d, fakes) = world("expert-global-project");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let list: &[&str] = &["expert", "list", "--global", "--project", KEY];
    let add: &[&str] = &[
        "expert",
        "add",
        "Files",
        "--global",
        "--project",
        KEY,
        "--about",
        "a",
        "--persona",
        "b",
    ];
    for args in [list, add] {
        let text = refused(&d, &fakes, &env, args, 2);
        assert!(
            text.contains("'--global' cannot be used with '--project"),
            "{text}"
        );
    }
    // `--project` before the verb escapes clap's check: still exit 2, and nothing is removed.
    web_add_global(&d, "g1", "Files", "a", "b", &json!({}));
    let text = refused(
        &d,
        &fakes,
        &env,
        &["expert", "--project", KEY, "rm", "Files", "--global"],
        2,
    );
    assert_eq!(text, "--global cannot be used with --project.\n");
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--global"],
        0,
    ))
    .expect("json");
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
    // `--item` names the item's project: another `--project` is refused (API-3).
    let text = refused(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "list",
            "--item",
            "it_0123456789",
            "--project",
            KEY,
        ],
        2,
    );
    assert_eq!(text, "--item cannot be used with --project.\n");
}

/// expert-projects R10.8: `add --global` is refused on the CLI for the human and the foreman, with
/// the text and exit 10 of D6, and nothing is written. An agent is refused as before. The web form
/// still adds a global expert.
#[test]
fn add_global_is_refused_on_the_cli() {
    let (d, fakes) = world("expert-add-global-refused");
    let settings = d.data.join("settings.json");
    web_add_global(&d, "g1", "Mongo DBA", "Documents", "b", &json!({}));
    let before = std::fs::read(&settings).expect("settings");
    let add = [
        "expert",
        "add",
        "Files",
        "--global",
        "--about",
        "Files.",
        "--persona",
        "You know files.",
    ];
    const NEW_GLOBAL: &str =
        "New experts belong to projects. Choose them with --add-project <project>.\n";
    let fm = foreman_env(&d);
    assert_eq!(refused(&d, &fakes, &[], &add, 10), NEW_GLOBAL);
    assert_eq!(refused(&d, &fakes, &env_ref(&fm), &add, 10), NEW_GLOBAL);
    let w = worker();
    let err = refused(&d, &fakes, &env_ref(&w), &add, 10);
    assert!(
        err.ends_with("Only the human or the foreman can change experts. Ask the foreman.\n"),
        "{err}"
    );
    assert_eq!(std::fs::read(&settings).expect("settings"), before);
    web_add_global(&d, "g2", "Files", "Files.", "You know files.", &json!({}));
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env_ref(&fm),
        &["--json", "expert", "list", "--global"],
        0,
    ))
    .expect("json");
    assert_eq!(rows.as_array().map(Vec::len), Some(2), "{rows}");
}

/// `copy` adds the expert for all projects to the project with its fields, and the original stays
/// (R5.1, R5.4). A worker can't copy: its reader has no instructions, so nothing is sent (D9).
#[test]
fn copy_adds_the_expert_to_the_project() {
    let (d, fakes) = world("expert-copy");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    web_add_global(
        &d,
        "g1",
        "PostgreSQL DBA",
        "Schema design",
        "You are a DBA.",
        &json!({"agent": {"agent": "claude", "model": "sonnet-5.5", "effort": "low"}}),
    );
    assert_eq!(
        expect(
            &d,
            &fakes,
            &env,
            &["expert", "copy", "PostgreSQL DBA", "--project", KEY],
            0,
        ),
        "project-1: added\nEveryone who can read the repo of project-1 can read this expert. You can turn this off later, but text that was committed can't be fully taken back.\n"
    );
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
    assert_eq!(rows[0]["scope"], "project");
    assert_eq!(rows[0]["description"], "Schema design");
    assert_eq!(rows[0]["instructions"], "You are a DBA.");
    assert_eq!(rows[0]["agent"], "claude");
    assert_eq!(rows[0]["model"], "sonnet-5.5");
    assert_eq!(rows[0]["effort"], "low");
    let original: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "show", "PostgreSQL DBA", "--global"],
        0,
    ))
    .expect("json");
    assert_eq!(original["scope"], "global");
    assert_eq!(original["description"], "Schema design");
    let w = worker();
    let w = env_ref(&w);
    let err = refused(
        &d,
        &fakes,
        &w,
        &["expert", "copy", "PostgreSQL DBA", "--project", KEY],
        10,
    );
    assert_eq!(
        err,
        "Only the human or the foreman can change experts. Ask the foreman.\n"
    );
}

/// `copy` refuses a name the project already has, with the reason, and changes nothing (R5.5).
#[test]
fn copy_refused_for_a_taken_name() {
    let (d, fakes) = world("expert-copy-taken");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    add_postgres(&d, &fakes);
    web_add_global(
        &d,
        "g1",
        "PostgreSQL DBA",
        "Schema design",
        "You are a DBA.",
        &json!({}),
    );
    let err = refused(
        &d,
        &fakes,
        &env,
        &["expert", "copy", "PostgreSQL DBA", "--project", KEY],
        10,
    );
    let id = id_in_key(&d, &fakes, &env, "PostgreSQL DBA");
    let want = format!(
        "Another expert is already named \"PostgreSQL DBA\" in project-1 (id {id}). Nothing was saved.\n"
    );
    assert!(err.ends_with(&want), "{err}");
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
    assert_eq!(rows[0]["scope"], "project");
}

/// R13.4 over the daemon: `copy` takes a global expert by its id, with the same result as by name.
/// An id no global expert has is the unknown-name refusal, with or without `--item`.
#[test]
fn copy_takes_an_id_over_the_daemon() {
    let (d, fakes) = world("expert-copy-id");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    web_add_global(
        &d,
        "g1",
        "PostgreSQL DBA",
        "Schema design",
        "You are a DBA.",
        &json!({"agent": {"agent": "claude", "model": "sonnet-5.5", "effort": "low"}}),
    );
    let global: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "show", "PostgreSQL DBA", "--global"],
        0,
    ))
    .expect("json");
    let id = global["id"].as_str().expect("id").to_owned();
    assert_eq!(
        expect(
            &d,
            &fakes,
            &env,
            &["expert", "copy", &id, "--project", KEY],
            0
        ),
        "project-1: added\nEveryone who can read the repo of project-1 can read this expert. You can turn this off later, but text that was committed can't be fully taken back.\n"
    );
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
    assert_eq!(rows[0]["name"], "PostgreSQL DBA");
    assert_eq!(rows[0]["description"], "Schema design");
    assert_eq!(rows[0]["instructions"], "You are a DBA.");
    assert_eq!(rows[0]["agent"], "claude");
    assert_eq!(rows[0]["model"], "sonnet-5.5");
    assert_eq!(rows[0]["effort"], "low");
    // The copy by name is now the taken-name refusal, as it is for a copy by name twice.
    let taken = refused(
        &d,
        &fakes,
        &env,
        &["expert", "copy", "PostgreSQL DBA", "--project", KEY],
        10,
    );
    let id = id_in_key(&d, &fakes, &env, "PostgreSQL DBA");
    let want = format!(
        "Another expert is already named \"PostgreSQL DBA\" in project-1 (id {id}). Nothing was saved.\n"
    );
    assert!(taken.ends_with(&want), "{taken}");

    let unknown = "pe_00000000ff";
    let none = refused(
        &d,
        &fakes,
        &env,
        &["expert", "copy", unknown, "--project", KEY],
        2,
    );
    assert_eq!(
        none,
        format!("No expert named \"{unknown}\" for all projects on this computer.\n")
    );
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
    let with_item = refused(
        &d,
        &fakes,
        &env,
        &["expert", "copy", unknown, "--project", KEY, "--item", &item],
        2,
    );
    assert_eq!(with_item, none);
}

/// An item whose record holds one answered chat with "Mongo DBA" for all projects from another
/// computer (global-experts D6): asked here, then this computer loses its global experts and
/// gets a new machine name. Returns the daemon, fakes, item and the other computer's name.
fn elsewhere(tag: &str) -> (Daemon, PathBuf, String, String) {
    let (mut d, fakes, _orca, main) = start_world_with(tag, |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    web_add_global(
        &d,
        "g1",
        "Mongo DBA",
        "Documents",
        "You are a Mongo DBA.",
        &json!({}),
    );
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "show", "Mongo DBA", "--global"],
        0,
    ))
    .expect("json");
    let rev = shown["rev"].as_str().expect("rev").to_owned();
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
    seed_session(&d, &item, &json!({"expert": "global", "rev": rev}), ANSWER);
    let log: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &["--json", "expert", "log", "--item", &item],
        0,
    ))
    .expect("json");
    let machine = log[0]["machine"].as_str().expect("machine").to_owned();
    d.stop();
    let path = d.data.join("settings.json");
    let mut settings: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("settings")).expect("json");
    settings["experts"] = json!([]);
    std::fs::write(&path, settings.to_string()).expect("settings");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.machine", "mac-b7c1"]);
    d.start();
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    (d, fakes, item, machine)
}

/// Global-experts R4.6: `list --item` shows an expert only on another computer with the
/// computer, in text and `--json`.
#[test]
fn list_item_shows_an_expert_elsewhere() {
    let (d, fakes, item, machine) = elsewhere("expert-list-elsewhere");
    let text = expect(&d, &fakes, &[], &["expert", "list", "--item", &item], 0);
    assert!(
        text.contains(&format!("Mongo DBA (only on {machine})")),
        "{text}"
    );
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &["--json", "expert", "list", "--item", &item],
        0,
    ))
    .expect("json");
    let row = rows
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["name"] == "Mongo DBA")
        .expect("Mongo DBA row");
    assert_eq!(row["scope"], "elsewhere", "{rows}");
    assert_eq!(row["machine"], machine.as_str(), "{rows}");
}

/// Global-experts R4.6: `show --item` of an expert only on another computer names the computer,
/// in text and `--json`, and gives no instructions.
#[test]
fn show_item_of_an_expert_elsewhere() {
    let (d, fakes, item, machine) = elsewhere("expert-show-elsewhere");
    let text = expect(
        &d,
        &fakes,
        &[],
        &["expert", "show", "Mongo DBA", "--item", &item],
        0,
    );
    assert!(
        text.contains(&format!("Mongo DBA lives only on {machine}.")),
        "{text}"
    );
    assert!(!text.contains("You are a Mongo DBA."), "{text}");
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &["--json", "expert", "show", "Mongo DBA", "--item", &item],
        0,
    ))
    .expect("json");
    assert_eq!(shown["scope"], "elsewhere", "{shown}");
    assert_eq!(shown["machine"], machine.as_str(), "{shown}");
}

/// `copy --item` of an expert only on another computer gives the rule exit of `ask` (R5.6).
#[test]
fn copy_of_an_expert_elsewhere_is_a_rule_refusal() {
    let (d, fakes, item, machine) = elsewhere("expert-copy-elsewhere");
    let text = refused(
        &d,
        &fakes,
        &[],
        &ex(&["expert", "copy", "Mongo DBA", "--item", &item]),
        10,
    );
    assert_eq!(
        text,
        format!("Mongo DBA lives only on {machine}. Run the copy there.\n")
    );
}

/// Global-experts R4.3: `log` names the computer of a global expert's chat from another
/// computer, in text and `--json` `from`.
#[test]
fn log_names_the_computer_of_a_chat_from_elsewhere() {
    let (d, fakes, item, machine) = elsewhere("expert-log-from");
    let text = expect(&d, &fakes, &[], &["expert", "log", "--item", &item], 0);
    assert!(
        text.contains(&format!("Mongo DBA (from {machine})")),
        "{text}"
    );
    assert!(text.contains(ANSWER), "{text}");
    let log: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &["--json", "expert", "log", "--item", &item],
        0,
    ))
    .expect("json");
    assert_eq!(log[0]["from"], machine.as_str(), "{log}");
}

/// Task 7 (design "Texts", CLI list states): an assigned global expert this computer removed
/// shows "removed from this computer"; one whose id this computer's global history no longer
/// knows shows "only on" the computer its line stored, in text and `--json`.
#[test]
fn list_item_shows_removed_computer_and_only_on() {
    let (mut d, fakes, _orca, _main) = start_world_with("expert-list-states", |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    for (i, (name, about)) in [
        ("Mongo DBA", "Documents"),
        ("Release helper", "Release notes"),
    ]
    .into_iter()
    .enumerate()
    {
        web_add_global(&d, &format!("g{i}"), name, about, "b", &json!({}));
    }
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "show", "Mongo DBA", "--global"],
        0,
    ))
    .expect("json");
    let mongo = shown["id"].as_str().expect("id").to_owned();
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
    // The harness clock stands still: lines fold in key order.
    for (name, key) in [("Mongo DBA", "t01"), ("Release helper", "t02")] {
        let assign = ["expert", "assign", name, "--item", &item, "--key", key];
        expect(&d, &fakes, &env, &assign, 0);
    }
    let rm = ["expert", "rm", "Release helper", "--global"];
    expect(&d, &fakes, &env, &rm, 0);
    // This computer forgets "Mongo DBA": its events leave the global history.
    d.stop();
    let path = d.data.join("settings.json");
    let mut settings: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("settings")).expect("json");
    let kept: Vec<Value> = settings["experts"]
        .as_array()
        .expect("experts")
        .iter()
        .filter(|e| !e.to_string().contains(&mongo))
        .cloned()
        .collect();
    settings["experts"] = json!(kept);
    std::fs::write(&path, settings.to_string()).expect("settings");
    d.start();
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");

    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &["--json", "expert", "list", "--item", &item],
        0,
    ))
    .expect("json");
    let row = |name: &str| {
        listed
            .as_array()
            .expect("rows")
            .iter()
            .find(|r| r["name"] == name)
            .cloned()
            .expect("row")
    };
    let far = row("Mongo DBA");
    assert_eq!(far["assignment"]["state"], "only-on", "{listed}");
    // Keyed as the lookup rows (F9).
    assert_eq!(far["id"], json!(mongo), "{listed}");
    assert_eq!(far["scope"], "elsewhere", "{listed}");
    let computer = far["assignment"]["computer"]
        .as_str()
        .expect("computer")
        .to_owned();
    assert_eq!(
        row("Release helper")["assignment"]["state"],
        "removed-computer",
        "{listed}"
    );
    let text = expect(&d, &fakes, &[], &["expert", "list", "--item", &item], 0);
    assert_eq!(
        text,
        format!(
            "Experts for {item}. Ask with: pernix expert ask \"<name>\" --item {item} \"<question>\"\n\
             Assigned:\n  Mongo DBA (whole item, only on {computer})\n  \
             Release helper (whole item, removed from this computer)\n"
        )
    );
}

/// Foreman ruling msg_fd33553624ce: a project expert with the name of an assigned global expert
/// holds that assignment in `--json` (F4); `change` takes an expert id (F6); a rerun of
/// `unassign` with the same `--key` after the row is gone answers as the first time (F10).
#[test]
fn item_expert_stand_in_id_and_rerun() {
    let (d, fakes, _orca, _main) = start_world_with("expert-stand-in", |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    web_add_global(&d, "g1", "Mongo DBA", "Documents", "b", &json!({}));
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
    let assign = [
        "expert",
        "assign",
        "Mongo DBA",
        "--item",
        &item,
        "--key",
        "t01",
    ];
    expect(&d, &fakes, &env, &assign, 0);
    let add = [
        "expert",
        "add",
        "Mongo DBA",
        "--about",
        "Indexes",
        "--persona",
        "b",
    ];
    expect(&d, &fakes, &env, &ex(&add), 0);
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--item", &item],
        0,
    ))
    .expect("json");
    let held: Vec<&Value> = listed
        .as_array()
        .expect("rows")
        .iter()
        .filter(|r| r.get("assignment").is_some())
        .collect();
    assert_eq!(held.len(), 1, "{listed}");
    assert_eq!(held[0]["scope"], "project", "{listed}");
    let id = held[0]["id"].as_str().expect("id").to_owned();
    let change = [
        "expert", "change", &id, "--item", &item, "--part", "whole", "--key", "t02",
    ];
    expect(&d, &fakes, &env, &change, 0);
    let un = [
        "expert",
        "unassign",
        "Mongo DBA",
        "--item",
        &item,
        "--key",
        "t03",
    ];
    let first = expect(&d, &fakes, &env, &un, 0);
    assert_eq!(expect(&d, &fakes, &env, &un, 0), first);
}

/// Dana in `KEY` with git on, then beta's repo closed (Orca lists another repo) and a restart:
/// pernixd can't read beta's experts. Returns Dana's id.
fn beta_unread(tag: &str) -> (Daemon, PathBuf, String) {
    let beta = common::SECOND_PROJECT;
    let (mut d, fakes, _main) = two_world(tag);
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git_key = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "b",
            "--git",
            &git_key,
        ]),
        0,
    );
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    let id = listed[0]["id"].as_str().expect("id").to_owned();
    d.stop();
    let mut p = fixture("project.list.json");
    let first_two = p["projects"].as_array().expect("projects")[..2].to_vec();
    p["projects"] = json!(first_two);
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    p["projects"][1]["displayName"] = json!(beta);
    p["projects"][1]["sourceRepoIds"] = json!(["repo-id-99"]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    d.start();
    served(&d, &fakes);
    until("beta is unreadable", || {
        let o = pernix(&d, &fakes, &["--json", "expert", "list", "--all"], &env);
        serde_json::from_slice::<Value>(&o.stdout)
            .is_ok_and(|v| v["unreadable"].to_string().contains(beta))
    });
    (d, fakes, id)
}

/// R4.5 over the daemon: a whole removal names the project whose experts can't be read, once, in
/// one sentence after the result, and exits 0 when the result is complete.
#[test]
fn rm_all_projects_names_a_project_that_cannot_be_read() {
    let (d, fakes, id) = beta_unread("expert-rm-unread");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let o = expect(
        &d,
        &fakes,
        &env,
        &["expert", "rm", &id, "--all-projects"],
        0,
    );
    assert!(
        o.ends_with(
            "Can't read the experts of beta now. If the expert is there, it stays there.\n"
        ),
        "{o}"
    );
    assert_eq!(o.matches("Can't read").count(), 1, "{o}");
}

/// R4.5, `--json` as today: the body alone on stdout, no sentence.
#[test]
fn rm_all_projects_with_json_names_no_unreadable_project() {
    let (d, fakes, id) = beta_unread("expert-rm-unread-json");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let o = expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "rm", &id, "--all-projects"],
        0,
    );
    assert!(serde_json::from_str::<Value>(o.trim_end()).is_ok(), "{o}");
    assert!(!o.contains("Can't read"), "{o}");
}

/// R4.5: a project whose experts are read and whose save is refused names its own result, so no
/// sentence about it. Exit 54 with the key, as any partial removal.
#[cfg(unix)]
#[test]
fn rm_all_projects_denied_project_gets_no_sentence() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _main) = two_world("expert-rm-denied");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git_key = format!("{KEY}=on");
    let git_beta = format!("{beta}=on");
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "b",
            "--git",
            &git_key,
        ]),
        0,
    );
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    let id = listed[0]["id"].as_str().expect("id").to_owned();
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "edit",
            &id,
            "--add-project",
            beta,
            "--git",
            &git_beta,
        ],
        0,
    );
    let second = d.scratch.root.join("second");
    deny_experts(&second, true);
    let o = pernix(
        &d,
        &fakes,
        &[
            "expert",
            "rm",
            &id,
            "--all-projects",
            "--key",
            "rm-denied-1",
        ],
        &env,
    );
    deny_experts(&second, false);
    assert_eq!(
        o.status.code(),
        Some(54),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let out = String::from_utf8(o.stdout).expect("utf-8 stdout");
    assert!(!out.contains("Can't read"), "{out}");
    assert!(out.contains("beta"), "{out}");
}

#[test]
fn rm_all_projects_with_every_project_readable_says_nothing_of_reads() {
    let (d, fakes, _orca, _main) = start_world_with("expert-rm-readable", |d, _| {
        let mut p = fixture("project.list.json");
        let first = p["projects"].as_array().expect("projects")[..1].to_vec();
        p["projects"] = json!(first);
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "add", "Dana", "--about", "a", "--persona", "b"]),
        0,
    );
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    let id = listed[0]["id"].as_str().expect("id").to_owned();
    let o = expect(
        &d,
        &fakes,
        &env,
        &["expert", "rm", &id, "--all-projects"],
        0,
    );
    assert!(!o.contains("Can't read"), "{o}");
}

/// R4.1, D5 over the daemon: an expert removed from its last project is added again by its id,
/// with git on or off. Its text comes back under the same id, and it is one expert. An unknown id
/// with `--add-project` is exit 16 with the unknown-expert line; a removed id without it too; a
/// lone `--model` names `--agent` (exit 2).
fn readded_by_id(tag: &str, git: bool) {
    let (d, fakes, _orca, _main) = start_world_with(tag, |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git_key = format!("{KEY}=on");
    let mut add = vec!["expert", "add", "Dana", "--about", "a", "--persona", "b"];
    if git {
        add.extend(["--git", &git_key]);
    }
    expect(&d, &fakes, &env, &ex(&add), 0);
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    let id = listed[0]["id"].as_str().expect("id").to_owned();
    expect(&d, &fakes, &env, &ex(&["expert", "rm", &id]), 0);
    let gone = refused(
        &d,
        &fakes,
        &env,
        &["expert", "edit", &id, "--about", "c"],
        16,
    );
    assert_eq!(gone, format!("No expert with id {id} on this computer.\n"));
    let lone = refused(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "edit",
            &id,
            "--add-project",
            KEY,
            "--model",
            "opus-5.5",
        ],
        2,
    );
    assert!(lone.contains("--agent"), "{lone}");
    let unknown = "pe_00000000ff";
    let none = refused(
        &d,
        &fakes,
        &env,
        &["expert", "edit", unknown, "--add-project", KEY],
        16,
    );
    assert_eq!(
        none,
        format!("No expert with id {unknown} on this computer.\n")
    );

    let mut back = vec!["expert", "edit", &id, "--add-project", KEY];
    if git {
        back.extend(["--git", &git_key]);
    }
    expect(&d, &fakes, &env, &back, 0);
    let rows: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    let dana: Vec<&Value> = rows
        .as_array()
        .expect("rows")
        .iter()
        .filter(|r| r["name"] == "Dana")
        .collect();
    assert_eq!(dana.len(), 1, "{rows}");
    assert_eq!(dana[0]["id"], id.as_str(), "{rows}");
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "show", &id],
        0,
    ))
    .expect("json");
    assert_eq!(shown["description"], "a", "{shown}");
}

#[test]
fn a_removed_expert_is_added_again_by_id_with_git_on() {
    readded_by_id("expert-readd-git", true);
}

#[test]
fn a_removed_expert_is_added_again_by_id_with_git_off() {
    readded_by_id("expert-readd-local", false);
}

/// R13.4 over the daemon: `assign` and `change --to` take an expert's id. A name that is another
/// expert's id is still found by its name first.
#[test]
fn assign_and_change_take_an_id_over_the_daemon() {
    let (d, fakes, _orca, _main) = start_world_with("expert-assign-id", |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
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
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "add", "Dana", "--about", "a", "--persona", "b"]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "add", "Eli", "--about", "a", "--persona", "b"]),
        0,
    );
    let id_of = |name: &str| -> String {
        let v: Value = serde_json::from_str(&expect(
            &d,
            &fakes,
            &env,
            &ex(&["--json", "expert", "list"]),
            0,
        ))
        .expect("json");
        let rows = v.as_array().expect("rows");
        rows.iter().find(|r| r["name"] == name).expect("row")["id"]
            .as_str()
            .expect("id")
            .to_owned()
    };
    let (dana, eli) = (id_of("Dana"), id_of("Eli"));
    expect(
        &d,
        &fakes,
        &env,
        &["expert", "assign", &dana, "--item", &item, "--key", "id-1"],
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert", "change", "Dana", "--item", &item, "--to", &eli, "--key", "id-2",
        ],
        0,
    );
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--item", &item],
        0,
    ))
    .expect("json");
    let held: Vec<&Value> = listed
        .as_array()
        .expect("rows")
        .iter()
        .filter(|r| r.get("assignment").is_some())
        .collect();
    assert_eq!(held.len(), 1, "{listed}");
    assert_eq!(held[0]["name"], "Eli", "{listed}");

    // An expert named like Dana's id: `assign <that id>` finds it by name, not Dana.
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "add", &dana, "--about", "a", "--persona", "b"]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &["expert", "assign", &dana, "--item", &item, "--key", "id-3"],
        0,
    );
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--item", &item],
        0,
    ))
    .expect("json");
    let named: Vec<&Value> = listed
        .as_array()
        .expect("rows")
        .iter()
        .filter(|r| r["name"] == dana.as_str() && r.get("assignment").is_some())
        .collect();
    assert_eq!(named.len(), 1, "{listed}");
    assert_ne!(named[0]["id"], dana.as_str(), "{listed}");
}

/// expert-projects D10, R3.3, R3.6, R3.7 and R10.7 over the daemon (task 15 follow-up): one expert
/// in two projects, one git on and one off, read back; a removal from one; the last project refused;
/// a global expert into a project keeps its id.
#[test]
fn one_expert_in_two_projects_over_the_daemon() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _orca, _main) = common::start_world_two("expert-two", |d, _| {
        let mut p = fixture("project.list.json");
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        p["projects"][1]["displayName"] = json!(beta);
        p["projects"][1]["sourceRepoIds"] = json!([common::SECOND_REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    until("beta served", || {
        pernix(&d, &fakes, &["project", "show", "--project", beta], &[])
            .status
            .code()
            == Some(0)
    });
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git = format!("{beta}=on");
    let added = expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
            "--add-project",
            beta,
            "--git",
            &git,
        ],
        0,
    );
    assert_eq!(
        added,
        format!(
            "{KEY}: added\n{beta}: added\nThe expert itself is stored only on this computer. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of {KEY}.\nEveryone who can read the repo of {beta} can read this expert. You can turn this off later, but text that was committed can't be fully taken back.\n"
        )
    );
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "Dana"]),
        0,
    ))
    .expect("json");
    let id = shown["id"].as_str().expect("id").to_owned();

    let left = expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "edit", "Dana", "--rm-project", beta]),
        0,
    );
    assert_eq!(
        left,
        format!(
            "{beta}: removed\nThe expert is removed from {beta}. Its saved text stays in the repo and in its git history.\n"
        )
    );
    let last = refused(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "edit", "Dana", "--rm-project", KEY]),
        10,
    );
    assert_eq!(
        last,
        format!(
            "This is the expert's last project on this computer. To remove the expert, run: pernix expert rm {id} --all-projects\n"
        )
    );
    expect(&d, &fakes, &env, &ex(&["expert", "show", "Dana"]), 0);
    let gone = expect(&d, &fakes, &env, &ex(&["expert", "rm", "Dana"]), 0);
    assert_eq!(gone, format!("{KEY}: removed\n"));
    let after = pernix(&d, &fakes, &ex(&["expert", "show", "Dana"]), &env);
    assert_ne!(after.status.code(), Some(0), "removed from every list");

    web_add_global(
        &d,
        "g1",
        "Ops",
        "Ops.",
        "You know ops.",
        &json!({"reason": "first one"}),
    );
    let ops_id = {
        let rows: Value = serde_json::from_str(&expect(
            &d,
            &fakes,
            &env,
            &["--json", "expert", "list", "--project", beta],
            0,
        ))
        .expect("json");
        rows.as_array()
            .expect("rows")
            .iter()
            .find(|r| r["name"] == "Ops")
            .expect("Ops is listed")["id"]
            .clone()
    };
    let into = expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "edit",
            "Ops",
            "--global",
            "--add-project",
            beta,
            "--git",
            &git,
        ],
        0,
    );
    assert!(into.starts_with(&format!("{beta}: added\n")), "{into}");
    assert!(
        into.ends_with("Projects you did not choose can no longer use this expert.\n"),
        "{into}"
    );
    let after: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--project", beta],
        0,
    ))
    .expect("json");
    let kept = after
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["name"] == "Ops")
        .expect("Ops is listed");
    assert_eq!(kept["id"], ops_id, "{after}");
}

/// expert-projects D10, R13.2-R13.4, R7.5 over the daemon: `list --all` gives one expert with a line
/// per copy, `--json` keeps the daemon's field order, `show` adds the author and time of each copy,
/// an id works with no project, and a git off or a removal leaves its line. `show --global` finds
/// a global expert with no `--project`.
#[test]
fn list_and_show_name_each_copy_over_the_daemon() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _orca, _main) = common::start_world_two("expert-lines", |d, _| {
        let mut p = fixture("project.list.json");
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        p["projects"][1]["displayName"] = json!(beta);
        p["projects"][1]["sourceRepoIds"] = json!([common::SECOND_REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    until("beta served", || {
        pernix(&d, &fakes, &["project", "show", "--project", beta], &[])
            .status
            .code()
            == Some(0)
    });
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
            "--add-project",
            beta,
            "--git",
            &git,
        ],
        0,
    );
    let shown: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "Dana"]),
        0,
    ))
    .expect("json");
    let id = shown["id"].as_str().expect("id").to_owned();

    // The copies come in project order; the projects Orca lists with a closed repo follow.
    let all = expect(&d, &fakes, &env, &["expert", "list", "--all"], 0);
    let (experts, unread) = all
        .split_once("Can't read the experts of:\n")
        .expect("unread");
    assert_eq!(
        experts,
        format!(
            "Experts. Ask with: pernix expert ask \"<name>\" --item <id> \"<question>\"\nOthers:\n  Dana ({id}): a\n    {beta}: only on this computer\n    {KEY}: in git\n"
        )
    );
    assert!(
        unread.contains("  project-3: repo repo-id-4: is not open\n"),
        "{all}"
    );
    let json_all = expect(&d, &fakes, &env, &["--json", "expert", "list", "--all"], 0);
    assert!(json_all.starts_with("{\"experts\":[{"), "{json_all}");
    let v: Value = serde_json::from_str(&json_all).expect("json");
    let dana = &v["experts"][0];
    assert_eq!(dana["global"], json!(false), "{v}");
    assert_eq!(dana["left"], json!([]), "{v}");
    let copies = dana["copies"].as_array().expect("copies");
    let copy = |k: &str| copies.iter().find(|c| c["project"] == k).expect("copy");
    assert_eq!(copy(KEY)["git"], json!(true), "{v}");
    assert_eq!(copy(beta)["git"], json!(false), "{v}");
    assert_eq!(copy(KEY)["state"], json!("in-step"), "{v}");

    let text = expect(&d, &fakes, &env, &ex(&["expert", "list"]), 0);
    assert!(
        text.ends_with(&format!(
            ": a\n    {beta}: only on this computer\n    {KEY}: in git\n"
        )),
        "{text}"
    );
    let show = expect(&d, &fakes, &env, &ex(&["expert", "show", "Dana"]), 0);
    assert!(
        show.contains(&format!(
            "Projects:\n  {beta}: only on this computer, changed by "
        )),
        "{show}"
    );
    assert!(
        show.contains(&format!("\n  {KEY}: in git, changed by ")),
        "{show}"
    );
    let by_id = expect(&d, &fakes, &env, &["expert", "show", &id], 0);
    assert!(by_id.contains("For: its projects\n"), "{by_id}");
    assert!(
        by_id.contains(&format!(
            "Projects:\n  {beta}: only on this computer, changed by "
        )),
        "{by_id}"
    );

    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "edit", "Dana", "--git", "off"]),
        0,
    );
    let off = expect(&d, &fakes, &env, &["expert", "list", "--all"], 0);
    let off = off.split("Can't read").next().expect("experts");
    assert!(
        off.ends_with(&format!(
            "    {beta}: only on this computer\n    {KEY}: only on this computer\n    text still in the repo of {KEY}\n"
        )),
        "{off}"
    );

    // Git on for beta first, so that its text is in a repo when it is removed.
    let beta_git = format!("{beta}=on");
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "edit", "Dana", "--git", &beta_git]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "edit", "Dana", "--rm-project", beta]),
        0,
    );
    let removed = expect(&d, &fakes, &env, &["expert", "list", "--all"], 0);
    let removed = removed.split("Can't read").next().expect("experts");
    assert!(
        removed.ends_with(&format!(
            "    {KEY}: only on this computer\n    text still in the repo of {KEY}\n    text still in the repo of {beta}\n"
        )),
        "{removed}"
    );
    assert!(!removed.contains(&format!("{beta}: ")), "{removed}");

    web_add_global(
        &d,
        "g1",
        "Ops",
        "Ops.",
        "You know ops.",
        &json!({"reason": "first one"}),
    );
    let global_list = expect(&d, &fakes, &env, &["expert", "list", "--global"], 0);
    assert!(global_list.contains("Ops"), "{global_list}");
    let global_show = expect(&d, &fakes, &env, &["expert", "show", "Ops", "--global"], 0);
    assert!(global_show.starts_with("Ops"), "{global_show}");
}

/// expert-projects R13.2 over the daemon: the project list and `--global` name each listed expert
/// with its id, and `show` prints `Id:` directly before `Rev:` for a project expert, a global one
/// and an id.
#[test]
fn listings_and_show_name_each_expert_with_its_id_over_the_daemon() {
    fn id_in(text: &str) -> String {
        let v: Value = serde_json::from_str(text).expect("json");
        v["id"].as_str().expect("id").to_owned()
    }
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _orca, _main) = common::start_world_two("expert-ids", |d, _| {
        let mut p = fixture("project.list.json");
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        p["projects"][1]["displayName"] = json!(beta);
        p["projects"][1]["sourceRepoIds"] = json!([common::SECOND_REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    until("beta served", || {
        pernix(&d, &fakes, &["project", "show", "--project", beta], &[])
            .status
            .code()
            == Some(0)
    });
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
            "--add-project",
            beta,
            "--git",
            &git,
        ],
        0,
    );
    let dana = id_in(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "show", "Dana"]),
        0,
    ));
    web_add_global(
        &d,
        "g1",
        "Ops",
        "Ops.",
        "You know ops.",
        &json!({"reason": "first one"}),
    );
    let ops = id_in(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "show", "Ops", "--global"],
        0,
    ));

    let project = expect(&d, &fakes, &env, &ex(&["expert", "list"]), 0);
    assert!(
        project.contains(&format!("\n  Dana ({dana}): a\n")),
        "{project}"
    );
    assert!(
        project.contains(&format!(
            "\n  Ops ({ops}) (all projects on this computer): Ops.\n"
        )),
        "{project}"
    );
    let global = expect(&d, &fakes, &env, &["expert", "list", "--global"], 0);
    assert_eq!(
        global,
        format!(
            "Experts. Ask with: pernix expert ask \"<name>\" --item <id> \"<question>\"\nOthers:\n  Ops ({ops}) (all projects on this computer): Ops.\n"
        )
    );
    let shown = expect(&d, &fakes, &env, &ex(&["expert", "show", "Dana"]), 0);
    assert!(shown.contains(&format!("\nId: {dana}\nRev: ")), "{shown}");
    let shown_global = expect(&d, &fakes, &env, &["expert", "show", "Ops", "--global"], 0);
    assert!(
        shown_global.contains(&format!("\nId: {ops}\nRev: ")),
        "{shown_global}"
    );
    let by_id = expect(&d, &fakes, &env, &["expert", "show", &dana], 0);
    assert!(by_id.contains(&format!("\nId: {dana}\nRev: ")), "{by_id}");
}

/// The lines holding `needle` of every `experts.jsonl` under `root`, outside `.git`.
fn lines_with(root: &Path, needle: &str) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(root).expect("dir").flatten() {
        let p = e.path();
        if p.file_name().is_some_and(|f| f == ".git") {
            continue;
        }
        if p.is_dir() {
            n += lines_with(&p, needle);
        } else if p.file_name().is_some_and(|f| f == "experts.jsonl") {
            let text = std::fs::read_to_string(&p).expect("experts.jsonl");
            n += text.lines().filter(|l| l.contains(needle)).count();
        }
    }
    n
}

/// The `experts.jsonl` under `root`, outside `.git`, as the daemon's project tests find it.
#[cfg(unix)]
fn experts_file(root: &Path) -> Option<PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        if p.file_name().is_some_and(|n| n == ".git") {
            continue;
        }
        if p.is_dir() {
            if let Some(f) = experts_file(&p) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == "experts.jsonl") {
            return Some(p);
        }
    }
    None
}

/// The id of the expert `name` in the project `KEY`, from its list.
fn id_in_key(d: &Daemon, fakes: &Path, env: &[(&str, &str)], name: &str) -> String {
    let list = &["--json", "expert", "list", "--project", KEY];
    let rows: Value = serde_json::from_str(&expect(d, fakes, env, list, 0)).expect("json");
    let hit = rows
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["name"] == name);
    hit.expect("the expert")["id"]
        .as_str()
        .expect("id")
        .to_owned()
}

/// Makes the expert lines under `root` read-only with `on`, so a write to them fails.
#[cfg(unix)]
fn deny_experts(root: &Path, on: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let f = experts_file(root).expect("experts.jsonl");
    let set = |p: &Path, mode| {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).expect("chmod");
    };
    set(&f, if on { 0o400 } else { 0o644 });
    set(
        f.parent().expect("project dir"),
        if on { 0o500 } else { 0o755 },
    );
}

/// D10, R10.5: an add for two projects, one denied. The save prints each project and the key on
/// stderr, exits 54 and keeps the expert in the other project. Without the key the same add is
/// refused as taken. With the key it finishes, exit 0, and the expert is one, with the same id in
/// both projects.
#[cfg(unix)]
#[test]
fn partial_add_over_the_daemon_finishes_with_the_same_key() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _orca, _main) = common::start_world_two("expert-partial-add", |d, _| {
        let mut p = fixture("project.list.json");
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        p["projects"][1]["displayName"] = json!(beta);
        p["projects"][1]["sourceRepoIds"] = json!([common::SECOND_REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    until("beta served", || {
        pernix(&d, &fakes, &["project", "show", "--project", beta], &[])
            .status
            .code()
            == Some(0)
    });
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git_beta = format!("{beta}=on");
    let git_key = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Helper",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            beta,
            "--git",
            &git_beta,
        ],
        0,
    );
    let second = d.scratch.root.join("second");
    deny_experts(&second, true);
    let add = [
        "expert",
        "add",
        "Dana",
        "--about",
        "a",
        "--persona",
        "p",
        "--project",
        KEY,
        "--add-project",
        beta,
        "--git",
        git_key.as_str(),
        "--git",
        git_beta.as_str(),
    ];
    let keyed: Vec<&str> = ["--key", "partial-1"].into_iter().chain(add).collect();
    let o = pernix(&d, &fakes, &keyed, &env);
    deny_experts(&second, false);
    assert_eq!(
        o.status.code(),
        Some(54),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(
        String::from_utf8(o.stderr).expect("utf-8 stderr"),
        "Saved only in some projects.\nRun the same command again with --key partial-1.\n"
    );
    assert_eq!(
        String::from_utf8(o.stdout).expect("utf-8 stdout"),
        "project-1: added\nbeta: not saved: repo repo-1 could not be written. Pernix's log has the details.\nEveryone who can read the repo of project-1 can read this expert. You can turn this off later, but text that was committed can't be fully taken back.\n"
    );
    let kept: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    assert_eq!(
        kept.as_array()
            .expect("rows")
            .iter()
            .filter(|r| r["name"] == "Dana")
            .count(),
        1,
        "{kept}"
    );

    let clash = refused(&d, &fakes, &env, &add, 10);
    let id = id_in_key(&d, &fakes, &env, "Dana");
    let want = format!(
        "Another expert is already named \"Dana\" in project-1 (id {id}). Nothing was saved.\n"
    );
    assert_eq!(clash, want);

    assert_eq!(
        expect(&d, &fakes, &env, &keyed, 0),
        format!(
            "project-1: added\nbeta: added\nEveryone who can read the repo of project-1 can read this expert. You can turn this off later, but text that was committed can't be fully taken back.\nEveryone who can read the repo of {beta} can read this expert. You can turn this off later, but text that was committed can't be fully taken back.\n"
        )
    );

    let dana_id = |args: &[&str]| -> Value {
        let v: Value = serde_json::from_str(&expect(&d, &fakes, &env, args, 0)).expect("json");
        let hits: Vec<&Value> = v
            .as_array()
            .expect("rows")
            .iter()
            .filter(|r| r["name"] == "Dana")
            .collect();
        assert_eq!(hits.len(), 1, "{v}");
        hits[0]["id"].clone()
    };
    let id_kept = dana_id(&ex(&["--json", "expert", "list"]));
    let id_beta = dana_id(&["--json", "expert", "list", "--project", beta]);
    assert_eq!(id_kept, id_beta);
}

/// Two projects, both with a repo open here: `KEY` and `beta`.
fn two_world(tag: &str) -> (Daemon, PathBuf, PathBuf) {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _orca, main) = common::start_world_two(tag, |d, _| {
        let mut p = fixture("project.list.json");
        let first_two = p["projects"].as_array().expect("projects")[..2].to_vec();
        p["projects"] = json!(first_two);
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        p["projects"][1]["displayName"] = json!(beta);
        p["projects"][1]["sourceRepoIds"] = json!([common::SECOND_REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    until("beta served", || {
        pernix(&d, &fakes, &["project", "show", "--project", beta], &[])
            .status
            .code()
            == Some(0)
    });
    (d, fakes, main)
}

/// The run must fail with `code`; returns its stdout and stderr.
fn refused_both(
    d: &Daemon,
    fakes: &Path,
    env: &[(&str, &str)],
    args: &[&str],
    code: i32,
) -> (String, String) {
    let o = pernix(d, fakes, args, env);
    assert_eq!(
        o.status.code(),
        Some(code),
        "pernix {args:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (
        String::from_utf8(o.stdout).expect("utf-8 stdout"),
        String::from_utf8(o.stderr).expect("utf-8 stderr"),
    )
}

/// The one JSON body of a `--json` refusal on stdout: one line feed at its end, no other.
fn json_body(stdout: &str) -> Value {
    let body = stdout.strip_suffix('\n').expect("a line feed at the end");
    assert!(!body.contains('\n'), "one line: {stdout}");
    serde_json::from_str(body).expect("json")
}

/// D6, R12.3, R12.13, R13.3: a refused save with `--json` prints the daemon's error body on
/// stdout, one line; the text stays on stderr and the exit is as before. Without `--json` stdout
/// stays empty. A repeated key with another request prints its body too.
#[cfg(unix)]
#[test]
fn refused_saves_print_the_body_with_json() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, main) = two_world("expert-refused-json");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git_key = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "b",
            "--git",
            &git_key,
        ]),
        0,
    );
    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &ex(&[
            "--json",
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "b",
        ]),
        10,
    );
    let body = json_body(&out);
    assert_eq!(body["detail"]["expert-save"]["code"], "name-taken", "{out}");
    assert_eq!(
        body["detail"]["expert-save"]["projects"][0]["project"], KEY,
        "{out}"
    );
    let id = id_in_key(&d, &fakes, &env, "Dana");
    let want = format!(
        "Another expert is already named \"Dana\" in project-1 (id {id}). Nothing was saved.\n"
    );
    assert_eq!(err, want);
    let (plain_out, _) = refused_both(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "add", "Dana", "--about", "a", "--persona", "b"]),
        10,
    );
    assert_eq!(plain_out, "", "without --json stdout stays empty");

    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &[
            "--json",
            "expert",
            "edit",
            &id,
            "--git",
            &format!("{beta}=on"),
        ],
        10,
    );
    let body = json_body(&out);
    assert_eq!(
        body["detail"]["expert-save"]["code"], "not-in-project",
        "{out}"
    );
    assert_eq!(
        body["detail"]["expert-save"]["projects"][0]["project"], beta,
        "{out}"
    );
    assert_eq!(
        err,
        "The expert is no longer in beta. Nothing was saved. Add it with --add-project beta.\n"
    );

    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "edit", &id, "--rm-project", KEY],
        10,
    );
    let body = json_body(&out);
    assert_eq!(body["detail"]["expert-save"]["code"], "no-project", "{out}");
    assert!(
        err.contains(&format!("pernix expert rm {id} --all-projects")),
        "{err}"
    );

    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "edit", &id, "--add-project", "nowhere"],
        18,
    );
    let body = json_body(&out);
    assert_eq!(
        body["detail"]["expert-save"]["code"], "not-writable",
        "{out}"
    );
    assert_eq!(
        body["detail"]["expert-save"]["projects"][0]["project"], "nowhere",
        "{out}"
    );
    assert_eq!(
        body["detail"]["expert-save"]["projects"][0]["reason"]["code"], "project-not-here",
        "{out}"
    );
    assert!(err.ends_with("Nothing was saved.\n"), "{err}");

    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &[
            "--json",
            "expert",
            "add",
            "--global",
            "Frank",
            "--about",
            "a",
            "--persona",
            "b",
        ],
        10,
    );
    let body = json_body(&out);
    assert_eq!(
        body["detail"]["expert-save"]["code"], "no-new-global",
        "{out}"
    );
    assert_eq!(
        err,
        "New experts belong to projects. Choose them with --add-project <project>.\n"
    );

    deny_experts(&main, true);
    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &ex(&[
            "--json",
            "expert",
            "add",
            "Eve",
            "--about",
            "a",
            "--persona",
            "b",
            "--git",
            &git_key,
        ]),
        18,
    );
    deny_experts(&main, false);
    let body = json_body(&out);
    assert_eq!(
        body["detail"]["expert-save"]["code"], "nothing-saved",
        "{out}"
    );
    assert_eq!(
        body["detail"]["expert-save"]["projects"][0]["project"], KEY,
        "{out}"
    );
    assert_eq!(
        body["detail"]["expert-save"]["projects"][0]["reason"]["code"], "write-failed",
        "{out}"
    );
    assert!(err.starts_with("Nothing was saved.\n"), "{err}");

    expect(
        &d,
        &fakes,
        &env,
        &[
            "--key",
            "rep-1",
            "expert",
            "add",
            "Gina",
            "--about",
            "a",
            "--persona",
            "b",
            "--project",
            beta,
        ],
        0,
    );
    let (out, _) = refused_both(
        &d,
        &fakes,
        &env,
        &[
            "--key",
            "rep-1",
            "--json",
            "expert",
            "add",
            "Hal",
            "--about",
            "a",
            "--persona",
            "b",
            "--project",
            beta,
        ],
        10,
    );
    let body = json_body(&out);
    assert!(body["message"].as_str().is_some(), "{out}");
}

/// D10: `show` of an id no expert has is the unknown-expert line and exit 16, with a project or
/// with none. An expert whose name has the form of an id is still found by its name.
#[test]
fn show_of_an_unknown_id_says_so_with_or_without_a_project() {
    let (d, fakes) = world("expert-show-unknown-id");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let name = "pe_0123456789";
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            name,
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
        ],
        0,
    );
    let missing = "pe_fedcba9876";
    let want = format!("No expert with id {missing} on this computer.\n");
    assert_eq!(
        refused(&d, &fakes, &env, &["expert", "show", missing], 16),
        want
    );
    assert_eq!(
        refused(&d, &fakes, &env, &ex(&["expert", "show", missing]), 16),
        want
    );
    let by_name = expect(&d, &fakes, &env, &ex(&["expert", "show", name]), 0);
    assert!(by_name.starts_with(name), "{by_name}");
}

/// D10, R7.5 over the daemon: an edit that the repo of beta refuses leaves beta's copy behind.
/// `list --all` and `show` name that copy with "gets the last change later" and the daemon's
/// reason.
#[cfg(unix)]
#[test]
fn a_copy_left_behind_names_its_reason_over_the_daemon() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _orca, _main) = common::start_world_two("expert-behind", |d, _| {
        let mut p = fixture("project.list.json");
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        p["projects"][1]["displayName"] = json!(beta);
        p["projects"][1]["sourceRepoIds"] = json!([common::SECOND_REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    until("beta served", || {
        pernix(&d, &fakes, &["project", "show", "--project", beta], &[])
            .status
            .code()
            == Some(0)
    });
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git = format!("{KEY}=on");
    let git_beta = format!("{beta}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
            "--add-project",
            beta,
            "--git",
            &git,
            "--git",
            &git_beta,
        ],
        0,
    );
    let second = d.scratch.root.join("second");
    deny_experts(&second, true);
    let o = pernix(
        &d,
        &fakes,
        &ex(&["expert", "edit", "Dana", "--about", "changed"]),
        &env,
    );
    deny_experts(&second, false);
    assert_eq!(
        o.status.code(),
        Some(54),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );

    // The daemon names no repo for this write, so its whole sentence is the reason.
    let behind = format!(
        "{beta}: in git, gets the last change later: the repo could not be written. Pernix's log has the details"
    );
    let all = expect(&d, &fakes, &env, &["expert", "list", "--all"], 0);
    assert!(all.contains(&format!("\n    {behind}\n")), "{all}");
    let shown = expect(&d, &fakes, &env, &ex(&["expert", "show", "Dana"]), 0);
    assert!(
        shown.contains(&format!("\n  {behind}, changed by ")),
        "{shown}"
    );
}

/// expert-projects R2.9 (task 20): `assign` and `change --to` of a local expert print its text
/// after the result. An expert in git, a global one and `--json` print none of it.
#[test]
fn assign_of_a_local_expert_prints_the_r2_9_text() {
    let (d, fakes, _orca, main) = start_world_with("assign-local-note", |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Local DBA",
            "--about",
            "Schema",
            "--persona",
            "b",
        ]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Second DBA",
            "--about",
            "Tuning",
            "--persona",
            "b",
        ]),
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "add",
            "Git DBA",
            "--about",
            "Indexes",
            "--persona",
            "b",
            "--git",
            "on",
        ]),
        0,
    );
    web_add_global(&d, "g1", "Files", "Files.", "You know files.", &json!({}));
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
    let other = common::planned_in(
        &d,
        &fakes,
        "spike",
        "Other plan",
        "claude",
        "opus-5.5",
        "high",
        KEY,
    );
    let note = format!(
        "The expert itself is stored only on this computer. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of {KEY}.\n"
    );
    let local = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "assign",
            "Local DBA",
            "--item",
            &item,
            "--key",
            "n1",
        ]),
        0,
    );
    assert_eq!(
        local,
        format!("Assigned \"Local DBA\" to whole item on {item}\n{note}")
    );
    // The same key again: the same answer, the note once, and one assignment line.
    let again = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "assign",
            "Local DBA",
            "--item",
            &item,
            "--key",
            "n1",
        ]),
        0,
    );
    assert_eq!(again, local);
    assert_eq!(lines_with(&main, "\"line\":\"assigned\""), 1);
    let git = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert", "assign", "Git DBA", "--item", &item, "--key", "n2",
        ]),
        0,
    );
    assert_eq!(
        git,
        format!("Assigned \"Git DBA\" to whole item on {item}\n")
    );
    let global = expect(
        &d,
        &fakes,
        &env,
        &ex(&["expert", "assign", "Files", "--item", &item, "--key", "n3"]),
        0,
    );
    assert_eq!(
        global,
        format!("Assigned \"Files\" to whole item on {item}\n")
    );
    let changed = expect(
        &d,
        &fakes,
        &env,
        &ex(&[
            "expert",
            "change",
            "Git DBA",
            "--to",
            "Second DBA",
            "--item",
            &item,
            "--key",
            "n4",
        ]),
        0,
    );
    assert_eq!(
        changed,
        format!("Changed \"Git DBA\" to \"Second DBA\" for whole item on {item}\n{note}")
    );
    let json_out = expect(
        &d,
        &fakes,
        &env,
        &[
            "--json",
            "expert",
            "assign",
            "Local DBA",
            "--item",
            &other,
            "--key",
            "n5",
        ],
        0,
    );
    assert!(
        !json_out.contains("stored only on this computer"),
        "{json_out}"
    );
    serde_json::from_str::<Value>(&json_out).expect("json");
}

/// F1: `--json` on an id no expert has prints pernixd's error body on stdout, one line, and the
/// unknown-expert line on stderr with exit 16. Without `--json` stdout stays empty.
#[test]
fn unknown_id_with_json_prints_the_body() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _main) = two_world("expert-unknown-json");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let unknown = ProjectEventId::from_raw([9, 9, 9, 9, 9]).to_string();
    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "edit", &unknown, "--add-project", beta],
        16,
    );
    let body = json_body(&out);
    assert_eq!(body["kind"], "not-found", "{out}");
    assert_eq!(
        err,
        format!("No expert with id {unknown} on this computer.\n")
    );
    let (plain_out, _) = refused_both(
        &d,
        &fakes,
        &env,
        &["expert", "edit", &unknown, "--add-project", beta],
        16,
    );
    assert_eq!(plain_out, "", "without --json stdout stays empty");
}

/// F2: `--json` on a refused `edit --global` prints the daemon's error body on stdout, once; the
/// text stays on stderr and the exit is as before. Without `--json` stdout stays empty.
#[test]
fn global_edit_refusal_prints_the_body_with_json() {
    let (d, fakes, _orca, _main) = start_world_with("expert-global-json", |d, _| in_project(d));
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    web_add_global(
        &d,
        "g1",
        "Mongo DBA",
        "Documents",
        "You are a Mongo DBA.",
        &json!({}),
    );
    web_add_global(&d, "g2", "Eve", "Documents", "You are Eve.", &json!({}));
    let (out, err) = refused_both(
        &d,
        &fakes,
        &env,
        &[
            "--json",
            "expert",
            "edit",
            "Eve",
            "--global",
            "--name",
            "Mongo DBA",
        ],
        15,
    );
    let body = json_body(&out);
    assert_eq!(body["kind"], "bad-request", "{out}");
    assert_eq!(
        err, "bad-request: Another expert already has this name.\n",
        "{err}"
    );
    let (plain_out, _) = refused_both(
        &d,
        &fakes,
        &env,
        &["expert", "edit", "Eve", "--global", "--name", "Mongo DBA"],
        15,
    );
    assert_eq!(plain_out, "", "without --json stdout stays empty");
}

/// D10, R4.5 over the daemon: a whole removal that one project refuses exits 54 with the head and
/// the key, and prints no removal sentence: that sentence is for a complete save.
#[cfg(unix)]
#[test]
fn partial_whole_removal_exits_54_without_the_sentence() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _orca, _main) = common::start_world_two("expert-partial-rm", |d, _| {
        let mut p = fixture("project.list.json");
        p["projects"][0]["sourceRepoIds"] = json!([REPO]);
        p["projects"][1]["displayName"] = json!(beta);
        p["projects"][1]["sourceRepoIds"] = json!([common::SECOND_REPO]);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    });
    served(&d, &fakes);
    agents_until(&d, &fakes, "orca");
    until("beta served", || {
        pernix(&d, &fakes, &["project", "show", "--project", beta], &[])
            .status
            .code()
            == Some(0)
    });
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let git_beta = format!("{beta}=on");
    let git_key = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
            "--add-project",
            beta,
            "--git",
            git_key.as_str(),
            "--git",
            git_beta.as_str(),
        ],
        0,
    );
    let listed: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &ex(&["--json", "expert", "list"]),
        0,
    ))
    .expect("json");
    let id = listed[0]["id"].as_str().expect("id").to_owned();
    let second = d.scratch.root.join("second");
    deny_experts(&second, true);
    let o = pernix(
        &d,
        &fakes,
        &[
            "--key",
            "partial-rm-1",
            "expert",
            "rm",
            &id,
            "--all-projects",
        ],
        &env,
    );
    deny_experts(&second, false);
    assert_eq!(
        o.status.code(),
        Some(54),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(
        String::from_utf8(o.stderr).expect("utf-8 stderr"),
        "Saved only in some projects.\nRun the same command again with --key partial-rm-1.\n"
    );
    let out = String::from_utf8(o.stdout).expect("utf-8 stdout");
    assert!(!out.contains("keeps its copy"), "{out}");
    assert!(
        out.contains("beta: not removed: repo repo-1 could not be written."),
        "{out}"
    );
    assert!(out.contains("project-1: removed\n"), "{out}");
}

/// Review 2 N2 (expert-projects R12.8, D10): an unfinished save of an expert named by its name
/// ends with the repeat by its id. The rename is saved in `KEY`, `beta` is denied: exit 54, and
/// the repeat with the printed key and the id, in place of the name, finishes with exit 0.
#[cfg(unix)]
#[test]
fn partial_edit_by_name_repeats_with_the_id_and_finishes() {
    let beta = common::SECOND_PROJECT;
    let (d, fakes, _main) = two_world("expert-partial-by-name");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let kon = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Fred",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
            "--git",
            kon.as_str(),
        ],
        0,
    );
    let beta_on = format!("{beta}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Helper",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            beta,
            "--git",
            beta_on.as_str(),
        ],
        0,
    );
    let list: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--project", KEY],
        0,
    ))
    .expect("json");
    let id = list
        .as_array()
        .expect("rows")
        .iter()
        .find(|e| e["name"] == "Fred")
        .expect("Fred")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let on = format!("{beta}=on");
    let second = d.scratch.root.join("second");
    let first = [
        "--key",
        "n2-a",
        "expert",
        "edit",
        "Fred",
        "--name",
        "Freda",
        "--project",
        KEY,
        "--add-project",
        beta,
        "--git",
        on.as_str(),
    ];
    deny_experts(&second, true);
    let o = pernix(&d, &fakes, &first, &env);
    deny_experts(&second, false);
    assert_eq!(
        o.status.code(),
        Some(54),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let err = String::from_utf8(o.stderr).expect("utf-8 stderr");
    let last = err.lines().last().expect("a last line");
    let printed =
        format!("Run the same command again with --key n2-a and {id} in place of the name.");
    assert_eq!(last, printed, "{err}");
    let again = [
        "--key",
        "n2-a",
        "expert",
        "edit",
        id.as_str(),
        "--name",
        "Freda",
        "--project",
        KEY,
        "--add-project",
        beta,
        "--git",
        on.as_str(),
    ];
    expect(&d, &fakes, &env, &again, 0);
}

/// R12.2: `edit` by name with only `--effort` takes the agent unit from the newest text of the
/// expert, not from the copy of the project named, which is behind (its rename was refused there).
#[cfg(unix)]
#[test]
fn edit_by_name_of_a_copy_that_is_behind_keeps_the_newest_model() {
    let beta = common::SECOND_PROJECT;
    let (mut d, fakes, _m) = two_world("edit-name-behind");
    let fm = foreman_env(&d);
    let env = env_ref(&fm);
    let bon = format!("{beta}=on");
    let kon = format!("{KEY}=on");
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Rita",
            "--about",
            "r",
            "--persona",
            "r",
            "--project",
            beta,
            "--git",
            &bon,
        ],
        0,
    );
    expect(
        &d,
        &fakes,
        &env,
        &[
            "expert",
            "add",
            "Dana",
            "--about",
            "a",
            "--persona",
            "p",
            "--project",
            KEY,
            "--add-project",
            beta,
            "--git",
            &kon,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
            "--effort",
            "medium",
        ],
        0,
    );
    let id = id_in_key(&d, &fakes, &env, "Dana");
    let second = d.scratch.root.join("second");
    let away = d.scratch.root.join("second-away");
    d.stop();
    std::fs::rename(&second, &away).expect("away");
    d.start();
    served(&d, &fakes);
    pernix(
        &d,
        &fakes,
        &[
            "expert",
            "edit",
            &id,
            "--name",
            "Rita",
            "--model",
            "sonnet-5.5",
            "--effort",
            "low",
        ],
        &env,
    );
    d.stop();
    std::fs::rename(&away, &second).expect("back");
    d.start();
    served(&d, &fakes);
    until("all readable", || {
        let o = pernix(&d, &fakes, &["--json", "expert", "list", "--all"], &env);
        serde_json::from_slice::<Value>(&o.stdout).is_ok_and(|v| v["unreadable"] == json!([]))
    });
    pernix(
        &d,
        &fakes,
        &[
            "expert",
            "edit",
            "Dana",
            "--effort",
            "high",
            "--project",
            beta,
        ],
        &env,
    );
    let v: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &env,
        &["--json", "expert", "list", "--all"],
        0,
    ))
    .expect("json");
    let e = v["experts"]
        .as_array()
        .expect("experts")
        .iter()
        .find(|e| e["id"] == id.as_str())
        .expect("Dana");
    assert_eq!(
        (&e["model"], &e["effort"]),
        (&json!("sonnet-5.5"), &json!("high")),
        "{e}"
    );
}
