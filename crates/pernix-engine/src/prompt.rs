//! The assignee's first prompt (assignee-start C6; spec-engine C7, R7). The title is item
//! data: the CLI writes it into a file, never into argv.

use std::fmt::Write as _;

use pernix_model::shell::shell_word;
use pernix_model::{AssignedExpert, ExpertRowState, Item, ItemId, ItemPart, ItemType, models};

/// One start line per `here` expert of the whole item and of `part` (R5.1, R5.2, D10, design
/// "Texts"). `assigned` is the item view's rows; a removed expert gets no line.
pub fn expert_lines(
    item: ItemId,
    assigned: &[AssignedExpert],
    part: Option<ItemPart>,
) -> Vec<Box<str>> {
    assigned
        .iter()
        .filter(|a| {
            a.state == ExpertRowState::Here && (a.part == ItemPart::Whole || Some(a.part) == part)
        })
        .map(|a| {
            let at = if a.part == ItemPart::Whole {
                "the whole item"
            } else {
                "this part"
            };
            // Required rows (required-consult R2.1) get the stronger sentence.
            let ask = if a.required {
                "You must ask it at least once."
            } else {
                "Ask it when it can help."
            };
            format!(
                "Expert \"{}\" is assigned to {at}. {ask} Ask it about: {} Run: pernix expert ask \"{}\" --item {item} \"<question>\"\n",
                a.name, a.description, a.name
            )
            .into()
        })
        .collect()
}

/// Spec items get the coordinator prompt (R7.1). Task items get the coordinator prompt too
/// (oneoff-coordinator R1, supersedes spec-engine R7.2); Spike items get the assignee prompt
/// with the spike report steps. Whole-item expert lines (`experts`) come before the standards; a
/// coordinator also gets the pass-on line after them (R5.3). All end with the repo standards when
/// given (R7.3).
pub fn start_prompt(item: &Item, standards: Option<&str>, experts: &[Box<str>]) -> String {
    let agent = item.agent.as_ref().map_or("unknown", |a| a.as_str());
    // One shell word (custom-models R9). A name Windows cannot quote goes in its token form, which
    // always is one.
    let model = item.model.as_ref().map_or_else(
        || "unknown".to_owned(),
        |m| {
            shell_word(m.as_str(), cfg!(windows))
                .unwrap_or_else(|_| models::stored(|| m.as_str().to_owned()))
        },
    );
    let id = item.id;
    let title = &item.title;
    // R3.9: QA declared yes needs approved test cases before T7.
    let cases = if item.needs_qa == Some(true) {
        "Case author:      start one in parallel with the worker; it writes test-cases.md; keep its terminal open until that doc is approved\n"
    } else {
        ""
    };
    // F8: each agent loads skills its own way; only Claude Code has the Skill tool and ~/.claude.
    let skill = if agent == "claude" {
        "load the pernix-coordinator skill by name first (Skill tool or /pernix:pernix-coordinator). Never search or read the plugin cache (~/.claude/plugins)."
    } else {
        "load the pernix-coordinator skill by name first, through your agent's own skill loading. Never search or read a plugin or skill cache directory."
    };
    let mut s = match item.ty {
        ItemType::Spec => format!(
            "You are the coordinator (assignee) of Pernix Spec item {id}: {title}\n\
             Read it:   pernix item show {id}\n\
             Skill:     {skill}\n\
             Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
             Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}\n\
             Role: coordinate. Start one author agent per doc, each in its own terminal, and workers through Orca orchestration, review their work, attach and submit the docs they write (pernix doc upload, pernix doc submit). Never write Requirements, Design, Test cases or Tasks yourself.\n\
             Phase brief:      pernix spec render --phase requirements|design|test-cases|dag|closeout --spec-dir <dir> [--goal <text>]\n\
             Plan check:       pernix spec validate <tasks.md>\n\
             Tasks approved:   pernix spec materialize {id}\n\
             Author reported:  keep its terminal open until its doc is approved, then pernix worker dispose <dispatch>\n\
             Worker reported:  pernix worker dispose <dispatch>, then pernix spec event {id} impl-done|verify-done ...\n\
             Progress:         pernix spec status {id}\n\
             Leaked terminals: pernix worker sweep\n\
             Record progress through pernix commands, never by editing .pernix/.\n"
        ),
        ItemType::Task => format!(
            "You are the coordinator (assignee) of Pernix Task item {id}: {title}\n\
             Read it:   pernix item show {id}\n\
             Skill:     {skill}\n\
             Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
             Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}\n\
             Role: coordinate. Doc phases (requirements, design, tasks) are skipped: no pernix spec materialize. Start one worker through Orca orchestration to do the work on a branch, commit and push, then a Code Review agent and a QA runner. Never write code yourself.\n\
             Worker reported:  pernix worker dispose <dispatch>, then pernix item branch, pernix item pushed, gh pr create, pernix item move {id} --to code-review\n\
             {cases}\
             Leaked terminals: pernix worker sweep\n\
             Record progress through pernix commands, never by editing .pernix/.\n"
        ),
        ItemType::Spike => format!(
            "You are the assignee of Pernix item {id} (spike): {title}\n\
             Read it:   pernix item show {id}\n\
             Skill:     pernix\n\
             Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
             Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}\n\
             Do the work the description asks. Record progress through pernix commands, never by editing .pernix/.\n\
             Report:    pernix spike report {id} <file>, then tell the foreman\n\
             Accepted:  once cleanup is recorded, pernix item move {id} --to done\n"
        ),
    };
    // Notes sent on the description before anyone worked on the item (it_e40e0d153c D8).
    if item
        .notes
        .iter()
        .any(|n| n.target.is_none() && n.sent.is_some())
    {
        let _ = writeln!(s, "Notes:     pernix item notes {id} --description");
    }
    for line in experts {
        s.push_str(line);
    }
    if !experts.is_empty() && item.ty != ItemType::Spike {
        s.push_str("Name such an expert in the brief of a worker that needs it.\n");
    }
    if let Some(std) = standards.filter(|s| !s.trim().is_empty()) {
        let _ = write!(s, "\nSTANDARDS (human feedback — binding):\n{std}");
    }
    s
}
