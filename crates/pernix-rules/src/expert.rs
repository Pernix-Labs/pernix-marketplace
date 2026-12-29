//! Which expert a name means (global-experts D5, D6, R3): the project's, this computer's
//! global one, or one known only from an item's record on another computer. Pure: no I/O,
//! no clock. Callers pass both folds, the item's consultation lines and this machine.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use pernix_model::text::MachineName;
use pernix_model::wire::ExpertElsewhere;
use pernix_model::{ConsultLine, ExpertRef, same_name};

use crate::project::{ExpertMiss, ExpertState, Fold};

/// One expert as a name finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found<'a> {
    Project(ExpertState<'a>),
    Global(ExpertState<'a>),
    Elsewhere(ExpertElsewhere<'a>),
}

/// True when a global `started` line is from another computer (D6): its `rev` is not in the
/// global history here and its machine is not `here`.
pub fn from_elsewhere(line: &ConsultLine, global: &Fold<'_>, here: Option<&MachineName>) -> bool {
    let ConsultLine::Started {
        expert: ExpertRef::Global,
        rev,
        machine,
        ..
    } = line
    else {
        return false;
    };
    let known = rev.is_some_and(|r| global.history.iter().any(|e| e.id == r));
    !known && Some(machine) != here
}

/// Every expert a name list shows, once per name: project experts, then global ones, then
/// experts elsewhere. Two live project experts with one name both show and hide the global one.
pub fn all<'a>(
    project: &Fold<'a>,
    global: &Fold<'a>,
    lines: &'a [ConsultLine],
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
    // The latest line of each name elsewhere, in order of first line.
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut elsewhere: Vec<ExpertElsewhere<'a>> = Vec::new();
    for line in lines.iter().filter(|l| from_elsewhere(l, global, here)) {
        let ConsultLine::Started {
            name,
            agent,
            machine,
            at,
            ..
        } = line
        else {
            continue;
        };
        let key = name.to_lowercase();
        if shown.contains(&key) {
            continue;
        }
        let e = ExpertElsewhere {
            name: Cow::Borrowed(name.as_ref()),
            machine: Cow::Borrowed(machine.as_str()),
            agent: *agent,
            last_asked: *at,
        };
        match index.get(&key) {
            Some(&i) => {
                if let Some(old) = elsewhere.get_mut(i).filter(|o| o.last_asked < e.last_asked) {
                    *old = e;
                }
            }
            None => {
                index.insert(key, elsewhere.len());
                elsewhere.push(e);
            }
        }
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
    all(project, global, lines, here)
        .into_iter()
        .find(|f| matches!(f, Found::Elsewhere(e) if same_name(&e.name, name)))
        .ok_or(ExpertMiss::Missing)
}
