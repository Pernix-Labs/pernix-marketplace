//! Tasks parser (spec-engine R1.1-R1.5, R1.7).

use pernix_model::IssueLevel;
use pernix_rules::tasks::{Line, parse, parse_bytes};

const PLAN: &str = "\
---
status: approved
---

# Tasks

<!--
  - [ ] 9 example inside a comment is not a task
-->

- [ ] 1 First task
  - Deps:
  - Files: src/a.rs, src/b.rs
  - Agent: claude:opus-5.5:high
  - Purpose: build it
    continuation line
  - Verify: standard
  - Files: ignored.rs

- [ ] 2. Second task
  - Deps: 1.
  - Isolation: worktree
  - Verify: none
prose ends the task
  - orphan indented line

## Heading
- [ ] 3 Third
  - Deps: 1, 2
";

#[test]
fn fields_body_and_order() {
    let p = parse(PLAN);
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let coords: Vec<&str> = p.tasks.iter().map(|t| t.coord).collect();
    assert_eq!(coords, ["1", "2", "3"]);
    let t = &p.tasks[0];
    assert_eq!(t.title, "First task");
    assert!(t.deps.is_empty());
    assert_eq!(t.files, ["src/a.rs", "src/b.rs"], "first Files wins");
    assert_eq!(t.agent, Some("claude:opus-5.5:high"));
    assert_eq!(t.verify, Some("standard"));
    assert_eq!(
        t.lines,
        [
            Line::Field("Deps", ""),
            Line::Field("Files", "src/a.rs, src/b.rs"),
            Line::Field("Agent", "claude:opus-5.5:high"),
            Line::Body("  - Purpose: build it"),
            Line::Body("    continuation line"),
            Line::Field("Verify", "standard"),
            Line::Field("Files", "ignored.rs"),
        ]
    );
    let t = &p.tasks[1];
    assert_eq!((t.coord, t.title), ("2", "Second task"));
    assert_eq!(t.deps, ["1"], "one trailing dot stripped");
    assert_eq!((t.isolation, t.verify), (Some("worktree"), Some("none")));
    assert_eq!(t.lines.len(), 3, "prose ended the task: {:?}", t.lines);
    assert_eq!(p.tasks[2].deps, ["1", "2"]);
}

#[test]
fn coord_rules_and_line_numbers() {
    let src = "- [ ] 1 ok\n- [ ] a bad\n\n- [ ] 1.a bad\n- [ ]\n- [ ] 2.10. ok\n- [ ] 1..2 bad\n";
    let p = parse(src);
    let coords: Vec<&str> = p.tasks.iter().map(|t| t.coord).collect();
    assert_eq!(coords, ["1", "2.10"]);
    assert_eq!(p.tasks[1].line, 6);
    let lines: Vec<Option<u32>> = p.issues.iter().map(|i| i.line).collect();
    assert_eq!(lines, [Some(2), Some(4), Some(5), Some(7)]);
    assert!(p.issues.iter().all(|i| i.level == IssueLevel::Error));
    assert!(
        p.issues[0]
            .message
            .starts_with("line 2: task line lacks numeric coord: - [ ] a bad"),
        "{:?}",
        p.issues[0]
    );
    let long = format!("- [ ] {} too long\n", "1".repeat(33));
    assert_eq!(parse(&long).issues.len(), 1);
    // Body lines after a bad task line belong to no task.
    let p = parse("- [ ] x\n  - Deps: 1\n");
    assert!(p.tasks.is_empty());
}

#[test]
fn ticked_boxes_accepted() {
    let p = parse("- [x] 1 done\n- [X] 2 done too\n- [ ] 3 open\n- [-] 4 bad\n- [xx] 5 bad\n");
    let got: Vec<(&str, bool)> = p.tasks.iter().map(|t| (t.coord, t.ticked)).collect();
    assert_eq!(got, [("1", true), ("2", true), ("3", false)]);
    assert_eq!(p.issues.len(), 2);
    assert!(p.issues[0].message.contains("task marker"));
    let a = parse("- [x] 1 t\n  - Files: a\n");
    let b = parse("- [ ] 1 t\n  - Files: a\n");
    assert_eq!(a.tasks[0].lines, b.tasks[0].lines);
    assert_eq!(a.tasks[0].title, b.tasks[0].title);
}

#[test]
fn coords_compare_as_strings() {
    let p = parse("- [ ] 2.1 a\n- [ ] 2.10 b\n  - Deps: 2.1\n- [ ] 2.01 c\n");
    let coords: Vec<&str> = p.tasks.iter().map(|t| t.coord).collect();
    assert_eq!(coords, ["2.1", "2.10", "2.01"]);
    assert_eq!(p.tasks[1].deps, ["2.1"]);
    let check = pernix_rules::tasks::validate(&p, None);
    assert_eq!(check.errors(), 0, "{:?}", check.issues);
    // 2.10 and 2.1 are different coords, so no duplicate; a dep on 2.100 is unknown.
    let p = parse("- [ ] 2.1 a\n- [ ] 2.10 b\n  - Deps: 2.100\n");
    let check = pernix_rules::tasks::validate(&p, None);
    assert!(
        check
            .issues
            .iter()
            .any(|i| &*i.message == "task 2.10: unknown dep 2.100")
    );
}

#[test]
fn crlf_bom_utf8() {
    let lf = "- [ ] 1 t\n  - Deps: \n  - body\n";
    let crlf = format!("\u{feff}{}", lf.replace('\n', "\r\n"));
    assert_eq!(parse(lf), parse(&crlf));
    assert_eq!(parse_bytes(crlf.as_bytes()).unwrap(), parse(lf));
    let mut bad = b"- [ ] 1 t\n".to_vec();
    bad.extend_from_slice(&[0xff, b'\n']);
    let e = parse_bytes(&bad).unwrap_err();
    assert_eq!(e.level, IssueLevel::Error);
    assert_eq!(&*e.message, "invalid UTF-8 at byte 10");
}

#[test]
fn repo_plans_parse() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/specs");
    let mut n = 0;
    for dir in std::fs::read_dir(root).unwrap() {
        let path = dir.unwrap().path().join("tasks.md");
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let p = parse_bytes(&bytes).unwrap();
        assert!(p.issues.is_empty(), "{}: {:?}", path.display(), p.issues);
        assert!(!p.tasks.is_empty(), "{}", path.display());
        n += 1;
    }
    assert!(n > 0);
}

/// F1: the DAG record title passes the store's title check. A long title is clipped on a
/// char boundary, a blank one takes the coord.
#[test]
fn record_title_fits_store_limit() {
    let long = "é".repeat(130);
    let doc = format!("# Tasks\n\n- [ ] 1 {long}\n- [ ] 2\n");
    let p = parse(&doc);
    let t = pernix_rules::tasks::record_title(&p.tasks[0]);
    assert_eq!(t.chars().count(), 120);
    assert!(long.starts_with(&*t));
    assert_eq!(&*pernix_rules::tasks::record_title(&p.tasks[1]), "2");
    for t in &p.tasks {
        pernix_model::text::check_title(&pernix_rules::tasks::record_title(t)).unwrap();
    }
}

#[test]
fn all_tasks_section() {
    let msg = "All tasks section must come once, before the first task";
    // Before the tasks, nested `###` kept, trailing blank lines trimmed; ends at a task.
    let p = parse(
        "# Tasks\n\n## All tasks\n\n- Gate: x\n### Env\n  - y\n\n\n- [ ] 1 A\n  - Files: a\n",
    );
    assert_eq!(p.all_tasks, Some("- Gate: x\n### Env\n  - y"));
    assert!(p.issues.is_empty());
    assert_eq!(p.tasks.len(), 1);
    // Ends at the next `## ` heading; runs to EOF when nothing follows.
    let p = parse("## All tasks\nrule\n## Plan\n- [ ] 1 A\n");
    assert_eq!(p.all_tasks, Some("rule"));
    assert_eq!(parse("## All tasks\nrule\n\n").all_tasks, Some("rule"));
    assert_eq!(
        parse("## All tasks\nrule\n# Tasks\n- [ ] 1 A\n").all_tasks,
        Some("rule")
    );
    // None, or empty.
    assert_eq!(parse(PLAN).all_tasks, None);
    let p = parse("## All tasks\n\n- [ ] 1 A\n");
    assert_eq!((p.all_tasks, p.issues.len()), (None, 0));
    // Twice: the first kept, the second an issue (an empty first counts too).
    for src in [
        "## All tasks\nrule\n## All tasks\nmore\n- [ ] 1 A\n",
        "## All tasks\n## All tasks\nmore\n- [ ] 1 A\n",
    ] {
        let p = parse(src);
        assert_eq!(p.issues.len(), 1, "{src}");
        assert_eq!(p.issues[0].level, IssueLevel::Error);
        assert!(p.issues[0].message.contains(msg));
        assert_ne!(p.all_tasks, Some("more"));
    }
    // After a task: an issue, and the task keeps no lines from it.
    let p = parse("- [ ] 1 A\n  - Files: a\n## All tasks\n  - Files: b\n");
    assert_eq!(p.issues.len(), 1);
    assert_eq!(p.issues[0].line, Some(3));
    assert!(p.issues[0].message.contains(msg));
    assert_eq!(p.all_tasks, None);
    assert_eq!(p.tasks[0].files, ["a"]);
    // CRLF ends trimmed.
    assert_eq!(
        parse("## All tasks\r\nrule\r\n\r\n- [ ] 1 A\r\n").all_tasks,
        Some("rule")
    );
}

#[test]
fn all_tasks_fence_heading_frontmatter() {
    // Fenced `# ` and `- [x]` lines stay inside the section and make no task.
    let p = parse("## All tasks\n```sh\n# run tests\n- [x] 9 not a task\n```\nrule\n- [ ] 1 A\n");
    assert_eq!(
        p.all_tasks,
        Some("```sh\n# run tests\n- [x] 9 not a task\n```\nrule")
    );
    assert_eq!((p.tasks.len(), p.tasks[0].coord), (1, "1"));
    assert!(p.issues.is_empty());
    // Heading case and spacing ignored.
    for h in ["## All Tasks", "##  all   TASKS  ", "## All\ttasks"] {
        let src = format!("{h}\nrule\n- [ ] 1 A\n");
        assert_eq!(parse(&src).all_tasks, Some("rule"), "{h}");
    }
    assert_eq!(parse("## All tasks here\nrule\n").all_tasks, None);
    // Inside frontmatter: ignored.
    let p = parse("---\nx: 1\n## All tasks\n---\nrule\n- [ ] 1 A\n");
    assert_eq!((p.all_tasks, p.issues.len(), p.tasks.len()), (None, 0, 1));
}

/// The shipped coordinator template parses and validates, All tasks included.
#[test]
fn shipped_template_validates() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src/pernix/skills/pernix-coordinator/templates/tasks.md"
    );
    let bytes = std::fs::read(path).unwrap();
    let p = parse_bytes(&bytes).unwrap();
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    assert_eq!(p.tasks.len(), 2);
    assert!(p.all_tasks.is_some_and(|s| s.contains("- Gate:")));
    let c = pernix_rules::tasks::validate(&p, None);
    assert!(c.ok(), "{:?}", c.issues);
}
