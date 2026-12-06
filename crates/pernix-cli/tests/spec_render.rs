//! `pernix spec render` (spec-engine C9, D10; R6.5, R6.7): item specs from the daemon with the
//! repo standards, phase specs locally with the cwd's git top standards; nothing changes.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::{env_ref, expect, fm_env, materialized, orca_calls, show};

const STANDARDS: &str = "- keep commits small\n";
const FOLD: &str = "\nSTANDARDS (human feedback \u{2014} binding):\n- keep commits small\n";

fn write_standards(root: &Path, text: &str) {
    let dir = root.join(".claude").join("orca-spec");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("standards.md"), text).unwrap();
}

/// `pernix spec render --phase …` run in `cwd`, cleared env, no data dir.
fn phase(cwd: &Path, home: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_pernix"))
        .args([
            "--data-dir",
            home.join("no-daemon").to_str().unwrap(),
            "spec",
            "render",
        ])
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("HOME", home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// R6.5: non-blank standards end every rendered spec; blank ones add nothing.
#[test]
fn standards_folded() {
    let (d, fakes, _, main, id) = materialized("spec-render-std");
    let impl_spec = || expect(&d, &fakes, &[], &["spec", "render", &id, "1"], 0);
    assert!(!impl_spec().contains("STANDARDS"), "no file yet");
    write_standards(&main, STANDARDS);
    assert!(impl_spec().ends_with(FOLD), "{}", impl_spec());
    let s = "ab".repeat(20);
    let verify = expect(
        &d,
        &fakes,
        &[],
        &["spec", "render", &id, "1", "--verify", "--sha", &s],
        0,
    );
    assert!(verify.ends_with(FOLD), "{verify}");
    write_standards(&main, " \n\n");
    assert!(!impl_spec().contains("STANDARDS"), "blank file folded");

    // Phase specs: the standards of the cwd's git top, from any subdir.
    let repo = d.scratch.root.join("arch");
    let sub = repo.join("docs").join("specs");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(&sub).unwrap();
    write_standards(&repo, STANDARDS);
    let home = d.scratch.root.join("home");
    for p in ["requirements", "design", "test-cases", "dag", "closeout"] {
        let (code, out, err) = phase(&sub, &home, &["--phase", p, "--spec-dir", "docs/specs/x"]);
        assert_eq!(code, 0, "{err}");
        assert!(out.ends_with(FOLD), "{p}: {out}");
        if p == "test-cases" {
            assert!(
                out.contains("Deliver: docs/specs/x/test-cases.md."),
                "{out}"
            );
        }
    }
    write_standards(&repo, "");
    let (_, out, err) = phase(
        &sub,
        &home,
        &["--phase", "dag", "--spec-dir", "docs/specs/x"],
    );
    assert!(!out.contains("STANDARDS") && err.is_empty(), "{out}{err}");
}

/// R6.7: render prints the spec to stdout and changes nothing; refusals keep the rule text.
#[test]
fn render_prints_only() {
    let (d, fakes, orca, _, id) = materialized("spec-render-only");
    let before = show(&d, &fakes, &id);
    let env = fm_env(&d, Some(&orca));
    let env = env_ref(&env);
    let out = expect(&d, &fakes, &env, &["spec", "render", &id, "2"], 0);
    assert!(out.contains("- [ ] 2 Second\n"), "{out}");
    assert!(out.contains(&format!("Pernix item {id}")), "{out}");
    let s = "cd".repeat(20);
    let out = expect(
        &d,
        &fakes,
        &env,
        &[
            "spec",
            "render",
            &id,
            "1",
            "--verify",
            "--sha",
            &s,
            "--note",
            "see a & b",
        ],
        0,
    );
    assert!(out.contains(&s) && out.contains("see a & b"), "{out}");
    let o = common::pernix(
        &d,
        &fakes,
        &["spec", "render", &id, "3", "--verify", "--sha", &s],
        &env,
    );
    assert_eq!(o.status.code(), Some(10));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        format!("rule: coord 3 of {id} has Verify: none; nothing to verify\n")
    );
    let o = common::pernix(&d, &fakes, &["spec", "render", &id, "9"], &env);
    assert_eq!(o.status.code(), Some(10));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        format!("rule: {id} has no coord 9\n")
    );
    let home = d.scratch.root.join("home");
    let tpl = d.scratch.root.join("tpl");
    let (code, out, err) = phase(
        &d.scratch.root,
        &home,
        &[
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
        out.contains(&format!("Templates: {}. Frontmatter", tpl.display())),
        "{out}"
    );
    assert!(!out.contains("docs/specs/_templates/"), "{out}");
    let (code, out, err) = phase(
        &d.scratch.root,
        &home,
        &["--phase", "dag", "--spec-dir", "docs/specs/x"],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(
            "MUST pass before pending-review flip: pernix spec validate docs/specs/x/tasks.md"
        ),
        "{out}"
    );
    assert_eq!(show(&d, &fakes, &id)["history"], before["history"]);
    assert!(orca_calls(&orca).is_empty());
}
