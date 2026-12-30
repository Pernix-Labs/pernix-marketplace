//! `pernix expert` (expert-settings D7, D9, D14, Appendix B; global-experts D8, D9): add, edit, rm,
//! copy, draft, show, list, log and verify. Writes go to `POST /api/project/commands`, or with
//! `--global` to `POST /api/experts/commands`. Reads go to `GET /api/experts` (the lookup),
//! `GET /api/agents`, `GET /api/experts/availability` and `GET /api/items/{id}/consultations`;
//! `draft` to `POST /api/experts/draft`. The expert-run guard is in `http::request`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Read, Write};

use pernix_model::wire::{
    AgentMatrixView, ConsultSessionView, ErrorKind, ExpertAvailability, ExpertDraft,
    ExpertElsewhere, ExpertLookup, ExpertView, ProjectCommand,
};
use pernix_model::{
    AgentName, ConsultId, EXPERT_AGENTS, ItemId, ModelName, PERSONA_MAX, RoleAgent, own_model,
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
        Expert::Draft(x) => draft(&d, x, global, out, err),
        Expert::Show(n) => show(&d, &scope, n, global, out, err),
        Expert::List(l) => list(&d, &scope, l, global, out, err),
        Expert::Add(w) => add(&d, &scope(err)?, w, global, out, err),
        Expert::Edit(e) => edit(&d, &scope(err)?, e, global, out, err),
        Expert::Rm(r) => rm(&d, &scope(err)?, r, global, out, err),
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
    let hits: Vec<&ExpertLookup<'b>> = rows
        .iter()
        .filter(|r| pernix_model::same_name(row_name(r), name))
        .collect();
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
        _ => Err(clash(err, name)),
    }
}

/// The refusal of a name two experts of one scope share (rule exit 10).
fn clash(err: &mut dyn Write, name: &str) -> u8 {
    let _ = writeln!(
        err,
        "Two experts are named \"{name}\" in this project. Ask the foreman to remove one."
    );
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
    let read = source_of(n.item, scope, err)?;
    let v = lookup_value(d, &read.query(), err)?;
    let rows = rows_of(&v, err)?;
    let hits: Vec<&ExpertLookup<'_>> = rows
        .iter()
        .filter(|r| pernix_model::same_name(row_name(r), &n.name))
        .collect();
    let states = read_states(d);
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
        return line(out, &to_json(&row_json(row, &states)));
    }
    match row {
        ExpertLookup::Elsewhere(x) => show_elsewhere(x, out),
        ExpertLookup::Global(e) => show_expert(
            e,
            &availability_of(e, &states),
            "all projects on this computer",
            "",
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
                out,
            )
        }
    }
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
    out: &mut dyn Write,
) -> Result<(), u8> {
    let mut s = prefix.to_owned();
    let _ = writeln!(s, "{}{}", e.name, mark(availability));
    let _ = writeln!(s, "For: {scope}");
    let _ = writeln!(s, "Ask it about: {}", e.description);
    let _ = writeln!(s, "Agent: {}", agent_line(e));
    let _ = writeln!(s, "Changed by {} at {}", actor(&e.by), utc(e.at));
    let _ = writeln!(s, "Rev: {}", e.rev);
    if let Some(r) = &e.reason {
        let _ = writeln!(s, "Reason: {r}");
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
    let read = source_of(l.item, scope, err)?;
    let v = lookup_value(d, &read.query(), err)?;
    let rows = rows_of(&v, err)?;
    let states = read_states(d);
    if let Some(item) = l.item {
        return expert_assign::list_item(d, item, &rows, &states, global, out, err);
    }
    if global.json {
        let listed: Vec<Value> = rows.iter().map(|r| row_json(r, &states)).collect();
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
        s.push_str(match &read {
            Source::Scope(Scope::Global) => {
                "No experts for all projects on this computer. Only the human or the foreman can add one.\n"
            }
            _ => "No experts in this project. Only the human or the foreman can add one.\n",
        });
    } else {
        s.push_str("Others:\n");
        for r in &rows {
            let _ = writeln!(s, "  {}", row_line(r, "", &states));
        }
    }
    write_out(out, &s)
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
    x: &ExpertDraftArgs,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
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
    // shortcut: the request body is two strings, serializing it cannot fail.
    let body = serde_json::to_vec(&json!({ "prompt": prompt, "form": form })).unwrap_or_default();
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
        if global.json {
            return line(out, &to_json(&f));
        }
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
        // Last field: its line breaks stay as Claude wrote them.
        let _ = writeln!(s, "Instructions: {}", f.instructions.trim());
        return write_out(out, &s);
    }
    // The agent named is the one that ran (assist-agent D11), not the setting's.
    let agent = display(v["agent"].as_str().unwrap_or_default());
    let unavailable = exit::code(ErrorKind::Unavailable);
    let (code, msg) = match v["error"].as_str() {
        Some("signed-out") => (
            exit::code(ErrorKind::Auth),
            format!("{agent} is signed out on this computer. Sign in and try again."),
        ),
        Some("bad-reply") => (
            unavailable,
            format!("{agent}'s reply didn't fit the form. Try again or fill it in yourself."),
        ),
        Some("too-old") => (
            unavailable,
            format!("{agent} is too old for AI help. Update {agent} and try again."),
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

fn add(
    d: &Daemon,
    scope: &Scope,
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
    let cmd = ProjectCommand::AddExpert {
        name: w.name.as_str().into(),
        description: about.into(),
        instructions: persona.into(),
        agent: (w.agent.is_some() || w.model.is_some() || w.effort.is_some()).then_some(
            RoleAgent {
                agent,
                model: w.model,
                effort: w.effort,
            },
        ),
        reason: w.reason.as_deref().map(Into::into),
        git: Some(true),
    };
    send(d, scope, global, &cmd, out, err)
}

fn edit(
    d: &Daemon,
    scope: &Scope,
    e: &ExpertEdit,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let w = &e.write;
    let persona = persona(w, err)?;
    let v = lookup_value(d, &scope.query(), err)?;
    let rows = rows_of(&v, err)?;
    let cur = expert_to_change(&rows, scope, &w.name, err)?;
    let agent = edited_agent(w, cur, err)?;
    if let Some(a) = agent {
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
    let cmd = ProjectCommand::EditExpert {
        expert: cur.id,
        name: e.rename.as_deref().map(Into::into),
        description: w.about.as_deref().map(Into::into),
        instructions: persona.map(Into::into),
        agent,
        reason: w.reason.as_deref().map(Into::into),
    };
    send(d, scope, global, &cmd, out, err)
}

/// The one expert `scope` changes under `name`: this project's own, or the one for all projects.
/// A name that only the other scope holds is refused with the flag that changes it (R6.3).
fn expert_to_change<'a, 'b>(
    rows: &'a [ExpertLookup<'b>],
    scope: &Scope,
    name: &str,
    err: &mut dyn Write,
) -> Result<&'a ExpertView<'b>, u8> {
    let hits: Vec<&ExpertView<'b>> = rows
        .iter()
        .filter_map(|r| match (r, scope) {
            (ExpertLookup::Project { expert: e, .. }, Scope::Project(_))
            | (ExpertLookup::Global(e), Scope::Global) => Some(e),
            _ => None,
        })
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
                project::usage(
                    err,
                    &format!(
                        "\"{name}\" is for all projects on this computer. Add --global to change it."
                    ),
                )
            }
            Scope::Project(_) => missing(false, name, err),
            Scope::Global => missing(true, name, err),
        }),
        _ => Err(clash(err, name)),
    }
}

/// The agent of an edited expert: `None` when no agent flag is given. A changed agent keeps
/// the old model and effort only when `--agent` is absent.
fn edited_agent(
    w: &ExpertWrite,
    cur: &ExpertView<'_>,
    err: &mut dyn Write,
) -> Result<Option<RoleAgent>, u8> {
    if w.agent.is_none() && w.model.is_none() && w.effort.is_none() {
        return Ok(None);
    }
    let agent = match w.agent {
        Some(a) => stored_agent(a),
        None => AgentName::new(cur.agent).ok_or_else(|| project::internal(err))?,
    };
    let (old_model, old_effort) = if w.agent.is_none() {
        (cur.model.and_then(ModelName::new), cur.effort)
    } else {
        (None, None)
    };
    Ok(Some(RoleAgent {
        agent,
        model: w.model.or(old_model),
        effort: w.effort.or(old_effort),
    }))
}

fn rm(
    d: &Daemon,
    scope: &Scope,
    r: &ExpertRm,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let v = lookup_value(d, &scope.query(), err)?;
    let rows = rows_of(&v, err)?;
    let cur = expert_to_change(&rows, scope, &r.name, err)?;
    let cmd = ProjectCommand::RmExpert {
        expert: cur.id,
        reason: r.reason.as_deref().map(Into::into),
    };
    send(d, scope, global, &cmd, out, err)
}

/// `copy <name> [--item <id>]`: the expert for all projects, added to `project` with its
/// fields (global-experts R5). Refused with nothing sent when this reader can't see its instructions.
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
    let found = rows.iter().find_map(|r| match r {
        ExpertLookup::Global(e) if pernix_model::same_name(e.name, &c.name) => Some(e),
        _ => None,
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
    let cmd = ProjectCommand::AddExpert {
        name: e.name.into(),
        description: (&*e.description).into(),
        instructions: e.instructions.as_deref().unwrap_or_default().into(),
        agent: Some(RoleAgent {
            agent,
            model: e.model.and_then(ModelName::new),
            effort: e.effort,
        }),
        reason: None,
        git: Some(true),
    };
    send(
        d,
        &Scope::Project(project.to_owned()),
        global,
        &cmd,
        out,
        err,
    )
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
    let body = d.answer(Method::Post, &path, &json, Some(&k), err)?;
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

pub(crate) fn write_out(out: &mut dyn Write, s: &str) -> Result<(), u8> {
    out.write_all(s.as_bytes()).map_err(|_| Local::Local.code())
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use pernix_model::wire::{ActorView, ExpertAdded};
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
        assert_eq!(
            String::from_utf8(err).expect("utf-8"),
            "Two experts are named \"PostgreSQL DBA\" in this project. Ask the foreman to remove one.\n"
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
}
