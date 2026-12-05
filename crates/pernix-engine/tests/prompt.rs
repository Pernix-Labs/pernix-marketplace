//! Start prompt (spec-engine C7): Spec = coordinator text (R7.1), One-Off = coordinator text
//! (oneoff-coordinator R1), report-only One-Off unchanged; all with the repo standards
//! appended when given.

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
         Skill:     pernix-coordinator\n\
         Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
         Prefix every pernix call with: PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5\n\
         Role: coordinate. Start architects and workers through Orca orchestration, review their work, attach and submit the docs they write (pernix doc upload, pernix doc submit). Never write Requirements, Design or Tasks yourself.\n\
         Architect brief:  pernix spec render --phase requirements|design|dag|closeout --spec-dir <dir> [--goal <text>]\n\
         Plan check:       pernix spec validate <tasks.md>\n\
         Tasks approved:   pernix spec materialize {id}\n\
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

#[test]
fn report_only_one_off_prompt_unchanged() {
    let mut item = support::fixture(ItemType::OneOff, Status::Planned);
    item.skips = Skips::ALL;
    let id = item.id;
    // The assignee-start text, byte for byte.
    let want = format!(
        "You are the assignee of Pernix item {id} (one-off): Fixture item\n\
         Read it:   pernix item show {id}\n\
         Skill:     pernix\n\
         Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
         Prefix every pernix call with: PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5\n\
         Do the work the description asks. Record progress through pernix commands, never by editing .pernix/.\n"
    );
    assert_eq!(start_prompt(&item, None), want);
    assert_eq!(
        start_prompt(&item, Some(STD)),
        format!("{want}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
}

#[test]
fn one_off_prompt_is_coordinator() {
    let item = support::fixture(ItemType::OneOff, Status::Planned);
    let id = item.id;
    let p = start_prompt(&item, None);
    let want = format!(
        "You are the coordinator (assignee) of Pernix One-Off item {id}: Fixture item\n\
         Read it:   pernix item show {id}\n\
         Skill:     pernix-coordinator\n\
         Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
         Prefix every pernix call with: PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5\n\
         Role: coordinate. Doc phases (requirements, design, tasks) are skipped: no architect, no pernix spec materialize. Start one worker through Orca orchestration to do the work on a branch, commit and push, then Code Review and QA agents. Never write code yourself.\n\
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
}
