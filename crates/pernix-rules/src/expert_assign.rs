//! Expert assignment on an item (it_6ecb454421 D2, D8, D9, D11, D12): fold of the lines, the
//! checks of a write, the parts an item has, and suggestions by word match. Pure.

use pernix_model::text::{MachineName, ModelName};
use pernix_model::{
    Actor, AssignedExpert, DocGate, DocKind, ExpertAssignLine, ExpertAssignPost, Item, ItemPart,
    ItemType, Millis, MissingExpert, MissingExperts, ProjectEventId, RuleError, Stage,
    SuggestReason, SuggestedExpert,
};

/// Words that never make a suggestion (D9).
const EVERYDAY: &[&str] = &[
    "a", "about", "all", "an", "and", "are", "as", "at", "be", "by", "can", "do", "for", "from",
    "has", "have", "how", "i", "in", "into", "is", "it", "its", "new", "no", "not", "of", "on",
    "one", "or", "our", "so", "that", "the", "their", "them", "then", "they", "this", "to", "up",
    "use", "was", "we", "what", "when", "which", "who", "will", "with", "you", "your", "http",
    "https", "www", "com",
];

/// One assigned row after `fold` (D2): the expert as the last line that set it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub expert: ProjectEventId,
    pub name: Box<str>,
    pub agent: Box<str>,
    pub model: Option<ModelName>,
    pub part: ItemPart,
    pub by: Actor,
    pub at: Millis,
    /// The computer of a global expert, as its last line stored it (D4).
    pub computer: Option<MachineName>,
    /// The mark of the line that set the row (required-consult D1).
    pub required: bool,
}

/// A live expert the caller found, project or global: id, name, "Ask it about", agent unit.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    pub expert: ProjectEventId,
    pub name: &'a str,
    pub about: &'a str,
    pub agent: &'a str,
}

fn line_key(l: &ExpertAssignLine) -> (Millis, &str) {
    match l {
        ExpertAssignLine::Assigned { at, key, .. }
        | ExpertAssignLine::Changed { at, key, .. }
        | ExpertAssignLine::Unassigned { at, key, .. }
        | ExpertAssignLine::ApprovedWithout { at, key, .. } => (*at, key.as_str()),
    }
}

/// The rows an item holds after its lines (D2): lines in time order, then key; one row per
/// expert; the last line wins. A change moves the row from `from` to `expert`.
pub fn fold(lines: &[ExpertAssignLine]) -> Vec<Row> {
    let mut order: Vec<&ExpertAssignLine> = lines.iter().collect();
    order.sort_by_key(|l| line_key(l));
    let mut rows: Vec<Row> = Vec::new();
    for l in order {
        match l {
            ExpertAssignLine::Assigned {
                at,
                by,
                expert,
                name,
                agent,
                model,
                part,
                computer,
                required,
                ..
            } => {
                rows.retain(|r| r.expert != *expert);
                rows.push(Row {
                    expert: *expert,
                    name: name.clone(),
                    agent: agent.as_str().into(),
                    model: *model,
                    part: *part,
                    by: *by,
                    at: *at,
                    computer: *computer,
                    required: *required,
                });
            }
            ExpertAssignLine::Changed {
                at,
                by,
                from,
                expert,
                name,
                agent,
                model,
                part,
                computer,
                required,
                ..
            } => {
                rows.retain(|r| r.expert != *from && r.expert != *expert);
                rows.push(Row {
                    expert: *expert,
                    name: name.clone(),
                    agent: agent.as_str().into(),
                    model: *model,
                    part: *part,
                    by: *by,
                    at: *at,
                    computer: *computer,
                    required: *required,
                });
            }
            ExpertAssignLine::Unassigned { expert, .. } => rows.retain(|r| r.expert != *expert),
            ExpertAssignLine::ApprovedWithout { .. } => {}
        }
    }
    rows
}

/// Whether `part` is `doc`'s part, or the whole item (required-consult D4).
fn covers(part: ItemPart, doc: DocKind) -> bool {
    match part {
        ItemPart::Whole => true,
        ItemPart::Requirements => doc == DocKind::Requirements,
        ItemPart::Design => doc == DocKind::Design,
        ItemPart::TestCases => doc == DocKind::TestCases,
        ItemPart::Tasks => doc == DocKind::Tasks,
    }
}

/// Per doc that waits for approval (gate `pending-review`): the required experts of that doc,
/// unanswered (required-consult D4). A row's state does not matter (R3.10). Docs in gate order.
pub fn missing(item: &Item, assigned: &[AssignedExpert]) -> Vec<MissingExperts> {
    let Some(docs) = item.docs.as_deref() else {
        return Vec::new();
    };
    DocKind::ALL
        .into_iter()
        .zip(docs.iter())
        .filter(|(_, state)| state.gate == DocGate::PendingReview)
        .filter_map(|(doc, _)| {
            let experts: Vec<MissingExpert> = assigned
                .iter()
                .filter(|a| a.required && !a.answered && covers(a.part, doc))
                .map(|a| MissingExpert {
                    expert: a.expert,
                    name: a.name.clone(),
                })
                .collect();
            (!experts.is_empty()).then_some(MissingExperts { doc, experts })
        })
        .collect()
}

/// The parts an item has (R1.2, D12): Whole item always; Spec adds the four doc parts, Test
/// cases unless QA is skipped; Task adds Test cases when QA is declared yes; Spike has none more.
pub fn parts_of(item: &Item) -> Vec<ItemPart> {
    match item.ty {
        ItemType::Spec => {
            let mut parts = vec![ItemPart::Whole, ItemPart::Requirements, ItemPart::Design];
            if !item.skips.contains(Stage::Qa) {
                parts.push(ItemPart::TestCases);
            }
            parts.push(ItemPart::Tasks);
            parts
        }
        ItemType::Task if item.needs_qa == Some(true) => {
            vec![ItemPart::Whole, ItemPart::TestCases]
        }
        ItemType::Task | ItemType::Spike => vec![ItemPart::Whole],
    }
}

/// Rights, then state, then the write itself (D11, R1.6-R1.8). `live` is the experts a write may
/// name, with their names: live project and global experts, and assigned rows only on another
/// computer (their Change keeps them, D5). A removed expert is not in it.
pub fn check(
    item: &Item,
    rows: &[Row],
    live: &[(ProjectEventId, &str)],
    who: Actor,
    post: &ExpertAssignPost,
) -> Result<(), RuleError> {
    let human_or_foreman = match who {
        Actor::Human => true,
        Actor::Agent(a) => a.foreman,
        Actor::System => false,
    };
    if !human_or_foreman {
        return Err(RuleError::ExpertAssignWho);
    }
    if item.status.is_terminal() {
        return Err(RuleError::ExpertItemClosed);
    }
    let name_of = |id: ProjectEventId| {
        live.iter()
            .find(|(e, _)| *e == id)
            .map(|(_, n)| (*n).to_owned())
            .or_else(|| {
                rows.iter()
                    .find(|r| r.expert == id)
                    .map(|r| r.name.to_string())
            })
            .unwrap_or_else(|| id.to_string())
    };
    let assigned = |id: ProjectEventId| rows.iter().any(|r| r.expert == id);
    let part_ok = |part: ItemPart| parts_of(item).contains(&part);
    let already = |id: ProjectEventId| RuleError::ExpertAlreadyAssigned {
        name: name_of(id).into(),
    };
    let not_assigned = |id: ProjectEventId| RuleError::ExpertNotAssigned {
        name: name_of(id).into(),
    };
    match *post {
        ExpertAssignPost::Assign { expert, part, .. } => {
            if !live.iter().any(|(e, _)| *e == expert) {
                return Err(RuleError::ExpertRemoved);
            }
            if assigned(expert) {
                return Err(already(expert));
            }
            if !part_ok(part) {
                return Err(RuleError::PartNotOnItem);
            }
        }
        ExpertAssignPost::Change { from, to, part, .. } => {
            if !assigned(from) {
                return Err(not_assigned(from));
            }
            if !live.iter().any(|(e, _)| *e == to) {
                return Err(RuleError::ExpertRemoved);
            }
            if to != from && assigned(to) {
                return Err(already(to));
            }
            if !part_ok(part) {
                return Err(RuleError::PartNotOnItem);
            }
        }
        ExpertAssignPost::Unassign { expert } => {
            if !assigned(expert) {
                return Err(not_assigned(expert));
            }
        }
    }
    Ok(())
}

/// Words of a text: runs of letters and digits.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// Suggests each live expert that a word of the title or the description names (D8). Title
/// first; the first word that matches is the reason, spelled as in the item. Experts in
/// `assigned` are left out. Nothing is stored and nothing is asked (R4.6).
pub fn suggest(
    title: &str,
    description: &str,
    experts: &[Candidate<'_>],
    assigned: &[ProjectEventId],
) -> Vec<SuggestedExpert> {
    let mut out = Vec::new();
    for e in experts {
        if assigned.contains(&e.expert) {
            continue;
        }
        let keys: Vec<String> = words(e.name)
            .chain(words(e.about))
            .map(str::to_lowercase)
            .collect();
        let hit = [("title", title), ("description", description)]
            .into_iter()
            .find_map(|(place, text)| {
                words(text).find_map(|w| {
                    let lower = w.to_lowercase();
                    (!EVERYDAY.contains(&lower.as_str()) && keys.contains(&lower)).then(|| {
                        SuggestReason {
                            word: w.into(),
                            place: place.into(),
                        }
                    })
                })
            });
        if let Some(reason) = hit {
            out.push(SuggestedExpert {
                expert: e.expert,
                name: e.name.into(),
                agent: e.agent.into(),
                reason,
            });
        }
    }
    out
}
