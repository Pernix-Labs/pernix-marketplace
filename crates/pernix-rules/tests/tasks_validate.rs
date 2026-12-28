//! DAG validator (spec-engine R2.1-R2.7, RG3).

mod support;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use pernix_model::{IssueLevel, Pick, text};
use pernix_rules::matrix::{Matrix, MatrixSource};
use pernix_rules::tasks::{Check, Hint, hint, parse, pick, validate};
use support::*;

fn check(src: &str, m: Option<&Matrix>) -> Check {
    validate(&parse(src), m)
}

fn errors(c: &Check) -> Vec<&str> {
    c.issues
        .iter()
        .filter(|i| i.level == IssueLevel::Error)
        .map(|i| &*i.message)
        .collect()
}

fn warnings(c: &Check) -> Vec<&str> {
    c.issues
        .iter()
        .filter(|i| i.level == IssueLevel::Warn)
        .map(|i| &*i.message)
        .collect()
}

#[test]
fn structural_errors_all_listed() {
    let src = "\
- [ ] 1 a
  - Deps: 1
- [ ] 1 dup
- [ ] 2 b
  - Deps: 9
  - Verify:
  - Isolation: container
- [ ] x bad
";
    let c = check(src, Some(&matrix()));
    assert_eq!(
        errors(&c),
        [
            "line 8: task line lacks numeric coord: - [ ] x bad",
            "duplicate coord 1",
            "task 1: depends on itself",
            "task 2: empty Verify — use standard | none | <instruction>",
            "task 2: Isolation must be `worktree` (or omit), got: container",
            "task 2: unknown dep 9",
        ]
    );
    let first = &c.issues[0];
    assert_eq!(first.line, Some(8));
    let dup = &c.issues[1];
    assert_eq!(
        (dup.line, dup.coord.map(|c| c.to_string())),
        (Some(3), Some("1".into()))
    );
    assert_eq!(errors(&check("# nothing\n", None)), ["no tasks found"]);
    let cyc = check("- [ ] 1 a\n  - Deps: 2\n- [ ] 2 b\n  - Deps: 1\n", None);
    assert_eq!(errors(&cyc), ["dependency cycle through 1"]);
    assert_eq!(cyc.issues[0].coord.map(|c| c.to_string()), Some("1".into()));
}

#[test]
fn shared_file_needs_dep_path() {
    let src = "\
- [ ] 1 a
  - Files: src/x.rs, src/y.rs
- [ ] 2 b
  - Files: src/y.rs src/x.rs
- [ ] 3 c
  - Deps: 1
  - Files: src/x.rs
- [ ] 4 d
  - Deps: 3
  - Files: src/x.rs
";
    let c = check(src, None);
    assert_eq!(
        errors(&c),
        [
            "tasks 1 and 2 both write src/x.rs but neither depends on the other — order them via Deps",
            "tasks 2 and 3 both write src/x.rs but neither depends on the other — order them via Deps",
            "tasks 2 and 4 both write src/x.rs but neither depends on the other — order them via Deps",
        ]
    );
    // 1 -> 3 -> 4 is a dep path (transitive), so 1 and 4 may share.
    let ok = check(
        "- [ ] 1 a\n  - Files: f\n- [ ] 2 b\n  - Deps: 1\n- [ ] 3 c\n  - Deps: 2\n  - Files: f\n",
        None,
    );
    assert!(ok.ok(), "{:?}", ok.issues);
}

/// A chain of `n` tasks, each depending on the previous.
fn chain(n: u32) -> String {
    let mut s = String::from("- [ ] 1 t\n");
    for i in 2..=n {
        let _ = write!(s, "- [ ] {i} t\n  - Deps: {}\n", i - 1);
    }
    s
}

#[test]
fn deep_chain_warns() {
    let c = check(&chain(10), Some(&matrix()));
    assert_eq!((c.depth, warnings(&c).len()), (10, 0));
    let c = check(&chain(11), Some(&matrix()));
    assert!(c.ok());
    assert_eq!(c.depth, 11);
    assert_eq!(
        warnings(&c),
        ["dep-chain depth 11 > 10 — long serial chains stall parallelism"]
    );
    // A deep chain does not overflow the stack.
    assert_eq!(check(&chain(20_000), None).depth, 20_000);
}

#[test]
fn ok_summary() {
    let src =
        "- [ ] 1 a\n- [ ] 2 b\n  - Deps: 1\n- [ ] 3 c\n  - Deps: 1\n- [ ] 4 d\n  - Deps: 2, 3\n";
    let c = check(src, Some(&matrix()));
    assert!(c.ok(), "{:?}", c.issues);
    assert_eq!((c.tasks, c.depth, c.issues.len()), (4, 3, 0));
}

#[test]
fn stages_stop_on_broken_graph() {
    // Unknown dep (stage 1) hides the cycle and the file overlap.
    let src = "- [ ] 1 a\n  - Deps: 2, 7\n  - Files: f\n- [ ] 2 b\n  - Deps: 1\n  - Files: f\n";
    assert_eq!(errors(&check(src, None)), ["task 1: unknown dep 7"]);
    // Cycle (stage 2) hides the overlap: 1 and 2 reach each other only through the cycle.
    let src =
        "- [ ] 1 a\n  - Deps: 2\n  - Files: f\n- [ ] 2 b\n  - Deps: 1\n- [ ] 3 c\n  - Files: f\n";
    assert_eq!(errors(&check(src, None)), ["dependency cycle through 1"]);
    // Overlap (stage 3) hides agent hints and the depth warning.
    let mut src = chain(12);
    src.push_str("- [ ] 20 x\n  - Files: f\n  - Agent: nobody\n- [ ] 21 y\n  - Files: f\n");
    let c = check(&src, Some(&matrix()));
    assert_eq!(errors(&c).len(), 1);
    assert!(errors(&c)[0].starts_with("tasks 20 and 21 both write f"));
    assert!(warnings(&c).is_empty());
}

fn agent(hint: &str, m: Option<&Matrix>) -> Check {
    check(&format!("- [ ] 1 t\n  - Agent: {hint}\n"), m)
}

#[test]
fn agent_hints_against_matrix() {
    let orca = matrix();
    for ok in [
        "any",
        "claude",
        "claude:opus-5.5",
        "claude:opus-5.5:xhigh",
        "codex:gpt-6-luna:low",
        "opencode",
    ] {
        let c = agent(ok, Some(&orca));
        assert!(c.issues.is_empty(), "{ok}: {:?}", c.issues);
    }
    assert_eq!(
        errors(&agent("cursor", Some(&orca))),
        ["task 1: Agent 'cursor' — unknown agent 'cursor' (listed: claude, codex, opencode)"]
    );
    assert_eq!(
        errors(&agent("claude:gpt-6-luna", Some(&orca))),
        [
            "task 1: Agent 'claude:gpt-6-luna' — unknown model 'gpt-6-luna' for claude (listed: opus-5.5, sonnet-5.5, haiku-5.5)"
        ]
    );
    assert_eq!(
        errors(&agent("claude:sonnet-5.5:xhigh", Some(&orca))),
        [
            "task 1: Agent 'claude:sonnet-5.5:xhigh' — effort 'xhigh' not listed for claude:sonnet-5.5 (listed: low, medium, high)"
        ]
    );
    assert_eq!(
        errors(&agent("opencode:any-model", Some(&orca))),
        ["task 1: Agent 'opencode:any-model' — opencode takes `<provider>/<model>`"]
    );
    // Syntax errors at every source.
    for m in [Some(&orca), None] {
        assert_eq!(
            errors(&agent("Claude", m)),
            ["task 1: Agent 'Claude' — expected any | <agent>[:<model-id>[:<effort>]]"]
        );
        assert_eq!(errors(&agent("claude:a:b:c", m)).len(), 1);
        // An own name with `:` is the model; an effort after it still parses (F3).
        let free = "openrouter/qwen/qwen3-coder:free";
        let v = format!("opencode:{free}");
        let h = hint(&v).unwrap();
        assert_eq!(
            h,
            Hint::Agent {
                agent: "opencode",
                model: Some(free),
                effort: None
            }
        );
        let v = format!("opencode:{free}:high");
        let h = hint(&v).unwrap();
        assert_eq!(
            h,
            Hint::Agent {
                agent: "opencode",
                model: Some(free),
                effort: Some("high")
            }
        );
        assert_eq!(
            errors(&agent("claude:opus-5.5:LOW", m)),
            ["task 1: Agent 'claude:opus-5.5:LOW' — unknown effort 'LOW'"]
        );
    }
    // Stale / agents-only: agent checked, model and effort warn.
    for source in [MatrixSource::Stale, MatrixSource::AgentsOnly] {
        let m = matrix_from(source);
        assert_eq!(errors(&agent("cursor", Some(&m))).len(), 1);
        let c = agent("claude:made-up:high", Some(&m));
        assert!(c.ok());
        assert_eq!(warnings(&c).len(), 1, "{:?}", c.issues);
        assert!(agent("claude", Some(&m)).issues.is_empty());
    }
    // Unavailable: syntax only plus one warning; `any` (or no hint) needs the matrix (RG3).
    let mut down = Matrix::unavailable();
    down.reason = Some("orca not found".into());
    let c = agent("cursor:x:high", Some(&down));
    assert!(c.ok());
    assert_eq!(
        warnings(&c),
        ["agent hints checked for syntax only: agent matrix unavailable: orca not found"]
    );
    assert_eq!(
        errors(&agent("any", Some(&down))),
        ["task 1: agent any needs the agent matrix: orca not found"]
    );
    assert_eq!(errors(&check("- [ ] 1 t\n", Some(&down))).len(), 1);
    // Offline: one warning, `any` passes.
    let c = check(
        "- [ ] 1 t\n  - Agent: any\n- [ ] 2 u\n  - Agent: cursor\n",
        None,
    );
    assert!(c.ok());
    assert_eq!(
        warnings(&c),
        ["agent hints checked for syntax only: no agent matrix (offline)"]
    );
}

#[test]
fn pick_any_and_explicit() {
    let m = matrix();
    let claude = text::parse_agent_name("claude").unwrap();
    // No model is_default in the fixture: the first model.
    assert_eq!(
        pick(None, &m).unwrap(),
        Pick {
            agent: claude,
            model: Some(text::parse_model_name("opus-5.5").unwrap()),
            effort: None
        }
    );
    assert_eq!(pick(Some("any"), &m), pick(None, &m));
    let p = pick(Some("codex:gpt-6-luna:high"), &m).unwrap();
    assert_eq!(
        (
            p.agent.as_str(),
            p.model.unwrap().as_str(),
            p.effort.unwrap().as_str()
        ),
        ("codex", "gpt-6-luna", "high")
    );
    let mut down = Matrix::unavailable();
    down.reason = Some("orca not found".into());
    assert_eq!(
        &*pick(None, &down).unwrap_err().message,
        "agent any needs the agent matrix: orca not found"
    );
    assert_eq!(pick(Some("claude"), &down).unwrap().agent, claude);
}

/// 200 tasks: 20 layers of 10, each depending on two of the layer above, one file each.
fn plan_200() -> String {
    let mut s = String::new();
    for i in 0..200u32 {
        let (layer, slot) = (i / 10, i % 10);
        let _ = writeln!(s, "- [ ] {}.{} Task number {i}", layer + 1, slot + 1);
        if layer > 0 {
            let _ = writeln!(
                s,
                "  - Deps: {layer}.{}, {layer}.{}",
                slot + 1,
                (slot + 1) % 10 + 1
            );
        }
        let _ = writeln!(s, "  - Files: src/f{}.rs, src/shared{}.rs", i, slot);
        let _ = writeln!(s, "  - Agent: claude:opus-5.5:high");
        let _ = writeln!(s, "  - Purpose: do the thing for task {i}");
    }
    s
}

#[test]
fn pure_and_fast() {
    let src = plan_200();
    let m = matrix();
    let first = check(&src, Some(&m));
    assert_eq!(first.tasks, 200);
    assert!(first.ok(), "{:?}", first.issues.first());
    let mut runs: Vec<Duration> = (0..5)
        .map(|_| {
            let t = Instant::now();
            let c = check(&src, Some(&m));
            let d = t.elapsed();
            // Pure: same input, same result.
            assert_eq!(c, first);
            d
        })
        .collect();
    runs.sort();
    let median = runs[2];
    println!("parse + validate 200 tasks: median {median:?} of {runs:?}");
    // RG9: fails only on a gross slowdown. Debug median: 20 ms idle, 478 ms with 200 busy processes on 10 cores.
    // The 5 ms release target (R2.7) is not asserted.
    assert!(median < Duration::from_secs(2), "{median:?}");
}
