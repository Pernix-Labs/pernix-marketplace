//! Which expert a name means (global-experts D5, D6, R3): the project's, this computer's
//! global one, or one known only from an item's record or a chat on another computer
//! (expert-projects D8). Pure: no I/O, no clock. Callers pass both folds, the item's
//! consultation lines, its assignment rows and this machine.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use pernix_model::text::{MachineName, parse_agent_name};
use pernix_model::wire::ExpertElsewhere;
use pernix_model::{ConsultLine, ExpertRef, ExpertRowState, ProjectEventId, RoleAgent, same_name};

use crate::expert_assign::Row;
use crate::project::{ExpertMiss, ExpertState, Fold, Place};

/// One expert as a name finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found<'a> {
    Project(ExpertState<'a>),
    Global(ExpertState<'a>),
    Elsewhere(ExpertElsewhere<'a>),
}

/// The computer an off place names other than `here` (D8 "Row"): the stored one when it is among
/// them, else the newest. None when only `here` is left.
pub fn other_holder(
    computers: &[MachineName],
    here: Option<&MachineName>,
    stored: Option<&MachineName>,
) -> Option<MachineName> {
    let others: Vec<&MachineName> = computers.iter().filter(|m| here != Some(*m)).collect();
    stored
        .filter(|s| others.contains(s))
        .or_else(|| others.first().copied())
        .copied()
}

/// The state of an assigned expert's row, by id, and the computer an `only-on` row names (D8
/// "Row"). The project's history first, then this computer's global history, else the expert
/// lives only on the computer its line stored. An off place names its computers without `here`,
/// the stored one when it is among them, else the newest. A computer name never decides: an id
/// in a history does.
pub fn row_state(
    project: &[ExpertState<'_>],
    global: &[ExpertState<'_>],
    expert: ProjectEventId,
    here: Option<&MachineName>,
    stored: Option<&MachineName>,
) -> (ExpertRowState, Option<MachineName>) {
    if let Some(x) = project.iter().find(|x| x.id() == expert) {
        if x.live() {
            return (ExpertRowState::Here, None);
        }
        let Place::Off { computers } = &x.place else {
            return (ExpertRowState::RemovedProject, None);
        };
        return match other_holder(computers, here, stored) {
            Some(m) => (ExpertRowState::OnlyOn, Some(m)),
            None => (ExpertRowState::RemovedProject, None),
        };
    }
    match global.iter().find(|x| x.id() == expert) {
        Some(x) if x.live() => (ExpertRowState::Here, None),
        Some(_) => (ExpertRowState::RemovedComputer, None),
        None => (ExpertRowState::OnlyOn, stored.copied()),
    }
}

/// The computer that has the expert of a chat from another computer, when the expert is not
/// usable here (D8 "Chats"): a global one whose rev this computer's global history lacks, or a
/// project one that `row_state` says `only-on` (git off with another computer left, or no line
/// here). A removed project expert is no holder. A line of this computer is never from elsewhere.
pub fn chat_holder(
    line: &ConsultLine,
    project: &Fold<'_>,
    global: &Fold<'_>,
    here: Option<&MachineName>,
) -> Option<MachineName> {
    let ConsultLine::Started {
        expert,
        rev,
        machine,
        ..
    } = line
    else {
        return None;
    };
    if Some(machine) == here {
        return None;
    }
    match expert {
        ExpertRef::Project(e) => {
            match row_state(&project.experts, &global.experts, *e, here, Some(machine)) {
                (ExpertRowState::OnlyOn, holder) => holder,
                _ => None,
            }
        }
        ExpertRef::Global => {
            let known = rev.is_some_and(|r| global.history.iter().any(|e| e.id == r));
            (!known).then_some(*machine)
        }
    }
}

/// True when a `started` line is from another computer and its expert is not usable here
/// (D8 "Chats"): see [`chat_holder`]. `from` labels the chat with the computer it was asked from.
pub fn from_elsewhere(
    line: &ConsultLine,
    project: &Fold<'_>,
    global: &Fold<'_>,
    here: Option<&MachineName>,
) -> bool {
    chat_holder(line, project, global, here).is_some()
}

/// Adds `e` unless its name is shown already; a name keeps its first entry, replaced only by a
/// later chat.
fn put<'a>(
    out: &mut Vec<ExpertElsewhere<'a>>,
    index: &mut HashMap<String, usize>,
    shown: &HashSet<String>,
    e: ExpertElsewhere<'a>,
) {
    let key = e.name.to_lowercase();
    if shown.contains(&key) {
        return;
    }
    match index.get(&key) {
        Some(&i) => {
            if let Some(old) = out.get_mut(i).filter(|o| o.last_asked < e.last_asked) {
                *old = e;
            }
        }
        None => {
            index.insert(key, out.len());
            out.push(e);
        }
    }
}

/// Every expert a name list shows, once per name: project experts, then global ones, then
/// experts elsewhere: chats from another computer, assigned rows that live only there, and
/// project experts whose git is off on another computer. Two live project experts with one name
/// both show and hide the global one.
pub fn all<'a>(
    project: &Fold<'a>,
    global: &Fold<'a>,
    lines: &'a [ConsultLine],
    rows: &[Row],
    here: Option<MachineName>,
) -> Vec<Found<'a>> {
    let here = here.as_ref();
    let mut shown: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for x in project.live_experts() {
        if let Some(d) = x.def() {
            shown.insert(d.name.as_str().to_lowercase());
        }
        out.push(Found::Project(x.clone()));
    }
    for x in global.live_experts() {
        let Some(d) = x.def() else { continue };
        if shown.insert(d.name.as_str().to_lowercase()) {
            out.push(Found::Global(x.clone()));
        }
    }
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut elsewhere: Vec<ExpertElsewhere<'a>> = Vec::new();
    for line in lines {
        let (
            Some(holder),
            ConsultLine::Started {
                name,
                agent,
                at,
                expert,
                ..
            },
        ) = (chat_holder(line, project, global, here), line)
        else {
            continue;
        };
        let e = ExpertElsewhere {
            name: Cow::Borrowed(name.as_ref()),
            machine: Cow::Owned(holder.as_str().to_owned()),
            agent: *agent,
            last_asked: Some(*at),
            global: matches!(expert, ExpertRef::Global),
        };
        put(&mut elsewhere, &mut index, &shown, e);
    }
    for r in rows {
        let (state, computer) = row_state(
            &project.experts,
            &global.experts,
            r.expert,
            here,
            r.computer.as_ref(),
        );
        let (ExpertRowState::OnlyOn, Some(machine)) = (state, computer) else {
            continue;
        };
        let Ok(agent) = parse_agent_name(&r.agent) else {
            continue;
        };
        let e = ExpertElsewhere {
            name: Cow::Owned(r.name.to_string()),
            machine: Cow::Owned(machine.as_str().to_owned()),
            agent: RoleAgent {
                agent,
                model: r.model,
                effort: None,
            },
            last_asked: None,
            global: false,
        };
        put(&mut elsewhere, &mut index, &shown, e);
    }
    for x in project.experts.iter().filter(|x| !x.live()) {
        let Some(d) = x.def() else { continue };
        let (state, computer) = row_state(&project.experts, &global.experts, x.id(), here, None);
        let (ExpertRowState::OnlyOn, Some(machine)) = (state, computer) else {
            continue;
        };
        let e = ExpertElsewhere {
            name: Cow::Borrowed(d.name.as_str()),
            machine: Cow::Owned(machine.as_str().to_owned()),
            agent: d.agent,
            last_asked: None,
            global: false,
        };
        put(&mut elsewhere, &mut index, &shown, e);
    }
    out.extend(elsewhere.into_iter().map(Found::Elsewhere));
    out
}

/// What a name means: the one live project expert, else the one live global expert, else the
/// expert elsewhere. Two live experts of one scope are `Ambiguous`, never a fall-through.
pub fn find<'a>(
    name: &str,
    project: &Fold<'a>,
    global: &Fold<'a>,
    lines: &'a [ConsultLine],
    rows: &[Row],
    here: Option<MachineName>,
) -> Result<Found<'a>, ExpertMiss> {
    match project.expert(name) {
        Ok(x) => return Ok(Found::Project(x.clone())),
        Err(ExpertMiss::Ambiguous) => return Err(ExpertMiss::Ambiguous),
        Err(ExpertMiss::Missing) => {}
    }
    match global.expert(name) {
        Ok(x) => return Ok(Found::Global(x.clone())),
        Err(ExpertMiss::Ambiguous) => return Err(ExpertMiss::Ambiguous),
        Err(ExpertMiss::Missing) => {}
    }
    all(project, global, lines, rows, here)
        .into_iter()
        .find(|f| matches!(f, Found::Elsewhere(e) if same_name(&e.name, name)))
        .ok_or(ExpertMiss::Missing)
}
