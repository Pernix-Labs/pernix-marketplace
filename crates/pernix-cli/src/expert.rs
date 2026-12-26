//! `pernix expert` (expert-settings D7, D9, D14, Appendix B): add, edit, rm, draft, show, list, log and
//! verify. Writes go to `POST /api/project/commands`; `draft` to `POST /api/experts/draft`; reads
//! to `GET /api/project`, `GET /api/agents`, `GET /api/experts/availability` and
//! `GET /api/items/{id}/consultations`. The expert-run guard is in `http::request`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Read, Write};

use pernix_model::wire::{
    AgentMatrixView, ConsultSessionView, ErrorKind, ExpertAvailability, ExpertDraft, ExpertView,
    ProjectCommand, ProjectView,
};
use pernix_model::{
    AgentName, ConsultId, EXPERT_AGENTS, ItemId, ModelName, PERSONA_MAX, RoleAgent,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cli::{
    Expert, ExpertArgs, ExpertDraftArgs, ExpertEdit, ExpertList, ExpertLog, ExpertRm, ExpertShow,
    ExpertVerify, ExpertWrite, Global,
};
use crate::exit::{self, Local};
use crate::expert_assign;
use crate::http::Method;
use crate::out::{self, actor, utc};
use crate::project::{self, Daemon};
use crate::{Env, build};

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
    let d = Daemon::open(global, env, err).ok_or(Local::Unreachable.code())?;
    // The project key: `--project`, else the project of the repo at the current directory.
    let key = |err: &mut dyn Write| match &a.project {
        Some(k) => Ok(k.as_str().to_owned()),
        None => project::default_key(&d, err),
    };
    match &a.verb {
        Expert::Ask(x) => crate::expert_ask::ask(&d, x, global, env, out, err),
        Expert::Wait(w) => crate::expert_ask::wait(&d, w, global, env, out, err),
        Expert::Stop(x) => crate::expert_ask::stop(&d, x, global, env, out, err),
        Expert::Log(l) => log(&d, global, l, out, err),
        Expert::Verify(v) => verify(&d, v, out, err),
        Expert::Draft(x) => draft(&d, x, global, out, err),
        Expert::Show(n) => show(&d, &key(err)?, n, global, out, err),
        Expert::List(l) => list(&d, &key(err)?, l, global, out, err),
        Expert::Add(w) => add(&d, &key(err)?, w, global, out, err),
        Expert::Edit(e) => edit(&d, &key(err)?, e, global, out, err),
        Expert::Rm(r) => rm(&d, &key(err)?, r, global, out, err),
        Expert::Assign(x) => expert_assign::assign(&d, &key(err)?, x, global, out, err),
        Expert::Change(x) => expert_assign::change(&d, &key(err)?, x, global, out, err),
        Expert::Unassign(x) => expert_assign::unassign(&d, x, global, out, err),
    }
}

// ---- reads ----

/// `GET /api/project` of `key`, parsed.
pub(crate) fn project_value(d: &Daemon, key: &str, err: &mut dyn Write) -> Result<Value, u8> {
    let path = format!("/api/project?project={}", build::pct(key));
    let body = d.answer(Method::Get, &path, &[], None, err)?;
    serde_json::from_slice(&body).map_err(|_| project::internal(err))
}

/// `GET /api/agents`, parsed (the reads `pernix agents` shows).
fn agents_value(d: &Daemon, err: &mut dyn Write) -> Result<Value, u8> {
    let body = d.answer(Method::Get, "/api/agents", &[], None, err)?;
    serde_json::from_slice(&body).map_err(|_| project::internal(err))
}

/// Live experts of a project view, add order.
fn experts(v: &Value) -> Option<Vec<ExpertView<'_>>> {
    let p = ProjectView::deserialize(v).ok()?;
    Some(p.experts.unwrap_or_default())
}

/// The live experts named `name`, case-insensitive (experts R10.2). Two machines may add one
/// name, so several match (experts D4 `Ambiguous`).
fn find<'a, 'b>(list: &'a [ExpertView<'b>], name: &str) -> Vec<&'a ExpertView<'b>> {
    list.iter()
        .filter(|e| pernix_model::same_name(e.name, name))
        .collect()
}

/// The one expert named `name`: a usage line naming the list command when none, the clash
/// refusal (rule exit 10) when two.
pub(crate) fn named<'a, 'b>(
    list: &'a [ExpertView<'b>],
    name: &str,
    err: &mut dyn Write,
) -> Result<&'a ExpertView<'b>, u8> {
    let hits = find(list, name);
    match hits.as_slice() {
        [e] => Ok(*e),
        [] => Err(project::usage(
            err,
            &format!(
                "No expert named \"{name}\" in this project. Run pernix expert list --item <id>."
            ),
        )),
        _ => {
            let _ = writeln!(
                err,
                "Two experts are named \"{name}\" in this project. Ask the foreman to remove one."
            );
            Err(exit::code(ErrorKind::Rule))
        }
    }
}

pub(crate) fn experts_or_internal<'a>(
    v: &'a Value,
    err: &mut dyn Write,
) -> Result<Vec<ExpertView<'a>>, u8> {
    experts(v).ok_or_else(|| project::internal(err))
}

fn show(
    d: &Daemon,
    key: &str,
    n: &ExpertShow,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let v = project_value(d, key, err)?;
    let list = experts_or_internal(&v, err)?;
    let hits = find(&list, &n.name);
    let states = read_states(d);
    if hits.len() > 1 {
        return show_clash(&hits, &n.name, &states, global.json, out);
    }
    let e = named(&list, &n.name, err)?;
    let listed = Listed {
        expert: e,
        availability: availability_of(e, &states),
    };
    if global.json {
        return line(out, &to_json(&listed));
    }
    let mut s = String::new();
    let _ = writeln!(s, "{}{}", e.name, mark(&listed.availability));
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

fn list(
    d: &Daemon,
    key: &str,
    l: &ExpertList,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let v = project_value(d, key, err)?;
    let list = experts_or_internal(&v, err)?;
    let states = read_states(d);
    if let Some(item) = l.item {
        return expert_assign::list_item(d, item, &list, &states, global, out, err);
    }
    if global.json {
        let listed: Vec<_> = list
            .iter()
            .map(|e| Listed {
                expert: e,
                availability: availability_of(e, &states),
            })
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
    if list.is_empty() {
        s.push_str("No experts in this project. Only the human or the foreman can add one.\n");
    } else {
        s.push_str("Others:\n");
        for e in &list {
            let cant = mark(&availability_of(e, &states));
            let _ = writeln!(s, "  {}{cant}: {}", e.name, e.description);
        }
    }
    write_out(out, &s)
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

/// One expert as `--json` shows it: its record and whether its agent can run (expert-settings D9).
#[derive(Serialize)]
struct Listed<'a, 'b> {
    #[serde(flatten)]
    expert: &'a ExpertView<'b>,
    availability: Availability,
}

#[derive(Serialize)]
pub(crate) struct Availability {
    state: ExpertAvailability,
    /// The text after "can't run:", `None` when the expert can run or the state is unknown.
    reason: Option<String>,
}

/// `e` as `--json` shows it: its record and availability.
pub(crate) fn listed_value(e: &ExpertView<'_>, states: &States) -> Value {
    serde_json::to_value(Listed {
        expert: e,
        availability: availability_of(e, states),
    })
    .unwrap_or_default()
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
        let _ = writeln!(s, "{}  {}  asked by {asker}", c.id, c.expert_name);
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

const SIGNED_OUT: &str = "Claude is signed out on this computer. Sign in and try again.";
const BAD_REPLY: &str = "Claude's reply didn't fit the form. Try again or fill it in yourself.";
const BUSY: &str = "Another fill-in is running. Try again when it ends.";
const CLAUDE_MISSING: &str = "Pernix can't find Claude. Run `pernix daemon install` again.";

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
    let (code, msg) = match v["error"].as_str() {
        Some("signed-out") => (exit::code(ErrorKind::Auth), SIGNED_OUT),
        Some("bad-reply") => (exit::code(ErrorKind::Unavailable), BAD_REPLY),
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
fn draft_refusal(body: &[u8], err: &mut dyn Write) -> u8 {
    let v: Option<Value> = serde_json::from_slice(body).ok();
    match v.as_ref().and_then(|v| v["kind"].as_str()) {
        Some("draft-busy") => {
            let _ = writeln!(err, "{BUSY}");
            exit::code(ErrorKind::DraftBusy)
        }
        Some("claude-missing") => {
            let _ = writeln!(err, "{CLAUDE_MISSING}");
            exit::code(ErrorKind::ClaudeMissing)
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
    key: &str,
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
    let agent = w.agent.unwrap_or_else(|| RoleAgent::builtin().agent);
    let av = agents_value(d, err)?;
    check_agent(
        &av,
        agent.as_str(),
        w.model.map(|m| m.as_str().to_owned()),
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
    };
    send(d, key, global, &cmd, out, err)
}

fn edit(
    d: &Daemon,
    key: &str,
    e: &ExpertEdit,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let w = &e.write;
    let persona = persona(w, err)?;
    let v = project_value(d, key, err)?;
    let list = experts_or_internal(&v, err)?;
    let cur = named(&list, &w.name, err)?;
    let agent = edited_agent(w, cur, err)?;
    if let Some(a) = agent {
        let av = agents_value(d, err)?;
        check_agent(
            &av,
            a.agent.as_str(),
            a.model.map(|m| m.as_str().to_owned()),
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
    send(d, key, global, &cmd, out, err)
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
        Some(a) => a,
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
    key: &str,
    r: &ExpertRm,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let v = project_value(d, key, err)?;
    let list = experts_or_internal(&v, err)?;
    let cur = named(&list, &r.name, err)?;
    let cmd = ProjectCommand::RmExpert {
        expert: cur.id,
        reason: r.reason.as_deref().map(Into::into),
    };
    send(d, key, global, &cmd, out, err)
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

/// The agent a new or changed expert runs on: claude only, installed here, its model in the
/// catalog (the reads `pernix agents` uses).
pub(crate) fn check_agent(
    av: &Value,
    agent: &str,
    model: Option<String>,
    err: &mut dyn Write,
) -> Result<(), u8> {
    if !EXPERT_AGENTS.contains(&agent) {
        return Err(project::usage(
            err,
            &format!("Experts can't run on {agent} yet. Use claude."),
        ));
    }
    let m = AgentMatrixView::deserialize(av).map_err(|_| project::internal(err))?;
    let Some(entry) = m.agents.iter().find(|a| a.name == agent) else {
        return Err(project::usage(
            err,
            &format!(
                "{agent} is not installed on this computer. Ask another expert or tell the human."
            ),
        ));
    };
    if let Some(model) = model
        && !entry.models.iter().any(|x| x.id == model)
    {
        return Err(project::usage(
            err,
            &format!("{agent} has no model {model} on this computer. Tell the human."),
        ));
    }
    Ok(())
}

/// Sends one project command; prints the daemon's summary, or its body with `--json`.
fn send(
    d: &Daemon,
    key: &str,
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
    let path = format!("/api/project/commands?project={}", build::pct(key));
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
        let list = [view(1, "PostgreSQL DBA"), view(2, "postgresql dba")];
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
}
