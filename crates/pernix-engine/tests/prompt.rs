//! Start prompt (spec-engine C7): Spec = coordinator text (R7.1), Task = coordinator text
//! (oneoff-coordinator R1), Spike = assignee text with the spike report steps; all with the
//! repo standards appended when given.

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod support;

use pernix_engine::prompt::start_prompt;
use pernix_model::{ItemType, Skips, Status};

const STD: &str = "- keep commits small\n";

#[test]
fn spec_start_prompt_is_coordinator() {
    let item = support::fixture(ItemType::Spec, Status::Specifying);
    let id = item.id;
    let p = start_prompt(&item, None);
    let want = format!(
        "You are the coordinator (assignee) of Pernix Spec item {id}: Fixture item\n\
         Read it:   pernix item show {id}\n\
         Skill:     load the pernix-coordinator skill by name first (Skill tool or /pernix:pernix-coordinator). Never search or read the plugin cache (~/.claude/plugins).\n\
         Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
         Prefix every pernix call with: PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5\n\
         Role: coordinate. Start one author agent per doc, each in its own terminal, and workers through Orca orchestration, review their work, attach and submit the docs they write (pernix doc upload, pernix doc submit). Never write Requirements, Design, Test cases or Tasks yourself.\n\
         Phase brief:      pernix spec render --phase requirements|design|test-cases|dag|closeout --spec-dir <dir> [--goal <text>]\n\
         Plan check:       pernix spec validate <tasks.md>\n\
         Tasks approved:   pernix spec materialize {id}\n\
         Author reported:  keep its terminal open until its doc is approved, then pernix worker dispose <dispatch>\n\
         Worker reported:  pernix worker dispose <dispatch>, then pernix spec event {id} impl-done|verify-done ...\n\
         Progress:         pernix spec status {id}\n\
         Leaked terminals: pernix worker sweep\n\
         Record progress through pernix commands, never by editing .pernix/.\n"
    );
    assert_eq!(p, want);
    // The engine never names the Orca writer (strict tripwire, D8).
    assert!(!p.contains("worker-start"));
    let with = start_prompt(&item, Some(STD));
    assert_eq!(
        with,
        format!("{want}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
    // Blank standards add nothing.
    assert_eq!(start_prompt(&item, Some(" \n")), want);
}

/// F8: the skill line is agent-neutral for agents other than Claude Code.
#[test]
fn coordinator_skill_line_per_agent() {
    for ty in [ItemType::Spec, ItemType::Task] {
        let mut item = support::fixture(ty, Status::Planned);
        for name in ["opencode", "agy"] {
            item.agent = Some(pernix_model::text::parse_agent_name(name).unwrap());
            let p = start_prompt(&item, None);
            assert!(p.contains("Skill:     load the pernix-coordinator skill by name first, through your agent's own skill loading. Never search or read a plugin or skill cache directory.\n"), "{name}");
            assert!(
                !p.contains(".claude") && !p.contains("Skill tool"),
                "{name}"
            );
        }
    }
}

#[test]
fn spike_prompt_is_assignee_with_report_steps() {
    let mut item = support::fixture(ItemType::Spike, Status::Planned);
    item.skips = Skips::ALL;
    let id = item.id;
    let want = format!(
        "You are the assignee of Pernix item {id} (spike): Fixture item\n\
         Read it:   pernix item show {id}\n\
         Skill:     pernix\n\
         Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
         Prefix every pernix call with: PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5\n\
         Do the work the description asks. Record progress through pernix commands, never by editing .pernix/.\n\
         Report:    pernix spike report {id} <file>, then tell the foreman\n\
         Accepted:  once cleanup is recorded, pernix item move {id} --to done\n"
    );
    assert_eq!(start_prompt(&item, None), want);
    assert_eq!(
        start_prompt(&item, Some(STD)),
        format!("{want}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
}

#[test]
fn task_prompt_is_coordinator() {
    let mut item = support::fixture(ItemType::Task, Status::Planned);
    item.needs_qa = Some(false);
    let id = item.id;
    let p = start_prompt(&item, None);
    let want = format!(
        "You are the coordinator (assignee) of Pernix Task item {id}: Fixture item\n\
         Read it:   pernix item show {id}\n\
         Skill:     load the pernix-coordinator skill by name first (Skill tool or /pernix:pernix-coordinator). Never search or read the plugin cache (~/.claude/plugins).\n\
         Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
         Prefix every pernix call with: PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5\n\
         Role: coordinate. Doc phases (requirements, design, tasks) are skipped: no pernix spec materialize. Start one worker through Orca orchestration to do the work on a branch, commit and push, then a Code Review agent and a QA runner. Never write code yourself.\n\
         Worker reported:  pernix worker dispose <dispatch>, then pernix item branch, pernix item pushed, gh pr create, pernix item move {id} --to code-review\n\
         Leaked terminals: pernix worker sweep\n\
         Record progress through pernix commands, never by editing .pernix/.\n"
    );
    assert_eq!(p, want);
    assert!(!p.contains("Do the work the description asks"));
    assert_eq!(
        start_prompt(&item, Some(STD)),
        format!("{want}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
    // Blank standards add nothing.
    assert_eq!(start_prompt(&item, Some(" \n")), want);
    // R3.9: QA declared yes adds the case-author line after the worker line; no adds nothing.
    item.needs_qa = Some(false);
    assert_eq!(start_prompt(&item, None), want);
    item.needs_qa = Some(true);
    let worker =
        "gh pr create, pernix item move {id} --to code-review\n".replace("{id}", &id.to_string());
    assert_eq!(
        start_prompt(&item, None),
        want.replace(
            &worker,
            &format!("{worker}Case author:      start one in parallel with the worker; it writes test-cases.md; keep its terminal open until that doc is approved\n")
        )
    );
}
