//! Start prompt (spec-engine C7): Spec = coordinator text (R7.1), Task = coordinator text
//! (oneoff-coordinator R1), Spike = assignee text with the spike report steps; all with the
//! repo standards appended when given.

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod support;

use pernix_engine::prompt::{expert_lines, start_prompt};
use pernix_model::{
    Actor, AssignedExpert, ExpertAsked, ExpertRowState, ItemPart, ItemType, Millis, ProjectEventId,
    Skips, Status,
};

const STD: &str = "- keep commits small\n";

#[test]
fn spec_start_prompt_is_coordinator() {
    let item = support::fixture(ItemType::Spec, Status::Specifying);
    let id = item.id;
    let p = start_prompt(&item, None, &[]);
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
    let with = start_prompt(&item, Some(STD), &[]);
    assert_eq!(
        with,
        format!("{want}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
    // Blank standards add nothing.
    assert_eq!(start_prompt(&item, Some(" \n"), &[]), want);
}

/// F8: the skill line is agent-neutral for agents other than Claude Code.
#[test]
fn coordinator_skill_line_per_agent() {
    for ty in [ItemType::Spec, ItemType::Task] {
        let mut item = support::fixture(ty, Status::Planned);
        for name in ["opencode", "agy"] {
            item.agent = Some(pernix_model::text::parse_agent_name(name).unwrap());
            let p = start_prompt(&item, None, &[]);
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
    assert_eq!(start_prompt(&item, None, &[]), want);
    assert_eq!(
        start_prompt(&item, Some(STD), &[]),
        format!("{want}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
}

#[test]
fn task_prompt_is_coordinator() {
    let mut item = support::fixture(ItemType::Task, Status::Planned);
    item.needs_qa = Some(false);
    let id = item.id;
    let p = start_prompt(&item, None, &[]);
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
        start_prompt(&item, Some(STD), &[]),
        format!("{want}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
    // Blank standards add nothing.
    assert_eq!(start_prompt(&item, Some(" \n"), &[]), want);
    // R3.9: QA declared yes adds the case-author line after the worker line; no adds nothing.
    item.needs_qa = Some(false);
    assert_eq!(start_prompt(&item, None, &[]), want);
    item.needs_qa = Some(true);
    let worker =
        "gh pr create, pernix item move {id} --to code-review\n".replace("{id}", &id.to_string());
    assert_eq!(
        start_prompt(&item, None, &[]),
        want.replace(
            &worker,
            &format!("{worker}Case author:      start one in parallel with the worker; it writes test-cases.md; keep its terminal open until that doc is approved\n")
        )
    );
}

fn row(n: u8, name: &str, part: ItemPart, state: ExpertRowState) -> AssignedExpert {
    AssignedExpert {
        expert: ProjectEventId::from_raw([0, 0, 0, 0, n]),
        name: name.into(),
        description: format!("About {name}.").into(),
        agent: "claude".into(),
        model: None,
        part,
        by: Actor::Human,
        at: Millis(0),
        state,
        computer: None,
        asked: ExpertAsked {
            count: 0,
            last_by: None,
            last_role: None,
            last_at: None,
        },
        required: false,
        answered: false,
    }
}

/// Required-consult R2.1, R2.2: a required row says so, for the whole item and for its part.
#[test]
fn required_expert_line_for_part_and_whole_item() {
    let item = support::fixture(ItemType::Spec, Status::Specifying);
    let id = item.id;
    let mut whole = row(1, "PostgreSQL DBA", ItemPart::Whole, ExpertRowState::Here);
    whole.required = true;
    let got = expert_lines(id, &[whole], None);
    assert!(
        got[0].contains(
            "is assigned to the whole item. You must ask it at least once. Ask it about:"
        )
    );
    let mut part = row(2, "Mongo DBA", ItemPart::Design, ExpertRowState::Here);
    part.required = true;
    let got = expert_lines(id, &[part], Some(ItemPart::Design));
    assert!(got[0].contains("is assigned to this part. You must ask it at least once."));
    assert!(!got[0].contains("Ask it when it can help."));
}

/// R5.1, R5.2: a whole-item expert gets its line before the standards, and a coordinator the
/// pass-on line after it. A part expert gets its own line only for its part.
#[test]
fn whole_item_expert_line_and_pass_on() {
    let item = support::fixture(ItemType::Spec, Status::Specifying);
    let id = item.id;
    let rows = [row(
        1,
        "PostgreSQL DBA",
        ItemPart::Whole,
        ExpertRowState::Here,
    )];
    let line = format!(
        "Expert \"PostgreSQL DBA\" is assigned to the whole item. Ask it when it can help. Ask it about: About PostgreSQL DBA. Run: pernix expert ask \"PostgreSQL DBA\" --item {id} \"<question>\"\n"
    );
    let lines = expert_lines(id, &rows, None);
    assert_eq!(lines, vec![Box::<str>::from(line.as_str())]);
    let base = start_prompt(&item, None, &[]);
    let pass = "Name such an expert in the brief of a worker that needs it.\n";
    assert_eq!(
        start_prompt(&item, Some(STD), &lines),
        format!("{base}{line}{pass}\nSTANDARDS (human feedback — binding):\n{STD}")
    );
    let part = [row(2, "Mongo DBA", ItemPart::Design, ExpertRowState::Here)];
    let got = expert_lines(id, &part, Some(ItemPart::Design));
    assert!(got[0].contains("is assigned to this part. Ask it when it can help."));
    assert!(expert_lines(id, &part, Some(ItemPart::Requirements)).is_empty());
    assert!(expert_lines(id, &part, None).is_empty());
}

/// R5.4: no expert keeps today's bytes; a removed expert gets no line.
#[test]
fn no_expert_and_removed_expert_keep_bytes() {
    let item = support::fixture(ItemType::Spec, Status::Specifying);
    let id = item.id;
    let base = start_prompt(&item, None, &[]);
    assert!(expert_lines(id, &[], None).is_empty());
    let gone = [row(
        3,
        "Old DBA",
        ItemPart::Whole,
        ExpertRowState::RemovedProject,
    )];
    assert!(expert_lines(id, &gone, None).is_empty());
    assert_eq!(
        start_prompt(&item, None, &expert_lines(id, &gone, None)),
        base
    );
}

/// Task 7 step 6: an expert only on another computer or removed from this one gets no line; a
/// global expert here keeps its line, as a project expert does.
#[test]
fn only_on_and_removed_computer_get_no_line() {
    let item = support::fixture(ItemType::Spec, Status::Specifying);
    let id = item.id;
    let mut far = row(5, "Release helper", ItemPart::Whole, ExpertRowState::OnlyOn);
    far.computer = Some("mac-7f3a".into());
    let rows = [
        far,
        row(
            6,
            "Old helper",
            ItemPart::Whole,
            ExpertRowState::RemovedComputer,
        ),
        row(7, "Cache expert", ItemPart::Whole, ExpertRowState::Here),
    ];
    let lines = expert_lines(id, &rows, None);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("Expert \"Cache expert\" is assigned to the whole item."));
}

/// R5.3: a spike gets the whole-item line but no pass-on line.
#[test]
fn spike_gets_line_without_pass_on() {
    let mut item = support::fixture(ItemType::Spike, Status::Planned);
    item.skips = Skips::ALL;
    let rows = [row(4, "Mongo DBA", ItemPart::Whole, ExpertRowState::Here)];
    let lines = expert_lines(item.id, &rows, None);
    assert_eq!(
        start_prompt(&item, None, &lines),
        format!("{}{}", start_prompt(&item, None, &[]), lines[0])
    );
}
