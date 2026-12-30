//! `pernix expert assign`, `change`, `unassign` and `list --item` (it_6ecb454421 D5, D8, D11, D12,
//! Appendix B "CLI"): the item's experts through `GET` and `POST /api/items/{id}/experts`. pernixd
//! checks rights and states; the expert-run guard is in `http::request`.

use std::fmt::Write as _;
use std::io::Write;

use pernix_model::wire::{CopyView, ErrorKind, ExpertLookup};
use pernix_model::{
    AssignedExpert, ExpertAssignPost, ExpertRowState, ItemExperts, ItemId, ItemPart,
    ProjectEventId, RuleError, SuggestReason, same_name,
};
use serde_json::{Value, json};

use crate::cli::{ExpertAssign, ExpertChange, ExpertUnassign, Global};
use crate::exit::{self, Local};
use crate::expert::{self, States};
use crate::http::Method;
use crate::project::{self, Daemon};

/// The rows a name is looked up in: the shared lookup of the item, or its assigned rows.
enum Among<'a, 'b> {
    Lookup(&'a [ExpertLookup<'b>]),
    Assigned(&'a [AssignedExpert]),
}

/// The expert a name stands for: its id, its name as shown, and the part of an assigned row.
struct Picked {
    expert: ProjectEventId,
    name: Box<str>,
    part: Option<ItemPart>,
}

/// The name step: `assign` and `--to` take what the shared lookup finds, a live project expert,
/// else a live global one here; an expert only on another computer is refused with its text.
/// `change` and `unassign` take an assigned row by id, or by name: the one that lives here, then
/// one only on another computer, then a removed one, the newest first (F6).
fn resolve_name(among: &Among<'_, '_>, name: &str, err: &mut dyn Write) -> Result<Picked, u8> {
    match among {
        Among::Lookup(rows) => {
            let e = expert::named(rows, name, err)?;
            Ok(Picked {
                expert: e.id,
                name: e.name.into(),
                part: None,
            })
        }
        Among::Assigned(rows) => {
            let rank = |a: &AssignedExpert| match a.state {
                ExpertRowState::Here => 0,
                ExpertRowState::OnlyOn => 1,
                ExpertRowState::RemovedProject | ExpertRowState::RemovedComputer => 2,
            };
            let row = rows
                .iter()
                .find(|a| a.expert.to_string() == name)
                .or_else(|| {
                    rows.iter()
                        .filter(|a| same_name(&a.name, name))
                        .min_by_key(|a| (rank(a), std::cmp::Reverse(a.at)))
                });
            let Some(row) = row else {
                let text = RuleError::ExpertNotAssigned { name: name.into() }.to_string();
                let _ = writeln!(err, "{text}");
                return Err(exit::code(ErrorKind::Rule));
            };
            Ok(Picked {
                expert: row.expert,
                name: row.name.clone(),
                part: Some(row.part),
            })
        }
    }
}

/// The assigned row `name` stands for. With `--key`, a row already gone (a rerun after a lost
/// answer) is looked up among the live experts, so the key reaches pernixd, which answers a
/// repeated request as the first time (F10).
fn assigned_row(
    d: &Daemon,
    item: ItemId,
    view: &ItemExperts,
    name: &str,
    global: &Global,
    err: &mut dyn Write,
) -> Result<Picked, u8> {
    let among = Among::Assigned(&view.assigned);
    if global.key.is_some() {
        if let Ok(p) = resolve_name(&among, name, &mut std::io::sink()) {
            return Ok(p);
        }
        let v = lookup(d, item, err)?;
        let rows = expert::rows_of(&v, err)?;
        if let Ok(p) = resolve_name(&Among::Lookup(&rows), name, &mut std::io::sink()) {
            return Ok(p);
        }
    }
    resolve_name(&among, name, err)
}

/// `GET /api/items/{id}/experts`, parsed.
fn item_view(d: &Daemon, item: ItemId, err: &mut dyn Write) -> Result<ItemExperts, u8> {
    let body = d.answer(
        Method::Get,
        &format!("/api/items/{item}/experts"),
        &[],
        None,
        err,
    )?;
    serde_json::from_slice(&body).map_err(|_| project::internal(err))
}

/// `POST /api/items/{id}/experts` with one key per attempt: `done` on success, the view with
/// `--json`.
fn send(
    d: &Daemon,
    item: ItemId,
    post: &ExpertAssignPost,
    done: &str,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let k = project::idem_key(global).ok_or_else(|| {
        let _ = writeln!(err, "no entropy for an idempotency key; pass --key");
        Local::Local.code()
    })?;
    // shortcut: wire bodies have no fallible serialize path.
    let json = serde_json::to_vec(post).unwrap_or_default();
    let body = d.answer(
        Method::Post,
        &format!("/api/items/{item}/experts"),
        &json,
        Some(&k),
        err,
    )?;
    if global.json {
        return expert::line(out, &String::from_utf8_lossy(&body));
    }
    expert::line(out, done)
}

/// `GET /api/experts?item=<id>`: the item's project experts, global ones here and ones elsewhere.
fn lookup(d: &Daemon, item: ItemId, err: &mut dyn Write) -> Result<Value, u8> {
    expert::lookup_value(d, &format!("item={item}"), err)
}

/// The project of `item`, from its record.
fn item_project(d: &Daemon, item: ItemId, err: &mut dyn Write) -> Result<String, u8> {
    let body = d.answer(Method::Get, &format!("/api/items/{item}"), &[], None, err)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| project::internal(err))?;
    let v = v.get("item").unwrap_or(&v);
    v["project"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| project::internal(err))
}

/// The R2.9 text of a local expert `id` picked for `item`: its copy here is local in the item's
/// project. None with `--json`, for an expert in git or a global one, or one not local there.
fn local_note(
    d: &Daemon,
    item: ItemId,
    global: &Global,
    rows: &[ExpertLookup<'_>],
    id: ProjectEventId,
    err: &mut dyn Write,
) -> Result<Option<String>, u8> {
    let copies = rows.iter().find_map(|r| match r {
        ExpertLookup::Project { expert, copies } if expert.id == id => Some(copies),
        _ => None,
    });
    let local = |c: &&CopyView<'_>| c.here && !c.git;
    let Some(copies) = copies.filter(|c| !global.json && c.iter().any(|c| local(&c))) else {
        return Ok(None);
    };
    let project = item_project(d, item, err)?;
    if !copies
        .iter()
        .any(|c| local(&c) && c.project.as_str() == project)
    {
        return Ok(None);
    }
    let saved = expert::ITEM_USE.replace("<project>", &expert::plain(&project));
    Ok(Some(format!("{} {saved}", expert::LOCAL_FIRST)))
}

/// Prints the note of [`local_note`] after the result line.
fn note_line(out: &mut dyn Write, note: Option<String>) -> Result<(), u8> {
    note.map_or(Ok(()), |n| expert::line(out, &n))
}

pub(crate) fn assign(
    d: &Daemon,
    a: &ExpertAssign,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let v = lookup(d, a.item, err)?;
    let rows = expert::rows_of(&v, err)?;
    let pick = resolve_name(&Among::Lookup(&rows), &a.name, err)?;
    let note = local_note(d, a.item, global, &rows, pick.expert, err)?;
    let post = ExpertAssignPost::Assign {
        expert: pick.expert,
        part: a.part,
        required: a.required.unwrap_or(false),
    };
    let done = format!(
        "Assigned \"{}\" to {} on {}",
        pick.name,
        part_word(a.part),
        a.item
    );
    send(d, a.item, &post, &done, global, out, err)?;
    note_line(out, note)
}

pub(crate) fn change(
    d: &Daemon,
    a: &ExpertChange,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    if a.to.is_none() && a.part.is_none() && a.required.is_none() {
        return Err(project::usage(
            err,
            "change needs --to, --part or --required",
        ));
    }
    let view = item_view(d, a.item, err)?;
    let from = assigned_row(d, a.item, &view, &a.name, global, err)?;
    let (to, to_name, note) = match &a.to {
        None => (from.expert, from.name.clone(), None),
        Some(name) => {
            let v = lookup(d, a.item, err)?;
            let rows = expert::rows_of(&v, err)?;
            let pick = resolve_name(&Among::Lookup(&rows), name, err)?;
            let note = local_note(d, a.item, global, &rows, pick.expert, err)?;
            (pick.expert, pick.name, note)
        }
    };
    // Without `--part` the row keeps its part (a `--to` change does not move it to whole item).
    let part = a
        .part
        .or(from.part)
        .or_else(|| {
            view.assigned
                .iter()
                .find(|x| x.expert == to)
                .map(|x| x.part)
        })
        .unwrap_or(ItemPart::Whole);
    let post = ExpertAssignPost::Change {
        from: from.expert,
        to,
        part,
        required: a.required,
    };
    let done = format!(
        "Changed \"{}\" to \"{}\" for {} on {}",
        from.name,
        to_name,
        part_word(part),
        a.item
    );
    send(d, a.item, &post, &done, global, out, err)?;
    note_line(out, note)
}

pub(crate) fn unassign(
    d: &Daemon,
    a: &ExpertUnassign,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let view = item_view(d, a.item, err)?;
    let from = assigned_row(d, a.item, &view, &a.name, global, err)?;
    let post = ExpertAssignPost::Unassign {
        expert: from.expert,
    };
    let done = format!("Unassigned \"{}\" from {}", from.name, a.item);
    send(d, a.item, &post, &done, global, out, err)
}

/// `list --item <id>`: "Assigned:" with part and state, "Others:" with the suggestion reason; with
/// `--json` each expert gains `assignment` or `suggested`, and a removed assigned expert its own entry.
pub(crate) fn list_item(
    d: &Daemon,
    item: ItemId,
    rows: &[ExpertLookup<'_>],
    states: &States,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let view = item_view(d, item, err)?;
    let assigned = |id: ProjectEventId| view.assigned.iter().find(|a| a.expert == id);
    let suggested = |r: &ExpertLookup<'_>| {
        id_of(r).and_then(|id| view.suggested.iter().find(|g| g.expert == id))
    };
    // An expert elsewhere has no id: its assigned row, if any, holds its name and stands for it.
    let held_elsewhere = |r: &ExpertLookup<'_>| {
        matches!(r, ExpertLookup::Elsewhere(x)
            if view.assigned.iter().any(|a| same_name(&a.name, &x.name)))
    };
    if global.json {
        let mut list: Vec<Value> = rows
            .iter()
            .filter(|r| !held_elsewhere(r))
            .map(|r| {
                let mut v = expert::row_json(r, states);
                if let Some(o) = v.as_object_mut() {
                    if let Some(a) = id_of(r).and_then(assigned) {
                        o.insert("assignment".into(), assignment_json(a));
                    }
                    if let Some(g) = suggested(r) {
                        o.insert(
                            "suggested".into(),
                            json!({"word": g.reason.word, "in": g.reason.place}),
                        );
                    }
                }
                v
            })
            .collect();
        // Every assigned row no lookup row holds (F4), keyed as the lookup rows (F9).
        let in_lookup = |id: ProjectEventId| rows.iter().any(|r| id_of(r) == Some(id));
        list.extend(
            view.assigned
                .iter()
                .filter(|a| !in_lookup(a.expert))
                .map(|a| {
                    let scope = match a.state {
                        ExpertRowState::RemovedProject => "project",
                        ExpertRowState::OnlyOn => "elsewhere",
                        ExpertRowState::Here | ExpertRowState::RemovedComputer => "global",
                    };
                    json!({
                        "id": a.expert,
                        "scope": scope,
                        "name": a.name,
                        "description": a.description,
                        "agent": a.agent,
                        "model": a.model,
                        "assignment": assignment_json(a),
                    })
                }),
        );
        return expert::line(out, &expert::to_json(&list));
    }
    let mut s = format!(
        "Experts for {item}. Ask with: pernix expert ask \"<name>\" --item {item} \"<question>\"\n"
    );
    if !view.assigned.is_empty() {
        s.push_str("Assigned:\n");
        for a in &view.assigned {
            let (state, cant) = match a.state {
                ExpertRowState::Here => (
                    String::new(),
                    expert::mark(&expert::availability_for(&a.agent, states)),
                ),
                ExpertRowState::RemovedProject => {
                    (", removed from the project".into(), String::new())
                }
                ExpertRowState::RemovedComputer => {
                    (", removed from this computer".into(), String::new())
                }
                ExpertRowState::OnlyOn => (
                    format!(", only on {}", a.computer.as_deref().unwrap_or_default()),
                    String::new(),
                ),
            };
            // A removed expert has no description left, so its row ends at the state.
            let desc = if a.description.is_empty() {
                String::new()
            } else {
                format!(": {}", a.description)
            };
            let req = if a.required { ", required" } else { "" };
            let _ = writeln!(
                s,
                "  {} ({}{req}{state}){cant}{desc}",
                a.name,
                part_label(a.part),
            );
        }
    }
    if rows.is_empty() && view.assigned.is_empty() {
        s.push_str("No experts in this project. Only the human or the foreman can add one.\n");
    }
    let others: Vec<&ExpertLookup<'_>> = rows
        .iter()
        .filter(|r| !held_elsewhere(r) && id_of(r).and_then(assigned).is_none())
        .collect();
    if !others.is_empty() {
        s.push_str("Others:\n");
        for r in others {
            let sug = suggested(r).map_or_else(String::new, |g| {
                format!(" (suggested: {})", reason(&g.reason))
            });
            let _ = writeln!(s, "  {}", expert::row_line(r, &sug, states));
        }
    }
    expert::write_out(out, &s)
}

/// The id of a lookup row that has one: an expert elsewhere is known only by name.
fn id_of(r: &ExpertLookup<'_>) -> Option<ProjectEventId> {
    match r {
        ExpertLookup::Project { expert: e, .. } | ExpertLookup::Global(e) => Some(e.id),
        ExpertLookup::Elsewhere(_) => None,
    }
}

/// `assignment` of a `--json` entry (it_6ecb454421 "Data and wire changes").
fn assignment_json(a: &AssignedExpert) -> Value {
    let mut v =
        json!({"part": a.part, "by": a.by, "at": a.at, "state": a.state, "required": a.required});
    if let (Some(c), Some(o)) = (&a.computer, v.as_object_mut()) {
        o.insert("computer".into(), json!(c));
    }
    v
}

/// The reason a suggestion gives, as the CLI shows it: "the title mentions Index".
fn reason(r: &SuggestReason) -> String {
    format!("the {} mentions {}", r.place, r.word)
}

/// A part as the done lines name it: "design", "whole item".
fn part_word(p: ItemPart) -> &'static str {
    match p {
        ItemPart::Whole => "whole item",
        ItemPart::Requirements => "requirements",
        ItemPart::Design => "design",
        ItemPart::TestCases => "test cases",
        ItemPart::Tasks => "tasks",
    }
}

/// A part with its role, as the list shows it: "design, architect", "whole item".
fn part_label(p: ItemPart) -> &'static str {
    match p {
        ItemPart::Whole => "whole item",
        ItemPart::Requirements => "requirements, product",
        ItemPart::Design => "design, architect",
        ItemPart::TestCases => "test cases, qa",
        ItemPart::Tasks => "tasks, team lead",
    }
}
