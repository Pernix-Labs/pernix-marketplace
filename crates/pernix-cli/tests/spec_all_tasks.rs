//! P4 integration (R7.2-R7.7): `pernix spec validate` on a tasks.md with an All tasks section and
//! `pernix spec render --phase design --templates <dir>`, both with no daemon, cleared env and a
//! scratch HOME.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::support::Scratch;

const TASKS: &str = "---\nstatus: draft\n---\n# Tasks\n\n## All tasks\n\n- Gate: cargo test --workspace\n\n### Env\n\nfakes only\n\n- [ ] 1 a\n  - Files: a.rs\n- [ ] 2 b\n  - Deps: 1\n";

fn pernix(root: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_pernix"))
        .arg("--data-dir")
        .arg(root.join("no-daemon"))
        .args(args)
        .current_dir(root)
        .env_clear()
        .env("HOME", root.join("home"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn validate_all_tasks_section() {
    let s = Scratch::new("all-tasks-validate");
    let root = &s.root;
    let ok = root.join("tasks.md");
    std::fs::write(&ok, TASKS).unwrap();
    let (code, out, err) = pernix(root, &["spec", "validate", ok.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.ends_with("OK: 2 task(s), max depth 2.\n"), "{out}");

    let late = root.join("late.md");
    std::fs::write(&late, format!("{TASKS}## All tasks\nmore\n")).unwrap();
    let (code, out, err) = pernix(root, &["spec", "validate", late.to_str().unwrap()]);
    assert_eq!(code, 30, "{out}{err}");
    assert!(
        out.contains("All tasks section must come once, before the first task"),
        "{out}"
    );
}

#[test]
fn render_design_with_templates() {
    let s = Scratch::new("all-tasks-render");
    let root = &s.root;
    let tpl = root.join("tpl");
    let (code, out, err) = pernix(
        root,
        &[
            "spec",
            "render",
            "--phase",
            "design",
            "--spec-dir",
            "docs/specs/x",
            "--templates",
            tpl.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!("Templates: {}.", tpl.display())),
        "{out}"
    );
    assert!(!out.contains("docs/specs/_templates/"), "{out}");
    // The dir is printed as given; render does no filesystem check.
    assert!(!tpl.exists());
}
