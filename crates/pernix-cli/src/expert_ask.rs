//! `pernix expert ask`, `wait` and `stop` (experts D2, D3, D6a, D8, D16, D18): the CLI starts the
//! expert's Orca terminal and types each question; pernixd records every line and saves an end
//! no CLI saw. The expert's instructions come from `POST /api/items/{id}/expert-start` and go
//! only into the `orca terminal create` argv: never printed, logged or written.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pernix_model::text::{ContentHash, parse_handle, parse_machine_name};
use pernix_model::wire::{ActorView, ConsultSessionView, ConsultTurnView, ExpertView};
use pernix_model::{
    Actor, ConsultFile, ConsultId, ConsultLine, ExpertRef, FailReason, GitFile, GitSnapshot,
    ItemId, Millis, ProjectEventId, QUESTION_MAX, RoleAgent, TurnOutcome,
};
use pernix_rules::consult::{AgentRow, Live, RowState, live, turn_end};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::cli::{ExpertAsk, ExpertStop, ExpertWait, Global};
use crate::exit::{self, Expert as Code, Local};
use crate::http::Method;
use crate::orca_write::{self, CallError, ORCA_CALL_KILL};
use crate::project::{self, Daemon};
use crate::role::{self, ExpertLaunch};
use crate::spawn::{self, Prog};
use crate::{Env, conn, sig};

/// `--wait` default: under Claude Code's 120 s shell timeout (design "Caller timeouts").
const WAIT_DEFAULT: u64 = 100;
/// One Orca read a second while `ask` or `wait` waits (D6a 3).
const POLL: Duration = Duration::from_secs(1);
/// Orca's own wait for the expert's idle prompt, and our kill after it.
const IDLE_MS: u128 = 60_000;
const IDLE_KILL: Duration = Duration::from_secs(70);

/// What an asker or waiter knows about one open turn.
struct Turn<'a> {
    item: ItemId,
    cs: ConsultId,
    turn: u32,
    name: &'a str,
    handle: Option<Box<str>>,
    sent_at: Option<Millis>,
    git: Option<GitSnapshot>,
    /// This process sent the question (D3 `whole_wait`).
    sent_here: bool,
    allow_changes: bool,
}

// ---- ask ----

#[allow(
    clippy::too_many_lines,
    reason = "D18 checks then the turn, in design order"
)]
pub(crate) fn ask(
    d: &Daemon,
    a: &ExpertAsk,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let gone = Gone::start();
    // D18 1: Orca.
    let orca = orca_write::orca_source(cfg!(feature = "fake"), env);
    let (Some(me), Some(wt), Some(exe)) = (
        env.orca_terminal_handle.as_deref().and_then(OsStr::to_str),
        env.orca_worktree_id.as_deref().and_then(OsStr::to_str),
        orca,
    ) else {
        return Err(project::usage(
            err,
            "Experts need Orca. Run this from a terminal in Orca.",
        ));
    };
    // D18 2: Windows (D17 Q7).
    if cfg!(windows) {
        return Err(project::usage(err, "Experts can't start on Windows yet."));
    }
    // D18 4: an expert never asks an expert (Q3, D9), before any request.
    if std::env::var_os("PERNIX_EXPERT_RUN").is_some() {
        let _ = writeln!(err, "An expert can't ask another expert.");
        return Err(Local::ExpertRun.code());
    }
    // D18 3: cwd in a worktree of the item's repo.
    let item = get(d, &format!("/api/items/{}", a.item), err)?;
    let item = item.get("item").unwrap_or(&item);
    let (Some(repo), Some(proj), Some(status)) = (
        item["repo"].as_str(),
        item["project"].as_str(),
        item["status"].as_str(),
    ) else {
        return Err(project::internal(err));
    };
    let sys = get(d, "/api/system", err)?;
    let repo_path = sys["repos"]
        .as_array()
        .and_then(|rs| rs.iter().find(|r| r["repo"] == repo))
        .and_then(|r| r["path"].as_str());
    let cwd = std::env::current_dir().map_err(|_| Local::Local.code())?;
    let top = repo_path
        .and_then(|p| same_repo(&cwd, Path::new(p), env))
        .ok_or_else(|| {
            project::usage(
                err,
                &format!("Run ask from a worktree of {repo}, the repo of {}.", a.item),
            )
        })?;
    // D18 5: the expert, live and not ambiguous.
    let pv = get(
        d,
        &format!("/api/project?project={}", crate::build::pct(proj)),
        err,
    )?;
    let experts = pernix_model::wire::ProjectView::deserialize(&pv)
        .map_err(|_| project::internal(err))?
        .experts
        .unwrap_or_default();
    let e: &ExpertView<'_> = crate::expert::named(&experts, &a.name, err)?;
    // D18 6: agent installed, model in its catalog.
    let av = get(d, "/api/agents", err)?;
    let unit = RoleAgent::builtin();
    let model = e
        .model
        .map(str::to_owned)
        .or_else(|| unit.model.map(|m| m.as_str().to_owned()));
    crate::expert::check_agent(&av, e.agent, model, err).map_err(|_| Code::Unavailable.code())?;
    // D18 7: signed in.
    if !signed_in(&cwd, env) {
        let _ = writeln!(
            err,
            "claude is signed out on this computer. The human must sign in again."
        );
        return Err(Code::Unavailable.code());
    }
    // D18 8-10: files, secrets, size.
    let files = files(&a.file, err)?;
    let q = question(&a.question, err)?;
    if let Some(p) = token_shape(&q) {
        return Err(project::usage(
            err,
            &format!("The question looks like it holds a secret ({p}…). Remove it and ask again."),
        ));
    }
    if q.len() > QUESTION_MAX {
        return Err(project::usage(
            err,
            "The question is over 1 MB. Shorten it, or point to files with --file.",
        ));
    }
    // D18 11: the session.
    let raw = d.answer(
        Method::Get,
        &format!("/api/items/{}/consultations", a.item),
        &[],
        None,
        err,
    )?;
    let sessions: Vec<ConsultSessionView<'_>> =
        serde_json::from_slice(&raw).map_err(|_| project::internal(err))?;
    let prior = match a.session {
        None => None,
        Some(cs) => {
            let Some(s) = sessions.iter().find(|s| s.id == cs) else {
                return Err(project::usage(
                    err,
                    &format!(
                        "No chat {cs} on {}. Leave out --session to start a new one.",
                        a.item
                    ),
                ));
            };
            if let Some(t) = s.turns.last().filter(|t| open(t)) {
                let _ = writeln!(
                    err,
                    "Still answering. Run: pernix expert wait {cs} --turn {}",
                    t.turn
                );
                return Err(exit::code(pernix_model::wire::ErrorKind::Rule));
            }
            Some(s)
        }
    };
    // D18 12: sealed.
    if matches!(status, "done" | "abandoned") {
        let _ = writeln!(err, "{} is sealed. Nothing can be added.", a.item);
        return Err(exit::code(pernix_model::wire::ErrorKind::Rule));
    }
    // The expert's start; refused in a paused project as every agent start.
    let body = json!({ "name": e.name }).to_string();
    let path = format!("/api/items/{}/expert-start", a.item);
    let start: Start =
        serde_json::from_slice(&d.answer(Method::Post, &path, body.as_bytes(), None, err)?)
            .map_err(|_| project::internal(err))?;

    let (cs, turn) = match prior {
        Some(s) => (s.id, s.turns.last().map_or(1, |t| t.turn + 1)),
        None => (new_cs(err)?, 1),
    };
    remember(global, env, cs, a.item);
    let mut text = q.clone();
    if !files.is_empty() {
        let list: Vec<String> = files
            .iter()
            .map(|f| format!("{} ({}, sha256 {})", f.name, f.bytes, hex(&f.sha256.0)))
            .collect();
        let _ = write!(text, "\n\nRead these first: {}", list.join(", "));
    }
    if a.allow_changes {
        text.push_str("\n\nYou may change files for this question.");
    }
    let live = prior.and_then(|s| s.terminal);
    let (handle, rev, agent) = match (live, prior) {
        // A follow-up into the live terminal keeps the rev and unit it started with.
        (Some(h), Some(s)) => {
            let last = s.turns.last();
            let rev = last.and_then(|t| t.rev).unwrap_or(start.rev);
            let agent = last.and_then(|t| t.agent).unwrap_or(start.agent);
            let deadline = Instant::now() + Duration::from_secs(a.wait.unwrap_or(WAIT_DEFAULT));
            let again = IdleEnd {
                cs,
                turn,
                next: ask_again(&e.name, a.item, cs),
            };
            idle_row(&exe, h, deadline, &again, &gone, out, err)?;
            (h.to_owned(), rev, agent)
        }
        _ => {
            if prior.is_none() {
                close_idle(&exe, me, &sessions);
            }
            if let Some(s) = prior {
                text = replay(s, &text);
            }
            let h = open_terminal(&exe, wt, &start, cs, a.item, &gone, err)?;
            (h, start.rev, start.agent)
        }
    };
    let started = ConsultLine::Started {
        id: cs,
        turn,
        at: now(),
        by: Actor::Human,
        expert: ExpertRef::Project(start.expert),
        rev: Some(rev),
        name: start.name.as_str().into(),
        agent,
        machine: parse_machine_name("unset").map_err(|_| project::internal(err))?,
        terminal: parse_handle(&handle).map_err(|_| project::internal(err))?,
        q: q.as_str().into(),
        files,
    };
    post_line(d, a.item, &started, err)?;
    let git = snapshot(&top, env);
    let sent_at = send(&exe, &handle, &text, err)?;
    let sent = ConsultLine::Sent {
        id: cs,
        turn,
        sent_at,
        git: git.clone(),
    };
    post_line(d, a.item, &sent, err)?;
    let t = Turn {
        item: a.item,
        cs,
        turn,
        name: &start.name,
        handle: Some(handle.into()),
        sent_at: Some(sent_at),
        git,
        sent_here: true,
        allow_changes: a.allow_changes,
    };
    follow(
        d,
        &exe,
        &t,
        &top,
        a.wait.unwrap_or(WAIT_DEFAULT),
        &gone,
        env,
        out,
        err,
    )
}

/// The expert's start from `POST /api/items/{id}/expert-start`.
#[derive(Deserialize)]
struct Start {
    expert: ProjectEventId,
    rev: ProjectEventId,
    name: String,
    agent: RoleAgent,
    persona: String,
}

fn open(t: &ConsultTurnView<'_>) -> bool {
    t.answer.is_none() && t.failed.is_none()
}

/// D2: the expert's terminal in the asker's worktree, without `--keep-open`, then the idle
/// wait, repeated while a prompt blocks it (D6a 5). Returns the handle.
fn open_terminal(
    exe: &Path,
    wt: &str,
    s: &Start,
    cs: ConsultId,
    item: ItemId,
    gone: &Gone,
    err: &mut dyn Write,
) -> Result<String, u8> {
    let cs_text = cs.to_string();
    let item_text = item.to_string();
    let model = s.agent.model.map(|m| m.as_str().to_owned());
    let effort = s.agent.effort.map(|e| crate::out::name(&e));
    let l = ExpertLaunch {
        consult: &cs_text,
        item: &item_text,
        name: &s.name,
        persona: &s.persona,
        agent: s.agent.agent.as_str(),
        model: model.as_deref(),
        effort: effort.as_deref(),
    };
    // Tests never read the live Orca's settings.
    let orca = (!cfg!(feature = "fake")).then(pernix_orca::Config::from_env);
    let permission = orca
        .as_ref()
        .and_then(|c| pernix_orca::agent_permission(c, "claude"));
    let cmd = role::expert_command(&l, permission, cfg!(windows)).map_err(|e| {
        let _ = writeln!(err, "{e}");
        Code::Unavailable.code()
    })?;
    let title = format!("Expert {}", s.name);
    let h = orca_write::terminal_create(exe, wt, &cmd, Some(&title), false, ORCA_CALL_KILL)
        .map_err(|e| orca_failed(err, "terminal create", &e))?;
    let h = h.as_str().to_owned();
    let mut told = None;
    loop {
        if gone.now() {
            return Err(Code::Running.code());
        }
        match orca_write::terminal_wait(exe, &h, IDLE_MS, IDLE_KILL) {
            Ok(None) => return Ok(h),
            Ok(Some(why)) => {
                if told.as_deref() != Some(&*why) {
                    // No `started` line yet, so no wait command can find this turn.
                    let _ = writeln!(
                        err,
                        "The expert waits for a person in its terminal: {why}. Answer it there, then run the same pernix expert ask again."
                    );
                    told = Some(why);
                }
            }
            Err(e) => {
                orca_worker_close(exe, &h);
                return Err(orca_failed(err, "terminal wait", &e));
            }
        }
    }
}

fn orca_worker_close(exe: &Path, h: &str) {
    let _ = crate::orca_worker::terminal_close(exe, h, ORCA_CALL_KILL);
}

fn orca_failed(err: &mut dyn Write, step: &str, e: &CallError) -> u8 {
    let why = match e {
        CallError::NotFound => "orca not found".to_owned(),
        CallError::Timeout => "no answer from orca".to_owned(),
        CallError::Failed(m) | CallError::BadReceipt(m) => {
            crate::start::clip(&crate::start::scrub(m)).into_owned()
        }
    };
    let _ = writeln!(err, "{step} failed: {why}");
    Code::Unavailable.code()
}

/// What `idle_row` prints at `--wait`: no `started` line names the new turn yet, so `next`
/// is the same ask.
struct IdleEnd {
    cs: ConsultId,
    turn: u32,
    next: String,
}

/// D6a 2: a question goes only to an idle agent: waits while its row is `working` or `waiting`,
/// until `deadline` (D6a 6), then `running` or `waiting` JSON.
fn idle_row(
    exe: &Path,
    h: &str,
    deadline: Instant,
    e: &IdleEnd,
    gone: &Gone,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    loop {
        let waiting = match ps_row(exe, h) {
            Some(r) if r.state != "done" => match live(&r.rule()) {
                Live::Waiting(kind, msg) => Some((
                    kind.unwrap_or("permission").to_owned(),
                    msg.unwrap_or_default().to_owned(),
                )),
                Live::Answering => None,
            },
            _ => return Ok(()),
        };
        if Instant::now() >= deadline {
            let o = match &waiting {
                None => to_json(&Running {
                    status: "running",
                    consultation: e.cs,
                    turn: e.turn,
                    next: &e.next,
                }),
                Some((why, detail)) => to_json(&Waiting {
                    status: "waiting",
                    why,
                    detail,
                    consultation: e.cs,
                    turn: e.turn,
                    next: &e.next,
                }),
            };
            line(out, &o);
            let _ = match &waiting {
                None => writeln!(
                    err,
                    "Still answering an earlier message. Run the same pernix expert ask again."
                ),
                Some((_, detail)) => writeln!(
                    err,
                    "The expert waits for a person in its terminal: {detail}. Answer it there, then run the same pernix expert ask again."
                ),
            };
            return Err(if waiting.is_some() {
                Code::Waiting.code()
            } else {
                Code::Running.code()
            });
        }
        if gone.sleep() {
            return Err(Code::Running.code());
        }
    }
}

/// The same ask: `pernix expert ask "<name>" --item <id> --session <cs> "<question>"`.
fn ask_again(name: &str, item: ItemId, cs: ConsultId) -> String {
    format!("pernix expert ask \"{name}\" --item {item} --session {cs} \"<question>\"")
}

/// D16 5: before a new consultation's terminal, the asker's other expert terminals with no open
/// turn close (one idle expert terminal per asker).
fn close_idle(exe: &Path, me: &str, sessions: &[ConsultSessionView<'_>]) {
    for s in sessions {
        let mine = matches!(s.asker, ActorView::Agent { handle, .. } if handle == me);
        if let Some(h) = s.terminal
            && mine
            && s.turns.last().is_none_or(|t| !open(t))
        {
            orca_worker_close(exe, h);
        }
    }
}

/// D16: a follow-up whose terminal is gone carries the earlier messages.
fn replay(s: &ConsultSessionView<'_>, text: &str) -> String {
    let mut r = String::from("Earlier messages of this consultation:\n");
    for t in &s.turns {
        let _ = writeln!(r, "\nQuestion {}: {}", t.turn, t.q);
        match &t.answer {
            Some(a) => {
                let _ = writeln!(r, "Answer {}: {a}", t.turn);
            }
            None => {
                let _ = writeln!(r, "Answer {}: none", t.turn);
            }
        }
    }
    let _ = write!(r, "\nNew question:\n{text}");
    r
}

/// `terminal send --enter`; `sent_at` = the receipt's `submit.enteredAt` (D6a 1).
fn send(exe: &Path, h: &str, text: &str, err: &mut dyn Write) -> Result<Millis, u8> {
    let a = [
        "terminal",
        "send",
        "--terminal",
        h,
        "--text",
        text,
        "--enter",
        "--json",
    ]
    .map(OsStr::new);
    let v = orca_write::orca_json(exe, &a, ORCA_CALL_KILL)
        .map_err(|e| orca_failed(err, "terminal send", &e))?;
    [
        "/result/send/prompt/submit/enteredAt",
        "/result/submit/enteredAt",
    ]
    .iter()
    .find_map(|p| v.pointer(p).and_then(Value::as_i64))
    .map(Millis)
    .ok_or_else(|| {
        orca_failed(
            err,
            "terminal send",
            &CallError::BadReceipt(v.to_string().into()),
        )
    })
}

fn post_line(
    d: &Daemon,
    item: ItemId,
    l: &ConsultLine,
    err: &mut dyn Write,
) -> Result<ConsultLine, u8> {
    // shortcut: consultation lines have no fallible serialize path.
    let body = serde_json::to_vec(l).unwrap_or_default();
    let key = format!("ex-{}-{}-{}", l.id(), l.turn(), kind(l));
    let path = format!("/api/items/{item}/consultations");
    let b = d.answer(Method::Post, &path, &body, Some(&key), err)?;
    serde_json::from_slice(&b).map_err(|_| project::internal(err))
}

fn kind(l: &ConsultLine) -> &'static str {
    match l {
        ConsultLine::Started { .. } => "started",
        ConsultLine::Sent { .. } => "sent",
        ConsultLine::Stop { .. } => "stop",
        ConsultLine::Ended { .. } => "ended",
    }
}

// ---- wait and stop ----

pub(crate) fn wait(
    d: &Daemon,
    w: &ExpertWait,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let gone = Gone::start();
    let item = recall(global, env, w.session, err)?;
    let exe = orca_write::orca_source(cfg!(feature = "fake"), env);
    let raw = fetch(d, item, err)?;
    let sessions = parse(&raw, err)?;
    let s = sessions.iter().find(|s| s.id == w.session);
    let Some(t) = s.and_then(|s| s.turns.iter().find(|t| t.turn == w.turn)) else {
        return Err(project::usage(
            err,
            &format!("No chat {}#{} on {item}.", w.session, w.turn),
        ));
    };
    let name = s.map_or(String::new(), |s| s.expert.to_string());
    let turn = Turn {
        item,
        cs: w.session,
        turn: w.turn,
        name: &name,
        handle: s.and_then(|s| s.terminal).map(Into::into),
        sent_at: t.sent_at,
        git: t.sent_git.as_deref().cloned(),
        sent_here: false,
        allow_changes: false,
    };
    let top = std::env::current_dir()
        .ok()
        .and_then(|c| toplevel(&c, env))
        .unwrap_or_default();
    let exe = exe.unwrap_or_default();
    follow(
        d,
        &exe,
        &turn,
        &top,
        w.wait.unwrap_or(WAIT_DEFAULT),
        &gone,
        env,
        out,
        err,
    )
}

/// D6a 7: the stop route, then `orca terminal close` when the terminal is still listed.
pub(crate) fn stop(
    d: &Daemon,
    s: &ExpertStop,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let item = recall(global, env, s.session, err)?;
    let raw = fetch(d, item, err)?;
    let before = parse(&raw, err)?;
    let handle = before
        .iter()
        .find(|x| x.id == s.session)
        .and_then(|x| x.terminal)
        .map(str::to_owned);
    let path = format!("/api/items/{item}/consultations/{}/stop", s.session);
    let b = d.answer(Method::Post, &path, b"{}", None, err)?;
    let end: ConsultLine = serde_json::from_slice(&b).map_err(|_| project::internal(err))?;
    if let (Some(h), Some(exe)) = (handle, orca_write::orca_source(cfg!(feature = "fake"), env))
        && listed(&exe, &h) != Some(false)
    {
        orca_worker_close(&exe, &h);
    }
    let name = before
        .iter()
        .find(|x| x.id == s.session)
        .map_or(String::new(), |x| x.expert.to_string());
    print_end(d, item, &name, &end, false, false, out, err)
}

// ---- the wait loop ----

/// Waits for the turn's end: the answer, a closed terminal, the end pernixd recorded, `--wait`
/// seconds or the caller gone (D6a 6). The turn goes on in the last two cases.
#[allow(clippy::too_many_arguments, reason = "one loop for ask and wait")]
fn follow(
    d: &Daemon,
    exe: &Path,
    t: &Turn<'_>,
    top: &Path,
    wait_s: u64,
    gone: &Gone,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let until = Instant::now() + Duration::from_secs(wait_s);
    let mut waiting: Option<(String, String)> = None;
    loop {
        // An end pernixd or a stop already recorded.
        let raw = fetch(d, t.item, err)?;
        let rec = parse(&raw, err)?
            .iter()
            .find(|s| s.id == t.cs)
            .and_then(|s| s.turns.iter().find(|x| x.turn == t.turn))
            .filter(|r| !open(r))
            .map(|r| ended_of(t, r));
        if let Some(end) = rec {
            return print_end(
                d,
                t.item,
                t.name,
                &end,
                t.sent_here,
                t.allow_changes,
                out,
                err,
            );
        }
        if let (Some(h), Some(sent_at)) = (t.handle.as_deref(), t.sent_at) {
            if let Some(row) = ps_row(exe, h) {
                let r = row.rule();
                if let Some(e) = turn_end(&r, h, sent_at) {
                    let outcome = TurnOutcome::Answered {
                        a: e.a.into(),
                        cut: e.cut,
                    };
                    return end_turn(d, t, outcome, top, env, out, err);
                }
                waiting = match live(&r) {
                    Live::Waiting(kind, msg) => Some((
                        kind.unwrap_or("permission").to_owned(),
                        msg.unwrap_or_default().to_owned(),
                    )),
                    Live::Answering => None,
                };
            }
            if listed(exe, h) == Some(false) {
                let outcome = TurnOutcome::Failed {
                    reason: FailReason::Closed,
                };
                return end_turn(d, t, outcome, top, env, out, err);
            }
        }
        if Instant::now() >= until {
            return not_yet(t, waiting.as_ref(), out, err);
        }
        if gone.sleep() {
            return Err(Code::Running.code());
        }
    }
}

/// `running` or `waiting` JSON and its stderr line (Appendix B).
fn not_yet(
    t: &Turn<'_>,
    waiting: Option<&(String, String)>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let next = format!("pernix expert wait {} --turn {}", t.cs, t.turn);
    match waiting {
        None => {
            let v = Running {
                status: "running",
                consultation: t.cs,
                turn: t.turn,
                next: &next,
            };
            line(out, &to_json(&v));
            let _ = writeln!(err, "Still answering. Run: {next}");
            Err(Code::Running.code())
        }
        Some((why, detail)) => {
            let v = Waiting {
                status: "waiting",
                why,
                detail,
                consultation: t.cs,
                turn: t.turn,
                next: &next,
            };
            line(out, &to_json(&v));
            let _ = writeln!(
                err,
                "The expert waits for a person in its terminal: {detail}. Run: {next}"
            );
            Err(Code::Waiting.code())
        }
    }
}

#[derive(Serialize)]
struct Running<'a> {
    status: &'a str,
    consultation: ConsultId,
    turn: u32,
    next: &'a str,
}

#[derive(Serialize)]
struct Waiting<'a> {
    status: &'a str,
    why: &'a str,
    detail: &'a str,
    consultation: ConsultId,
    turn: u32,
    next: &'a str,
}

#[derive(Serialize)]
struct Advice<'a> {
    kind: &'a str,
    source: String,
    consultation: ConsultId,
    turn: u32,
    answer: &'a str,
    cut: bool,
    changed_while_working: &'a [Box<str>],
}

/// Posts this reader's `ended`, then prints the line pernixd recorded (the first one wins).
fn end_turn(
    d: &Daemon,
    t: &Turn<'_>,
    outcome: TurnOutcome,
    top: &Path,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let changed = t
        .git
        .as_ref()
        .map(|g| changed(g, &snapshot(top, env).unwrap_or_default()));
    let at = now();
    let end = ConsultLine::Ended {
        id: t.cs,
        turn: t.turn,
        at,
        outcome,
        ms: t
            .sent_at
            .map_or(0, |s| u64::try_from(at.0 - s.0).unwrap_or(0)),
        changed_while_working: changed,
        whole_wait: t.sent_here,
    };
    let rec = post_line(d, t.item, &end, err)?;
    print_end(
        d,
        t.item,
        t.name,
        &rec,
        t.sent_here,
        t.allow_changes,
        out,
        err,
    )
}

/// The recorded end of `r` as an `ended` line (for printing only).
fn ended_of(t: &Turn<'_>, r: &ConsultTurnView<'_>) -> ConsultLine {
    let outcome = match (&r.answer, r.failed) {
        (Some(a), _) => TurnOutcome::Answered {
            a: a.as_ref().into(),
            cut: r.cut,
        },
        (None, f) => TurnOutcome::Failed {
            reason: f.unwrap_or(FailReason::Closed),
        },
    };
    ConsultLine::Ended {
        id: t.cs,
        turn: t.turn,
        at: r.ended_at.unwrap_or(Millis(0)),
        outcome,
        ms: 0,
        changed_while_working: r
            .changed_while_working
            .as_ref()
            .map(|v| v.iter().map(|p| p.as_ref().into()).collect()),
        whole_wait: false,
    }
}

/// Prints a recorded end: the advice JSON (exit 0 or 52), or the failure line (exit 53).
#[allow(
    clippy::too_many_arguments,
    reason = "the recorded line and who waited"
)]
fn print_end(
    d: &Daemon,
    item: ItemId,
    name: &str,
    end: &ConsultLine,
    sent_here: bool,
    allow_changes: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let ConsultLine::Ended {
        id,
        turn,
        outcome,
        changed_while_working,
        whole_wait,
        ..
    } = end
    else {
        return Err(project::internal(err));
    };
    match outcome {
        TurnOutcome::Answered { a, cut } => {
            let changed = changed_while_working.as_deref().unwrap_or_default();
            let v = Advice {
                kind: "advice",
                source: format!("expert {name}"),
                consultation: *id,
                turn: *turn,
                answer: a,
                cut: *cut,
                changed_while_working: changed,
            };
            line(out, &to_json(&v));
            if *cut {
                let _ = writeln!(
                    err,
                    "The answer was cut at 8000 characters. Ask a follow-up for the rest."
                );
            }
            if changed.is_empty() {
                return Ok(());
            }
            let paths = changed.join(", ");
            if sent_here && *whole_wait && !allow_changes {
                let _ = writeln!(
                    err,
                    "Files changed while the expert worked, and you did not allow changes: {paths}. Keep or undo them yourself."
                );
                return Err(Code::ChangedFiles.code());
            }
            if !sent_here {
                let _ = writeln!(
                    err,
                    "Files changed while the expert worked: {paths}. You or your workers may have changed them."
                );
            }
            Ok(())
        }
        TurnOutcome::Failed {
            reason: FailReason::Closed,
        } => {
            let _ = writeln!(
                err,
                "The expert's terminal closed before it answered. Ask again."
            );
            Err(Code::Unavailable.code())
        }
        TurnOutcome::Failed {
            reason: FailReason::Stopped,
        } => {
            let raw = fetch(d, item, &mut io::sink()).unwrap_or_default();
            let who = parse(&raw, &mut io::sink())
                .ok()
                .and_then(|ss| {
                    let s = ss.into_iter().find(|s| s.id == *id)?;
                    let t = s.turns.into_iter().find(|t| t.turn == *turn)?;
                    t.stopped_by.map(|a| crate::out::actor(&a))
                })
                .unwrap_or_else(|| "someone".into());
            let _ = writeln!(
                err,
                "Stopped by {who}. Ask again if you still need an answer."
            );
            Err(Code::Unavailable.code())
        }
    }
}

// ---- Orca reads ----

/// The fields of a `worktree ps` agent row the turn rule reads.
struct Row {
    state: String,
    address: String,
    started: i64,
    last: String,
    kind: Option<String>,
    message: Option<String>,
}

impl Row {
    fn rule(&self) -> AgentRow<'_> {
        AgentRow {
            address: &self.address,
            state: match self.state.as_str() {
                "working" => RowState::Working,
                "done" => RowState::Done,
                "waiting" => RowState::Waiting,
                "blocked" => RowState::Blocked,
                _ => RowState::Other,
            },
            state_started_at: Millis(self.started),
            last_assistant_message: &self.last,
            program_kind: self.kind.as_deref(),
            program_message: self.message.as_deref(),
        }
    }
}

/// The `orca worktree ps --json` agent row of terminal `h`; None when absent or unread.
fn ps_row(exe: &Path, h: &str) -> Option<Row> {
    let v = orca_write::orca_json(
        exe,
        &["worktree", "ps", "--json"].map(OsStr::new),
        ORCA_CALL_KILL,
    )
    .ok()?;
    let rows = v.pointer("/result/worktrees")?.as_array()?;
    let a = rows
        .iter()
        .filter_map(|w| w["agents"].as_array())
        .flatten()
        .find(|a| a["address"] == h)?;
    let s = |k: &str| a[k].as_str().map(str::to_owned);
    Some(Row {
        state: s("state")?,
        address: h.to_owned(),
        started: a["stateStartedAt"].as_i64().unwrap_or(0),
        last: s("lastAssistantMessage").unwrap_or_default(),
        kind: a
            .pointer("/programStatus/kind")
            .and_then(Value::as_str)
            .map(Into::into),
        message: a
            .pointer("/programStatus/message")
            .and_then(Value::as_str)
            .map(Into::into),
    })
}

/// D6a 4: whether `h` is in a good `orca terminal list --json` read (exit 0, `ok: true`);
/// None when the read says nothing.
fn listed(exe: &Path, h: &str) -> Option<bool> {
    let v = orca_write::orca_json(
        exe,
        &["terminal", "list", "--json"].map(OsStr::new),
        ORCA_CALL_KILL,
    )
    .ok()
    .filter(|v| v["ok"] == true)?;
    let rows = v.pointer("/result/terminals")?.as_array()?;
    Some(rows.iter().any(|t| t["handle"] == h))
}

// ---- local checks ----

/// D18 3: the worktree root of `cwd` when it shares its git dir with `repo`.
fn same_repo(cwd: &Path, repo: &Path, env: &Env) -> Option<PathBuf> {
    let common = |dir: &Path| {
        let o = git(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            env,
        )?;
        std::fs::canonicalize(o.trim()).ok()
    };
    (common(cwd)? == common(repo)?)
        .then(|| toplevel(cwd, env))
        .flatten()
}

fn toplevel(dir: &Path, env: &Env) -> Option<PathBuf> {
    git(dir, &["rev-parse", "--show-toplevel"], env).map(|s| PathBuf::from(s.trim()))
}

fn git(dir: &Path, args: &[&str], env: &Env) -> Option<String> {
    let mut a = vec![OsStr::new("-C"), dir.as_os_str()];
    a.extend(args.iter().map(OsStr::new));
    let o = spawn::run(Prog::Git, &a, &[], Prog::Git.timeout(), env).ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// D3: `git status --porcelain=v2` of the worktree and a sha256 of every dirty or untracked file.
fn snapshot(top: &Path, env: &Env) -> Option<GitSnapshot> {
    let s = git(
        top,
        &["status", "--porcelain=v2", "-z", "--untracked-files=all"],
        env,
    )?;
    let mut files = Vec::new();
    let mut parts = s.split('\0');
    while let Some(e) = parts.next() {
        let path = match e.as_bytes().first() {
            Some(b'1' | b'u') => e
                .splitn(if e.starts_with('1') { 9 } else { 11 }, ' ')
                .last(),
            Some(b'2') => {
                let p = e.splitn(10, ' ').last();
                parts.next(); // the rename's origin path
                p
            }
            Some(b'?') => e.get(2..),
            _ => None,
        };
        if let Some(p) = path.filter(|p| !p.is_empty()) {
            let sha = std::fs::read(top.join(p))
                .ok()
                .map(|b| ContentHash(Sha256::digest(&b).into()));
            files.push(GitFile {
                path: p.into(),
                sha256: sha,
            });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Some(GitSnapshot { files })
}

/// Paths whose state differs between the two snapshots.
fn changed(before: &GitSnapshot, after: &GitSnapshot) -> Vec<Box<str>> {
    let find = |s: &GitSnapshot, p: &str| s.files.iter().find(|f| &*f.path == p).map(|f| f.sha256);
    let mut out: Vec<Box<str>> = before
        .files
        .iter()
        .chain(&after.files)
        .map(|f| &*f.path)
        .filter(|p| find(before, p) != find(after, p))
        .map(Into::into)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// D18 7: `claude auth status --json` says `loggedIn: true`.
fn signed_in(cwd: &Path, env: &Env) -> bool {
    let args = ["auth", "status", "--json"].map(OsStr::new);
    spawn::run_in(Prog::Claude, &args, cwd, env)
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
        .is_some_and(|v| v["loggedIn"] == true)
}

/// D8: each `--file` with its size and sha256; secret-looking names refused.
fn files(paths: &[PathBuf], err: &mut dyn Write) -> Result<Vec<ConsultFile>, u8> {
    let mut out = Vec::new();
    for p in paths {
        if secret_path(p) {
            return Err(project::usage(
                err,
                &format!("Refused --file {}: it may hold secrets.", p.display()),
            ));
        }
        let b = std::fs::read(p).map_err(|e| {
            let _ = writeln!(err, "{}: {e}", p.display());
            Local::Local.code()
        })?;
        out.push(ConsultFile {
            name: p.to_string_lossy().into(),
            bytes: b.len() as u64,
            sha256: ContentHash(Sha256::digest(&b).into()),
        });
    }
    Ok(out)
}

/// D8 slip guard: `.env*`, key files, `.npmrc`, `.netrc`, `credentials*`, and paths under
/// `.ssh/`, `.aws/`, `.gnupg/`.
fn secret_path(p: &Path) -> bool {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let dir = p
        .components()
        .any(|c| matches!(c.as_os_str().to_str(), Some(".ssh" | ".aws" | ".gnupg")));
    dir || name.starts_with(".env")
        || name.ends_with(".pem")
        || name.ends_with(".key")
        || name.starts_with("id_")
        || name == ".npmrc"
        || name == ".netrc"
        || name.starts_with("credentials")
}

/// D8: the token shape a question holds, if any.
fn token_shape(q: &str) -> Option<&'static str> {
    const PREFIXES: [&str; 3] = ["ghp_", "github_pat_", "sk-ant-"];
    if let Some(p) = PREFIXES.iter().find(|p| q.contains(*p)) {
        return Some(p);
    }
    let akia = q.match_indices("AKIA").any(|(i, _)| {
        q[i + 4..]
            .bytes()
            .take(16)
            .filter(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            .count()
            == 16
    });
    if akia {
        return Some("AKIA");
    }
    (q.contains("-----BEGIN") && q.contains("PRIVATE KEY-----")).then_some("-----BEGIN")
}

/// The question text; `-` reads stdin.
fn question(q: &str, err: &mut dyn Write) -> Result<String, u8> {
    if q != "-" {
        return Ok(q.to_owned());
    }
    let mut s = String::new();
    io::stdin().read_to_string(&mut s).map_err(|e| {
        let _ = writeln!(err, "stdin: {e}");
        Local::Local.code()
    })?;
    Ok(s)
}

// ---- the caller (D6a 6) ----

/// Whether `ask` or `wait` lost its caller: SIGHUP (or another stop signal), a closed stdout,
/// or its parent process gone.
struct Gone {
    #[cfg(unix)]
    parent: u32,
}

impl Gone {
    fn start() -> Gone {
        let _ = sig::install();
        Gone {
            #[cfg(unix)]
            parent: std::os::unix::process::parent_id(),
        }
    }

    fn now(&self) -> bool {
        #[cfg(unix)]
        if std::os::unix::process::parent_id() != self.parent || stdout_closed() {
            return true;
        }
        sig::caught().is_some()
    }

    /// Sleeps one poll in short steps; true as soon as the caller is gone.
    fn sleep(&self) -> bool {
        let until = Instant::now() + POLL;
        while Instant::now() < until {
            if self.now() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.now()
    }
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "poll(2) on stdout: no std API tells a closed pipe reader"
)]
fn stdout_closed() -> bool {
    let mut p = libc::pollfd {
        fd: 1,
        events: 0,
        revents: 0,
    };
    // SAFETY: one valid pollfd, zero timeout.
    let n = unsafe { libc::poll(&raw mut p, 1, 0) };
    n == 1 && p.revents & (libc::POLLERR | libc::POLLHUP) != 0
}

// ---- small helpers ----

fn get(d: &Daemon, path: &str, err: &mut dyn Write) -> Result<Value, u8> {
    let b = d.answer(Method::Get, path, &[], None, err)?;
    serde_json::from_slice(&b).map_err(|_| project::internal(err))
}

/// `GET /api/items/{id}/consultations` as bytes; parse with [`parse`].
fn fetch(d: &Daemon, item: ItemId, err: &mut dyn Write) -> Result<Vec<u8>, u8> {
    d.answer(
        Method::Get,
        &format!("/api/items/{item}/consultations"),
        &[],
        None,
        err,
    )
}

fn parse<'a>(raw: &'a [u8], err: &mut dyn Write) -> Result<Vec<ConsultSessionView<'a>>, u8> {
    serde_json::from_slice(raw).map_err(|_| project::internal(err))
}

fn new_cs(err: &mut dyn Write) -> Result<ConsultId, u8> {
    let mut b = [0u8; 5];
    getrandom::fill(&mut b).map_err(|_| {
        let _ = writeln!(err, "no entropy for a chat id");
        Local::Local.code()
    })?;
    Ok(ConsultId::from_raw(b))
}

/// `<data>/expert-chats`: which item a chat is on, for `wait` and `stop` (their forms name the
/// chat only). Written by `ask`; one `cs_… it_…` line per chat.
fn chats_file(global: &Global, env: &Env) -> Option<PathBuf> {
    conn::data_dir(global.data_dir.as_deref(), env).map(|d| d.join("expert-chats"))
}

fn remember(global: &Global, env: &Env, cs: ConsultId, item: ItemId) {
    let Some(f) = chats_file(global, env) else {
        return;
    };
    if recall_in(&f, cs).is_some() {
        return;
    }
    let line = format!("{cs} {item}\n");
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(f)
        .and_then(|mut w| w.write_all(line.as_bytes()));
}

fn recall_in(f: &Path, cs: ConsultId) -> Option<ItemId> {
    let text = std::fs::read_to_string(f).ok()?;
    let want = cs.to_string();
    text.lines()
        .filter_map(|l| l.split_once(' '))
        .find(|(c, _)| *c == want)
        .and_then(|(_, i)| ItemId::parse(i.trim()).ok())
}

fn recall(global: &Global, env: &Env, cs: ConsultId, err: &mut dyn Write) -> Result<ItemId, u8> {
    chats_file(global, env)
        .and_then(|f| recall_in(&f, cs))
        .ok_or_else(|| project::usage(err, &format!("No chat {cs} on this computer.")))
}

fn now() -> Millis {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Millis(ms)
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
}

fn to_json<T: Serialize>(v: &T) -> String {
    // shortcut: these output structs have no fallible serialize path.
    serde_json::to_string(v).unwrap_or_default()
}

fn line(out: &mut dyn Write, s: &str) {
    let _ = writeln!(out, "{s}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slip_guard_names() {
        for p in [
            ".env",
            ".env.local",
            "a/id_rsa",
            "k.pem",
            "x.key",
            ".npmrc",
            ".netrc",
            "credentials.json",
            "h/.ssh/config",
            ".aws/config",
            ".gnupg/x",
        ] {
            assert!(secret_path(Path::new(p)), "{p}");
        }
        for p in ["design.md", "src/env.rs", "identity.rs"] {
            assert!(!secret_path(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn token_shapes() {
        let ghp = ["gh", "p_", "abc"].concat();
        assert_eq!(token_shape(&format!("use {ghp}")), Some("ghp_"));
        let akia = ["AK", "IA", "ABCDEFGHIJKLMNOP"].concat();
        assert_eq!(token_shape(&akia), Some("AKIA"));
        assert_eq!(token_shape("AKIA is a prefix"), None);
        assert_eq!(token_shape("plain question"), None);
    }

    #[test]
    fn replay_text() {
        let raw = json!({
            "id": "cs_3f9a12bc04", "expert": "DBA", "machine": "m", "asker": "human",
            "turns": [{"turn": 1, "at": 1, "q": "Which index?", "endedAt": 2,
                "answer": "A partial one.", "cut": false, "failed": null}],
            "live": null
        })
        .to_string();
        let s: ConsultSessionView<'_> = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            replay(&s, "And the order?"),
            "Earlier messages of this consultation:\n\nQuestion 1: Which index?\nAnswer 1: A partial one.\n\nNew question:\nAnd the order?"
        );
    }
}
