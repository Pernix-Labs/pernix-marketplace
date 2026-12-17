//! Prompt render (spec-engine R5.6, R6.1-R6.4, R6.6). Goldens in `tests/fixtures/render/`;
//! regenerate with `PERNIX_BLESS=1 cargo test -p pernix-rules --test tasks_render`.

use pernix_model::{AttachmentId, GitSha, ItemId, TaskId, text::parse_task_id};
use pernix_rules::dag::spec_hash;
use pernix_rules::render::{
    Ctx, Phase, VerifyNone, impl_spec, phase_spec, rework_spec, role_text, task_block, verify_spec,
};
use pernix_rules::tasks::{Task, parse};

const PLAN: &str = "\
- [ ] 1 Base
  - Files: src/base.rs

- [x] 2.1 Parser: tokens and lines
  - Deps: 1
  - Files: src/parse.rs, tests/parse.rs
  - Agent: claude:opus-5.5:high
  - Purpose: line-based parser, borrowed input.
  - Tests: `parse_ok`, `parse_err`.
      indented detail kept verbatim
  - Verify: standard

- [ ] 3 Custom check
  - Deps: 2.1
  - Verify: run `cargo test -p x` and confirm the bench is under 5 ms
  - Isolation: worktree
  - Purpose: tune.

- [ ] 4 Docs only
  - Verify: none
";

const STANDARDS: &str = "# Worker standards\n- Keep commits small.\n";

fn ctx(standards: Option<&str>) -> Ctx<'_> {
    Ctx {
        item: ItemId::from_raw([1, 2, 3, 4, 5]),
        title: "Spec engine",
        requirements: Some(AttachmentId::from_raw([9, 9, 9, 9, 1])),
        design: Some(AttachmentId::from_raw([9, 9, 9, 9, 2])),
        standards,
        all_tasks: None,
    }
}

fn task<'a>(tasks: &'a [Task<'a>], coord: &str) -> &'a Task<'a> {
    tasks.iter().find(|t| t.coord == coord).unwrap()
}

fn sha() -> GitSha {
    GitSha::parse(&"ab".repeat(20)).unwrap()
}

fn golden(name: &str, got: &str) {
    let path = format!(
        "{}/tests/fixtures/render/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PERNIX_BLESS").is_some() {
        std::fs::write(&path, got).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert_eq!(got, want, "{name} differs from {path}");
}

fn render(f: impl FnOnce(&mut String)) -> String {
    let mut s = String::new();
    f(&mut s);
    s
}

#[test]
fn ticks_do_not_drift() {
    let ticked = PLAN.replace("- [ ] ", "- [x] ");
    let unticked = PLAN.replace("- [x] ", "- [ ] ");
    let (a, b) = (parse(&ticked), parse(&unticked));
    let deps: [TaskId; 1] = [parse_task_id("task_00000000000a").unwrap()];
    for (x, y) in a.tasks.iter().zip(&b.tasks) {
        assert!(x.ticked && !y.ticked);
        let (sx, sy) = (
            render(|o| impl_spec(x, &ctx(None), o)),
            render(|o| impl_spec(y, &ctx(None), o)),
        );
        assert_eq!(sx, sy);
        assert_eq!(spec_hash(&sx, &deps), spec_hash(&sy, &deps));
        assert!(sx.contains(&format!("- [ ] {} ", x.coord)));
    }
    // Spec text and dep ids both feed the hash.
    let s = render(|o| impl_spec(&a.tasks[0], &ctx(None), o));
    assert_ne!(spec_hash(&s, &deps), spec_hash(&s, &[]));
    assert_ne!(spec_hash(&s, &[]), spec_hash(&format!("{s} "), &[]));
}

#[test]
fn impl_spec_golden() {
    let p = parse(PLAN);
    let s = render(|o| impl_spec(task(&p.tasks, "2.1"), &ctx(Some(STANDARDS)), o));
    golden("impl", &s);
    assert!(s.starts_with("ROLE: impl worker."));
    assert!(s.contains("TASK:\n- [ ] 2.1 Parser: tokens and lines\n  - Deps: 1\n"));
    assert!(s.ends_with(
        "\nSTANDARDS (human feedback — binding):\n# Worker standards\n- Keep commits small.\n"
    ));
}

#[test]
fn verify_spec_golden() {
    let p = parse(PLAN);
    let s = render(|o| {
        verify_spec(
            task(&p.tasks, "2.1"),
            &ctx(None),
            &sha(),
            Some("fixed the tokenizer"),
            o,
        )
        .unwrap();
    });
    golden("verify", &s);
    assert!(s.contains(&format!("git show {}", sha())));
    assert!(s.contains("Check: acceptance met"));
    let s = render(|o| {
        verify_spec(task(&p.tasks, "3"), &ctx(Some(STANDARDS)), &sha(), None, o).unwrap()
    });
    golden("verify-custom", &s);
    assert!(s.contains("Verify instruction (replaces standard): run `cargo test -p x`"));
    assert!(!s.contains("Impl note"));
    let mut out = String::new();
    assert_eq!(
        verify_spec(task(&p.tasks, "4"), &ctx(None), &sha(), None, &mut out),
        Err(VerifyNone)
    );
}

#[test]
fn rework_spec_golden() {
    let p = parse(PLAN);
    let t = task(&p.tasks, "3");
    let requests = "1. src/x.rs:12 handle the empty case\n2. add a test\n\n";
    let s = render(|o| rework_spec(t, &ctx(Some(STANDARDS)), 2, requests, o));
    golden("rework", &s);
    let imp = render(|o| impl_spec(t, &ctx(Some(STANDARDS)), o));
    assert!(s.starts_with(imp.trim_end_matches('\n')));
    assert!(s.ends_with(
        "\n\nREWORK 2 — verifier change requests (fix ALL, same rules as original task):\n1. src/x.rs:12 handle the empty case\n2. add a test\n"
    ));
}

#[test]
fn phase_specs_golden() {
    let dir = "docs/specs/2026-01-01-example";
    for (phase, goal) in [
        (Phase::Requirements, Some("Add the thing.\nKeep it small.")),
        (Phase::Design, None),
        (Phase::TestCases, None),
        (Phase::Dag, None),
        (Phase::Closeout, Some("Close it.")),
    ] {
        let standards = (phase == Phase::Closeout).then_some(STANDARDS);
        let s = render(|o| phase_spec(phase, dir, None, goal, standards, o));
        golden(&format!("phase-{}", phase.as_str()), &s);
        assert!(s.contains("Never run pernix doc commands: the coordinator uploads and submits."));
        assert_eq!(Phase::parse(phase.as_str()), Some(phase));
    }
    let dag = render(|o| phase_spec(Phase::Dag, dir, None, None, None, o));
    assert!(dag.contains(
        "MUST pass before pending-review flip: pernix spec validate docs/specs/2026-01-01-example/tasks.md"
    ));
    assert!(dag.contains("Agent: any | <agent>[:<model-id>[:<effort>]]"));
    assert!(!dag.contains(".sh"), "no plugin script paths (DV8)");
    let close = render(|o| phase_spec(Phase::Closeout, dir, None, None, None, o));
    assert!(close.contains("\n1. docs/architecture/") && close.contains("\n3. Stale sweep"));
    assert!(!close.contains("Rules: write ONLY"));
}

#[test]
fn doc_phases_carry_their_role_definition() {
    let dir = "docs/specs/2026-01-01-example";
    for (phase, role) in [
        (Phase::Requirements, "ROLE: product."),
        (Phase::Design, "ROLE: architect."),
        (Phase::TestCases, "ROLE: QA."),
        (Phase::Dag, "ROLE: team lead."),
    ] {
        let body = role_text(phase).unwrap_or_else(|| panic!("{phase:?}: no role body"));
        assert!(body.starts_with(role) && body.ends_with('\n'), "{body}");
        assert!(!body.contains("---"), "frontmatter left in {phase:?}");
        let s = render(|o| phase_spec(phase, dir, None, None, None, o));
        assert!(s.starts_with(body), "{phase:?}");
    }
    assert_eq!(role_text(Phase::Closeout), None);
}

#[test]
fn deterministic_and_pinned_version() {
    let p = parse(PLAN);
    let t = task(&p.tasks, "2.1");
    let a = render(|o| impl_spec(t, &ctx(Some(STANDARDS)), o));
    let b = render(|o| impl_spec(t, &ctx(Some(STANDARDS)), o));
    assert_eq!(a, b);
    // Output is a function of the task block and the context only: a later revision of
    // the Tasks doc renders differently, the pinned one stays byte-identical.
    let revised = PLAN.replace("borrowed input.", "borrowed input, no copies.");
    let q = parse(&revised);
    let c = render(|o| impl_spec(task(&q.tasks, "2.1"), &ctx(Some(STANDARDS)), o));
    assert_ne!(a, c);
    let again = parse(PLAN);
    assert_eq!(
        a,
        render(|o| impl_spec(task(&again.tasks, "2.1"), &ctx(Some(STANDARDS)), o))
    );
    // Blank standards add nothing.
    let none = render(|o| impl_spec(t, &ctx(None), o));
    assert_eq!(none, render(|o| impl_spec(t, &ctx(Some(" \n\t\n")), o)));
    assert!(!none.contains("STANDARDS"));
    // task_block alone: normalized marker, fields, verbatim body.
    let block = render(|o| task_block(t, o));
    assert_eq!(
        block,
        "- [ ] 2.1 Parser: tokens and lines\n  - Deps: 1\n  - Files: src/parse.rs, tests/parse.rs\n  - Agent: claude:opus-5.5:high\n  - Purpose: line-based parser, borrowed input.\n  - Tests: `parse_ok`, `parse_err`.\n      indented detail kept verbatim\n  - Verify: standard\n"
    );
}

const ALL_PLAN: &str = "\
---
status: approved
---
# Tasks

## All tasks

- Gate: `cargo test -p x` green.
### Env
- Scratch HOME only.

- [ ] 1 Base
  - Files: src/base.rs
  - Verify: run the gate
";

#[test]
fn all_tasks_golden() {
    let p = parse(ALL_PLAN);
    let all = p.all_tasks.unwrap();
    let t = &p.tasks[0];
    let c = Ctx {
        all_tasks: Some(all),
        ..ctx(Some(STANDARDS))
    };
    let fold = "\nALL TASKS (spec-wide, binding):\n- Gate: `cargo test -p x` green.\n### Env\n- Scratch HOME only.\n\nSTANDARDS";
    let imp = render(|o| impl_spec(t, &c, o));
    golden("impl-all-tasks", &imp);
    assert!(imp.contains(&format!("  - Verify: run the gate\n{fold}")));
    let ver = render(|o| verify_spec(t, &c, &sha(), None, o).unwrap());
    golden("verify-all-tasks", &ver);
    assert!(ver.contains(fold));
    let rew = render(|o| rework_spec(t, &c, 1, "1. fix it", o));
    golden("rework-all-tasks", &rew);
    assert!(rew.contains(fold) && rew.ends_with("1. fix it\n"));
    // Blank or absent adds nothing.
    let none = render(|o| impl_spec(t, &ctx(Some(STANDARDS)), o));
    let blank = Ctx {
        all_tasks: Some(" \n"),
        ..ctx(Some(STANDARDS))
    };
    assert_eq!(none, render(|o| impl_spec(t, &blank, o)));
    assert!(!none.contains("ALL TASKS"));
}

#[test]
fn phase_spec_templates() {
    let dir = "docs/specs/2026-01-01-example";
    let tpl = "/skills/pernix-coordinator/templates";
    let s = render(|o| phase_spec(Phase::Requirements, dir, Some(tpl), None, None, o));
    golden("phase-requirements-templates", &s);
    assert!(s.contains(&format!("Templates: {tpl}. Frontmatter")));
    assert!(!s.contains("docs/specs/_templates/"));
}
