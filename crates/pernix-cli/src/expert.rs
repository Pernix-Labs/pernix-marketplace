//! `pernix expert` (expert-settings D7, D9, D14, Appendix B; global-experts D8, D9): add, edit, rm,
//! copy, draft, show, list, log and verify. A project's add, edit, rm and copy save over
//! `POST /api/experts/save`; `--global` writes go to `POST /api/experts/commands`. Reads go to `GET /api/experts` (the lookup),
//! `GET /api/agents`, `GET /api/experts/availability` and `GET /api/items/{id}/consultations`;
//! `draft` to `POST /api/experts/draft`. The expert-run guard is in `http::request`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Read, Write};

use pernix_model::wire::{
    AgentMatrixView, ConsultSessionView, CopyState, CopyView, Did, Error, ErrorDetail, ErrorKind,
    ExpertAvailability, ExpertDraft, ExpertElsewhere, ExpertEverywhere, ExpertLookup, ExpertReason,
    ExpertSaveCode, ExpertSaveRefusal, ExpertSaved, ExpertView, ExpertsAll, LeftPlace,
    ProjectCommand, ProjectRefusal, ProjectSaved, ReasonView, SaveCode,
};
use pernix_model::{
    AgentName, ConsultId, EXPERT_AGENTS, Effort, ItemId, ModelName, PERSONA_MAX, ProjectEventId,
    ProjectKey, RoleAgent, own_model,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cli::{
    Expert, ExpertArgs, ExpertCopy, ExpertDraftArgs, ExpertEdit, ExpertList, ExpertLog, ExpertRm,
    ExpertShow, ExpertVerify, ExpertWrite, Global,
};
use crate::exit::{self, Local};
use crate::expert_assign;
use crate::http::Method;
use crate::out::{self, actor, utc};
use crate::project::{self, Daemon};
use crate::role::{self, ExpertLaunch};
use crate::{Env, build};

const FOREMAN_ONLY: &str = "Only the human or the foreman can change experts. Ask the foreman.";

pub fn run(
    a: &ExpertArgs,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match flow(a, global, env, out, err) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn flow(
    a: &ExpertArgs,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    // `--project` given before the verb escapes clap's conflicts: refuse it here, nothing sent (R6.2).
    if a.project.is_some() {
        if is_global(&a.verb) {
            return Err(project::usage(
                err,
                "--global cannot be used with --project.",
            ));
        }
        if matches!(
            &a.verb,
            Expert::List(ExpertList { item: Some(_), .. })
                | Expert::Show(ExpertShow { item: Some(_), .. })
        ) {
            return Err(project::usage(err, "--item cannot be used with --project."));
        }
    }
    if let Expert::Rm(r) = &a.verb
        && r.all_projects
        && a.project.is_some()
    {
        return Err(project::usage(
            err,
            "--all-projects cannot be used with --project.",
        ));
    }
    let d = Daemon::open(global, env, err).ok_or(Local::Unreachable.code())?;
    // The project key: `--project`, else the project of the repo at the current directory.
    let key = |err: &mut dyn Write| match &a.project {
        Some(Some(k)) => Ok(k.as_str().to_owned()),
        _ => project::default_key(&d, err),
    };
    // Whose experts a verb changes or reads: the ones for all projects, else this project's.
    let scope = |err: &mut dyn Write| -> Result<Scope, u8> {
        if is_global(&a.verb) {
            Ok(Scope::Global)
        } else {
            key(err).map(Scope::Project)
        }
    };
    match &a.verb {
        Expert::Ask(x) => crate::expert_ask::ask(&d, x, global, env, out, err),
        Expert::Wait(w) => crate::expert_ask::wait(&d, w, global, env, out, err),
        Expert::Stop(x) => crate::expert_ask::stop(&d, x, global, env, out, err),
        Expert::Log(l) => log(&d, global, l, out, err),
        Expert::Verify(v) => verify(&d, v, out, err),
        Expert::Draft(x) => draft(&d, &scope, x, global, out, err),
        Expert::Show(n) => show(&d, &scope, n, global, out, err),
        Expert::List(l) => list(&d, &scope, l, global, out, err),
        Expert::Add(w) => add(&d, &scope, &a.project, w, global, out, err),
        Expert::Edit(e) => edit(&d, &scope, e, global, out, err),
        Expert::Rm(r) => rm(&d, &scope, r, global, out, err),
        Expert::Copy(c) => copy(&d, &key(err)?, c, global, out, err),
        Expert::Assign(x) => expert_assign::assign(&d, x, global, out, err),
        Expert::Change(x) => expert_assign::change(&d, x, global, out, err),
        Expert::Unassign(x) => expert_assign::unassign(&d, x, global, out, err),
    }
}

/// The verb's `--global` flag: it reads or changes the experts for all projects (R6.2).
fn is_global(verb: &Expert) -> bool {
    match verb {
        Expert::Add(w) => w.global,
        Expert::Edit(e) => e.write.global,
        Expert::Draft(x) => x.global,
        Expert::Rm(r) => r.global,
        Expert::Show(n) => n.global,
        Expert::List(l) => l.global,
        _ => false,
    }
}

/// Whose experts a verb changes: this project's, or the ones for all projects on this computer.
enum Scope {
    Project(String),
    Global,
}

impl Scope {
    /// The `GET /api/experts` query of this scope.
    fn query(&self) -> String {
        match self {
            Scope::Project(k) => format!("project={}", build::pct(k)),
            Scope::Global => "scope=global".to_owned(),
        }
    }
}

/// What a read names: an item's record (its project's experts and the ones elsewhere), or a scope.
enum Source {
    Item(ItemId),
    Scope(Scope),
}

impl Source {
    fn query(&self) -> String {
        match self {
            Source::Item(i) => format!("item={i}"),
            Source::Scope(s) => s.query(),
        }
    }
}

/// The read a verb's `--item` names, else its scope. clap keeps `--global` and `--item` apart.
fn source_of(
    item: Option<ItemId>,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    err: &mut dyn Write,
) -> Result<Source, u8> {
    match item {
        Some(i) => Ok(Source::Item(i)),
        None => scope(err).map(Source::Scope),
    }
}

// ---- reads ----

/// `GET /api/experts?<query>`, parsed.
pub(crate) fn lookup_value(d: &Daemon, query: &str, err: &mut dyn Write) -> Result<Value, u8> {
    let path = format!("/api/experts?{query}");
    let body = d.answer(Method::Get, &path, &[], None, err)?;
    serde_json::from_slice(&body).map_err(|_| project::internal(err))
}

/// The lookup rows of a parsed `GET /api/experts`.
pub(crate) fn rows_of<'a>(v: &'a Value, err: &mut dyn Write) -> Result<Vec<ExpertLookup<'a>>, u8> {
    Vec::<ExpertLookup<'a>>::deserialize(v).map_err(|_| project::internal(err))
}

/// The name a lookup row goes by.
fn row_name<'a>(r: &'a ExpertLookup<'_>) -> &'a str {
    match r {
        ExpertLookup::Project { expert: e, .. } | ExpertLookup::Global(e) => e.name,
        ExpertLookup::Elsewhere(x) => &x.name,
    }
}

/// `GET /api/agents`, parsed (the reads `pernix agents` shows).
fn agents_value(d: &Daemon, err: &mut dyn Write) -> Result<Value, u8> {
    let body = d.answer(Method::Get, "/api/agents", &[], None, err)?;
    serde_json::from_slice(&body).map_err(|_| project::internal(err))
}

/// The one expert an ask of `name` uses among the lookup `rows` (global-experts R3): its
/// project or global row. A usage line naming the list command when none, the clash refusal
/// (rule exit 10) when two project experts share it (experts D4 `Ambiguous`), the Appendix B
/// refusal (rule exit 10) for one only on another computer (R4.4).
pub(crate) fn named<'a, 'b>(
    rows: &'a [ExpertLookup<'b>],
    name: &str,
    err: &mut dyn Write,
) -> Result<&'a ExpertView<'b>, u8> {
    named_with(rows, name, None, err)
}

/// [`named`] for `ask` of an item in `project`: the refusal of an expert only on another
/// computer gives the text of expert-projects D8, the form that switches git on there.
pub(crate) fn named_ask<'a, 'b>(
    rows: &'a [ExpertLookup<'b>],
    name: &str,
    project: &str,
    err: &mut dyn Write,
) -> Result<&'a ExpertView<'b>, u8> {
    named_with(rows, name, Some(project), err)
}

fn named_with<'a, 'b>(
    rows: &'a [ExpertLookup<'b>],
    name: &str,
    project: Option<&str>,
    err: &mut dyn Write,
) -> Result<&'a ExpertView<'b>, u8> {
    let by_name: Vec<&ExpertLookup<'b>> = rows
        .iter()
        .filter(|r| pernix_model::same_name(row_name(r), name))
        .collect();
    // R13.4: a name that matches wins; else an id picks its row among these rows, so two experts
    // of one name are each reachable by id. An expert only on another computer has no id here.
    let hits = match (by_name.is_empty(), expert_id(name)) {
        (true, Some(id)) => rows
            .iter()
            .filter(|r| matches!(r, ExpertLookup::Project { expert: e, .. } | ExpertLookup::Global(e) if e.id == id))
            .collect(),
        _ => by_name,
    };
    match hits.as_slice() {
        [ExpertLookup::Project { expert: e, .. } | ExpertLookup::Global(e)] => Ok(e),
        [ExpertLookup::Elsewhere(x)] => {
            let _ = match project {
                Some(p) => {
                    // expert-projects D8: the form that switches git on for this project or for a
                    // global expert.
                    let form = match x.global {
                        true => format!("--global --add-project {p} --git on"),
                        false => format!("--project {p} --git on"),
                    };
                    writeln!(
                        err,
                        "{n} lives only on {m}. Ask from that computer, or switch git on for {p} there: pernix expert edit \"{n}\" {form}",
                        n = x.name,
                        m = x.machine
                    )
                }
                None => writeln!(
                    err,
                    "{n} lives only on {m}. Ask from that computer, or run: pernix expert copy \"{n}\" --project",
                    n = x.name,
                    m = x.machine
                ),
            };
            Err(exit::code(ErrorKind::Rule))
        }
        [] => Err(missing(false, name, err)),
        _ => Err(clash(err, name, &hits)),
    }
}

/// The refusal of a name two experts of one scope share (rule exit 10). It lists the ids of the
/// rows that have one (R8.6): a row only on another computer has none here.
fn clash(err: &mut dyn Write, name: &str, rows: &[&ExpertLookup<'_>]) -> u8 {
    let ids: Vec<String> = rows
        .iter()
        .filter_map(|r| match r {
            ExpertLookup::Project { expert: e, .. } | ExpertLookup::Global(e) => {
                Some(e.id.to_string())
            }
            ExpertLookup::Elsewhere(_) => None,
        })
        .collect();
    let _ = match ids.is_empty() {
        true => writeln!(
            err,
            "Two experts are named \"{name}\" in this project. Ask the foreman to remove one."
        ),
        false => writeln!(
            err,
            "Two experts are named \"{name}\" in this project: {}. Use one of these ids, or ask the foreman to remove one.",
            ids.join(", ")
        ),
    };
    exit::code(ErrorKind::Rule)
}

/// No expert has `name`: the Appendix B line of the experts for all projects when `global`,
/// else of the project's (an `--item` read is the item's project).
fn missing(global: bool, name: &str, err: &mut dyn Write) -> u8 {
    match global {
        true => project::usage(
            err,
            &format!("No expert named \"{name}\" for all projects on this computer."),
        ),
        false => project::usage(
            err,
            &format!(
                "No expert named \"{name}\" in this project. Run pernix expert list --item <id>."
            ),
        ),
    }
}

fn show(
    d: &Daemon,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    n: &ExpertShow,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    // An id names its expert from any place, with no project (expert-projects D10, R13.4).
    if n.item.is_none()
        && !n.global
        && let Some(id) = expert_id(&n.name)
    {
        let av = all_value(d, err)?;
        let all = all_of(&av, err)?;
        if let Some(x) = all.experts.iter().find(|x| x.expert.id == id) {
            return show_by_id(x, &read_states(d), global, out);
        }
        // No expert has this id; an expert named like an id is still found by its name below.
        if !all
            .experts
            .iter()
            .any(|x| pernix_model::same_name(x.expert.name, &n.name))
        {
            return Err(no_id(&n.name, err));
        }
    }
    let read = source_of(n.item, scope, err)?;
    let v = lookup_value(d, &read.query(), err)?;
    let rows = rows_of(&v, err)?;
    let hits: Vec<&ExpertLookup<'_>> = rows
        .iter()
        .filter(|r| pernix_model::same_name(row_name(r), &n.name))
        .collect();
    let states = read_states(d);
    // A project read adds each expert's copies and places from GET /api/experts/all (D10).
    let av = match &read {
        Source::Scope(Scope::Project(_)) => Some(all_value(d, err)?),
        _ => None,
    };
    let all = match &av {
        Some(v) => Some(all_of(v, err)?),
        None => None,
    };
    let row = match hits.as_slice() {
        [] => {
            let global = matches!(read, Source::Scope(Scope::Global));
            return Err(missing(global, &n.name, err));
        }
        [row] => *row,
        _ => {
            let views: Vec<&ExpertView<'_>> = hits
                .iter()
                .filter_map(|r| match r {
                    ExpertLookup::Project { expert: e, .. } => Some(e),
                    _ => None,
                })
                .collect();
            return show_clash(&views, &n.name, &states, global.json, out);
        }
    };
    if global.json {
        return line(out, &to_json(&row_json_in(row, &states, all.as_ref())));
    }
    let lines = lines_in(row, all.as_ref(), true);
    match row {
        ExpertLookup::Elsewhere(x) => show_elsewhere(x, out),
        ExpertLookup::Global(e) => show_expert(
            e,
            &availability_of(e, &states),
            "all projects on this computer",
            "",
            &lines,
            shown_id(n, e),
            out,
        ),
        ExpertLookup::Project { expert: e, .. } => {
            // The project's expert hides a global one of the same name: say so first (R3.6).
            let mut prefix = String::new();
            if global_named(d, &n.name, err)? {
                let _ = writeln!(
                    prefix,
                    "Two experts are named {}. This project's one is used.",
                    n.name
                );
            }
            show_expert(
                e,
                &availability_of(e, &states),
                "this project",
                &prefix,
                &lines,
                shown_id(n, e),
                out,
            )
        }
    }
}

/// No expert on this computer has the id `text` (D10): the unknown-expert line and exit 16.
fn no_id(text: &str, err: &mut dyn Write) -> u8 {
    let _ = writeln!(err, "No expert with id {text} on this computer.");
    exit::code(ErrorKind::NotFound)
}

/// `show` of an expert named by its id (expert-projects D10): its projects, from any place.
fn show_by_id(
    x: &ExpertEverywhere<'_>,
    states: &States,
    global: &Global,
    out: &mut dyn Write,
) -> Result<(), u8> {
    if global.json {
        let scope = if x.global { "global" } else { "project" };
        return line(
            out,
            &to_json(&with_projects(listed_json(&x.expert, states, scope), x)),
        );
    }
    let scope = if x.global {
        "all projects on this computer"
    } else {
        "its projects"
    };
    show_expert(
        &x.expert,
        &availability_of(&x.expert, states),
        scope,
        "",
        &project_lines(x, true),
        Some(x.expert.id),
        out,
    )
}

/// The id `show` prints for `e` (R13.2): every `show` but the one of `--item`, which keeps its text.
fn shown_id(n: &ExpertShow, e: &ExpertView<'_>) -> Option<ProjectEventId> {
    n.item.is_none().then_some(e.id)
}

/// Whether an expert for all projects on this computer is named `name`.
fn global_named(d: &Daemon, name: &str, err: &mut dyn Write) -> Result<bool, u8> {
    let v = lookup_value(d, &Scope::Global.query(), err)?;
    let rows = rows_of(&v, err)?;
    Ok(rows
        .iter()
        .any(|r| matches!(r, ExpertLookup::Global(e) if pernix_model::same_name(e.name, name))))
}

/// `show` of one expert in full: `prefix` first, then the scope it is for, its fields and instructions.
fn show_expert(
    e: &ExpertView<'_>,
    availability: &Availability,
    scope: &str,
    prefix: &str,
    lines: &[String],
    id: Option<ProjectEventId>,
    out: &mut dyn Write,
) -> Result<(), u8> {
    let mut s = prefix.to_owned();
    let _ = writeln!(s, "{}{}", e.name, mark(availability));
    let _ = writeln!(s, "For: {scope}");
    let _ = writeln!(s, "Ask it about: {}", e.description);
    let _ = writeln!(s, "Agent: {}", agent_line(e));
    let _ = writeln!(s, "Changed by {} at {}", actor(&e.by), utc(e.at));
    if let Some(id) = id {
        let _ = writeln!(s, "Id: {id}");
    }
    let _ = writeln!(s, "Rev: {}", e.rev);
    if let Some(r) = &e.reason {
        let _ = writeln!(s, "Reason: {r}");
    }
    if !lines.is_empty() {
        s.push_str("Projects:\n");
        for l in lines {
            let _ = writeln!(s, "  {l}");
        }
    }
    match &e.instructions {
        Some(t) => {
            s.push_str("Instructions:\n");
            for l in t.lines() {
                let _ = writeln!(s, "  {l}");
            }
        }
        None if e.instructions_hidden => {
            s.push_str("Instructions: shown only to the human and the foreman.\n");
        }
        None => {}
    }
    write_out(out, &s)
}

/// `show` of an expert known only from an item's record: where it lives, never its instructions (R4.6).
fn show_elsewhere(x: &ExpertElsewhere<'_>, out: &mut dyn Write) -> Result<(), u8> {
    let mut s = String::new();
    let _ = writeln!(s, "{} lives only on {}.", x.name, x.machine);
    let _ = writeln!(s, "Agent: {}", role_line(&x.agent));
    if let Some(at) = x.last_asked {
        let _ = writeln!(s, "Last asked: {}", utc(at));
    }
    write_out(out, &s)
}

/// `show` of a name two live experts share: both, each with its id, author and time (exit 0).
fn show_clash(
    hits: &[&ExpertView<'_>],
    name: &str,
    states: &States,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), u8> {
    if json {
        let listed: Vec<_> = hits
            .iter()
            .map(|e| Listed {
                expert: e,
                availability: availability_of(e, states),
                scope: "project",
            })
            .collect();
        return line(out, &to_json(&listed));
    }
    let mut s = format!("Two experts are named \"{name}\" in this project.\n");
    for e in hits {
        let _ = writeln!(s, "{}  Changed by {} at {}", e.id, actor(&e.by), utc(e.at));
    }
    write_out(out, &s)
}

fn agent_line(e: &ExpertView<'_>) -> String {
    let mut parts = vec![e.agent.to_owned()];
    parts.extend(e.model.map(str::to_owned));
    parts.extend(e.effort.map(|x| x.as_str().to_owned()));
    parts.join(" ")
}

fn role_line(a: &RoleAgent) -> String {
    let mut parts = vec![a.agent.as_str().to_owned()];
    parts.extend(a.model.map(|m| m.as_str().to_owned()));
    parts.extend(a.effort.map(|x| x.as_str().to_owned()));
    parts.join(" ")
}

fn list(
    d: &Daemon,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    l: &ExpertList,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    if l.all {
        return list_all(d, global, out, err);
    }
    let read = source_of(l.item, scope, err)?;
    let v = lookup_value(d, &read.query(), err)?;
    let rows = rows_of(&v, err)?;
    let states = read_states(d);
    if let Some(item) = l.item {
        return expert_assign::list_item(d, item, &rows, &states, global, out, err);
    }
    // A project read adds each expert's copies and places from GET /api/experts/all (D10).
    let av = match &read {
        Source::Scope(Scope::Project(_)) => Some(all_value(d, err)?),
        _ => None,
    };
    let all = match &av {
        Some(v) => Some(all_of(v, err)?),
        None => None,
    };
    if global.json {
        let listed: Vec<Value> = rows
            .iter()
            .map(|r| row_json_in(r, &states, all.as_ref()))
            .collect();
        return line(out, &to_json(&listed));
    }
    let mut s = String::new();
    match l.item {
        Some(i) => {
            let _ = writeln!(
                s,
                "Experts for {i}. Ask with: pernix expert ask \"<name>\" --item {i} \"<question>\""
            );
        }
        None => s.push_str(
            "Experts. Ask with: pernix expert ask \"<name>\" --item <id> \"<question>\"\n",
        ),
    }
    if rows.is_empty() {
        let empty = match &read {
            Source::Scope(Scope::Global) => {
                format!("No experts for all projects on this computer. {NEW_GLOBAL}\n")
            }
            _ => "No experts in this project. Only the human or the foreman can add one.\n"
                .to_owned(),
        };
        s.push_str(&empty);
    } else {
        s.push_str("Others:\n");
        for r in &rows {
            let _ = writeln!(s, "  {}", listed_row(r, &states));
            for text in lines_in(r, all.as_ref(), false) {
                let _ = writeln!(s, "    {text}");
            }
        }
    }
    write_out(out, &s)
}

/// `list --all` (expert-projects D10): every expert once with its id, then its project lines, then
/// the projects whose experts can't be read. `--json` is the body of `GET /api/experts/all` as sent.
fn list_all(
    d: &Daemon,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let body = d.answer(Method::Get, ALL_PATH, &[], None, err)?;
    if global.json {
        let text = std::str::from_utf8(&body).map_err(|_| project::internal(err))?;
        return line(out, text);
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| project::internal(err))?;
    let all = ExpertsAll::deserialize(&v).map_err(|_| project::internal(err))?;
    let states = read_states(d);
    let mut s = String::from(
        "Experts. Ask with: pernix expert ask \"<name>\" --item <id> \"<question>\"\n",
    );
    if all.experts.is_empty() {
        s.push_str("No experts on this computer. Only the human or the foreman can add one.\n");
    } else {
        s.push_str("Others:\n");
        for x in &all.experts {
            let _ = writeln!(s, "  {}", listed_line(&x.expert, x.global, &states));
            for text in project_lines(x, false) {
                let _ = writeln!(s, "    {text}");
            }
        }
    }
    if !all.unreadable.is_empty() {
        s.push_str("Can't read the experts of:\n");
        for u in &all.unreadable {
            let mut line = String::new();
            let head = format!("  {}", plain(u.project.as_str()));
            push_reason(&mut line, &head, reason_text(&u.reason));
            let _ = writeln!(s, "{line}");
        }
    }
    write_out(out, &s)
}

/// The `GET /api/experts/all` body of `d`, parsed.
fn all_value(d: &Daemon, err: &mut dyn Write) -> Result<Value, u8> {
    let body = d.answer(Method::Get, ALL_PATH, &[], None, err)?;
    serde_json::from_slice(&body).map_err(|_| project::internal(err))
}

/// The parsed `GET /api/experts/all` of `v`.
fn all_of<'a>(v: &'a Value, err: &mut dyn Write) -> Result<ExpertsAll<'a>, u8> {
    ExpertsAll::deserialize(v).map_err(|_| project::internal(err))
}

/// The expert of `all` a lookup row names; None for an expert known only elsewhere.
fn everywhere_for<'a, 'b>(
    all: Option<&'a ExpertsAll<'b>>,
    r: &ExpertLookup<'_>,
) -> Option<&'a ExpertEverywhere<'b>> {
    let id = match r {
        ExpertLookup::Project { expert: e, .. } | ExpertLookup::Global(e) => e.id,
        ExpertLookup::Elsewhere(_) => return None,
    };
    all?.experts.iter().find(|x| x.expert.id == id)
}

/// The project lines of a lookup row, empty without a read of `all` (D10).
fn lines_in(r: &ExpertLookup<'_>, all: Option<&ExpertsAll<'_>>, by: bool) -> Vec<String> {
    everywhere_for(all, r)
        .map(|x| project_lines(x, by))
        .unwrap_or_default()
}

/// `row_json` with the fields of expert-projects D9 in a project read.
fn row_json_in(r: &ExpertLookup<'_>, states: &States, all: Option<&ExpertsAll<'_>>) -> Value {
    match everywhere_for(all, r) {
        Some(x) => with_projects(row_json(r, states), x),
        None => row_json(r, states),
    }
}

/// `v` with the fields of expert-projects D9 that a project read adds: `global`, `copies`, `left`.
fn with_projects(mut v: Value, x: &ExpertEverywhere<'_>) -> Value {
    if let Value::Object(m) = &mut v {
        m.insert("global".into(), json!(x.global));
        m.insert("copies".into(), json!(x.copies));
        m.insert("left".into(), json!(x.left));
    }
    v
}

/// The lines under one expert (expert-projects D10): each copy with its state, the place where it
/// is not live, and "text still in the repo" where a repo keeps its text. `by`: a copy also names its
/// author and time (`show`).
pub(crate) fn project_lines(e: &ExpertEverywhere<'_>, by: bool) -> Vec<String> {
    let mut out = Vec::new();
    for c in &e.copies {
        out.push(copy_line(c, by));
        if c.text_in_repo && !c.git {
            out.push(text_line(c.project.as_str()));
        }
    }
    for l in &e.left {
        if let (LeftPlace::Off, Some(m)) = (l.place, &l.computer) {
            out.push(format!(
                "{}: only on {}",
                plain(l.project.as_str()),
                plain(m)
            ));
        }
        if l.text_in_repo {
            out.push(text_line(l.project.as_str()));
        }
    }
    out
}

/// One copy's line: `alpha: in git`, `beta: only on this computer`, with its state and reason.
fn copy_line(c: &CopyView<'_>, by: bool) -> String {
    let place = if c.git {
        "in git"
    } else {
        "only on this computer"
    };
    let mut s = format!("{}: {place}", plain(c.project.as_str()));
    if !c.here {
        s.push_str(", the project is not here now");
    } else {
        let why = c.reason.as_ref().and_then(reason_text);
        match c.state {
            CopyState::InStep => {}
            CopyState::Later => push_reason(&mut s, ", gets the last change later", why),
            CopyState::NameTaken => push_reason(&mut s, ", not updated", why),
        }
    }
    if by {
        let _ = write!(s, ", changed by {} at {}", actor(&c.by), utc(c.at));
    }
    s
}

/// `head`, then the reason after a colon when there is one.
fn push_reason(s: &mut String, head: &str, why: Option<String>) {
    s.push_str(head);
    if let Some(r) = why {
        let _ = write!(s, ": {r}");
    }
}

fn text_line(project: &str) -> String {
    format!("text still in the repo of {}", plain(project))
}

/// The head line of an expert a listing shows (expert-projects R13.2): its name, its id, the scope
/// when it is for all projects, the mark of an agent that can't run, and its description.
fn listed_line(e: &ExpertView<'_>, global: bool, states: &States) -> String {
    let scope = if global {
        " (all projects on this computer)"
    } else {
        ""
    };
    format!(
        "{} ({}){scope}{}: {}",
        plain(e.name),
        e.id,
        mark(&availability_of(e, states)),
        plain(&e.description)
    )
}

/// One row of the project or `--global` list: [`listed_line`] for a listed expert, `row_line`
/// for one only on another computer (no id here).
fn listed_row(r: &ExpertLookup<'_>, states: &States) -> String {
    match r {
        ExpertLookup::Project { expert: e, .. } => listed_line(e, false, states),
        ExpertLookup::Global(e) => listed_line(e, true, states),
        ExpertLookup::Elsewhere(_) => row_line(r, "", states),
    }
}

/// One lookup row of `list`: its name, the scope or computer it names, `sug` (a suggestion reason
/// or empty), and the mark of an agent that can't run.
pub(crate) fn row_line(r: &ExpertLookup<'_>, sug: &str, states: &States) -> String {
    match r {
        ExpertLookup::Project { expert: e, .. } => format!(
            "{}{sug}{}: {}",
            e.name,
            mark(&availability_of(e, states)),
            e.description
        ),
        ExpertLookup::Global(e) => format!(
            "{} (all projects on this computer){sug}{}: {}",
            e.name,
            mark(&availability_of(e, states)),
            e.description
        ),
        ExpertLookup::Elsewhere(x) => format!("{} (only on {})", x.name, x.machine),
    }
}

/// One lookup row as `--json` shows it. An expert elsewhere is its lookup record, `scope` included.
pub(crate) fn row_json(r: &ExpertLookup<'_>, states: &States) -> Value {
    match r {
        ExpertLookup::Project { expert: e, .. } => listed_json(e, states, "project"),
        ExpertLookup::Global(e) => listed_json(e, states, "global"),
        // shortcut: wire views have no fallible serialize path.
        ExpertLookup::Elsewhere(_) => serde_json::to_value(r).unwrap_or_default(),
    }
}

fn listed_json(e: &ExpertView<'_>, states: &States, scope: &'static str) -> Value {
    // shortcut: wire views have no fallible serialize path.
    serde_json::to_value(Listed {
        expert: e,
        availability: availability_of(e, states),
        scope,
    })
    .unwrap_or_default()
}

/// Each expert agent's state from `GET /api/experts/availability` (expert-settings D9). A failed read
/// is empty: every agent `unknown`, no mark, and the command still exits 0.
pub(crate) type States = BTreeMap<String, ExpertAvailability>;

pub(crate) fn read_states(d: &Daemon) -> States {
    d.answer(
        Method::Get,
        "/api/experts/availability",
        &[],
        None,
        &mut io::sink(),
    )
    .ok()
    .and_then(|b| serde_json::from_slice(&b).ok())
    .unwrap_or_default()
}

/// One expert as `--json` shows it: its record, whether its agent can run (expert-settings D9) and
/// whose it is (global-experts D8).
#[derive(Serialize)]
struct Listed<'a, 'b> {
    #[serde(flatten)]
    expert: &'a ExpertView<'b>,
    availability: Availability,
    /// `project` or `global`.
    scope: &'static str,
}

#[derive(Serialize)]
pub(crate) struct Availability {
    state: ExpertAvailability,
    /// The text after "can't run:", `None` when the expert can run or the state is unknown.
    reason: Option<String>,
}

fn availability_of(e: &ExpertView<'_>, states: &States) -> Availability {
    availability_for(e.agent, states)
}

/// The availability of an expert's agent `agent`; unknown when the read did not list it.
pub(crate) fn availability_for(agent: &str, states: &States) -> Availability {
    let state = states
        .get(agent)
        .copied()
        .unwrap_or(ExpertAvailability::Unknown);
    let reason = match state {
        ExpertAvailability::NotInstalled => Some(format!("{agent} is not installed")),
        ExpertAvailability::SignedOut => Some(format!("{agent} is signed out")),
        ExpertAvailability::Ok | ExpertAvailability::Unknown => None,
    };
    Availability { state, reason }
}

/// The text mark of an expert that can't run: ` (can't run: claude is signed out)`.
pub(crate) fn mark(a: &Availability) -> String {
    a.reason
        .as_ref()
        .map_or_else(String::new, |r| format!(" (can't run: {r})"))
}

fn log(
    d: &Daemon,
    global: &Global,
    l: &ExpertLog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let raw = consultations_body(d, l.item, l.session, err)?;
    let v: Value = serde_json::from_slice(&raw).map_err(|_| project::internal(err))?;
    let all = Vec::<ConsultSessionView<'_>>::deserialize(&v).map_err(|_| project::internal(err))?;
    let picked = pick(&all, l.session, l.item, err)?;
    if global.json {
        return match l.session {
            None => line(out, &String::from_utf8_lossy(&raw)),
            Some(_) => line(out, &to_json(&picked)),
        };
    }
    let mut s = String::new();
    if picked.is_empty() {
        let _ = writeln!(s, "No expert chats on {}.", l.item);
    }
    for c in &picked {
        let asker = c
            .turns
            .first()
            .map_or_else(String::new, |t| actor(&t.asker));
        // The computer of an expert from another one (global-experts R4.3).
        let from = c.from.map_or_else(String::new, |m| format!(" (from {m})"));
        // The agent and its model; no model set = the agent only (expert-agents D10).
        let model = c
            .expert_model
            .as_deref()
            .map_or_else(String::new, |m| format!(" {m}"));
        let _ = writeln!(
            s,
            "{}  {}{from}  {}{model}  asked by {asker}",
            c.id, c.expert_name, c.expert_agent
        );
        for t in &c.turns {
            let _ = writeln!(s, "  #{} {}", t.turn, t.q);
            match (&t.answer, t.failed) {
                (Some(a), _) => {
                    for ln in a.lines() {
                        let _ = writeln!(s, "     {ln}");
                    }
                }
                (None, Some(f)) => {
                    let _ = writeln!(s, "     failed: {}", out::name(&f));
                }
                (None, None) => s.push_str("     still answering\n"),
            }
        }
    }
    write_out(out, &s)
}

/// `GET /api/items/{id}/consultations` as bytes (the `--json` body).
/// `GET /api/items/{id}/consultations`, only session `cs` when given (the route's filter).
pub(crate) fn consultations_body(
    d: &Daemon,
    item: ItemId,
    cs: Option<ConsultId>,
    err: &mut dyn Write,
) -> Result<Vec<u8>, u8> {
    let path = match cs {
        Some(cs) => format!("/api/items/{item}/consultations?session={cs}"),
        None => format!("/api/items/{item}/consultations"),
    };
    d.answer(Method::Get, &path, &[], None, err)
}

/// The sessions to print: all, or the one `--session` names.
fn pick<'a, 'b>(
    all: &'a [ConsultSessionView<'b>],
    session: Option<ConsultId>,
    item: ItemId,
    err: &mut dyn Write,
) -> Result<Vec<&'a ConsultSessionView<'b>>, u8> {
    let Some(cs) = session else {
        return Ok(all.iter().collect());
    };
    let hit: Vec<_> = all.iter().filter(|c| c.id == cs).collect();
    if hit.is_empty() {
        return Err(project::usage(
            err,
            &format!("No chat {cs} on {item}. Leave out --session to start a new one."),
        ));
    }
    Ok(hit)
}

// ---- draft ----

const BUSY: &str = "Another fill-in is running. Try again when it ends.";

/// An agent's name as its texts show it: `claude` is `Claude` (assist-agent R6.4).
fn display(agent: &str) -> String {
    let mut c = agent.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The agent a refusal names: `detail.unavailable.reason` (assist-agent D4, D7).
fn refused_agent(v: Option<&Value>) -> String {
    v.and_then(|v| v["detail"]["unavailable"]["reason"].as_str())
        .unwrap_or_default()
        .to_owned()
}

/// `expert draft "<prompt>"` (expert-settings D3, D4, D7): the reply as text or `--json`. Saves nothing.
fn draft(
    d: &Daemon,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    x: &ExpertDraftArgs,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    // The expert to change, as its newest text holds it (draft D18, D19); none for a new one.
    let expert = match &x.expert {
        Some(name) => Some(edit_source(d, scope, name, err)?),
        None if x.global => {
            return Err(project::usage(
                err,
                "--global needs --expert: it names the expert to change.",
            ));
        }
        None => None,
    };
    let prompt = if x.prompt == "-" {
        let mut s = String::new();
        io::stdin()
            .read_to_string(&mut s)
            .map_err(|_| Local::Local.code())?;
        s
    } else {
        x.prompt.clone()
    };
    let form = form_id(err)?;
    // shortcut: the request body is strings and the expert's fields, serializing it cannot fail.
    let mut req = json!({ "prompt": prompt, "form": form });
    if let Some(e) = &expert {
        req["expert"] = e.clone();
    }
    let body = serde_json::to_vec(&req).unwrap_or_default();
    let (head, raw) = d.stream("/api/experts/draft", &body, err)?;
    if head.status != 200 {
        return Err(draft_refusal(&raw, err));
    }
    // The run's last non-blank line; blank lines are keepalives.
    let text = String::from_utf8_lossy(&raw);
    let Some(last) = text.lines().rev().find(|l| !l.trim().is_empty()) else {
        return Err(d.lost(err, Local::Unreachable));
    };
    let v: Value = serde_json::from_str(last).map_err(|_| project::internal(err))?;
    if let Some(f) = v.get("draft") {
        let f: ExpertDraft =
            serde_json::from_value(f.clone()).map_err(|_| project::internal(err))?;
        if expert.is_some() {
            let changed: Vec<&str> = v["changed"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            return edit_out(out, err, &f, &changed, global.json);
        }
        if global.json {
            return line(out, &to_json(&f));
        }
        return write_out(out, &draft_text(&f));
    }
    // The agent named is the one that ran (assist-agent D11), not the setting's.
    let agent = display(v["agent"].as_str().unwrap_or_default());
    let unavailable = exit::code(ErrorKind::Unavailable);
    let edit = expert.is_some();
    let (code, msg) = match v["error"].as_str() {
        Some("signed-out") => (
            exit::code(ErrorKind::Auth),
            format!("{agent} is signed out on this computer. Sign in and try again."),
        ),
        Some("bad-reply") if edit => (
            unavailable,
            format!("{agent}'s reply didn't fit the form. Try again or change it yourself."),
        ),
        Some("bad-reply") => (
            unavailable,
            format!("{agent}'s reply didn't fit the form. Try again or fill it in yourself."),
        ),
        Some("timed-out") => (
            unavailable,
            format!(
                "{agent} took longer than 5 minutes. Ask for a smaller change, or edit the fields yourself."
            ),
        ),
        Some("too-old") => (
            unavailable,
            format!("{agent} is too old for AI help. Update {agent} and try again."),
        ),
        Some("failed") if edit => (
            unavailable,
            format!(
                "{agent} couldn't change the form. Try again or check `pernix settings ai-help`."
            ),
        ),
        Some("failed") => (
            unavailable,
            format!(
                "{agent} couldn't fill in the form. Try again or check `pernix settings ai-help`."
            ),
        ),
        _ => return Err(project::internal(err)),
    };
    let _ = writeln!(err, "{msg}");
    Err(code)
}

/// A random id for the open form (expert-settings D4): each `draft` is its own form.
fn form_id(err: &mut dyn Write) -> Result<String, u8> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|_| {
        let _ = writeln!(err, "no entropy for a fill-in id");
        Local::Local.code()
    })?;
    Ok(format!("{:016x}", u64::from_le_bytes(b)))
}

/// The expert `--expert` names, as its newest text holds it: the six fields the draft run gets
/// (draft D18, D19). Refused with nothing sent when its instructions are hidden from this reader.
fn edit_source(
    d: &Daemon,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    name: &str,
    err: &mut dyn Write,
) -> Result<Value, u8> {
    let id = match expert_id(name) {
        Some(id) => id,
        None => {
            let s = scope(err)?;
            let v = lookup_value(d, &s.query(), err)?;
            let rows = rows_of(&v, err)?;
            expert_to_change(&rows, &s, name, None, err)?.id
        }
    };
    let body = d.answer(Method::Get, ALL_PATH, &[], None, err)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| project::internal(err))?;
    let all = ExpertsAll::deserialize(&v).map_err(|_| project::internal(err))?;
    let Some(x) = all.experts.iter().find(|x| x.expert.id == id) else {
        return Err(no_id(&id.to_string(), err));
    };
    let e = &x.expert;
    if e.instructions_hidden {
        let _ = writeln!(err, "{FOREMAN_ONLY}");
        return Err(exit::code(ErrorKind::Rule));
    }
    Ok(json!({
        "name": e.name,
        "description": e.description,
        "instructions": e.instructions.as_deref().unwrap_or_default(),
        "agent": e.agent,
        "model": e.model,
        "effort": e.effort.as_ref().map(Effort::as_str),
    }))
}

/// An edit draft's answer: the whole expert and the keys the run changed (draft D20). Saves nothing.
fn edit_out(
    out: &mut dyn Write,
    err: &mut dyn Write,
    f: &ExpertDraft,
    changed: &[&str],
    json: bool,
) -> Result<(), u8> {
    if json {
        let mut v = serde_json::to_value(f).map_err(|_| project::internal(err))?;
        v["changed"] = json!(changed);
        return line(out, &to_json(&v));
    }
    let head = match changed.is_empty() {
        true => "Nothing changed.\n".to_owned(),
        false => {
            let labels: Vec<&str> = changed.iter().map(|k| field_label(k)).collect();
            format!("Changed: {}\n", labels.join(", "))
        }
    };
    write_out(out, &format!("{head}{}", draft_text(f)))
}

/// The text label of a changed key of an edit draft.
fn field_label(key: &str) -> &'static str {
    match key {
        "name" => "Name",
        "description" => "Ask it about",
        "instructions" => "Instructions",
        "agent" => "Agent",
        "model" => "Model",
        _ => "Effort",
    }
}

/// The text of a draft's fields. Instructions come last: their line breaks stay as Claude wrote them.
fn draft_text(f: &ExpertDraft) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Name: {}", f.name);
    let _ = writeln!(s, "Ask it about: {}", f.description);
    let _ = writeln!(s, "Agent: {}", f.agent);
    if let Some(m) = &f.model {
        let _ = writeln!(s, "Model: {m}");
    }
    if let Some(e) = &f.effort {
        let _ = writeln!(s, "Effort: {}", e.as_str());
    }
    let _ = writeln!(s, "Instructions: {}", f.instructions.trim());
    s
}

/// A draft refused before any run: the approved text of its kind, else the daemon's own line.
/// Review round 2 API-1: the draft's 503 when Orca lists no expert agent.
const NO_EXPERT_AGENT: &str = "No expert agent is installed on this computer. Install Claude, Codex, OpenCode or Antigravity.";

fn draft_refusal(body: &[u8], err: &mut dyn Write) -> u8 {
    let v: Option<Value> = serde_json::from_slice(body).ok();
    match v.as_ref().and_then(|v| v["kind"].as_str()) {
        Some("draft-busy") => {
            let _ = writeln!(err, "{BUSY}");
            exit::code(ErrorKind::DraftBusy)
        }
        Some("agent-missing") => {
            let agent = display(&refused_agent(v.as_ref()));
            let _ = writeln!(
                err,
                "Pernix can't find {agent}. If it is installed, run `pernix daemon install` again."
            );
            exit::code(ErrorKind::AgentMissing)
        }
        Some("ai-help-agent") => {
            let agent = display(&refused_agent(v.as_ref()));
            let _ = writeln!(
                err,
                "AI help no longer works with {agent}. Choose another with `pernix settings ai-help --agent`."
            );
            exit::code(ErrorKind::AiHelpAgent)
        }
        Some("unavailable") if refused_agent(v.as_ref()) == "expert-agents" => {
            let _ = writeln!(err, "{NO_EXPERT_AGENT}");
            exit::code(ErrorKind::Unavailable)
        }
        _ => out::error(err, body).unwrap_or_else(|l| {
            let _ = writeln!(err, "internal: undecodable error body from pernixd");
            l.code()
        }),
    }
}

// ---- writes ----

/// The texts of expert-projects D10 (R2.9, R3.3, R3.6, R3.7, R4.5, R10.7). `<project>` and
/// `<computer>` are filled in; each is printed after the results, once per project it names.
pub(crate) const LOCAL_FIRST: &str = "The expert itself is stored only on this computer.";
pub(crate) const ITEM_USE: &str = "When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of <project>.";
const GIT_ON_NOTE: &str = "Everyone who can read the repo of <project> can read this expert. You can turn this off later, but text that was committed can't be fully taken back.";
const GIT_OFF_HEAD: &str = "New changes stay on this computer.";
const GIT_OFF_NAME: &str = "The repo of <project> now names it: <computer>.";
const GIT_OFF_TAIL: &str = "The text saved so far stays in the repo, and everyone who can read the repo can still read it. Your other computers can no longer use this expert in <project>.";
const REMOVED_NOTE: &str = "The expert is removed from <project>. Its saved text stays in the repo and in its git history.";
const WHOLE_NOTE: &str = "A project that is not on this computer keeps its copy.";
const GLOBAL_NOTE: &str = "Projects you did not choose can no longer use this expert.";
const PARTIAL_HEAD: &str = "Saved only in some projects.";
const PART_HEAD: &str = "Saved only in part. The edit was not saved.";
const NOTHING_SAVED: &str = "Nothing was saved.";
const NEW_GLOBAL: &str =
    "New experts belong to projects. Choose them with --add-project <project>.";
const SAVE_PATH: &str = "/api/experts/save";
const ALL_PATH: &str = "/api/experts/all";

/// Help of `--add-project`, `--git`, `--rm-project` and `--all-projects`, and of `rm`: the texts
/// their results print (R2.9, R3.3, R3.6, R3.7, R4.5, R10.7).
pub(crate) const ADD_PROJECT_HELP: &str = "A project the expert joins (repeatable). The expert itself is stored only on this computer. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of <project>. With --global, projects you did not choose can no longer use this expert.";
pub(crate) const GIT_HELP: &str = "Git choice of a project, on or off (repeatable). --git on without a key is for the project of --project. on: Everyone who can read the repo of <project> can read this expert. You can turn this off later, but text that was committed can't be fully taken back. off: New changes stay on this computer. The text saved so far stays in the repo, and everyone who can read the repo can still read it. Your other computers can no longer use this expert in <project>. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of <project>.";
pub(crate) const REMOVE_PROJECT_HELP: &str = "A project the expert leaves (repeatable). The expert is removed from <project>. Its saved text stays in the repo and in its git history.";
pub(crate) const REMOVE_HELP: &str = "Remove an expert from the project, or from every project with --all-projects. The expert is removed from <project>. Its saved text stays in the repo and in its git history. A project that is not on this computer keeps its copy.";
pub(crate) const GLOBAL_HELP: &str = "The expert for all projects on this computer, not the project's. A new one is refused: choose projects with --add-project.";
pub(crate) const ALL_PROJECTS_HELP: &str = "Remove the expert from every project on this computer. A project that is not on this computer keeps its copy.";

/// What a save's texts and refusals name: the expert's name and id, and what the command did.
struct Saving {
    id: Option<String>,
    /// A new expert: `no-project` then asks for a project, not for the removal of the last one.
    new: bool,
    /// `rm --all-projects`: R4.5 is printed.
    whole: bool,
    /// `edit --global --add-project`: R10.7 is printed.
    global_into: bool,
    /// An id no list held: pernixd's not-found answer is the unknown-expert line (exit 16).
    unknown: bool,
    /// The command named the expert by its name, not its id: its repeat names the id (N2).
    by_name: bool,
    /// `rm --all-projects` without `--json`: the projects whose experts can't be read (R4.5).
    unreadable: Vec<String>,
}

/// The last line of an unfinished save: its repeat with the key. A command that named the
/// expert by its name repeats with the id too, because the name may be gone by then.
fn again_line(key: &str, s: &Saving) -> String {
    match (s.by_name, s.id.as_deref()) {
        (true, Some(id)) => {
            format!("Run the same command again with --key {key} and {id} in place of the name.")
        }
        _ => format!("Run the same command again with --key {key}."),
    }
}

/// One expert a write changes: its id and the fields its agent unit keeps (`edit`).
struct Cur {
    id: ProjectEventId,
    name: String,
    agent: String,
    model: Option<String>,
    effort: Option<Effort>,
    /// Live for all projects here and in no project here (an id's read of `/api/experts/all`).
    global_only: bool,
}

impl Cur {
    fn of(e: &ExpertView<'_>) -> Cur {
        Cur {
            id: e.id,
            name: e.name.to_owned(),
            agent: e.agent.to_owned(),
            model: e.model.map(str::to_owned),
            effort: e.effort,
            global_only: false,
        }
    }
}

/// `Scope::Project`'s key; a global scope has none (a project add never has one).
fn key_of(s: Scope) -> String {
    match s {
        Scope::Project(k) => k,
        Scope::Global => String::new(),
    }
}

/// The expert id a name argument is, when it is one (`pe_…`).
fn expert_id(s: &str) -> Option<ProjectEventId> {
    ProjectEventId::parse(s).ok()
}

/// Refuses a project named twice in one command (usage).
fn once(keys: &[String], err: &mut dyn Write) -> Result<(), u8> {
    for (i, k) in keys.iter().enumerate() {
        if keys[..i].contains(k) {
            return Err(project::usage(
                err,
                &format!("Project {k} is named more than once in one command."),
            ));
        }
    }
    Ok(())
}

/// The `--git [key=]on|off` words: each project's choice. A word without a key means `unkeyed`.
fn git_choices(
    words: &[String],
    unkeyed: Option<&str>,
    err: &mut dyn Write,
) -> Result<Vec<(String, bool)>, u8> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for w in words {
        let (key, value) = w.rsplit_once('=').unwrap_or(("", w.as_str()));
        let on = match value {
            "on" => true,
            "off" => false,
            _ => {
                return Err(project::usage(
                    err,
                    "--git takes on or off, for one project: --git <key>=on",
                ));
            }
        };
        let k = match (key, unkeyed) {
            ("", Some(k)) => k.to_owned(),
            ("", None) => {
                return Err(project::usage(
                    err,
                    "--git without a project key needs one project: --git <key>=on",
                ));
            }
            (k, _) => match pernix_model::text::parse_project_key(k) {
                Ok(_) => k.to_owned(),
                Err(_) => return Err(project::usage(err, &format!("{k} is no project key"))),
            },
        };
        out.push((k, on));
    }
    let keys: Vec<String> = out.iter().map(|(k, _)| k.clone()).collect();
    once(&keys, err)?;
    Ok(out)
}

/// The project an unkeyed `--git` of `words` is for, when the command names it: the key of the
/// first keyed word, else the scope's project.
fn git_hint(words: &[String], scope_key: Option<&str>) -> Option<String> {
    match words.first() {
        Some(w) => match w.rsplit_once('=') {
            Some((k, _)) => Some(k.to_owned()),
            None => scope_key.map(str::to_owned),
        },
        None => None,
    }
}

/// The projects an `add` names, and the project an unkeyed `--git` is for: `--project` when
/// given, else the scope's when no `--add-project` is, then the `--add-project` ones.
fn add_targets(
    explicit: &Option<Option<ProjectKey>>,
    extra: &[ProjectKey],
    scope_key: Option<&str>,
    err: &mut dyn Write,
) -> Result<(Vec<String>, Option<String>), u8> {
    let primary: Option<String> = match explicit {
        Some(Some(k)) => Some(k.as_str().to_owned()),
        Some(None) => Some(
            scope_key
                .map(str::to_owned)
                .ok_or_else(|| project::internal(err))?,
        ),
        None if extra.is_empty() => Some(
            scope_key
                .map(str::to_owned)
                .ok_or_else(|| project::internal(err))?,
        ),
        None => None,
    };
    let mut targets: Vec<String> = primary.iter().cloned().collect();
    targets.extend(extra.iter().map(|k| k.as_str().to_owned()));
    once(&targets, err)?;
    let unkeyed = primary.or_else(|| match targets.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    });
    Ok((targets, unkeyed))
}

/// The text of a reason code (D6), with its repo. A code whose sentence names the repo keeps the
/// daemon's whole sentence when the daemon names no repo. `None` when there is no text at all.
fn reason_text(r: &ReasonView) -> Option<String> {
    let named = |f: fn(&str) -> String| match r.repo.as_deref() {
        Some(repo) => f(repo),
        None => r.text.to_string(),
    };
    let text = match r.code {
        ExpertReason::ProjectNotHere => "the project is not on this computer".to_owned(),
        ExpertReason::NoRepo => "the project has no repo that Pernix can use here".to_owned(),
        ExpertReason::RepoOpening => {
            named(|repo| format!("repo {repo} is still opening. Try again in a moment"))
        }
        ExpertReason::RepoClosed => r.text.to_string(),
        ExpertReason::RepoReadOnly => named(|repo| {
            format!("repo {repo} was written by a newer Pernix. Update Pernix on this computer")
        }),
        ExpertReason::DataUnreadable => {
            named(|repo| format!("the project data in repo {repo} can't be read"))
        }
        ExpertReason::NamesUnreadable => {
            "the names of the other experts in the project can't be read now".to_owned()
        }
        ExpertReason::NameTaken => r.text.to_string(),
        ExpertReason::LocalStore => {
            "Pernix can't save on this computer. Check settings.json in its data folder".to_owned()
        }
        ExpertReason::PlaceFirst => r.text.to_string(),
        ExpertReason::WriteFailed => {
            named(|repo| format!("repo {repo} could not be written. Pernix's log has the details"))
        }
        ExpertReason::RepoListIncomplete => {
            "Orca's list of repos is incomplete. Pernix waits for the full list".to_owned()
        }
        ExpertReason::ComputerNameMissing => r.text.to_string(),
    };
    let text = plain(&text);
    (!text.is_empty()).then_some(text)
}

/// Control characters of a daemon text or name, as `line::clean` leaves them.
pub(crate) fn plain(s: &str) -> String {
    let mut b = Vec::new();
    crate::line::clean(&mut b, s, usize::MAX);
    String::from_utf8_lossy(&b).into_owned()
}

/// Names joined as a list: `a`, `a and b`, `a, b and c`.
fn names(v: &[&str]) -> String {
    match v.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The other experts of a name-taken reason (`another expert is already named "<name>" (id <id>)`,
/// joined by ` and `), by name and id. None for another text.
fn holders(text: &str) -> Option<Vec<(&str, &str)>> {
    let mut rest = text.strip_prefix("another expert is already named ")?;
    let mut out = Vec::new();
    loop {
        let (who, after) = rest.strip_prefix('"')?.split_once("\" (id ")?;
        let (id, tail) = after.split_once(')')?;
        out.push((who, id));
        match tail.strip_prefix(" and ") {
            Some(next) => rest = next,
            None => return tail.is_empty().then_some(out),
        }
    }
}

/// One project's result line (D10). A reason that is absent is left out, never printed empty.
fn result_line(p: &ProjectSaved, whole: bool) -> String {
    let name = plain(p.project.as_str());
    let reason = p.reason.as_ref().and_then(reason_text);
    let done = match p.did {
        Did::Edited => "saved",
        Did::Added => "added",
        Did::GitOn => "now in git",
        Did::Removed => "removed",
        Did::GitOff => "only on this computer now",
        Did::Unchanged => "unchanged",
    };
    let partial = p.held < p.repos;
    let counted = format!("{} of {} repos", p.held, p.repos);
    match (p.code, reason) {
        (SaveCode::Later, Some(r)) => {
            format!("{name}: gets it later: {r}. Pernix finishes this by itself.")
        }
        (SaveCode::Later, None) => {
            format!("{name}: gets it later. Pernix finishes this by itself.")
        }
        (SaveCode::Done, None) if partial && p.repos > 1 => {
            format!("{name}: {done} in {counted}; the rest get it at the next sync")
        }
        (SaveCode::Done, None) => format!("{name}: {done}"),
        (SaveCode::Done, Some(r)) if partial && p.did == Did::GitOff => {
            format!("{name}: only on this computer now, saved in {counted}: {r}.")
        }
        (SaveCode::Done, Some(r)) if partial && p.did == Did::Removed => {
            format!("{name}: removed in {counted}: {r}.")
        }
        // M2: only a local copy has no repo (`repos` 0 for RemoveLocal rows), and its store
        // reason is not about a repo.
        (SaveCode::Done, Some(r))
            if whole
                && p.did == Did::Removed
                && p.repos == 0
                && p.reason
                    .as_ref()
                    .is_some_and(|c| c.code != ExpertReason::LocalStore) =>
        {
            format!(
                "{name}: removed on this computer. {r}. If the expert is in git there, it comes back."
            )
        }
        (SaveCode::Done, Some(r)) => format!("{name}: {done}. Not finished: {r}."),
        (SaveCode::Failed, r) => {
            let verb = match p.did {
                Did::Removed => "not removed",
                Did::GitOff => "still in git",
                Did::Added | Did::GitOn => "not saved",
                Did::Edited | Did::Unchanged => "not changed",
            };
            match r {
                Some(r) => format!("{name}: {verb}: {r}."),
                None => format!("{name}: {verb}."),
            }
        }
    }
}

/// The texts a save's answer prints after its results (D10), from `did`, `git` and `text_in_repo`.
fn notes(saved: &ExpertSaved, s: &Saving) -> Vec<String> {
    let mut v = Vec::new();
    for p in saved.projects.iter().filter(|p| p.code != SaveCode::Failed) {
        let proj = plain(p.project.as_str());
        let filled = |t: String| t.replace("<project>", &proj);
        match (p.did, p.git) {
            (Did::GitOff, _) => {
                let named = match p.computer.as_deref() {
                    Some(c) => format!(" {}", GIT_OFF_NAME.replace("<computer>", &plain(c))),
                    None => String::new(),
                };
                v.push(filled(format!(
                    "{GIT_OFF_HEAD}{named} {GIT_OFF_TAIL} {ITEM_USE}"
                )));
            }
            (Did::Added | Did::GitOn, Some(true)) => v.push(filled(GIT_ON_NOTE.to_owned())),
            (Did::Added, Some(false)) => v.push(filled(format!("{LOCAL_FIRST} {ITEM_USE}"))),
            (Did::Removed, _) if p.text_in_repo => v.push(filled(REMOVED_NOTE.to_owned())),
            _ => {}
        }
    }
    if saved.complete && s.whole {
        v.push(WHOLE_NOTE.to_owned());
    }
    if saved.complete && s.global_into {
        v.push(GLOBAL_NOTE.to_owned());
    }
    v
}

/// The refusal of a save as D6 sets it: its text on stderr, and its exit code.
fn refused_save(
    e: &Error<'_>,
    r: &ExpertSaveRefusal,
    s: &Saving,
    key: &str,
    err: &mut dyn Write,
) -> u8 {
    let reason = |p: &ProjectRefusal| p.reason.as_ref().and_then(reason_text);
    let projects: Vec<String> = r
        .projects
        .iter()
        .map(|p| plain(p.project.as_str()))
        .collect();
    match r.code {
        // The reason names the other expert, by name and id, whatever the change named (D6).
        // D6: one sentence, the name, then each project with the id of its other expert.
        ExpertSaveCode::NameTaken => {
            let mut name = None;
            let mut places = Vec::new();
            for p in &r.projects {
                let Some(holders) = p.reason.as_ref().and_then(|r| holders(&r.text)) else {
                    continue;
                };
                for (who, id) in holders {
                    name.get_or_insert(who);
                    places.push(format!("{} (id {id})", plain(p.project.as_str())));
                }
            }
            match name {
                Some(name) => {
                    let _ = writeln!(
                        err,
                        "Another expert is already named \"{}\" in {}. Nothing was saved.",
                        plain(name),
                        names(&places.iter().map(String::as_str).collect::<Vec<_>>())
                    );
                }
                None => {
                    let _ = writeln!(
                        err,
                        "Another expert already has this name. Nothing was saved."
                    );
                }
            }
        }
        ExpertSaveCode::NotWritable => {
            for p in &r.projects {
                let mut line = String::new();
                let head = format!("{} can't be changed now", plain(p.project.as_str()));
                push_reason(&mut line, &head, reason(p));
                let _ = writeln!(err, "{line}. Nothing was saved.");
            }
        }
        ExpertSaveCode::NoProject => match s.new {
            true => {
                let _ = writeln!(err, "Choose at least one project.");
            }
            false => {
                let id = s.id.as_deref().unwrap_or_default();
                let _ = writeln!(
                    err,
                    "This is the expert's last project on this computer. To remove the expert, run: pernix expert rm {id} --all-projects"
                );
            }
        },
        ExpertSaveCode::NothingSaved => {
            let _ = writeln!(err, "{NOTHING_SAVED}");
            for p in &r.projects {
                let (name, why) = (plain(p.project.as_str()), reason(p));
                match why {
                    None => {
                        let _ = writeln!(err, "{name}: not saved.");
                    }
                    Some(why) => {
                        let _ = writeln!(err, "{name}: {why}");
                    }
                }
            }
            let _ = writeln!(err, "{}", again_line(key, s));
        }
        ExpertSaveCode::NoNewGlobal => {
            let _ = writeln!(err, "{NEW_GLOBAL}");
        }
        ExpertSaveCode::NotInProject => {
            for p in &projects {
                let _ = writeln!(
                    err,
                    "The expert is no longer in {p}. Nothing was saved. Add it with --add-project {p}."
                );
            }
        }
    }
    exit::of_error(e)
}

/// Sends one save (`POST /api/experts/save`, D5), prints its answer (D10) and returns its exit:
/// 0 when complete, 54 when only some projects took it, a refusal's code otherwise.
fn post_save(
    d: &Daemon,
    body: &Value,
    s: &Saving,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let k = project::idem_key(global).ok_or_else(|| {
        let _ = writeln!(err, "no entropy for an idempotency key; pass --key");
        Local::Local.code()
    })?;
    // shortcut: a save body is plain JSON, its serialize has no failing path.
    let json = serde_json::to_vec(body).unwrap_or_default();
    let (head, reply) = d.reply(Method::Post, SAVE_PATH, &json, Some(&*k), err)?;
    if head.status != 200 && global.json {
        error_body(out, &reply)?;
    }
    if head.status != 200 && s.unknown && is_not_found(&reply) {
        return Err(no_id(s.id.as_deref().unwrap_or_default(), err));
    }
    if head.status != 200
        && let Ok(v) = serde_json::from_slice::<Value>(&reply)
        && let Ok(e) = Error::deserialize(&v)
        && let ErrorDetail::ExpertSave(r) = &e.detail
    {
        return Err(refused_save(&e, r, s, &k, err));
    }
    let answer = d.ok_body(SAVE_PATH, &head, reply, err)?;
    let saved: ExpertSaved = serde_json::from_slice(&answer).map_err(|_| project::internal(err))?;
    print_saved(&saved, &answer, s, &k, global.json, out, err)
}

/// The projects whose experts can't be read now (`GET /api/experts/all`), each once, in its order.
fn unreadable_of(d: &Daemon, err: &mut dyn Write) -> Result<Vec<String>, u8> {
    let v = all_value(d, err)?;
    let all = all_of(&v, err)?;
    let mut keys: Vec<String> = Vec::new();
    for u in &all.unreadable {
        let k = u.project.as_str();
        if !keys.iter().any(|x| x == k) {
            keys.push(k.to_owned());
        }
    }
    Ok(keys)
}

/// R4.5: the sentence of a whole removal about the projects whose experts can't be read. A project
/// the save's result names already is left out.
fn unread_note(unreadable: &[String], saved: &ExpertSaved) -> Option<String> {
    let left: Vec<String> = unreadable
        .iter()
        .filter(|k| {
            !saved
                .projects
                .iter()
                .any(|p| p.project.as_str() == k.as_str())
        })
        .map(|k| plain(k))
        .collect();
    if left.is_empty() {
        return None;
    }
    let list: Vec<&str> = left.iter().map(String::as_str).collect();
    Some(format!(
        "Can't read the experts of {} now. If the expert is there, it stays there.",
        names(&list)
    ))
}

/// Prints a save's answer (D10): the results, then the texts. `--json` prints the body alone on stdout.
/// The exit is 0 when complete, 54 when only some projects took the save.
fn print_saved(
    saved: &ExpertSaved,
    body: &[u8],
    s: &Saving,
    key: &str,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    if json {
        line(out, &String::from_utf8_lossy(body))?;
    } else {
        if !saved.complete {
            let first = match saved.edit_saved {
                Some(false) => PART_HEAD,
                _ => PARTIAL_HEAD,
            };
            line(err, first)?;
        }
        for p in &saved.projects {
            line(out, &result_line(p, s.whole))?;
        }
        for n in notes(saved, s) {
            line(out, &n)?;
        }
        if let Some(n) = unread_note(&s.unreadable, saved) {
            line(out, &n)?;
        }
    }
    if !saved.complete {
        line(err, &again_line(key, s))?;
    }
    match saved.complete {
        true => Ok(()),
        false => Err(exit::Expert::Partial.code()),
    }
}

/// The body of `add` (D10): the projects named, each with its git choice only when named. An
/// unkeyed `--git` is for `--project`, or for the one project named.
fn add_body(
    explicit: &Option<Option<ProjectKey>>,
    w: &ExpertWrite,
    about: &str,
    persona: &str,
    role: Option<&RoleAgent>,
    scope_key: Option<&str>,
    err: &mut dyn Write,
) -> Result<Value, u8> {
    let (targets, unkeyed) = add_targets(explicit, &w.add_project, scope_key, err)?;
    let gits = git_choices(&w.git, unkeyed.as_deref(), err)?;
    if let Some((k, _)) = gits.iter().find(|(k, _)| !targets.contains(k)) {
        return Err(project::usage(
            err,
            &format!(
                "Project {k} is not one of the projects of this add. Name it with --project or --add-project {k}."
            ),
        ));
    }
    let projects: Vec<Value> = targets
        .iter()
        .map(|t| {
            let mut op = json!({"op": "add", "project": t});
            if let Some((_, on)) = gits.iter().find(|(k, _)| k == t) {
                op["git"] = json!(on);
            }
            op
        })
        .collect();
    let mut body = json!({
        "kind": "save",
        "name": w.name,
        "description": about,
        "instructions": persona,
        "projects": projects,
    });
    if let Some(a) = role {
        body["agent"] = json!(a);
    }
    if let Some(r) = &w.reason {
        body["reason"] = json!(r);
    }
    Ok(body)
}

/// The body of `edit` of expert `id`: only the fields and projects named. `global` says the expert
/// is taken for all projects, so an unkeyed `--git` is for the one `--add-project`.
fn edit_body(
    e: &ExpertEdit,
    global: bool,
    id: ProjectEventId,
    persona: Option<&str>,
    agent: Option<&RoleAgent>,
    scope_key: Option<&str>,
    err: &mut dyn Write,
) -> Result<Value, u8> {
    let w = &e.write;
    let adds: Vec<String> = w
        .add_project
        .iter()
        .map(|k| k.as_str().to_owned())
        .collect();
    let rms: Vec<String> = e.rm_project.iter().map(|k| k.as_str().to_owned()).collect();
    let unkeyed = match global {
        true => match adds.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        },
        false => scope_key.map(str::to_owned),
    };
    let gits = git_choices(&w.git, unkeyed.as_deref(), err)?;
    let named: Vec<String> = adds.iter().chain(&rms).cloned().collect();
    once(&named, err)?;
    if let Some((k, _)) = gits.iter().find(|(g, _)| rms.contains(g)) {
        return Err(project::usage(
            err,
            &format!("Project {k} is both left and given a git choice."),
        ));
    }
    let mut projects: Vec<Value> = Vec::new();
    for k in &adds {
        let mut op = json!({"op": "add", "project": k});
        if let Some((_, on)) = gits.iter().find(|(g, _)| g == k) {
            op["git"] = json!(on);
        }
        projects.push(op);
    }
    projects.extend(rms.iter().map(|k| json!({"op": "remove", "project": k})));
    for (k, on) in gits.iter().filter(|(g, _)| !adds.contains(g)) {
        projects.push(json!({"op": "git", "project": k, "git": on}));
    }
    let mut body = json!({"kind": "save", "expert": id, "projects": projects});
    if let Some(n) = &e.rename {
        body["name"] = json!(n);
    }
    if let Some(a) = &w.about {
        body["description"] = json!(a);
    }
    if let Some(p) = persona {
        body["instructions"] = json!(p);
    }
    if let Some(a) = agent {
        body["agent"] = json!(a);
    }
    if let Some(r) = &w.reason {
        body["reason"] = json!(r);
    }
    Ok(body)
}

/// The body of `rm` (D5): the whole expert with `project` none, else its copy in that project.
fn remove_body(id: ProjectEventId, project: Option<&str>, reason: Option<&str>) -> Value {
    let mut body = json!({"kind": "remove", "expert": id});
    if let Some(p) = project {
        body["project"] = json!(p);
    }
    if let Some(r) = reason {
        body["reason"] = json!(r);
    }
    body
}

fn add(
    d: &Daemon,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    explicit: &Option<Option<ProjectKey>>,
    w: &ExpertWrite,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let about = w
        .about
        .as_deref()
        .ok_or_else(|| project::usage(err, "--about is required"))?;
    let persona = persona(w, err)?
        .ok_or_else(|| project::usage(err, "--persona or --persona-file is required"))?;
    let agent = stored_agent(w.agent.unwrap_or_else(|| RoleAgent::builtin().agent));
    let av = agents_value(d, err)?;
    check_agent(
        &av,
        agent.as_str(),
        w.model.map(|m| m.as_str().to_owned()),
        err,
    )?;
    check_choice(
        &agent,
        w.model.as_ref().map(|m| m.as_str()),
        w.effort.as_ref().map(|e| e.as_str()),
        err,
    )?;
    let role =
        (w.agent.is_some() || w.model.is_some() || w.effort.is_some()).then_some(RoleAgent {
            agent,
            model: w.model,
            effort: w.effort,
        });
    if w.global {
        if !w.add_project.is_empty() || !w.git.is_empty() {
            return Err(project::usage(
                err,
                "--add-project and --git name projects: they cannot go with --global.",
            ));
        }
        let cmd = ProjectCommand::AddExpert {
            name: w.name.as_str().into(),
            description: about.into(),
            instructions: persona.into(),
            agent: role,
            reason: w.reason.as_deref().map(Into::into),
            git: Some(true),
        };
        return send(d, &Scope::Global, global, &cmd, out, err);
    }
    // The scope's project is named only when no explicit project and no `--add-project` is.
    let needs_scope = match explicit {
        Some(Some(_)) => false,
        Some(None) => true,
        None => w.add_project.is_empty(),
    };
    let scope_key = match needs_scope {
        true => Some(key_of(scope(err)?)),
        false => None,
    };
    let body = add_body(
        explicit,
        w,
        about,
        &persona,
        role.as_ref(),
        scope_key.as_deref(),
        err,
    )?;
    let s = Saving {
        id: None,
        new: true,
        whole: false,
        global_into: false,
        unknown: false,
        by_name: false,
        unreadable: Vec::new(),
    };
    post_save(d, &body, &s, global, out, err)
}

/// The expert of `GET /api/experts/all` with id `text`: its name, agent unit and whether it is
/// only global here. None when no expert has the id.
fn find_by_id(d: &Daemon, text: &str, err: &mut dyn Write) -> Result<Option<Cur>, u8> {
    let body = d.answer(Method::Get, ALL_PATH, &[], None, err)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| project::internal(err))?;
    let all = ExpertsAll::deserialize(&v).map_err(|_| project::internal(err))?;
    let id = expert_id(text).ok_or_else(|| project::internal(err))?;
    Ok(all.experts.iter().find(|x| x.expert.id == id).map(|x| Cur {
        id,
        name: x.expert.name.to_owned(),
        agent: x.expert.agent.to_owned(),
        model: x.expert.model.map(str::to_owned),
        effort: x.expert.effort,
        global_only: x.global && !x.copies.iter().any(|c| c.here),
    }))
}

/// [`find_by_id`] where the expert must exist: the unknown-expert line and exit 16 otherwise.
fn cur_by_id(d: &Daemon, text: &str, err: &mut dyn Write) -> Result<Cur, u8> {
    match find_by_id(d, text, err)? {
        Some(c) => Ok(c),
        None => Err(no_id(text, err)),
    }
}

fn edit(
    d: &Daemon,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    e: &ExpertEdit,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let w = &e.write;
    let persona = persona(w, err)?;
    let id_form = expert_id(&w.name).is_some();
    // An unkeyed `--git` is for the scope's project, or for the one `--add-project` of `--global`.
    let keyless = w.git.iter().any(|g| !g.contains('='));
    let scope_needed = !id_form || (keyless && !(w.global && w.add_project.len() == 1));
    let s = match scope_needed {
        true => Some(scope(err)?),
        false => None,
    };
    let scope_key = match &s {
        Some(Scope::Project(k)) => Some(k.clone()),
        _ => None,
    };
    let adds: Vec<String> = w
        .add_project
        .iter()
        .map(|k| k.as_str().to_owned())
        .collect();
    // An id the list does not hold goes on to pernixd when it adds a project: pernixd decides (R4.1).
    let cur = match (&s, id_form) {
        (_, true) => match find_by_id(d, &w.name, err)? {
            Some(c) => Some(c),
            None if adds.is_empty() => return Err(no_id(&w.name, err)),
            None => None,
        },
        (Some(s), false) => {
            let v = lookup_value(d, &s.query(), err)?;
            let rows = rows_of(&v, err)?;
            let hint = git_hint(&w.git, scope_key.as_deref());
            Some(Cur::of(expert_to_change(
                &rows,
                s,
                &w.name,
                hint.as_deref(),
                err,
            )?))
        }
        (None, false) => return Err(project::internal(err)),
    };
    // A name may find a copy that is behind: the agent unit comes from the newest text (R12.2).
    let cur = match cur {
        Some(c) if !id_form && w.agent.is_none() && (w.model.is_some() || w.effort.is_some()) => {
            Some(find_by_id(d, &c.id.to_string(), err)?.unwrap_or(c))
        }
        other => other,
    };
    // An id of an expert only global here is taken for all projects, as its name would be.
    let global_only = cur.as_ref().is_some_and(|c| c.global_only);
    let global_path = w.global || (id_form && global_only);
    if let Some(c) = &cur
        && id_form
        && c.global_only
        && !w.global
        && !w.git.is_empty()
        && adds.is_empty()
    {
        let k = git_hint(&w.git, scope_key.as_deref()).unwrap_or_default();
        return Err(project::usage(
            err,
            &format!(
                "\"{}\" is for all projects on this computer. Run: pernix expert edit --global \"{}\" --add-project {k} --git {k}=on",
                c.name, c.name
            ),
        ));
    }
    let agent = edited_agent(w, cur.as_ref(), err)?;
    if let Some(c) = &cur
        && global_path
        && adds.is_empty()
        && e.rm_project.is_empty()
        && w.git.is_empty()
    {
        let cmd = ProjectCommand::EditExpert {
            expert: c.id,
            name: e.rename.as_deref().map(Into::into),
            description: w.about.as_deref().map(Into::into),
            instructions: persona.map(Into::into),
            agent,
            reason: w.reason.as_deref().map(Into::into),
        };
        return send(d, &Scope::Global, global, &cmd, out, err);
    }
    if let Some(a) = &agent {
        let av = agents_value(d, err)?;
        check_agent(
            &av,
            a.agent.as_str(),
            a.model.map(|m| m.as_str().to_owned()),
            err,
        )?;
        check_choice(
            &a.agent,
            a.model.as_ref().map(|m| m.as_str()),
            a.effort.as_ref().map(|e| e.as_str()),
            err,
        )?;
    }
    let id = cur
        .as_ref()
        .map(|c| c.id)
        .or_else(|| expert_id(&w.name))
        .ok_or_else(|| project::internal(err))?;
    let body = edit_body(
        e,
        global_path,
        id,
        persona.as_deref(),
        agent.as_ref(),
        scope_key.as_deref(),
        err,
    )?;
    let s = Saving {
        id: Some(id.to_string()),
        new: false,
        whole: false,
        global_into: global_path && !adds.is_empty(),
        unknown: cur.is_none(),
        by_name: !id_form,
        unreadable: Vec::new(),
    };
    post_save(d, &body, &s, global, out, err)
}

/// The one expert `scope` changes under `name` (an id, or a name): this project's own, or the one
/// for all projects. A name that only the other scope holds is refused with the flag that changes
/// it (R6.3). `git` is the project of a git choice: its refusal names the form that takes it.
/// Two experts of one name are refused with both ids (exit 10).
fn expert_to_change<'a, 'b>(
    rows: &'a [ExpertLookup<'b>],
    scope: &Scope,
    name: &str,
    git: Option<&str>,
    err: &mut dyn Write,
) -> Result<&'a ExpertView<'b>, u8> {
    let in_scope: Vec<&ExpertView<'b>> = rows
        .iter()
        .filter_map(|r| match (r, scope) {
            (ExpertLookup::Project { expert: e, .. }, Scope::Project(_))
            | (ExpertLookup::Global(e), Scope::Global) => Some(e),
            _ => None,
        })
        .collect();
    if let Some(e) = expert_id(name).and_then(|id| in_scope.iter().find(|e| e.id == id)) {
        return Ok(*e);
    }
    let hits: Vec<&ExpertView<'b>> = in_scope
        .iter()
        .copied()
        .filter(|e| pernix_model::same_name(e.name, name))
        .collect();
    match hits.as_slice() {
        [e] => Ok(*e),
        [] => Err(match scope {
            Scope::Project(_)
                if rows.iter().any(|r| {
                    matches!(r, ExpertLookup::Global(e) if pernix_model::same_name(e.name, name))
                }) =>
            {
                match git {
                    Some(k) => project::usage(
                        err,
                        &format!(
                            "\"{name}\" is for all projects on this computer. Run: pernix expert edit --global \"{name}\" --add-project {k} --git {k}=on"
                        ),
                    ),
                    None => project::usage(
                        err,
                        &format!(
                            "\"{name}\" is for all projects on this computer. Add --global to change it."
                        ),
                    ),
                }
            }
            Scope::Project(_) => missing(false, name, err),
            Scope::Global => missing(true, name, err),
        }),
        _ => {
            let ids: Vec<String> = hits.iter().map(|e| e.id.to_string()).collect();
            let _ = writeln!(
                err,
                "Two experts are named \"{name}\". Use one of them by its id: {}.",
                ids.join(", ")
            );
            Err(exit::code(ErrorKind::Rule))
        }
    }
}

/// The agent of an edited expert: `None` when no agent flag is given. A changed agent keeps
/// the old model and effort only when `--agent` is absent.
fn edited_agent(
    w: &ExpertWrite,
    cur: Option<&Cur>,
    err: &mut dyn Write,
) -> Result<Option<RoleAgent>, u8> {
    if w.agent.is_none() && w.model.is_none() && w.effort.is_none() {
        return Ok(None);
    }
    let agent = match w.agent {
        Some(a) => stored_agent(a),
        None => {
            let c = cur.ok_or_else(|| {
                project::usage(
                    err,
                    "Give --agent with --model or --effort: this expert is in no project here, so its agent is not known.",
                )
            })?;
            AgentName::new(&c.agent).ok_or_else(|| project::internal(err))?
        }
    };
    let (old_model, old_effort) = match (w.agent, cur) {
        (None, Some(c)) => (c.model.as_deref().and_then(ModelName::new), c.effort),
        _ => (None, None),
    };
    Ok(Some(RoleAgent {
        agent,
        model: w.model.or(old_model),
        effort: w.effort.or(old_effort),
    }))
}

fn rm(
    d: &Daemon,
    scope: &dyn Fn(&mut dyn Write) -> Result<Scope, u8>,
    r: &ExpertRm,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    if r.global {
        let v = lookup_value(d, "scope=global", err)?;
        let rows = rows_of(&v, err)?;
        let cur = expert_to_change(&rows, &Scope::Global, &r.name, None, err)?;
        let cmd = ProjectCommand::RmExpert {
            expert: cur.id,
            reason: r.reason.as_deref().map(Into::into),
        };
        return send(d, &Scope::Global, global, &cmd, out, err);
    }
    let reason = r.reason.as_deref();
    let (id, project) = match expert_id(&r.name) {
        Some(_) => {
            let cur = cur_by_id(d, &r.name, err)?;
            if cur.global_only {
                if !r.all_projects {
                    return Err(project::usage(
                        err,
                        &format!(
                            "\"{}\" is for all projects on this computer. Add --global to change it.",
                            cur.name
                        ),
                    ));
                }
                let cmd = ProjectCommand::RmExpert {
                    expert: cur.id,
                    reason: reason.map(Into::into),
                };
                return send(d, &Scope::Global, global, &cmd, out, err);
            }
            let project = match r.all_projects {
                true => None,
                false => Some(key_of(scope(err)?)),
            };
            (cur.id, project)
        }
        None => {
            let s = scope(err)?;
            let v = lookup_value(d, &s.query(), err)?;
            let rows = rows_of(&v, err)?;
            let cur = expert_to_change(&rows, &s, &r.name, None, err)?;
            let project = match r.all_projects {
                true => None,
                false => Some(key_of(s)),
            };
            (cur.id, project)
        }
    };
    let body = remove_body(id, project.as_deref(), reason);
    // The read comes before the save: a failed read ends the command as the other reads do.
    let unreadable = match (r.all_projects, global.json) {
        (true, false) => unreadable_of(d, err)?,
        _ => Vec::new(),
    };
    let s = Saving {
        id: Some(id.to_string()),
        new: false,
        whole: r.all_projects,
        global_into: false,
        unknown: false,
        by_name: expert_id(&r.name).is_none(),
        unreadable,
    };
    post_save(d, &body, &s, global, out, err)
}

/// `copy <name> [--item <id>]`: the expert for all projects, added to `project` with its
/// fields (global-experts R5) and git on (R10.9, R3.3). Refused with nothing sent when this reader
/// can't see its instructions.
fn copy(
    d: &Daemon,
    project: &str,
    c: &ExpertCopy,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let v = lookup_value(d, &Scope::Global.query(), err)?;
    let rows = rows_of(&v, err)?;
    // R13.4: a global expert's name wins, else its id picks it among the same rows.
    let by_name = rows.iter().find_map(|r| match r {
        ExpertLookup::Global(e) if pernix_model::same_name(e.name, &c.name) => Some(e),
        _ => None,
    });
    let found = by_name.or_else(|| {
        let id = expert_id(&c.name)?;
        rows.iter().find_map(|r| match r {
            ExpertLookup::Global(e) if e.id == id => Some(e),
            _ => None,
        })
    });
    let Some(e) = found else {
        // The item's record may name it on another computer: say where it lives (R5.6).
        if let Some(item) = c.item {
            let v = lookup_value(d, &format!("item={item}"), err)?;
            let rows = rows_of(&v, err)?;
            let elsewhere = rows.iter().find_map(|r| match r {
                ExpertLookup::Elsewhere(x) if pernix_model::same_name(&x.name, &c.name) => Some(x),
                _ => None,
            });
            if let Some(x) = elsewhere {
                // The rule exit of `ask` for the same state (R4.4), not a usage error.
                let _ = writeln!(
                    err,
                    "{} lives only on {}. Run the copy there.",
                    x.name, x.machine
                );
                return Err(exit::code(ErrorKind::Rule));
            }
        }
        return Err(missing(true, &c.name, err));
    };
    if e.instructions_hidden {
        let _ = writeln!(err, "{FOREMAN_ONLY}");
        return Err(exit::code(ErrorKind::Rule));
    }
    let agent = AgentName::new(e.agent).ok_or_else(|| project::internal(err))?;
    let role = RoleAgent {
        agent,
        model: e.model.and_then(ModelName::new),
        effort: e.effort,
    };
    let body = json!({
        "kind": "save",
        "name": e.name,
        "description": e.description,
        "instructions": e.instructions.as_deref().unwrap_or_default(),
        "agent": role,
        "projects": [{"op": "add", "project": project, "git": true}],
    });
    let s = Saving {
        id: None,
        new: true,
        whole: false,
        global_into: false,
        unknown: false,
        by_name: false,
        unreadable: Vec::new(),
    };
    post_save(d, &body, &s, global, out, err)
}

/// `--persona` or `--persona-file` text (`-` reads stdin); `None` when neither is given.
fn persona(w: &ExpertWrite, err: &mut dyn Write) -> Result<Option<String>, u8> {
    let text: String = match (&w.persona, &w.persona_file) {
        (Some(t), _) => t.clone(),
        (None, Some(p)) if p.as_os_str() == "-" => {
            let mut s = String::new();
            io::stdin()
                .read_to_string(&mut s)
                .map_err(|_| Local::Local.code())?;
            s
        }
        (None, Some(p)) => project::read_text(p, err)?.into(),
        (None, None) => return Ok(None),
    };
    if text.len() > PERSONA_MAX {
        return Err(project::usage(err, pernix_rules::project::PERSONA_BIG));
    }
    Ok(Some(text))
}

/// The stored name of an agent typed on the command line: `agy` is Orca's `antigravity`
/// (expert-agents D4).
fn stored_agent(a: AgentName) -> AgentName {
    if a.as_str() == "agy" {
        AgentName::new("antigravity").unwrap_or(a)
    } else {
        a
    }
}

/// The expert agents for a text: `claude, codex, opencode or antigravity`.
fn agent_list() -> String {
    match EXPERT_AGENTS.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The model and effort an agent would misread, refused before any write (expert-agents D2): the same
/// value checks `ask` runs on the start command. The command itself is dropped.
fn check_choice(
    agent: &AgentName,
    model: Option<&str>,
    effort: Option<&str>,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let launch = ExpertLaunch {
        consult: "",
        item: "",
        name: "",
        instructions: "",
        agent: agent.as_str(),
        model,
        effort,
        dir: "",
    };
    role::expert_command(&launch, None, false)
        .map(drop)
        .map_err(|e| project::usage(err, &e.to_string()))
}

/// The agent a new or changed expert runs on: an expert agent, installed here, its model in the
/// catalog when Orca lists models for it (the reads `pernix agents` uses).
pub(crate) fn check_agent(
    av: &Value,
    agent: &str,
    model: Option<String>,
    err: &mut dyn Write,
) -> Result<(), u8> {
    if !EXPERT_AGENTS.contains(&agent) {
        return Err(project::usage(
            err,
            &format!("Experts can't run on {agent}. Use {}.", agent_list()),
        ));
    }
    let m = AgentMatrixView::deserialize(av).map_err(|_| project::internal(err))?;
    let Some(entry) = m.agents.iter().find(|a| a.name == agent) else {
        let label = role::expert_agent(agent).map_or(agent, |a| a.label);
        return Err(project::usage(
            err,
            &format!(
                "{label} is not installed on this computer. Ask another expert or tell the human."
            ),
        ));
    };
    // An own-model agent takes its name by pattern, never by Orca's list (custom-models D14).
    if let Some(row) = own_model::of(agent) {
        let name = match model.as_deref().map(ModelName::new) {
            Some(None) => {
                return Err(project::usage(
                    err,
                    &format!("{agent} takes `{}`", row.pattern),
                ));
            }
            Some(Some(name)) => Some(name),
            None => None,
        };
        return own_model::check(agent, name.as_ref(), None)
            .map_err(|r| project::usage(err, &r.cli()));
    }
    if let Some(model) = model
        && !entry.models.is_empty()
        && !entry.models.iter().any(|x| x.id == model)
    {
        return Err(project::usage(
            err,
            &format!("{agent} has no model {model} on this computer. Tell the human."),
        ));
    }
    Ok(())
}

/// Sends one command to the project's commands, or to the global experts' route with `--global`;
/// prints the daemon's summary, or its body with `--json`.
fn send(
    d: &Daemon,
    scope: &Scope,
    global: &Global,
    cmd: &ProjectCommand,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let k = project::idem_key(global).ok_or_else(|| {
        let _ = writeln!(err, "no entropy for an idempotency key; pass --key");
        Local::Local.code()
    })?;
    // shortcut: wire commands have no fallible serialize path.
    let json = serde_json::to_vec(cmd).unwrap_or_default();
    let path = match scope {
        Scope::Project(key) => format!("/api/project/commands?project={}", build::pct(key)),
        Scope::Global => "/api/experts/commands".to_owned(),
    };
    let (head, reply) = d.reply(Method::Post, &path, &json, Some(&k), err)?;
    if head.status != 200 && global.json {
        error_body(out, &reply)?;
    }
    if head.status != 200
        && let Ok(v) = serde_json::from_slice::<Value>(&reply)
        && let Ok(e) = Error::deserialize(&v)
        && let ErrorDetail::ExpertSave(r) = &e.detail
        && r.code == ExpertSaveCode::NoNewGlobal
    {
        let _ = writeln!(err, "{NEW_GLOBAL}");
        return Err(exit::of_error(&e));
    }
    let body = d.ok_body(&path, &head, reply, err)?;
    if global.json {
        return line(out, &String::from_utf8_lossy(&body));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| project::internal(err))?;
    line(out, v["summary"].as_str().unwrap_or("Saved."))
}

// ---- verify ----

/// One `**Consulted** <name>, `cs_…#<turn>`` blockquote of a doc.
struct Quote<'a> {
    name: &'a str,
    cs: &'a str,
    turn: u32,
    /// The quoted text, whitespace collapsed.
    text: String,
}

/// Every blockquote whose first line is a Consulted header (design "Quote and verify").
fn quotes(md: &str) -> Vec<Quote<'_>> {
    let mut found = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    for raw in md.lines().chain(std::iter::once("")) {
        if let Some(rest) = raw.strip_prefix('>') {
            block.push(rest.strip_prefix(' ').unwrap_or(rest));
        } else if let Some((&first, body)) = block.split_first() {
            if let Some((name, cs, turn)) = header(first) {
                found.push(Quote {
                    name,
                    cs,
                    turn,
                    text: collapse(&body.join(" ")),
                });
            }
            block.clear();
        }
    }
    found
}

/// `**Consulted** <name>, `cs_<10 hex>#<turn>``.
fn header(line: &str) -> Option<(&str, &str, u32)> {
    let rest = line.strip_prefix("**Consulted** ")?;
    let (name, cite) = rest.split_once(", `")?;
    let cite = cite.strip_suffix('`')?;
    let (cs, turn) = cite.split_once('#')?;
    let hex = cs.strip_prefix("cs_")?;
    if hex.len() != 10 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((name, cs, turn.parse().ok()?))
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Each quote in order: pieces split on `…` must occur in the recorded answer, in order.
fn judge(q: &Quote<'_>, sessions: &[ConsultSessionView<'_>]) -> (bool, String) {
    let at = format!("{}#{}", q.cs, q.turn);
    let hit = sessions
        .iter()
        .filter(|s| s.id.to_string() == q.cs)
        .find_map(|s| s.turns.iter().find(|t| t.turn == q.turn).map(|t| (s, t)));
    let Some((s, answer)) = hit.and_then(|(s, t)| Some((s, t.answer.as_ref()?))) else {
        return (false, format!("unknown: no answer {at} on this item"));
    };
    if &*s.expert_name != q.name {
        return (
            false,
            format!("wrong name: {at} was answered by {}", s.expert_name),
        );
    }
    let answer = collapse(answer);
    let mut from = 0;
    for piece in q.text.split('…').map(collapse).filter(|p| !p.is_empty()) {
        match answer[from..].find(piece.as_str()) {
            Some(i) => from += i + piece.len(),
            None => {
                return (
                    false,
                    format!("changed: the quote does not match the answer in {at}"),
                );
            }
        }
    }
    (true, format!("ok: matches {at}"))
}

fn verify(
    d: &Daemon,
    v: &ExpertVerify,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let text = project::read_text(&v.file, err)?;
    let found = quotes(&text);
    let raw = consultations_body(d, v.item, None, err)?;
    let body: Value = serde_json::from_slice(&raw).map_err(|_| project::internal(err))?;
    let sessions =
        Vec::<ConsultSessionView<'_>>::deserialize(&body).map_err(|_| project::internal(err))?;
    if found.is_empty() {
        return line(out, &format!("no Consulted quotes in {}", v.file.display()));
    }
    let mut s = String::new();
    let mut all = true;
    for q in &found {
        let (ok, msg) = judge(q, &sessions);
        all &= ok;
        let _ = writeln!(s, "{msg}");
    }
    write_out(out, &s)?;
    if all {
        Ok(())
    } else {
        Err(exit::code(ErrorKind::NotVerified))
    }
}

// ---- output ----

pub(crate) fn to_json<T: serde::Serialize>(v: &T) -> String {
    // shortcut: wire views have no fallible serialize path.
    serde_json::to_string(v).unwrap_or_default()
}

pub(crate) fn line(out: &mut dyn Write, s: &str) -> Result<(), u8> {
    writeln!(out, "{s}").map_err(|_| Local::Local.code())
}

/// Whether a daemon error body is a not-found answer.
fn is_not_found(body: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    Error::deserialize(&v).is_ok_and(|e| e.kind == ErrorKind::NotFound)
}

/// A refusal's JSON error body on stdout with `--json` (R12.3, R13.3): one line, the body as it
/// came. A body that is no JSON prints nothing.
fn error_body(out: &mut dyn Write, body: &[u8]) -> Result<(), u8> {
    match serde_json::from_slice::<Value>(body) {
        Ok(_) => line(out, String::from_utf8_lossy(body).trim_end_matches('\n')),
        Err(_) => Ok(()),
    }
}

pub(crate) fn write_out(out: &mut dyn Write, s: &str) -> Result<(), u8> {
    out.write_all(s.as_bytes()).map_err(|_| Local::Local.code())
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use pernix_model::wire::{ActorView, ExpertAdded, LeftView};
    use pernix_model::{Millis, ProjectEventId};

    use super::*;

    fn view<'a>(raw: u8, name: &'a str) -> ExpertView<'a> {
        ExpertView {
            id: ProjectEventId::from_raw([0, 0, 0, 0, raw]),
            rev: ProjectEventId::from_raw([0, 0, 0, 0, raw]),
            name,
            description: Cow::Borrowed("Schema design"),
            instructions: None,
            instructions_hidden: true,
            agent: "claude",
            model: None,
            effort: None,
            by: ActorView::Human,
            at: Millis(1_767_225_600_000),
            reason: None,
            added: ExpertAdded {
                by: ActorView::Human,
                at: Millis(1_767_225_600_000),
                reason: None,
            },
        }
    }

    /// Two live experts named one: edit and rm get the clash line and rule exit 10 (D4, R10.2).
    #[test]
    fn clash_refuses_with_the_rule_exit() {
        let list = [
            ExpertLookup::Project {
                expert: view(1, "PostgreSQL DBA"),
                copies: Vec::new(),
            },
            ExpertLookup::Project {
                expert: view(2, "postgresql dba"),
                copies: Vec::new(),
            },
        ];
        let mut err = Vec::new();
        assert_eq!(
            named(&list, "PostgreSQL DBA", &mut err).err(),
            Some(exit::code(ErrorKind::Rule))
        );
        let [a, b] = [1u8, 2].map(|n| ProjectEventId::from_raw([0, 0, 0, 0, n]).to_string());
        assert_eq!(
            String::from_utf8(err).expect("utf-8"),
            format!(
                "Two experts are named \"PostgreSQL DBA\" in this project: {a}, {b}. Use one of these ids, or ask the foreman to remove one.\n"
            )
        );
    }

    /// R8.6: the clash text lists the ids of the rows that have one; an expert only on another
    /// computer has none here, and when no row has one the text of before stays.
    #[test]
    fn clash_lists_only_the_ids_that_exist() {
        let elsewhere = || {
            ExpertLookup::Elsewhere(ExpertElsewhere {
                name: "Dana".into(),
                machine: "mac-7f3a".into(),
                agent: pernix_model::RoleAgent::builtin(),
                last_asked: None,
                global: false,
            })
        };
        let text = |list: &[ExpertLookup<'_>]| {
            let mut err = Vec::new();
            assert_eq!(
                named(list, "Dana", &mut err).err(),
                Some(exit::code(ErrorKind::Rule))
            );
            String::from_utf8(err).expect("utf-8")
        };
        let one = ProjectEventId::from_raw([0, 0, 0, 0, 1]);
        let mixed = [
            ExpertLookup::Project {
                expert: view(1, "Dana"),
                copies: Vec::new(),
            },
            elsewhere(),
        ];
        assert_eq!(
            text(&mixed),
            format!(
                "Two experts are named \"Dana\" in this project: {one}. Use one of these ids, or ask the foreman to remove one.\n"
            )
        );
        assert_eq!(
            text(&[elsewhere(), elsewhere()]),
            "Two experts are named \"Dana\" in this project. Ask the foreman to remove one.\n"
        );
    }

    /// expert-projects D8: an ask of an expert only on another computer names the project's
    /// git switch, or the global form for a global expert; nothing else is printed.
    #[test]
    fn ask_refusal_names_the_git_switch_in_both_forms() {
        let elsewhere = |global: bool| {
            ExpertLookup::Elsewhere(ExpertElsewhere {
                name: "Mongo DBA".into(),
                machine: "mac-7f3a".into(),
                agent: pernix_model::RoleAgent::builtin(),
                last_asked: None,
                global,
            })
        };
        let text = |list: &[ExpertLookup<'_>]| {
            let mut err = Vec::new();
            assert_eq!(
                named_ask(list, "Mongo DBA", "alpha", &mut err).err(),
                Some(exit::code(ErrorKind::Rule))
            );
            String::from_utf8(err).expect("utf-8")
        };
        assert_eq!(
            text(&[elsewhere(false)]),
            "Mongo DBA lives only on mac-7f3a. Ask from that computer, or switch git on for alpha there: pernix expert edit \"Mongo DBA\" --project alpha --git on\n"
        );
        assert_eq!(
            text(&[elsewhere(true)]),
            "Mongo DBA lives only on mac-7f3a. Ask from that computer, or switch git on for alpha there: pernix expert edit \"Mongo DBA\" --global --add-project alpha --git on\n"
        );
    }

    /// No live expert of the name: the Appendix B line with `--item <id>`.
    #[test]
    fn missing_name_names_the_list_command() {
        let mut err = Vec::new();
        assert_eq!(named(&[], "Mongo DBA", &mut err).err(), Some(2));
        assert_eq!(
            String::from_utf8(err).expect("utf-8"),
            "No expert named \"Mongo DBA\" in this project. Run pernix expert list --item <id>.\n"
        );
    }

    /// `show` of a clash names both experts with their ids, author and time (exit 0).
    #[test]
    fn show_clash_names_both() {
        let (a, b) = (view(1, "PostgreSQL DBA"), view(2, "postgresql dba"));
        let mut out = Vec::new();
        show_clash(&[&a, &b], "PostgreSQL DBA", &States::new(), false, &mut out).expect("shown");
        let text = String::from_utf8(out).expect("utf-8");
        assert!(
            text.starts_with("Two experts are named \"PostgreSQL DBA\" in this project.\n"),
            "{text}"
        );
        assert!(text.contains(&format!("{}  Changed by ", a.id)), "{text}");
        assert!(text.contains(&format!("{}  Changed by ", b.id)), "{text}");
    }

    /// Orca lists no models for the agent: any model passes (expert-agents D5).
    #[test]
    fn check_agent_takes_any_model_when_none_is_listed() {
        let av = json!({"source": "orca", "readAt": 1, "reason": null, "agents": [
            {"name": "claude", "label": "Claude", "isDefault": true, "models": []}
        ]});
        let mut err = Vec::new();
        assert_eq!(
            check_agent(&av, "claude", Some("nope".to_owned()), &mut err),
            Ok(())
        );
        assert!(err.is_empty());
    }

    /// An agent outside `EXPERT_AGENTS` is refused, and the text names every expert agent.
    #[test]
    fn check_agent_refuses_an_unknown_agent_with_the_list() {
        let av = json!({"source": "orca", "readAt": 1, "reason": null, "agents": []});
        let mut err = Vec::new();
        assert_eq!(check_agent(&av, "foo", None, &mut err), Err(2));
        let text = String::from_utf8(err).expect("utf-8");
        assert!(text.starts_with("Experts can't run on foo. Use "), "{text}");
        for name in EXPERT_AGENTS {
            assert!(text.contains(name), "{text}");
        }
    }

    fn key(p: &str) -> ProjectKey {
        pernix_model::text::parse_project_key(p).expect("key")
    }

    /// expert-projects R13.2: `listed_line` builds the head line of a listed expert in one place;
    /// an expert only on another computer has no id here, and `row_line` (`--item`) is unchanged.
    #[test]
    fn listed_rows_name_each_expert_with_its_id() {
        let states: States = BTreeMap::new();
        let mut signed_out: States = BTreeMap::new();
        signed_out.insert("claude".to_owned(), ExpertAvailability::SignedOut);
        let mongo = view(7, "Mongo DBA");
        let id = mongo.id.to_string();
        assert_eq!(
            listed_line(&mongo, false, &states),
            format!("Mongo DBA ({id}): Schema design")
        );
        assert_eq!(
            listed_line(&mongo, true, &states),
            format!("Mongo DBA ({id}) (all projects on this computer): Schema design")
        );
        assert_eq!(
            listed_line(&mongo, false, &signed_out),
            format!("Mongo DBA ({id}) (can't run: claude is signed out): Schema design")
        );
        let tabbed = view(7, "Mongo\tDBA");
        assert_eq!(
            listed_line(&tabbed, false, &states),
            format!("Mongo DBA ({id}): Schema design")
        );
        let project = ExpertLookup::Project {
            expert: mongo.clone(),
            copies: vec![],
        };
        assert_eq!(
            listed_row(&project, &states),
            format!("Mongo DBA ({id}): Schema design")
        );
        assert_eq!(
            listed_row(&ExpertLookup::Global(mongo.clone()), &states),
            format!("Mongo DBA ({id}) (all projects on this computer): Schema design")
        );
        let elsewhere = ExpertLookup::Elsewhere(ExpertElsewhere {
            name: "Mongo DBA".into(),
            machine: "mac-7f3a".into(),
            agent: pernix_model::RoleAgent::builtin(),
            last_asked: None,
            global: false,
        });
        assert_eq!(
            listed_row(&elsewhere, &states),
            "Mongo DBA (only on mac-7f3a)"
        );
        assert_eq!(row_line(&project, "", &states), "Mongo DBA: Schema design");
    }

    fn copy(
        project: &str,
        here: bool,
        git: bool,
        state: CopyState,
        reason: Option<ReasonView>,
        text_in_repo: bool,
    ) -> CopyView<'static> {
        CopyView {
            project: key(project),
            here,
            git,
            state,
            reason,
            by: ActorView::Human,
            at: Millis(0),
            text_in_repo,
        }
    }

    fn why(code: ExpertReason, repo: Option<&str>, text: &str) -> Option<ReasonView> {
        Some(ReasonView {
            code,
            repo: repo.map(Into::into),
            text: text.into(),
        })
    }

    fn everywhere(
        copies: Vec<CopyView<'static>>,
        left: Vec<LeftView>,
    ) -> ExpertEverywhere<'static> {
        ExpertEverywhere {
            expert: view(1, "DBA"),
            global: false,
            copies,
            left,
        }
    }

    /// Every state and place of a copy gives its line (D10), with the text after it.
    #[test]
    fn project_lines_name_each_state_and_place() {
        let taken = "another expert there is already named \"DBA\"";
        let cases = [
            (
                copy("alpha", true, true, CopyState::InStep, None, false),
                vec!["alpha: in git"],
            ),
            (
                copy("beta", true, false, CopyState::InStep, None, false),
                vec!["beta: only on this computer"],
            ),
            (
                copy(
                    "gamma",
                    true,
                    true,
                    CopyState::Later,
                    why(ExpertReason::RepoOpening, Some("ra"), ""),
                    false,
                ),
                vec![
                    "gamma: in git, gets the last change later: repo ra is still opening. Try again in a moment",
                ],
            ),
            (
                copy(
                    "delta",
                    true,
                    true,
                    CopyState::NameTaken,
                    why(ExpertReason::NameTaken, None, taken),
                    false,
                ),
                vec!["delta: in git, not updated: another expert there is already named \"DBA\""],
            ),
            (
                copy(
                    "beta",
                    true,
                    false,
                    CopyState::Later,
                    why(ExpertReason::PlaceFirst, None, "waits until git is off"),
                    true,
                ),
                vec![
                    "beta: only on this computer, gets the last change later: waits until git is off",
                    "text still in the repo of beta",
                ],
            ),
            (
                copy("old-app", false, false, CopyState::InStep, None, false),
                vec!["old-app: only on this computer, the project is not here now"],
            ),
            (
                copy(
                    "old-git",
                    false,
                    true,
                    CopyState::Later,
                    why(
                        ExpertReason::ProjectNotHere,
                        None,
                        "the project is not on this computer",
                    ),
                    false,
                ),
                vec!["old-git: in git, the project is not here now"],
            ),
        ];
        for (c, want) in cases {
            let got = project_lines(&everywhere(vec![c], vec![]), false);
            assert_eq!(got, want);
        }
    }

    /// `show` adds the author and time of each copy, `list` does not.
    #[test]
    fn project_lines_show_author_and_time_of_a_copy() {
        let c = copy("alpha", true, true, CopyState::InStep, None, false);
        let got = project_lines(&everywhere(vec![c], vec![]), true);
        assert_eq!(
            got,
            vec![format!(
                "alpha: in git, changed by human at {}",
                utc(Millis(0))
            )]
        );
    }

    /// Places where the expert is not live: `off` names its computer, `removed` names nothing, and
    /// a repo that keeps the text says so (R3.10, G2).
    #[test]
    fn project_lines_name_the_place_a_copy_left() {
        let left = |place, computer: Option<&str>, text_in_repo| LeftView {
            project: key("zeta"),
            place,
            computer: computer.map(Into::into),
            text_in_repo,
        };
        let cases = [
            (
                left(LeftPlace::Off, Some("mac-b"), true),
                vec!["zeta: only on mac-b", "text still in the repo of zeta"],
            ),
            (
                left(LeftPlace::Removed, None, true),
                vec!["text still in the repo of zeta"],
            ),
            (left(LeftPlace::Removed, None, false), vec![]),
        ];
        for (l, want) in cases {
            let got = project_lines(&everywhere(vec![], vec![l]), false);
            assert_eq!(got, want);
        }
    }

    /// Names with a line break or tab print on one line (`plain`).
    #[test]
    fn project_lines_keep_one_line_per_name() {
        let left = LeftView {
            project: key("zeta"),
            place: LeftPlace::Off,
            computer: Some("mac\tb\nc".into()),
            text_in_repo: false,
        };
        let got = project_lines(&everywhere(vec![], vec![left]), false);
        assert_eq!(got, vec!["zeta: only on mac b c"]);
    }

    /// Every reason code has a text in a copy's line (D6): the reason is never printed empty.
    #[test]
    fn project_lines_give_every_reason_a_text() {
        let codes = [
            ExpertReason::ProjectNotHere,
            ExpertReason::NoRepo,
            ExpertReason::RepoOpening,
            ExpertReason::RepoClosed,
            ExpertReason::RepoReadOnly,
            ExpertReason::DataUnreadable,
            ExpertReason::NamesUnreadable,
            ExpertReason::NameTaken,
            ExpertReason::LocalStore,
            ExpertReason::PlaceFirst,
            ExpertReason::WriteFailed,
            ExpertReason::RepoListIncomplete,
            ExpertReason::ComputerNameMissing,
        ];
        for code in codes {
            let c = copy(
                "alpha",
                true,
                true,
                CopyState::Later,
                why(code, Some("ra"), "text"),
                false,
            );
            let got = project_lines(&everywhere(vec![c], vec![]), false);
            let prefix = "alpha: in git, gets the last change later: ";
            assert!(
                got[0].starts_with(prefix) && got[0].len() > prefix.len(),
                "{code:?}: {got:?}"
            );
        }
        // With a repo the sentence names it (D6); with none, the daemon's whole sentence is shown.
        let named = [
            (
                ExpertReason::RepoOpening,
                "repo ra is still opening. Try again in a moment",
            ),
            (
                ExpertReason::RepoReadOnly,
                "repo ra was written by a newer Pernix. Update Pernix on this computer",
            ),
            (
                ExpertReason::DataUnreadable,
                "the project data in repo ra can't be read",
            ),
            (
                ExpertReason::WriteFailed,
                "repo ra could not be written. Pernix's log has the details",
            ),
        ];
        let line = |code, repo, text| {
            let c = copy(
                "alpha",
                true,
                true,
                CopyState::Later,
                why(code, repo, text),
                false,
            );
            project_lines(&everywhere(vec![c], vec![]), false).remove(0)
        };
        let prefix = "alpha: in git, gets the last change later";
        for (code, sentence) in named {
            assert_eq!(
                line(code, Some("ra"), "daemon text"),
                format!("{prefix}: {sentence}"),
                "{code:?}"
            );
            let no_repo = "the daemon's whole sentence";
            assert_eq!(
                line(code, None, no_repo),
                format!("{prefix}: {no_repo}"),
                "{code:?}"
            );
        }
        // A reason with no text leaves no colon behind.
        assert_eq!(
            line(ExpertReason::WriteFailed, None, ""),
            prefix,
            "empty text"
        );
    }
}

#[cfg(test)]
mod save_tests {
    use pernix_model::ProjectEventId;
    use pernix_model::wire::{
        Did, ErrorKind, ExpertReason, ExpertSaveCode, ExpertSaveRefusal, ProjectRefusal,
        ProjectSaved, ReasonView, SaveCode,
    };

    use super::*;

    fn key(p: &str) -> ProjectKey {
        pernix_model::text::parse_project_key(p).expect("key")
    }

    fn saved_project(
        p: &str,
        did: Did,
        code: SaveCode,
        git: Option<bool>,
        computer: Option<&str>,
        text_in_repo: bool,
    ) -> ProjectSaved {
        ProjectSaved {
            project: key(p),
            did,
            code,
            reason: None,
            git,
            text_in_repo,
            held: 1,
            repos: 1,
            computer: computer.map(Into::into),
        }
    }

    fn saving() -> Saving {
        Saving {
            id: None,
            new: true,
            whole: false,
            global_into: false,
            unknown: false,
            by_name: false,
            unreadable: Vec::new(),
        }
    }

    fn answer(
        complete: bool,
        edit_saved: Option<bool>,
        projects: Vec<ProjectSaved>,
    ) -> ExpertSaved {
        ExpertSaved {
            expert: ProjectEventId::from_raw([1, 2, 3, 4, 5]),
            complete,
            edit_saved,
            projects,
        }
    }

    /// D10: each text once per project it names, with the exact sentences of R2.9, R3.3, R3.6, R3.7.
    #[test]
    fn texts_name_each_project_once() {
        let saved = answer(
            true,
            None,
            vec![
                saved_project("alpha", Did::GitOn, SaveCode::Done, Some(true), None, false),
                saved_project(
                    "beta",
                    Did::GitOff,
                    SaveCode::Done,
                    Some(false),
                    Some("m-7f3a"),
                    true,
                ),
                saved_project(
                    "gamma",
                    Did::Added,
                    SaveCode::Done,
                    Some(false),
                    None,
                    false,
                ),
                saved_project("delta", Did::Removed, SaveCode::Done, None, None, true),
            ],
        );
        assert_eq!(
            notes(&saved, &saving()),
            [
                "Everyone who can read the repo of alpha can read this expert. You can turn this off later, but text that was committed can't be fully taken back.",
                "New changes stay on this computer. The repo of beta now names it: m-7f3a. The text saved so far stays in the repo, and everyone who can read the repo can still read it. Your other computers can no longer use this expert in beta. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of beta.",
                "The expert itself is stored only on this computer. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of gamma.",
                "The expert is removed from delta. Its saved text stays in the repo and in its git history.",
            ]
        );
    }

    /// R3.6: with no repo naming the computer, only the name sentence is left out.
    #[test]
    fn git_off_without_a_name_leaves_out_the_name_sentence() {
        let saved = answer(
            true,
            None,
            vec![saved_project(
                "beta",
                Did::GitOff,
                SaveCode::Done,
                Some(false),
                None,
                true,
            )],
        );
        let n = notes(&saved, &saving());
        assert!(n[0].starts_with("New changes stay on this computer. The text saved so far"));
        assert!(!n[0].contains("names it"));
    }

    /// A partial save: head on stderr, one line per project, the key, exit 54; `--json` keeps stdout to the body.
    #[test]
    fn partial_save_exits_54_with_head_and_key() {
        let saved = answer(
            false,
            Some(true),
            vec![
                saved_project("alpha", Did::Edited, SaveCode::Done, Some(true), None, true),
                saved_project("beta", Did::Added, SaveCode::Failed, None, None, false),
            ],
        );
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = print_saved(&saved, b"{}", &saving(), "k1", false, &mut out, &mut err);
        assert_eq!(code, Err(54));
        assert_eq!(
            String::from_utf8(err).expect("utf8"),
            "Saved only in some projects.\nRun the same command again with --key k1.\n"
        );
        assert_eq!(
            String::from_utf8(out).expect("utf8"),
            "alpha: saved\nbeta: not saved.\n"
        );
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            print_saved(&saved, b"{}", &saving(), "k1", true, &mut out, &mut err),
            Err(54)
        );
        assert_eq!(
            (out, err),
            (
                b"{}\n".to_vec(),
                b"Run the same command again with --key k1.\n".to_vec()
            )
        );
    }

    /// A complete save prints no head and exits 0.
    #[test]
    fn complete_save_exits_0() {
        let saved = answer(
            true,
            None,
            vec![saved_project(
                "alpha",
                Did::Edited,
                SaveCode::Done,
                Some(true),
                None,
                true,
            )],
        );
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            print_saved(&saved, b"{}", &saving(), "k1", false, &mut out, &mut err),
            Ok(())
        );
        assert!(err.is_empty());
        assert_eq!(String::from_utf8(out).expect("utf8"), "alpha: saved\n");
    }

    fn refusal(code: ExpertSaveCode, projects: Vec<ProjectRefusal>) -> ExpertSaveRefusal {
        ExpertSaveRefusal { code, projects }
    }

    fn refused_text(r: &ExpertSaveRefusal, s: &Saving) -> (String, u8) {
        let e = pernix_model::wire::Error {
            kind: ErrorKind::ExpertSave,
            detail: pernix_model::wire::ErrorDetail::ExpertSave(r.clone()),
            message: "",
        };
        let mut err = Vec::new();
        let code = refused_save(&e, r, s, "k1", &mut err);
        (String::from_utf8(err).expect("utf8"), code)
    }

    /// D6: one row per refusal code, its text and its exit.
    #[test]
    fn refusal_codes_text_and_exit() {
        let alpha = |reason: Option<ReasonView>| ProjectRefusal {
            project: key("alpha"),
            reason,
        };
        let closed = ReasonView {
            code: ExpertReason::RepoClosed,
            repo: Some("r1".into()),
            text: "the repo is closed".into(),
        };
        let s = saving();
        let taken = ReasonView {
            code: ExpertReason::NameTaken,
            repo: None,
            text: "another expert is already named \"Dana\" (id pe_0000000002)".into(),
        };
        assert_eq!(
            refused_text(&refusal(ExpertSaveCode::NameTaken, vec![alpha(Some(taken))]), &s),
            (
                "Another expert is already named \"Dana\" in alpha (id pe_0000000002). Nothing was saved.\n".into(),
                10
            )
        );
        assert_eq!(
            refused_text(
                &refusal(ExpertSaveCode::NotWritable, vec![alpha(Some(closed))]),
                &s
            ),
            (
                "alpha can't be changed now: the repo is closed. Nothing was saved.\n".into(),
                18
            )
        );
        assert_eq!(
            refused_text(&refusal(ExpertSaveCode::NoProject, vec![]), &s),
            ("Choose at least one project.\n".into(), 10)
        );
        let last = Saving {
            id: Some("pe_0000000001".into()),
            new: false,
            whole: false,
            global_into: false,
            unknown: false,
            by_name: false,
            unreadable: Vec::new(),
        };
        assert_eq!(
            refused_text(&refusal(ExpertSaveCode::NoProject, vec![]), &last),
            ("This is the expert's last project on this computer. To remove the expert, run: pernix expert rm pe_0000000001 --all-projects\n".into(), 10)
        );
        let gone = ReasonView {
            code: ExpertReason::ProjectNotHere,
            repo: None,
            text: String::new().into(),
        };
        assert_eq!(
            refused_text(&refusal(ExpertSaveCode::NothingSaved, vec![alpha(Some(gone))]),
                &s
            ),
            ("Nothing was saved.\nalpha: the project is not on this computer\nRun the same command again with --key k1.\n".into(), 18)
        );
        assert_eq!(
            refused_text(&refusal(ExpertSaveCode::NothingSaved, vec![alpha(None)]), &s),
            ("Nothing was saved.\nalpha: not saved.\nRun the same command again with --key k1.\n".into(), 18)
        );
        assert_eq!(
            refused_text(&refusal(ExpertSaveCode::NoNewGlobal, vec![]), &s),
            (
                "New experts belong to projects. Choose them with --add-project <project>.\n"
                    .into(),
                10
            )
        );
        assert_eq!(
            refused_text(&refusal(ExpertSaveCode::NotInProject, vec![alpha(None)]), &s),
            ("The expert is no longer in alpha. Nothing was saved. Add it with --add-project alpha.\n".into(), 10)
        );
    }

    /// D6: every reason code has its text, with the repo named where the text names one.
    #[test]
    fn every_reason_code_has_a_text() {
        let codes = [
            ExpertReason::ProjectNotHere,
            ExpertReason::NoRepo,
            ExpertReason::RepoOpening,
            ExpertReason::RepoClosed,
            ExpertReason::RepoReadOnly,
            ExpertReason::DataUnreadable,
            ExpertReason::NamesUnreadable,
            ExpertReason::NameTaken,
            ExpertReason::LocalStore,
            ExpertReason::PlaceFirst,
            ExpertReason::WriteFailed,
            ExpertReason::RepoListIncomplete,
            ExpertReason::ComputerNameMissing,
        ];
        for code in codes {
            let r = ReasonView {
                code,
                repo: Some("r1".into()),
                text: "daemon text".into(),
            };
            assert!(reason_text(&r).is_some(), "{code:?}");
        }
        let opening = ReasonView {
            code: ExpertReason::RepoOpening,
            repo: Some("r1".into()),
            text: "".into(),
        };
        assert_eq!(
            reason_text(&opening).as_deref(),
            Some("repo r1 is still opening. Try again in a moment")
        );
    }

    /// `--git`: `key=on|off`, or unkeyed for the one project; a repeat or a bad word is usage.
    #[test]
    fn git_words_parse_and_refuse() {
        let words = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        let mut err = Vec::new();
        assert_eq!(
            git_choices(&words(&["alpha=on", "beta=off"]), None, &mut err),
            Ok(vec![("alpha".into(), true), ("beta".into(), false)])
        );
        assert_eq!(
            git_choices(&words(&["on"]), Some("alpha"), &mut err),
            Ok(vec![("alpha".into(), true)])
        );
        assert_eq!(git_choices(&words(&["on"]), None, &mut err), Err(2));
        assert_eq!(
            git_choices(&words(&["alpha=on", "alpha=off"]), None, &mut err),
            Err(2)
        );
        assert_eq!(
            git_choices(&words(&["alpha=maybe"]), None, &mut err),
            Err(2)
        );
    }

    /// D6: a name clash of a save whose change names no name still names the other expert.
    #[test]
    fn name_taken_without_the_expert_name() {
        let s = Saving {
            id: None,
            new: false,
            whole: false,
            global_into: false,
            unknown: false,
            by_name: false,
            unreadable: Vec::new(),
        };
        let taken = ReasonView {
            code: ExpertReason::NameTaken,
            repo: None,
            text: "another expert is already named \"Dana\" (id pe_0000000002)".into(),
        };
        let r = refusal(
            ExpertSaveCode::NameTaken,
            vec![ProjectRefusal {
                project: key("alpha"),
                reason: Some(taken),
            }],
        );
        assert_eq!(
            refused_text(&r, &s),
            (
                "Another expert is already named \"Dana\" in alpha (id pe_0000000002). Nothing was saved.\n"
                    .into(),
                10
            )
        );
    }

    /// D6: two projects, each with the id of its other expert; one sentence, "Nothing was saved." once.
    #[test]
    fn name_taken_in_two_projects_names_each_id_once() {
        let s = saving();
        let holder = |id: &str| ReasonView {
            code: ExpertReason::NameTaken,
            repo: None,
            text: format!("another expert is already named \"Dana\" (id {id})").into(),
        };
        let r = refusal(
            ExpertSaveCode::NameTaken,
            vec![
                ProjectRefusal {
                    project: key("alpha"),
                    reason: Some(holder("pe_0000000001")),
                },
                ProjectRefusal {
                    project: key("beta"),
                    reason: Some(holder("pe_0000000002")),
                },
            ],
        );
        assert_eq!(
            refused_text(&r, &s),
            (
                "Another expert is already named \"Dana\" in alpha (id pe_0000000001) and beta (id pe_0000000002). Nothing was saved.\n".into(),
                10
            )
        );
    }

    /// R4.5: the sentence of the unread projects names each project once, and not one the
    /// result names already; none when no project is left.
    #[test]
    fn unread_note_names_each_project_once() {
        let saved = answer(
            true,
            None,
            vec![saved_project(
                "alpha",
                Did::Removed,
                SaveCode::Done,
                None,
                None,
                false,
            )],
        );
        let note = |unread: &[&str]| {
            let unread: Vec<String> = unread.iter().map(|k| (*k).to_owned()).collect();
            unread_note(&unread, &saved)
        };
        let sentence = |who: &str| {
            Some(format!(
                "Can't read the experts of {who} now. If the expert is there, it stays there."
            ))
        };
        assert_eq!(note(&[]), None);
        assert_eq!(note(&["beta"]), sentence("beta"));
        assert_eq!(note(&["beta", "gamma"]), sentence("beta and gamma"));
        assert_eq!(
            note(&["beta", "gamma", "delta"]),
            sentence("beta, gamma and delta")
        );
        assert_eq!(note(&["alpha", "beta"]), sentence("beta"));
        assert_eq!(note(&["alpha"]), None);
    }

    /// `--json` of an incomplete save: the body on stdout, and on stderr the key alone.
    #[test]
    fn partial_json_save_prints_the_key_only() {
        let saved = answer(
            false,
            None,
            vec![saved_project(
                "alpha",
                Did::Added,
                SaveCode::Done,
                None,
                None,
                false,
            )],
        );
        let s = saving();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            print_saved(&saved, b"{\"x\":1}", &s, "k1", true, &mut out, &mut err),
            Err(54)
        );
        assert_eq!(String::from_utf8(out).expect("utf8"), "{\"x\":1}\n");
        assert_eq!(
            String::from_utf8(err).expect("utf8"),
            "Run the same command again with --key k1.\n"
        );
    }
}

#[cfg(test)]
mod body_tests {
    use clap::Parser;
    use pernix_model::ProjectEventId;
    use pernix_model::wire::ExpertLookup;
    use serde_json::json;

    use super::*;
    use crate::cli::{Cli, Cmd};

    /// The project flag and the verb of a parsed `pernix expert` line.
    fn parsed(argv: &[&str]) -> (Option<Option<ProjectKey>>, Expert) {
        let cli = Cli::try_parse_from(std::iter::once("pernix").chain(argv.iter().copied()))
            .expect("parses");
        match cli.cmd {
            Cmd::Expert(a) => (a.project, a.verb),
            _ => panic!("not an expert line"),
        }
    }

    fn id() -> ProjectEventId {
        ProjectEventId::from_raw([1, 2, 3, 4, 5])
    }

    /// The body of an `add` line, with `default` as the current directory's project.
    fn add_of(argv: &[&str]) -> Result<Value, u8> {
        let (explicit, verb) = parsed(argv);
        let Expert::Add(w) = verb else {
            panic!("not an add")
        };
        let about = w.about.clone().unwrap_or_default();
        add_body(
            &explicit,
            &w,
            &about,
            "p",
            None,
            Some("default"),
            &mut Vec::new(),
        )
    }

    /// The body of an `edit` line of expert `id()`, `default` as the scope's project. The read of
    /// the expert is agent `claude` with model `sonnet`, as an `edit` of an id gets it.
    fn edit_of(argv: &[&str]) -> Result<Value, u8> {
        let (_, verb) = parsed(argv);
        let Expert::Edit(e) = verb else {
            panic!("not an edit")
        };
        let cur = Cur {
            id: id(),
            name: "Dana".into(),
            agent: "claude".into(),
            model: Some("sonnet".into()),
            effort: None,
            global_only: false,
        };
        let agent = edited_agent(&e.write, Some(&cur), &mut Vec::new())?;
        let persona = e.write.persona.clone();
        let global = e.write.global;
        edit_body(
            &e,
            global,
            id(),
            persona.as_deref(),
            agent.as_ref(),
            Some("default"),
            &mut Vec::new(),
        )
    }

    /// D10 `add`: only the named fields and projects; a git choice only when named (R2.2).
    #[test]
    fn add_bodies_name_only_what_the_line_names() {
        let base = |projects: Value| json!({"kind": "save", "name": "Dana", "description": "a", "instructions": "p", "projects": projects});
        let args = |extra: &[&'static str]| {
            let mut v = vec!["expert", "add", "Dana", "--about", "a", "--persona", "p"];
            v.extend_from_slice(extra);
            v
        };
        // No project named: the current directory's project, git not named.
        assert_eq!(
            add_of(&args(&[])),
            Ok(base(json!([{"op": "add", "project": "default"}])))
        );
        assert_eq!(
            add_of(&args(&["--project", "alpha"])),
            Ok(base(json!([{"op": "add", "project": "alpha"}])))
        );
        // `--git on` without a key is for the `--project` when given (point 3).
        assert_eq!(
            add_of(&args(&[
                "--project",
                "alpha",
                "--add-project",
                "beta",
                "--git",
                "on"
            ])),
            Ok(base(json!([
                {"op": "add", "project": "alpha", "git": true},
                {"op": "add", "project": "beta"}
            ])))
        );
        // Keyed choices for named projects only; the reason goes when named.
        let mut reasoned = args(&[
            "--add-project",
            "beta",
            "--add-project",
            "gamma",
            "--git",
            "beta=off",
        ]);
        reasoned.extend(["--reason", "for the spec"]);
        let mut want = base(json!([
            {"op": "add", "project": "beta", "git": false},
            {"op": "add", "project": "gamma"}
        ]));
        want["reason"] = json!("for the spec");
        assert_eq!(add_of(&reasoned), Ok(want));
        // Refusals before anything is sent (points 1 to 3, and a project named twice).
        assert_eq!(
            add_of(&args(&["--add-project", "alpha", "--git", "alhpa=on"])),
            Err(2)
        );
        assert_eq!(
            add_of(&args(&[
                "--add-project",
                "alpha",
                "--add-project",
                "beta",
                "--git",
                "on"
            ])),
            Err(2)
        );
        assert_eq!(
            add_of(&args(&[
                "--project",
                "alpha",
                "--add-project",
                "beta",
                "--git",
                "gamma=on"
            ])),
            Err(2)
        );
        assert_eq!(
            add_of(&args(&["--project", "alpha", "--add-project", "alpha"])),
            Err(2)
        );
    }

    /// D10 `edit <id>`: the id, the fields named, and the projects named by their flags.
    #[test]
    fn edit_bodies_name_only_what_the_line_names() {
        let i = id().to_string();
        let i = i.as_str();
        assert_eq!(
            edit_of(&["expert", "edit", i, "--about", "x"]),
            Ok(json!({"kind": "save", "expert": i, "projects": [], "description": "x"}))
        );
        assert_eq!(
            edit_of(&["expert", "edit", i, "--persona", "p"]),
            Ok(json!({"kind": "save", "expert": i, "projects": [], "instructions": "p"}))
        );
        assert_eq!(
            edit_of(&["expert", "edit", i, "--name", "new", "--persona", "p"]),
            Ok(
                json!({"kind": "save", "expert": i, "projects": [], "name": "new", "instructions": "p"})
            )
        );
        // `--agent` with its model: the unit as the line names it.
        let codex = RoleAgent {
            agent: AgentName::new("codex").expect("agent"),
            model: ModelName::new("m1"),
            effort: None,
        };
        assert_eq!(
            edit_of(&["expert", "edit", i, "--agent", "codex", "--model", "m1"]),
            Ok(json!({"kind": "save", "expert": i, "projects": [], "agent": codex}))
        );
        // `--effort` alone: the agent and model of the read are kept (as today).
        let effort = match parsed(&["expert", "edit", i, "--effort", "high"]).1 {
            Expert::Edit(e) => e.write.effort,
            _ => None,
        };
        let kept = RoleAgent {
            agent: AgentName::new("claude").expect("agent"),
            model: ModelName::new("sonnet"),
            effort,
        };
        assert_eq!(
            edit_of(&["expert", "edit", i, "--effort", "high"]),
            Ok(json!({"kind": "save", "expert": i, "projects": [], "agent": kept}))
        );
        assert_eq!(
            edit_of(&[
                "expert",
                "edit",
                i,
                "--add-project",
                "beta",
                "--rm-project",
                "gamma",
                "--git",
                "beta=on"
            ]),
            Ok(json!({"kind": "save", "expert": i, "projects": [
                {"op": "add", "project": "beta", "git": true},
                {"op": "remove", "project": "gamma"}
            ]}))
        );
        assert_eq!(
            edit_of(&["expert", "edit", i, "--git", "beta=off"]),
            Ok(json!({"kind": "save", "expert": i, "projects": [
                {"op": "git", "project": "beta", "git": false}
            ]}))
        );
        // An unkeyed `--git` is for the scope's project.
        assert_eq!(
            edit_of(&["expert", "edit", i, "--git", "on"]),
            Ok(json!({"kind": "save", "expert": i, "projects": [
                {"op": "git", "project": "default", "git": true}
            ]}))
        );
        // `--global` with one `--add-project`: the unkeyed `--git on` is for it (point 2).
        assert_eq!(
            edit_of(&[
                "expert",
                "edit",
                i,
                "--global",
                "--add-project",
                "alpha",
                "--git",
                "on"
            ]),
            Ok(json!({"kind": "save", "expert": i, "projects": [
                {"op": "add", "project": "alpha", "git": true}
            ]}))
        );
        assert_eq!(
            edit_of(&[
                "expert",
                "edit",
                i,
                "--global",
                "--add-project",
                "alpha",
                "--add-project",
                "beta",
                "--git",
                "on"
            ]),
            Err(2)
        );
        assert_eq!(
            edit_of(&[
                "expert",
                "edit",
                i,
                "--rm-project",
                "alpha",
                "--git",
                "alpha=on"
            ]),
            Err(2)
        );
    }

    /// D5 `rm`: the whole expert without a project, else its copy in one project.
    #[test]
    fn remove_bodies() {
        let i = id().to_string();
        assert_eq!(
            remove_body(id(), None, None),
            json!({"kind": "remove", "expert": i})
        );
        assert_eq!(
            remove_body(id(), Some("alpha"), Some("why")),
            json!({"kind": "remove", "expert": i, "project": "alpha", "reason": "why"})
        );
    }

    /// Two experts of one name are refused with both ids (exit 10, R8.6).
    #[test]
    fn two_experts_of_one_name_list_both_ids() {
        let row = |n: u8| {
            let i = ProjectEventId::from_raw([n, 0, 0, 0, 0]);
            json!({
                "scope": "project", "id": i, "rev": i, "name": "Dana",
                "description": "d", "instructions": null, "instructionsHidden": false,
                "agent": "claude", "model": null, "effort": null,
                "by": "human", "at": 1, "added": {"by": "human", "at": 1}, "copies": []
            })
        };
        let v = json!([row(1), row(2)]);
        let rows = Vec::<ExpertLookup<'_>>::deserialize(&v).expect("rows");
        let mut err = Vec::new();
        let scope = Scope::Project("alpha".into());
        assert!(matches!(
            expert_to_change(&rows, &scope, "Dana", None, &mut err),
            Err(10)
        ));
        let ids = [1u8, 2].map(|n| ProjectEventId::from_raw([n, 0, 0, 0, 0]).to_string());
        assert_eq!(
            String::from_utf8(err).expect("utf8"),
            format!(
                "Two experts are named \"Dana\". Use one of them by its id: {}, {}.\n",
                ids[0], ids[1]
            )
        );
    }

    /// R13.4: an id picks its one of two experts of one name; the name still clashes, and an id
    /// that no row has is the unknown-name refusal of the command (exit 2).
    #[test]
    fn an_id_picks_one_of_two_experts_of_one_name() {
        let row = |n: u8| {
            let i = ProjectEventId::from_raw([n, 0, 0, 0, 0]);
            json!({
                "scope": "project", "id": i, "rev": i, "name": "Dana",
                "description": "d", "instructions": null, "instructionsHidden": false,
                "agent": "claude", "model": null, "effort": null,
                "by": "human", "at": 1, "added": {"by": "human", "at": 1}, "copies": []
            })
        };
        let v = json!([row(1), row(2)]);
        let rows = Vec::<ExpertLookup<'_>>::deserialize(&v).expect("rows");
        let mut err = Vec::new();
        let second = ProjectEventId::from_raw([2, 0, 0, 0, 0]);
        let picked = named(&rows, &second.to_string(), &mut err).expect("by id");
        assert_eq!(picked.id, second);
        assert!(named(&rows, "Dana", &mut err).is_err());
        let other = ProjectEventId::from_raw([9, 0, 0, 0, 0]);
        let mut unknown = Vec::new();
        assert_eq!(
            named(&rows, &other.to_string(), &mut unknown).err(),
            Some(2)
        );
        assert!(
            String::from_utf8(unknown)
                .expect("utf8")
                .starts_with(&format!("No expert named \"{other}\" in this project."))
        );
    }

    /// R13.4: a name that matches wins over an id; an expert named like another's id is found by
    /// that name.
    #[test]
    fn a_name_that_looks_like_an_id_wins() {
        let id = ProjectEventId::from_raw([1, 0, 0, 0, 0]).to_string();
        let row = |n: u8, name: &str| {
            let i = ProjectEventId::from_raw([n, 0, 0, 0, 0]);
            json!({
                "scope": "project", "id": i, "rev": i, "name": name,
                "description": "d", "instructions": null, "instructionsHidden": false,
                "agent": "claude", "model": null, "effort": null,
                "by": "human", "at": 1, "added": {"by": "human", "at": 1}, "copies": []
            })
        };
        let v = json!([row(1, "Dana"), row(2, &id)]);
        let rows = Vec::<ExpertLookup<'_>>::deserialize(&v).expect("rows");
        let mut err = Vec::new();
        let by_name = named(&rows, &id, &mut err).expect("by name");
        assert_eq!(by_name.id, ProjectEventId::from_raw([2, 0, 0, 0, 0]));
    }

    /// D10: each result line; a reason that is absent is never printed empty.
    #[test]
    fn result_lines() {
        let line = |did, code, reason: Option<&str>, held, repos| ProjectSaved {
            project: pernix_model::text::parse_project_key("alpha").expect("key"),
            did,
            code,
            reason: reason.map(|r| ReasonView {
                code: ExpertReason::RepoOpening,
                repo: Some("r1".into()),
                text: r.into(),
            }),
            git: None,
            text_in_repo: false,
            held,
            repos,
            computer: None,
        };
        let r = "repo r1 is still opening. Try again in a moment";
        assert_eq!(
            result_line(&line(Did::GitOff, SaveCode::Done, Some(r), 1, 2), false),
            format!("alpha: only on this computer now, saved in 1 of 2 repos: {r}.")
        );
        assert_eq!(
            result_line(&line(Did::Removed, SaveCode::Done, Some(r), 1, 2), false),
            format!("alpha: removed in 1 of 2 repos: {r}.")
        );
        assert_eq!(
            result_line(&line(Did::Added, SaveCode::Done, Some(r), 1, 1), false),
            format!("alpha: added. Not finished: {r}.")
        );
        assert_eq!(
            result_line(&line(Did::Edited, SaveCode::Failed, None, 0, 1), false),
            "alpha: not changed."
        );
        // Review 2 N5: a whole removal of a local copy whose repo can't be read names the repo.
        assert_eq!(
            result_line(&line(Did::Removed, SaveCode::Done, Some(r), 0, 0), true),
            format!(
                "alpha: removed on this computer. {r}. If the expert is in git there, it comes back."
            )
        );
        // The same result of a removal that is not a whole one waits for its edit: not that line.
        assert_eq!(
            result_line(&line(Did::Removed, SaveCode::Done, Some(r), 0, 0), false),
            format!("alpha: removed. Not finished: {r}.")
        );
        // M2: a whole removal that also took a git copy from a repo keeps the plain line.
        assert_eq!(
            result_line(&line(Did::Removed, SaveCode::Done, Some(r), 2, 2), true),
            format!("alpha: removed. Not finished: {r}.")
        );
        // M2: a local copy that can't be saved is not a repo's reason: the plain line too.
        let store = "Pernix can't save on this computer. Check settings.json in its data folder";
        let mut local = line(Did::Removed, SaveCode::Done, Some(store), 0, 0);
        local.reason.as_mut().expect("reason").code = ExpertReason::LocalStore;
        assert_eq!(
            result_line(&local, true),
            format!("alpha: removed. Not finished: {store}.")
        );
        assert_eq!(
            result_line(&line(Did::Edited, SaveCode::Later, None, 0, 1), false),
            "alpha: gets it later. Pernix finishes this by itself."
        );
    }

    /// R2.9 and R3.7 in the help of `--git`, `--rm-project` and `rm`, in the words of the consts.
    #[test]
    fn help_holds_the_texts() {
        let item_use = "When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of <project>.";
        let removed = "The expert is removed from <project>. Its saved text stays in the repo and in its git history.";
        // R3.3, R3.6 (without its computer sentence) and the second sentence of R2.9.
        for text in [GIT_ON_NOTE, GIT_OFF_HEAD, GIT_OFF_TAIL, item_use] {
            assert!(GIT_HELP.contains(text), "{text}");
        }
        assert!(REMOVE_PROJECT_HELP.contains(removed));
        assert!(REMOVE_HELP.contains(removed));
        // R2.9, the whole text, in the help of `--add-project`.
        assert!(ADD_PROJECT_HELP.contains(LOCAL_FIRST));
        assert!(ADD_PROJECT_HELP.contains(item_use));
    }

    /// `print_saved`, an answer saved with `edit_saved: false`: the other first line (D10).
    #[test]
    fn partial_edit_not_saved_has_its_first_line() {
        let saved = ExpertSaved {
            expert: ProjectEventId::from_raw([1, 2, 3, 4, 5]),
            complete: false,
            edit_saved: Some(false),
            projects: vec![],
        };
        let s = Saving {
            id: None,
            new: true,
            whole: false,
            global_into: false,
            unknown: false,
            by_name: false,
            unreadable: Vec::new(),
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            print_saved(&saved, b"{}", &s, "k1", false, &mut out, &mut err),
            Err(54)
        );
        assert_eq!(
            String::from_utf8(err).expect("utf8"),
            "Saved only in part. The edit was not saved.\nRun the same command again with --key k1.\n"
        );
        assert!(out.is_empty());
    }
}
