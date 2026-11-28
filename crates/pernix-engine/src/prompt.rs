//! The assignee's first prompt (assignee-start C6; spec-engine C7, R7). The title is item
//! data: the CLI writes it into a file, never into argv.

use std::fmt::Write as _;

use pernix_model::{Item, ItemType};

/// Spec items get the coordinator prompt (R7.1), One-Off items the assignee prompt (R7.2);
/// both end with the repo standards when given (R7.3).
pub fn start_prompt(item: &Item, standards: Option<&str>) -> String {
    let agent = item.agent.as_ref().map_or("unknown", |a| a.as_str());
    let model = item.model.as_ref().map_or("unknown", |m| m.as_str());
    let id = item.id;
    let title = &item.title;
    let mut s = match item.ty {
        ItemType::Spec => format!(
            "You are the coordinator (assignee) of Pernix Spec item {id}: {title}\n\
             Read it:   pernix item show {id}\n\
             Skill:     pernix-coordinator\n\
             Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
             Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}\n\
             Role: coordinate. Start architects and workers through Orca orchestration, review their work, attach and submit the docs they write (pernix doc upload, pernix doc submit). Never write Requirements, Design or Tasks yourself.\n\
             Architect brief:  pernix spec render --phase requirements|design|dag|closeout --spec-dir <dir> [--goal <text>]\n\
             Plan check:       pernix spec validate <tasks.md>\n\
             Tasks approved:   pernix spec materialize {id}\n\
             Worker reported:  pernix worker dispose <dispatch>, then pernix spec event {id} impl-done|verify-done ...\n\
             Progress:         pernix spec status {id}\n\
             Leaked terminals: pernix worker sweep\n\
             Record progress through pernix commands, never by editing .pernix/.\n"
        ),
        ItemType::OneOff => format!(
            "You are the assignee of Pernix item {id} (one-off): {title}\n\
             Read it:   pernix item show {id}\n\
             Skill:     pernix\n\
             Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.\n\
             Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}\n\
             Do the work the description asks. Record progress through pernix commands, never by editing .pernix/.\n"
        ),
    };
    if let Some(std) = standards.filter(|s| !s.trim().is_empty()) {
        let _ = write!(s, "\nSTANDARDS (human feedback — binding):\n{std}");
    }
    s
}
