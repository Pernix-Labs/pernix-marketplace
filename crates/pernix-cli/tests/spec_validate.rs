//! `pernix spec validate` (spec-engine C9; R3.1-R3.4): every issue, the old summary, exit 30 when
//! invalid; agent hints against the daemon's matrix, offline still validates; no write, no Orca.

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use common::support::Daemon;
use common::{env_ref, expect, fm_env, pernix, run_pernix, start_world};
use pernix_model::wire::TasksCheck;

const VALID: &str =
    "# Tasks\n\n- [ ] 1 a\n  - Files: a.rs\n- [ ] 2 b\n  - Deps: 1\n  - Agent: claude\n";
const INVALID: &str = "- [ ] 1 a\n  - Deps: 7\n- [ ] 1 b\n";

fn plan(d: &Daemon, name: &str, text: &str) -> PathBuf {
    let p = d.scratch.root.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

fn run(d: &Daemon, fakes: &Path, args: &[&str]) -> (i32, String, String) {
    let o = pernix(d, fakes, args, &[]);
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// R3.1: `ERROR:` / `WARN:` lines, then `OK: N task(s), max depth D.`; invalid exits 30.
#[test]
fn plain_output_and_exit() {
    let (d, fakes, _, _) = start_world("spec-validate-plain");
    let ok = plan(&d, "ok.md", VALID);
    let out = expect(
        &d,
        &fakes,
        &[],
        &["spec", "validate", ok.to_str().unwrap()],
        0,
    );
    assert_eq!(out, "OK: 2 task(s), max depth 2.\n");

    let bad = plan(&d, "bad.md", INVALID);
    let (code, out, err) = run(&d, &fakes, &["spec", "validate", bad.to_str().unwrap()]);
    assert_eq!(code, 30, "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines.len() >= 3, "{out}");
    assert!(
        lines[..lines.len() - 1]
            .iter()
            .all(|l| l.starts_with("ERROR: ")),
        "{out}"
    );
    assert!(out.contains("duplicate"), "{out}");
    assert!(out.contains("unknown dep 7"), "{out}");
    assert_eq!(
        *lines.last().unwrap(),
        format!("INVALID: {} error(s).", lines.len() - 1)
    );

    // One All tasks section before the tasks passes; a second one is an issue.
    let all = format!("## All tasks\n- Gate: x\n\n{VALID}");
    let ok = plan(&d, "all.md", &all);
    let out = expect(
        &d,
        &fakes,
        &[],
        &["spec", "validate", ok.to_str().unwrap()],
        0,
    );
    assert_eq!(out, "OK: 2 task(s), max depth 2.\n");
    let twice = plan(&d, "twice.md", &format!("{all}## All tasks\nmore\n"));
    let (code, out, err) = run(&d, &fakes, &["spec", "validate", twice.to_str().unwrap()]);
    assert_eq!(code, 30, "{err}");
    assert!(
        out.contains("ERROR: line 11: All tasks section must come once, before the first task"),
        "{out}"
    );

    // A deep chain warns but passes.
    let mut chain = String::new();
    for i in 1..=12 {
        let _ = writeln!(chain, "- [ ] {i} t");
        if i > 1 {
            let _ = writeln!(chain, "  - Deps: {}", i - 1);
        }
    }
    let deep = plan(&d, "deep.md", &chain);
    let out = expect(
        &d,
        &fakes,
        &[],
        &["spec", "validate", deep.to_str().unwrap()],
        0,
    );
    assert!(out.starts_with("WARN: dep-chain depth 12"), "{out}");
    assert!(out.ends_with("OK: 12 task(s), max depth 12.\n"), "{out}");

    // Unreadable file: exit 5.
    let (code, _, err) = run(&d, &fakes, &["spec", "validate", "/nonexistent/tasks.md"]);
    assert_eq!(code, 5, "{err}");
}

/// R3.2: `--json` decodes to the generated `TasksCheck`.
#[test]
fn json_decodes() {
    let (d, fakes, _, _) = start_world("spec-validate-json");
    let bad = plan(&d, "bad.md", INVALID);
    let o = pernix(
        &d,
        &fakes,
        &["--json", "spec", "validate", bad.to_str().unwrap()],
        &[],
    );
    assert_eq!(o.status.code(), Some(30));
    let v = roundtrip!(TasksCheck, String::from_utf8(o.stdout).unwrap());
    assert_eq!(v["tasks"], 2);
    assert!(v["issues"][0]["level"] == "error", "{v}");
    let ok = plan(&d, "ok.md", VALID);
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--json", "spec", "validate", ok.to_str().unwrap()],
        0,
    );
    let v = roundtrip!(TasksCheck, out);
    assert_eq!(
        (v["tasks"].as_u64(), v["depth"].as_u64()),
        (Some(2), Some(2))
    );
}

/// R3.3: hints are checked against the daemon's matrix; with no daemon the plan still
/// validates, with the offline warning.
#[test]
fn offline_still_validates() {
    let (d, fakes, _, _) = start_world("spec-validate-offline");
    let unknown = plan(&d, "unknown.md", "- [ ] 1 a\n  - Agent: nobody\n");
    let (code, out, _) = run(&d, &fakes, &["spec", "validate", unknown.to_str().unwrap()]);
    assert_eq!(code, 30, "{out}");
    assert!(
        out.starts_with("ERROR: ") && out.contains("nobody"),
        "{out}"
    );

    let ok = plan(&d, "ok.md", VALID);
    let none = d.scratch.root.join("no-daemon");
    let home = d.scratch.root.join("home");
    let o = run_pernix(
        &none,
        &home,
        &fakes,
        &["spec", "validate", ok.to_str().unwrap()],
        &[],
        b"",
    );
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "WARN: agent hints checked for syntax only: no agent matrix (offline)\n\
         OK: 2 task(s), max depth 2.\n"
    );
    let o = run_pernix(
        &none,
        &home,
        &fakes,
        &["spec", "validate", unknown.to_str().unwrap()],
        &[],
        b"",
    );
    assert_eq!(o.status.code(), Some(0), "offline: syntax only");
}

/// R3.4: validate writes nothing and makes no Orca call, even with `orca` injected.
#[test]
fn read_only() {
    let (d, fakes, orca, _) = start_world("spec-validate-ro");
    let dir = d.scratch.root.join("plan");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("tasks.md");
    std::fs::write(&p, INVALID).unwrap();
    let board = expect(&d, &fakes, &[], &["--json", "item", "list"], 0);
    let env = fm_env(&d, Some(&orca));
    for json in [false, true] {
        let mut args = vec!["spec", "validate", p.to_str().unwrap()];
        if json {
            args.insert(0, "--json");
        }
        let o = pernix(&d, &fakes, &args, &env_ref(&env));
        assert_eq!(o.status.code(), Some(30));
    }
    assert_eq!(std::fs::read_to_string(&p).unwrap(), INVALID);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    assert!(
        !orca.parent().unwrap().join("fake-orca.log").exists(),
        "orca ran"
    );
    assert_eq!(
        expect(&d, &fakes, &[], &["--json", "item", "list"], 0),
        board
    );
}
