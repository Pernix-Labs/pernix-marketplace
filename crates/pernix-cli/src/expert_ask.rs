//! `pernix expert ask`, `wait` and `stop` (experts D2, D3, D6a, D8, D16, D18): the CLI starts the
//! expert's Orca terminal and types each question; pernixd records every line and saves an end
//! no CLI saw. The expert's instructions come from `POST /api/items/{id}/expert-start` and go
//! only into the `orca terminal create` argv: never printed or logged, and written only to
//! Antigravity's private file (folder 0700, file 0600, expert-agents D3), deleted before the
//! first question.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pernix_model::expert_run::{CHATS_FILE, Opened, RUN_DIR, run_name};
use pernix_model::text::{ContentHash, parse_handle};
use pernix_model::wire::{
    ActorView, ConsultSessionView, ConsultTurnView, ExpertStartView, ExpertView,
};
use pernix_model::{
    ConsultFile, ConsultId, ConsultLine, ConsultPost, FailReason, GitFile, GitSnapshot, ItemId,
    Millis, QUESTION_MAX, TurnOutcome,
};
use pernix_rules::consult::{Live, live, turn_end};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::cli::{ExpertAsk, ExpertStop, ExpertWait, Global};
use crate::exit::{self, Expert as Code, Local};
use crate::http::Method;
use crate::orca_write::{
    self, CallError, IDLE_KILL_MARGIN, IDLE_MIN_MS, IDLE_MS, Lost, ORCA_CALL_KILL, lost, old_done,
    ps_row,
};
use crate::project::{self, Daemon};
use crate::role::{self, ExpertLaunch};
use crate::spawn::{self, Prog};
use crate::{Env, conn, sig};

/// `--wait` default: under Claude Code's 120 s shell timeout (design "Caller timeouts").
const WAIT_DEFAULT: u64 = 100;
/// One Orca read a second while `ask` or `wait` waits (D6a 3).
const POLL: Duration = Duration::from_secs(1);
/// Bytes a `sent` line's git snapshot may take: above it `git` is null, so the line always fits
/// the route's body cap (a path plus its hash and the JSON around them per file).
const SNAPSHOT_MAX: usize = 1 << 20;

/// What an asker or waiter knows about one open turn.
struct Turn<'a> {
    item: ItemId,
    cs: ConsultId,
    turn: u32,
    name: &'a str,
    /// The agent's key (`claude`); empty when the caller does not know it (`wait`).
    agent: &'a str,
    handle: Option<Box<str>>,
    sent_at: Option<Millis>,
    git: Option<GitSnapshot>,
    /// This process sent the question (D3 `whole_wait`).
    sent_here: bool,
    allow_changes: bool,
    /// The expert's folder when it is not the caller's own worktree (it_03a183860d).
    folder: Option<String>,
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
    let caller = Caller::start();
    // D18 1: Orca.
    let orca = orca_write::orca_source(cfg!(feature = "fake"), env);
    let (Some(me), Some(exe)) = (
        env.orca_terminal_handle.as_deref().and_then(OsStr::to_str),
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
    if env.pernix_expert_run.is_some() {
        let _ = writeln!(err, "An expert can't ask another expert.");
        return Err(Local::ExpertRun.code());
    }
    // D18 3 (it_03a183860d): the item, not the terminal, decides where the expert works.
    let item = get(d, &format!("/api/items/{}", a.item), err)?;
    let item = item.get("item").unwrap_or(&item);
    let (Some(repo), Some(status), Some(pkey)) = (
        item["repo"].as_str(),
        item["status"].as_str(),
        item["project"].as_str(),
    ) else {
        return Err(project::internal(err));
    };
    let sys = get(d, "/api/system", err)?;
    let repo_path = sys["repos"]
        .as_array()
        .and_then(|rs| rs.iter().find(|r| r["repo"] == repo))
        .and_then(|r| r["path"].as_str());
    let cwd = std::env::current_dir().map_err(|_| Local::Local.code())?;
    let main = repo_path.map(Path::new);
    let here = main.and_then(|p| same_repo(&cwd, p, env));
    let assigned = item["assignments"]
        .as_array()
        .and_then(|v| v.iter().rev().find(|x| x["end"].is_null()))
        .and_then(|x| x["worktree"].as_str())
        .map(Path::new);
    // D18 5: the expert, live and not ambiguous: project, else global here (global-experts R3).
    let lv = crate::expert::lookup_value(d, &format!("item={}", a.item), err)?;
    let experts = crate::expert::rows_of(&lv, err)?;
    let e: &ExpertView<'_> = crate::expert::named_ask(&experts, &a.name, pkey, err)?;
    // D18 6: agent installed, model in its catalog; no model and no fallback: none checked
    // (expert-agents D5).
    let av = get(d, "/api/agents", err)?;
    let entry = role::expert_agent(e.agent);
    let model = e
        .model
        .or_else(|| entry.and_then(|x| x.model_fallback))
        .map(str::to_owned);
    crate::expert::check_agent(&av, e.agent, model, err).map_err(|_| Code::Unavailable.code())?;
    // D18 7: signed in, by the agent's own check, else pernixd's; unknown goes on
    // (expert-agents D6).
    let signed_out = match entry.map(|x| &x.sign_in) {
        Some(role::SignIn::Shell(check)) => !check(&cwd, env),
        Some(role::SignIn::Daemon) => signed_out(d, e.agent),
        Some(role::SignIn::None) | None => false,
    };
    if signed_out {
        let _ = writeln!(
            err,
            "{} is signed out on this computer. The human must sign in again.",
            e.agent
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
    // D18 11: the session; all of the item's for a new one (D16 5 closes the asker's idle ones).
    let raw = crate::expert::consultations_body(d, a.item, a.session, err)?;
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
    // A follow-up stays in the folder its chat started in; gone, it is a chat whose terminal
    // is gone.
    let chat = prior.and_then(|s| {
        s.turns
            .iter()
            .rev()
            .find_map(|t| t.sent_git.as_deref())
            .map(|g| PathBuf::from(&*g.root))
    });
    let chat_gone = chat.as_deref().is_some_and(|c| !c.is_dir());
    let place = choose(
        chat.as_deref(),
        here.as_deref(),
        assigned,
        main,
        Path::is_dir,
    )
    .ok_or_else(|| {
        project::usage(
            err,
            &format!(
                "{repo}, the repo of {}, has no checkout on this computer that Pernix knows.",
                a.item
            ),
        )
    })?;
    if let Some(why) = place.refusal(repo, a.allow_changes, main, None) {
        return Err(project::usage(err, &why));
    }
    // The expert's start; refused in a paused project as every agent start.
    let body = json!({ "name": e.name, "session": a.session, "folder": place.dir }).to_string();
    let path = format!("/api/items/{}/expert-start", a.item);
    let start: ExpertStartView =
        serde_json::from_slice(&d.answer(Method::Post, &path, body.as_bytes(), None, err)?)
            .map_err(|_| project::internal(err))?;
    if let Some(why) = place.refusal(repo, a.allow_changes, main, Some(start.worktree.as_deref())) {
        let _ = writeln!(err, "{why}");
        return Err(Code::Unavailable.code());
    }
    let wt = start.worktree.as_deref().unwrap_or_default();
    let top = place.dir.as_path();
    // D3 output: the folder, when it is not the asker's own.
    let elsewhere = (here.as_deref() != Some(top)).then(|| top.to_string_lossy().into_owned());
    if let Some(text) = place.text(repo) {
        let _ = writeln!(err, "{text}");
    }

    let (cs, turn) = match prior {
        Some(s) => (s.id, s.turns.last().map_or(1, |t| t.turn + 1)),
        None => (new_cs(err)?, 1),
    };
    let chats = chats_file(global, env);
    if let Some(f) = &chats {
        // Review DATA-1, R2-2: a terminal an earlier ask of this asker opened but no line
        // records; a follow-up reads only its own chat.
        close_unrecorded(&exe, f, a.item, me, &sessions, a.session);
    }
    remember(chats.as_deref(), &format!("{cs} {}", a.item), err);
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
    let deadline = Instant::now() + Duration::from_secs(a.wait.unwrap_or(WAIT_DEFAULT));
    // `--wait` ends with the same ask: no `started` line names the new turn yet.
    let again = Report {
        cs,
        turn,
        next: ask_again(e.name, a.item, a.session),
        same_ask: true,
        folder: elsewhere.clone(),
    };
    let mut live = prior.and_then(|s| s.terminal);
    if chat_gone && let Some(h) = live.take() {
        close_expert_terminal(&exe, h);
    }
    // A terminal in another worktree (opened by v0.0.28 to v0.0.30) is gone too.
    if let Some(h) = live
        && !idle_row(&exe, h, wt, deadline, &again, &caller, out, err)?
    {
        close_expert_terminal(&exe, h);
        live = None;
    }
    // pernixd keeps the definition a live terminal started with (D16), so the ask sends only
    // the expert id.
    let (handle, opened) = match live {
        Some(h) => (h.to_owned(), false),
        None => {
            // OpenCode with a model: its own list first, nothing created on a refusal (D9).
            if let Some(m) = start
                .agent
                .model
                .filter(|_| start.agent.agent.as_str() == "opencode")
            {
                crate::opencode_check::listed(m.as_str(), top, env).map_err(|e| {
                    let _ = writeln!(err, "{e}");
                    Code::Unavailable.code()
                })?;
            }
            if prior.is_none() {
                let text = chats
                    .as_deref()
                    .and_then(|f| std::fs::read_to_string(f).ok());
                close_idle(&exe, me, &sessions, text.as_deref().unwrap_or_default());
            }
            if let Some(s) = prior {
                text = replay(s, &text);
            }
            let l = Opening {
                chats: chats.as_deref(),
                cs,
                turn,
                item: a.item,
                asker: me,
                report: &again,
                deadline,
            };
            (
                open_terminal(&exe, wt, &start, &l, &caller, out, err)?,
                true,
            )
        }
    };
    let started = ConsultPost::Started {
        id: cs,
        turn,
        at: now(),
        expert: start.expert,
        rev: Some(start.rev),
        terminal: parse_handle(&handle).map_err(|_| project::internal(err))?,
        q: q.as_str().into(),
        files,
    };
    if let Err(c) = post_line(d, a.item, &started, err) {
        // Review DATA-2 (a): no line records the terminal this ask opened.
        if opened {
            close_expert_terminal(&exe, &handle);
        }
        return Err(c);
    }
    let git = snapshot(top, env);
    let sent = send(&exe, &handle, &text, err).and_then(|sent_at| {
        let p = ConsultPost::Sent {
            id: cs,
            turn,
            sent_at,
            git: git.clone(),
        };
        post_line(d, a.item, &p, err).map(|_| sent_at)
    });
    let sent_at = match sent {
        Ok(at) => at,
        Err(c) => {
            // Review DATA-2 (b): the turn has no `sent` line, so no watch could end it.
            fail_turn(d, &exe, a.item, cs, turn, &handle, opened);
            return Err(c);
        }
    };
    let t = Turn {
        item: a.item,
        cs,
        turn,
        name: &start.name,
        agent: start.agent.agent.as_str(),
        handle: Some(handle.into()),
        sent_at: Some(sent_at),
        git,
        sent_here: true,
        allow_changes: a.allow_changes,
        folder: elsewhere,
    };
    follow(d, &exe, &t, top, deadline, &caller, env, out, err)
}

/// Ends a turn whose send failed. A terminal this ask opened is closed, so pernixd records
/// the turn `closed`; a follow-up into a live terminal records `not-sent` here, which keeps the
/// terminal for the next question (review R2-4).
fn fail_turn(
    d: &Daemon,
    exe: &Path,
    item: ItemId,
    cs: ConsultId,
    turn: u32,
    handle: &str,
    opened: bool,
) {
    if opened {
        close_expert_terminal(exe, handle);
        return;
    }
    let end = ConsultPost::Ended {
        id: cs,
        turn,
        at: now(),
        outcome: TurnOutcome::Failed {
            reason: FailReason::NotSent,
        },
        ms: 0,
        changed_while_working: None,
        whole_wait: false,
    };
    let _ = post_line(d, item, &end, &mut io::sink());
}

fn open(t: &ConsultTurnView<'_>) -> bool {
    t.answer.is_none() && t.failed.is_none()
}

/// What `open_terminal` needs beside the start: where it notes the new terminal and how it
/// reports `--wait`.
struct Opening<'a> {
    chats: Option<&'a Path>,
    cs: ConsultId,
    turn: u32,
    item: ItemId,
    asker: &'a str,
    report: &'a Report,
    deadline: Instant,
}

/// D2: the expert's terminal in the asker's worktree, without `--keep-open`, then the idle
/// wait, repeated while a prompt blocks it (D6a 5) until `--wait`: then the `waiting` report,
/// exit 51. The new handle is noted in the local chats map first, so on every way out the
/// asker's next ask can close it while no line records it (review DATA-1). Returns the handle.
fn open_terminal(
    exe: &Path,
    wt: &str,
    s: &ExpertStartView,
    o: &Opening<'_>,
    caller: &Caller,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<String, u8> {
    let cs_text = o.cs.to_string();
    let item_text = o.item.to_string();
    let model = s.agent.model.map(|m| m.as_str().to_owned());
    let effort = s.agent.effort.map(|e| crate::out::name(&e));
    let pid = crate::spawn::own_pid();
    let dir = o.chats.map(|c| run_dir(c, &cs_text, pid));
    let l = ExpertLaunch {
        consult: &cs_text,
        item: &item_text,
        name: &s.name,
        instructions: &s.instructions,
        agent: s.agent.agent.as_str(),
        model: model.as_deref(),
        effort: effort.as_deref(),
        dir: dir.as_deref().and_then(Path::to_str).unwrap_or_default(),
    };
    // Tests never read the live Orca's settings. expert-agents D7: the expert's own agent's
    // choice.
    let orca = (!cfg!(feature = "fake")).then(pernix_orca::Config::from_env);
    let permission = orca
        .as_ref()
        .and_then(|c| pernix_orca::agent_permission(c, l.agent));
    let start = role::expert_command(&l, permission, cfg!(windows)).map_err(|e| {
        let _ = writeln!(err, "{e}");
        Code::Unavailable.code()
    })?;
    // expert-agents D3: the agent's file before its terminal; gone once the agent is idle or the
    // terminal is.
    let dir = match (&start.file, &dir) {
        (None, _) => None,
        (Some(text), Some(dir)) if !l.dir.is_empty() => {
            let dir = dir.clone();
            write_run_file(&dir, text).map_err(|e| {
                let _ = writeln!(
                    err,
                    "could not write the expert's file in {}: {e}",
                    dir.display()
                );
                let _ = std::fs::remove_dir_all(&dir);
                Local::Local.code()
            })?;
            Some(dir)
        }
        (Some(_), _) => {
            let _ = writeln!(err, "could not write the expert's file: no data folder");
            return Err(Local::Local.code());
        }
    };
    let drop_file = || {
        if let Some(dir) = &dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    };
    let title = format!("Expert {}", s.name);
    let h =
        orca_write::terminal_create(exe, wt, &start.command, Some(&title), false, ORCA_CALL_KILL)
            .map_err(|e| {
            drop_file();
            orca_failed(err, "terminal create", &e)
        })?;
    let h = h.as_str().to_owned();
    // Review R2-3: the pid tells a later ask that this one still runs.
    let opened = Opened {
        cs: &cs_text,
        item: &item_text,
        terminal: &h,
        asker: o.asker,
        turn: o.turn,
        pid,
    };
    remember(o.chats, &opened.line(), err);
    let mut told = None;
    loop {
        if caller.is_gone() {
            return Err(Code::Running.code());
        }
        // Review R2-6: each wait ends by `--wait`, so the report comes in time.
        let left = o
            .deadline
            .saturating_duration_since(Instant::now())
            .as_millis();
        let ms = left.clamp(IDLE_MIN_MS, IDLE_MS);
        let kill = Duration::from_millis(u64::try_from(ms).unwrap_or(u64::MAX)) + IDLE_KILL_MARGIN;
        match orca_write::terminal_wait(exe, &h, ms, kill) {
            Ok(None) => {
                drop_file();
                // expert-agents D9a: the pause before the first question.
                if orca_write::pause(l.agent, || caller.sleep()) {
                    return Err(Code::Running.code());
                }
                return Ok(h);
            }
            Ok(Some(why)) => {
                if Instant::now() >= o.deadline {
                    return Err(report(out, err, o.report, Some(("permission", &why))));
                }
                if told.as_deref() != Some(&*why) {
                    let _ = writeln!(
                        err,
                        "The expert waits for a person in its terminal: {why}. Answer it there, then run the same pernix expert ask again."
                    );
                    told = Some(why);
                }
                // Review R2-5: Orca may answer a blocked wait at once.
                if caller.sleep() {
                    return Err(Code::Running.code());
                }
            }
            // A wait that ran to `--wait` timed out: the expert still starts, noted for the
            // next ask.
            Err(_) if Instant::now() >= o.deadline => return Err(report(out, err, o.report, None)),
            Err(e) => {
                close_expert_terminal(exe, &h);
                drop_file();
                return Err(orca_failed(err, "terminal wait", &e));
            }
        }
    }
}

fn close_expert_terminal(exe: &Path, h: &str) {
    let _ = crate::orca_worker::terminal_close(exe, h, ORCA_CALL_KILL);
}

/// Review DATA-1, R2-2, R2-3: closes each terminal the chats map notes for `item` and asker
/// `me` whose turn no `started` line records (`sessions`: all of the item's, or only chat
/// `only`), unless the ask that opened it still runs. One `terminal list` read; none when it
/// fails.
fn close_unrecorded(
    exe: &Path,
    chats: &Path,
    item: ItemId,
    me: &str,
    sessions: &[ConsultSessionView<'_>],
    only: Option<ConsultId>,
) {
    let Ok(text) = std::fs::read_to_string(chats) else {
        return;
    };
    let item = item.to_string();
    let recorded = |cs: &str, turn: u32| {
        sessions
            .iter()
            .any(|s| s.id.to_string() == cs && s.turns.iter().any(|t| t.turn == turn))
    };
    let noted: Vec<Opened<'_>> = text
        .lines()
        .filter_map(Opened::parse)
        .filter(|o| o.item == item && o.asker == me)
        .filter(|o| {
            only.is_none_or(|x| x.to_string() == o.cs) && !recorded(o.cs, o.turn) && !running(o.pid)
        })
        .collect();
    if noted.is_empty() {
        return;
    }
    let Some(live) = crate::orca_worker::terminal_read(exe) else {
        return;
    };
    for o in noted {
        let listed = live.handles.contains(o.terminal);
        if listed {
            close_expert_terminal(exe, o.terminal);
        } else if live.truncated {
            // Maybe open past the cut: its file stays, the sweep removes it once it is gone.
            continue;
        }
        // expert-agents D3: a file an ask left for a prompt goes with its terminal.
        let _ = std::fs::remove_dir_all(run_dir(chats, o.cs, o.pid));
    }
}

/// expert-agents D3: `<data>/expert-run/<cs>.<ask pid>`, next to `<data>/expert-chats`.
fn run_dir(chats: &Path, cs: &str, pid: u32) -> PathBuf {
    chats.with_file_name(RUN_DIR).join(run_name(cs, pid))
}

/// expert-agents D3: `<dir>/.agents/agents/pernix-expert.md`, folders 0700, file 0600.
fn write_run_file(dir: &Path, text: &str) -> io::Result<()> {
    let agents = dir.join(".agents/agents");
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&agents)?;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(agents.join("pernix-expert.md"))?
        .write_all(text.as_bytes())
}

/// expert-agents D6: pernixd knows `agent` is signed out; a failed read, a missing agent or
/// `unknown` go on. Only that agent's check runs.
fn signed_out(d: &Daemon, agent: &str) -> bool {
    d.answer(
        Method::Get,
        &format!("/api/experts/availability?agent={agent}"),
        &[],
        None,
        &mut io::sink(),
    )
    .ok()
    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    .is_some_and(|v| v[agent] == "signed-out")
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

/// What a `--wait` that ends before the answer reports: the chat, its turn and the command
/// to run next. `same_ask`: no `started` line names the turn yet, so `next` is the same ask.
struct Report {
    cs: ConsultId,
    turn: u32,
    next: String,
    same_ask: bool,
    folder: Option<String>,
}

/// Prints the `running` or `waiting` JSON and its stderr line (Appendix B), returns exit 50
/// or 51: the one output contract of `ask` and `wait` (review DRY-8).
fn report(
    out: &mut dyn Write,
    err: &mut dyn Write,
    r: &Report,
    waiting: Option<(&str, &str)>,
) -> u8 {
    let next = &*r.next;
    match waiting {
        None => {
            let v = Running {
                status: "running",
                consultation: r.cs,
                turn: r.turn,
                next,
                folder: r.folder.as_deref(),
            };
            line(out, &to_json(&v));
            let _ = if r.same_ask {
                writeln!(
                    err,
                    "Still answering an earlier message. Run the same pernix expert ask again."
                )
            } else {
                writeln!(err, "Still answering. Run: {next}")
            };
            Code::Running.code()
        }
        Some((why, detail)) => {
            let v = Waiting {
                status: "waiting",
                why,
                detail,
                consultation: r.cs,
                turn: r.turn,
                next,
                folder: r.folder.as_deref(),
            };
            line(out, &to_json(&v));
            let _ = if r.same_ask {
                writeln!(
                    err,
                    "The expert waits for a person in its terminal: {detail}. Answer it there, then run the same pernix expert ask again."
                )
            } else {
                writeln!(
                    err,
                    "The expert waits for a person in its terminal: {detail}. Run: {next}"
                )
            };
            Code::Waiting.code()
        }
    }
}

/// D6a 2: a question goes only to an idle agent: waits while its row is `working` or `waiting`,
/// until `deadline` (D6a 6), then the `running` or `waiting` report. False: Orca lists `h` as done
/// in another worktree than `wt`.
#[allow(clippy::too_many_arguments)]
fn idle_row(
    exe: &Path,
    h: &str,
    wt: &str,
    deadline: Instant,
    r: &Report,
    caller: &Caller,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, u8> {
    loop {
        let waiting = match ps_row(exe, h) {
            Some(row) if row.state != "done" => match live(&row.rule()) {
                Live::Waiting(kind, msg) => Some((
                    kind.unwrap_or("permission").to_owned(),
                    msg.unwrap_or_default().to_owned(),
                )),
                Live::Answering => None,
            },
            // Replaced only once done, so a running answer in another worktree is kept.
            Some(row) if row.worktree.as_deref().is_some_and(|w| w != wt) => return Ok(false),
            _ => return Ok(true),
        };
        if Instant::now() >= deadline {
            let w = waiting.as_ref().map(|(k, m)| (k.as_str(), m.as_str()));
            return Err(report(out, err, r, w));
        }
        if caller.sleep() {
            return Err(Code::Running.code());
        }
    }
}

/// The same ask: `pernix expert ask "<name>" --item <id> [--session <cs>] "<question>"`.
fn ask_again(name: &str, item: ItemId, cs: Option<ConsultId>) -> String {
    match cs {
        Some(cs) => {
            format!("pernix expert ask \"{name}\" --item {item} --session {cs} \"<question>\"")
        }
        None => format!("pernix expert ask \"{name}\" --item {item} \"<question>\""),
    }
}

/// D16 5: before a new consultation's terminal, the asker's other expert terminals with no open
/// turn close (one idle expert terminal per asker). A terminal is also mine when `chats` (the
/// chats file) notes that this pane opened it: a human asker's turn carries no handle.
fn close_idle(exe: &Path, me: &str, sessions: &[ConsultSessionView<'_>], chats: &str) {
    for s in sessions {
        let last = s.turns.last();
        let opened = |h: &str| {
            chats
                .lines()
                .filter_map(Opened::parse)
                .any(|o| o.terminal == h && o.asker == me)
        };
        let mine = matches!(last.map(|t| &t.asker), Some(ActorView::Agent { handle, .. }) if *handle == me)
            || s.terminal.is_some_and(opened);
        if let Some(h) = s.terminal
            && mine
            && last.is_none_or(|t| !open(t))
        {
            close_expert_terminal(exe, h);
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

/// Posts `l`; returns the line pernixd recorded.
fn post_line(
    d: &Daemon,
    item: ItemId,
    l: &ConsultPost,
    err: &mut dyn Write,
) -> Result<ConsultLine, u8> {
    post_as(d, item, l, l.kind(), err)
}

/// `post_line` with `what` as the last part of its idempotency key.
fn post_as(
    d: &Daemon,
    item: ItemId,
    l: &ConsultPost,
    what: &str,
    err: &mut dyn Write,
) -> Result<ConsultLine, u8> {
    // shortcut: consultation lines have no fallible serialize path.
    let body = serde_json::to_vec(l).unwrap_or_default();
    let key = format!("ex-{}-{}-{what}", l.id(), l.turn());
    let path = format!("/api/items/{item}/consultations");
    let b = d.answer(Method::Post, &path, &body, Some(&key), err)?;
    serde_json::from_slice(&b).map_err(|_| project::internal(err))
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
    let caller = Caller::start();
    let item = recall(global, env, w.session, err)?;
    let exe = orca_write::orca_source(cfg!(feature = "fake"), env);
    let raw = fetch(d, item, Some(w.session), err)?;
    let sessions = parse(&raw, err)?;
    let s = sessions.iter().find(|s| s.id == w.session);
    let Some(t) = s.and_then(|s| s.turns.iter().find(|t| t.turn == w.turn)) else {
        return Err(project::usage(
            err,
            &format!("No chat {}#{} on {item}.", w.session, w.turn),
        ));
    };
    let name = s.map_or(String::new(), |s| s.expert_name.to_string());
    let turn = Turn {
        item,
        cs: w.session,
        turn: w.turn,
        name: &name,
        agent: s.map_or("", |s| s.expert_agent.as_ref()),
        handle: s.and_then(|s| s.terminal).map(Into::into),
        sent_at: t.sent_at,
        git: t.sent_git.as_deref().cloned(),
        sent_here: false,
        allow_changes: false,
        folder: None,
    };
    let own = std::env::current_dir()
        .ok()
        .and_then(|c| toplevel(&c, env))
        .unwrap_or_default();
    // it_03a183860d: the folder the question was sent in, wherever `wait` runs.
    let top = turn
        .git
        .as_ref()
        .map(|g| PathBuf::from(&*g.root))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| own.clone());
    let turn = Turn {
        folder: (top != own).then(|| top.to_string_lossy().into_owned()),
        ..turn
    };
    let exe = exe.unwrap_or_default();
    let until = Instant::now() + Duration::from_secs(w.wait.unwrap_or(WAIT_DEFAULT));
    follow(d, &exe, &turn, &top, until, &caller, env, out, err)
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
    let raw = fetch(d, item, Some(s.session), err)?;
    let before = parse(&raw, err)?;
    let handle = before
        .iter()
        .find(|x| x.id == s.session)
        .and_then(|x| x.terminal)
        .map(str::to_owned);
    let path = format!("/api/items/{item}/consultations/{}/stop", s.session);
    let (head, b) = d.reply(Method::Post, &path, b"{}", None, err)?;
    let close = |h: Option<String>| {
        if let (Some(h), Some(exe)) = (h, orca_write::orca_source(cfg!(feature = "fake"), env))
            && listed(&exe, &h) != Some(false)
        {
            close_expert_terminal(&exe, &h);
        }
    };
    // F1: an idle chat has no turn to stop; its terminal still closes.
    if head.status != 200 && no_open_turn(&b) {
        close(handle);
        let _ = writeln!(
            out,
            "Chat {} has no open turn. Closed its terminal.",
            s.session
        );
        return Ok(());
    }
    let b = d.ok_body(&path, &head, b, err)?;
    let end: ConsultLine = serde_json::from_slice(&b).map_err(|_| project::internal(err))?;
    close(handle);
    let name = before
        .iter()
        .find(|x| x.id == s.session)
        .map_or(String::new(), |x| x.expert_name.to_string());
    let agent = before
        .iter()
        .find(|x| x.id == s.session)
        .map_or(String::new(), |x| x.expert_agent.to_string());
    print_end(d, item, &name, &agent, &end, false, false, None, out, err)
}

/// The route's `no open turn` refusal.
fn no_open_turn(body: &[u8]) -> bool {
    use pernix_model::wire::{Error, ErrorDetail};
    use pernix_model::{ConsultRefusal, RuleError};
    use serde::Deserialize as _;
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    matches!(
        Error::deserialize(&v).map(|e| e.detail),
        Ok(ErrorDetail::Rule(r)) if matches!(
            *r,
            RuleError::Consult {
                code: ConsultRefusal::NoOpenTurn
            }
        )
    )
}

// ---- the wait loop ----

/// Waits for the turn's end: the answer, a closed terminal, the end pernixd recorded, `until`
/// (the `--wait` deadline) or the caller gone (D6a 6). The turn goes on in the last two cases.
#[allow(clippy::too_many_arguments, reason = "one loop for ask and wait")]
fn follow(
    d: &Daemon,
    exe: &Path,
    t: &Turn<'_>,
    top: &Path,
    until: Instant,
    caller: &Caller,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let mut waiting: Option<(String, String)> = None;
    loop {
        // An end pernixd or a stop already recorded.
        let raw = fetch(d, t.item, Some(t.cs), err)?;
        let rec = parse(&raw, err)?
            .iter()
            .find(|s| s.id == t.cs)
            .and_then(|s| s.turns.iter().find(|x| x.turn == t.turn))
            .filter(|r| !open(r))
            .map(|r| ended_of(t, r));
        if let Some(mut end) = rec {
            add_list(d, t, &mut end, top, env);
            return print_end(
                d,
                t.item,
                t.name,
                t.agent,
                &end,
                t.sent_here,
                t.allow_changes,
                t.folder.as_deref(),
                out,
                err,
            );
        }
        if let (Some(h), Some(sent_at)) = (t.handle.as_deref(), t.sent_at) {
            if let Some(row) = ps_row(exe, h) {
                let r = row.rule();
                if let Some(e) = turn_end(&r, h, sent_at) {
                    return end_turn(d, t, e.into(), top, env, out, err);
                }
                waiting = match live(&r) {
                    Live::Waiting(kind, msg) => Some((
                        kind.unwrap_or("permission").to_owned(),
                        msg.unwrap_or_default().to_owned(),
                    )),
                    Live::Answering => None,
                };
                if old_done(&row, sent_at) {
                    match lost(exe, h, sent_at, now(), until, |r| old_done(r, sent_at)) {
                        Lost::Yes => {
                            // expert-agents D9a: recorded first, so pernixd doesn't record
                            // `closed`.
                            let outcome = TurnOutcome::Failed {
                                reason: FailReason::NotSent,
                            };
                            let r = end_turn(d, t, outcome, top, env, out, err);
                            close_expert_terminal(exe, h);
                            return r;
                        }
                        Lost::Waiting(why) => waiting = Some(("permission".to_owned(), why)),
                        Lost::No => {}
                    }
                }
            }
            if listed(exe, h) == Some(false) {
                let outcome = TurnOutcome::Failed {
                    reason: FailReason::Closed,
                };
                return end_turn(d, t, outcome, top, env, out, err);
            }
        }
        if Instant::now() >= until {
            let r = Report {
                cs: t.cs,
                turn: t.turn,
                next: format!("pernix expert wait {} --turn {}", t.cs, t.turn),
                same_ask: false,
                folder: t.folder.clone(),
            };
            let w = waiting.as_ref().map(|(k, m)| (k.as_str(), m.as_str()));
            return Err(report(out, err, &r, w));
        }
        if caller.sleep() {
            return Err(Code::Running.code());
        }
    }
}

#[derive(Serialize)]
struct Running<'a> {
    status: &'a str,
    consultation: ConsultId,
    turn: u32,
    next: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a str>,
}

#[derive(Serialize)]
struct Waiting<'a> {
    status: &'a str,
    why: &'a str,
    detail: &'a str,
    consultation: ConsultId,
    turn: u32,
    next: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a str>,
}

#[derive(Serialize)]
struct Advice<'a> {
    kind: &'a str,
    source: String,
    consultation: ConsultId,
    turn: u32,
    answer: &'a str,
    cut: bool,
    /// `null`: nobody compared the snapshots.
    changed_while_working: Option<&'a [Box<str>]>,
    /// The expert's folder when it is not the caller's own worktree (it_03a183860d).
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a str>,
}

/// The paths changed since the send. Review DATA-5: only the worktree the send's snapshot came
/// from, and only a read end snapshot, compares; otherwise nothing is known about changed files.
fn compare(t: &Turn<'_>, top: &Path, env: &Env) -> Option<Vec<Box<str>>> {
    let sent = t.git.as_ref().filter(|g| Path::new(&*g.root) == top)?;
    Some(changed(sent, &snapshot(top, env)?))
}

/// pernixd often records the end first and can't compare (D3): fills the list `end` lacks and
/// sends it to pernixd. A refused post (a sealed item) still prints the list here.
fn add_list(d: &Daemon, t: &Turn<'_>, end: &mut ConsultLine, top: &Path, env: &Env) {
    let ConsultLine::Ended {
        id,
        turn,
        at,
        outcome,
        ms,
        changed_while_working: list @ None,
        whole_wait,
    } = end
    else {
        return;
    };
    let Some(paths) = compare(t, top, env) else {
        return;
    };
    *list = Some(paths);
    *whole_wait = t.sent_here;
    let post = ConsultPost::Ended {
        id: *id,
        turn: *turn,
        at: *at,
        outcome: outcome.clone(),
        ms: *ms,
        changed_while_working: list.clone(),
        whole_wait: *whole_wait,
    };
    // Its own key: an `ended` without a list may already hold the turn's.
    let _ = post_as(d, t.item, &post, "ended-list", &mut io::sink());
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
    let changed = compare(t, top, env);
    let at = now();
    let end = ConsultPost::Ended {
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
        t.agent,
        &rec,
        t.sent_here,
        t.allow_changes,
        t.folder.as_deref(),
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

/// The text of a turn that ended without an answer: names the agent when `agent` is known.
fn no_answer_text(agent: &str) -> String {
    match role::expert_agent(agent) {
        Some(a) => format!("{} ended without an answer. Look at its terminal.", a.label),
        None => "The expert ended without an answer. Look at its terminal.".to_owned(),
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
    agent: &str,
    end: &ConsultLine,
    sent_here: bool,
    allow_changes: bool,
    folder: Option<&str>,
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
            let v = Advice {
                kind: "advice",
                source: format!("expert {name}"),
                consultation: *id,
                turn: *turn,
                answer: a,
                cut: *cut,
                changed_while_working: changed_while_working.as_deref(),
                folder,
            };
            line(out, &to_json(&v));
            if *cut {
                let _ = writeln!(
                    err,
                    "The answer was cut at 8000 characters. Ask a follow-up for the rest."
                );
            }
            let changed = changed_while_working.as_deref().unwrap_or_default();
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
            reason: FailReason::NotSent,
        } => {
            let _ = writeln!(err, "The question did not reach the expert. Ask again.");
            Err(Code::Unavailable.code())
        }
        TurnOutcome::Failed {
            reason: FailReason::NoAnswer,
        } => {
            let _ = writeln!(err, "{}", no_answer_text(agent));
            Err(Code::Unavailable.code())
        }
        TurnOutcome::Failed {
            reason: FailReason::Stopped,
        } => {
            let raw = fetch(d, item, Some(*id), &mut io::sink()).unwrap_or_default();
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

/// D6a 4: whether `h` is in a good `orca terminal list` read; None when the read says
/// nothing: it failed, or it is cut short without `h`.
fn listed(exe: &Path, h: &str) -> Option<bool> {
    let live = crate::orca_worker::terminal_read(exe)?;
    match live.handles.contains(h) {
        true => Some(true),
        false if live.truncated => None,
        false => Some(false),
    }
}

// ---- local checks ----

/// Which of the candidates of D18 3 (it_03a183860d) the expert's folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    /// The worktree of the current directory.
    Here,
    /// The folder the follow-up's chat started in, another than the two others.
    Chat,
    /// The worktree of the item's open assignment.
    Assigned,
    /// The main checkout of the item's repo that Pernix knows.
    Main,
}

#[derive(Debug, PartialEq, Eq)]
struct Place {
    dir: PathBuf,
    case: Case,
}

/// D18 3 (it_03a183860d): the chat's folder for a follow-up, else the first of the current
/// worktree, the open assignment's worktree and the main checkout that `exists`.
fn choose(
    chat: Option<&Path>,
    here: Option<&Path>,
    assigned: Option<&Path>,
    main: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> Option<Place> {
    let place = |dir: &Path, case| Place {
        dir: dir.to_owned(),
        case,
    };
    if let Some(c) = chat.filter(|c| exists(c)) {
        let case = match () {
            () if here == Some(c) => Case::Here,
            () if main == Some(c) => Case::Main,
            () => Case::Chat,
        };
        return Some(place(c, case));
    }
    [
        (here, Case::Here),
        (assigned, Case::Assigned),
        (main, Case::Main),
    ]
    .into_iter()
    .find_map(|(p, case)| p.filter(|p| exists(p)).map(|p| place(p, case)))
}

impl Place {
    /// Why the ask can't start here: `--allow-changes` in the main checkout `main`, however it
    /// was chosen; with `worktree` (pernixd's answer, after the start route), a folder Orca does
    /// not know.
    fn refusal(
        &self,
        repo: &str,
        allow_changes: bool,
        main: Option<&Path>,
        worktree: Option<Option<&str>>,
    ) -> Option<String> {
        let dir = self.dir.display();
        // Real paths: the repo path Pernix knows may go through a link, the git top does not.
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
        if allow_changes && main.is_some_and(|m| real(m) == real(&self.dir)) {
            return Some(format!(
                "--allow-changes is refused in {dir}, the main checkout of {repo}. Ask from a worktree of {repo}, or leave out --allow-changes."
            ));
        }
        matches!(worktree, Some(None)).then(|| {
            format!("Orca does not know the worktree {dir}, so the expert can't start there: open it in Orca, then ask again.")
        })
    }

    /// The line `ask` prints when the expert works outside the current worktree.
    fn text(&self, repo: &str) -> Option<String> {
        let dir = self.dir.display();
        match self.case {
            Case::Here => None,
            Case::Chat => Some(format!(
                "The expert works in {dir}, where this chat started."
            )),
            Case::Assigned => Some(format!(
                "The expert works in {dir}, the worktree of the item's open assignment."
            )),
            Case::Main => Some(format!(
                "The expert works in {dir}, the main checkout of {repo}."
            )),
        }
    }
}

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
    let mut paths = Vec::new();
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
            paths.push(p);
        }
    }
    // Review DATA-4: a path, its 64-hex hash and about 30 bytes of JSON per file.
    if paths.iter().map(|p| p.len() + 100).sum::<usize>() > SNAPSHOT_MAX {
        return None;
    }
    let mut files: Vec<GitFile> = paths
        .into_iter()
        .map(|p| GitFile {
            path: p.into(),
            sha256: std::fs::read(top.join(p))
                .ok()
                .map(|b| ContentHash(Sha256::digest(&b).into())),
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Some(GitSnapshot {
        root: top.to_string_lossy().into(),
        files,
    })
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

/// The process that called `ask` or `wait`; it is gone after SIGHUP (or another stop signal),
/// a closed stdout, or when the parent process is gone.
struct Caller {
    #[cfg(unix)]
    parent: u32,
}

impl Caller {
    fn start() -> Caller {
        let _ = sig::install();
        Caller {
            #[cfg(unix)]
            parent: std::os::unix::process::parent_id(),
        }
    }

    fn is_gone(&self) -> bool {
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
            if self.is_gone() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.is_gone()
    }
}

/// Whether process `pid` runs (review R2-3).
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "kill(2) with signal 0: no std API asks for another pid"
)]
fn running(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 sends nothing, it only checks the pid.
    let alive = unsafe { libc::kill(pid, 0) } == 0;
    alive || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Experts do not start on Windows yet: no ask there notes a terminal.
#[cfg(not(unix))]
fn running(_pid: u32) -> bool {
    false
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

/// `GET /api/items/{id}/consultations?session=<cs>` as bytes; parse with [`parse`].
fn fetch(
    d: &Daemon,
    item: ItemId,
    cs: Option<ConsultId>,
    err: &mut dyn Write,
) -> Result<Vec<u8>, u8> {
    crate::expert::consultations_body(d, item, cs, err)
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
/// chat only), and each expert terminal `ask` opened. Written by `ask`: a `cs_… it_…` line per
/// chat, a `cs_… it_… <terminal> <asker> <turn> <ask pid>` line per opened terminal.
fn chats_file(global: &Global, env: &Env) -> Option<PathBuf> {
    // Absolute, as the service install takes `--data-dir`: agy's `--add-dir` runs in another
    // directory (expert-agents D3).
    conn::data_dir(global.data_dir.as_deref(), env)
        .and_then(|d| std::path::absolute(d.join(CHATS_FILE)).ok())
}

/// Appends `line` unless the same line is there; a failed write warns (review DATA-11): `wait`
/// and `stop` depend on it.
fn remember(f: Option<&Path>, line: &str, err: &mut dyn Write) {
    let Some(f) = f else {
        return;
    };
    let mut words = line.split(' ');
    if std::fs::read_to_string(f).is_ok_and(|t| t.lines().any(|l| l == line)) {
        return;
    }
    let r = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(f)
        .and_then(|mut w| w.write_all(format!("{line}\n").as_bytes()));
    if let Err(e) = r {
        let _ = writeln!(
            err,
            "warning: could not note chat {} of {} on this computer: {e}. pernix expert wait and stop may not find it.",
            words.next().unwrap_or_default(),
            words.next().unwrap_or_default()
        );
    }
}

fn recall_in(f: &Path, cs: ConsultId) -> Option<ItemId> {
    let text = std::fs::read_to_string(f).ok()?;
    let want = cs.to_string();
    text.lines()
        .map(|l| l.split(' '))
        .find_map(|mut w| (w.next() == Some(&*want)).then(|| w.next()).flatten())
        .and_then(|i| ItemId::parse(i.trim()).ok())
}

fn recall(global: &Global, env: &Env, cs: ConsultId, err: &mut dyn Write) -> Result<ItemId, u8> {
    chats_file(global, env)
        .and_then(|f| recall_in(&f, cs))
        .ok_or_else(|| project::usage(err, &format!("No chat {cs} on this computer.")))
}

pub(crate) fn now() -> Millis {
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

    /// it_03a183860d F-A: a link to the main checkout does not get around the refusal.
    #[cfg(unix)]
    #[test]
    fn main_checkout_through_a_link() {
        let root =
            std::env::temp_dir().join(format!("pernix-main-link-{}", crate::spawn::own_pid()));
        let real = root.join("main");
        let link = root.join("link");
        std::fs::create_dir_all(&real).expect("dir");
        std::os::unix::fs::symlink(&real, &link).expect("link");
        let p = Place {
            dir: real,
            case: Case::Here,
        };
        let why = p.refusal("r1", true, Some(&link), None);
        let other = p.refusal("r1", true, Some(&root), None);
        std::fs::remove_dir_all(&root).expect("clean");
        assert!(why.is_some_and(|w| w.starts_with("--allow-changes is refused in")));
        assert_eq!(other, None);
    }

    /// it_03a183860d: the folder choice and its two refusals, one row per case.
    #[test]
    fn folder_choice() {
        struct Row<'a> {
            chat: Option<&'a Path>,
            here: Option<&'a Path>,
            assigned: Option<&'a Path>,
            exists: &'a [&'a str],
            allow: bool,
            /// pernixd's answer: `None` before the start route, `Some(None)` Orca does not know it.
            orca: Option<Option<&'a str>>,
            want: Option<(&'a Path, Case)>,
            refused: bool,
        }
        let (h, a, m) = (Path::new("/h"), Path::new("/a"), Path::new("/m"));
        let known = Some(Some("r::/x"));
        let row = |chat, here, assigned, exists, allow, orca, want, refused| Row {
            chat,
            here,
            assigned,
            exists,
            allow,
            orca,
            want,
            refused,
        };
        let rows = [
            // 1: the current worktree, also with an assignment elsewhere.
            row(
                None,
                Some(h),
                Some(a),
                &["/h", "/a", "/m"][..],
                true,
                known,
                Some((h, Case::Here)),
                false,
            ),
            // 2: the open assignment's worktree.
            row(
                None,
                None,
                Some(a),
                &["/a", "/m"],
                true,
                known,
                Some((a, Case::Assigned)),
                false,
            ),
            // 3: the main checkout; without --allow-changes it goes on.
            row(
                None,
                None,
                None,
                &["/m"],
                false,
                known,
                Some((m, Case::Main)),
                false,
            ),
            // 2 gone: 3.
            row(
                None,
                None,
                Some(a),
                &["/m"],
                false,
                known,
                Some((m, Case::Main)),
                false,
            ),
            // --allow-changes in 3: refused before the start route and after it.
            row(
                None,
                None,
                None,
                &["/m"],
                true,
                None,
                Some((m, Case::Main)),
                true,
            ),
            row(
                None,
                None,
                Some(a),
                &["/m"],
                true,
                known,
                Some((m, Case::Main)),
                true,
            ),
            // Orca does not know the chosen worktree: refused, nothing else is tried.
            row(
                None,
                Some(h),
                Some(a),
                &["/h", "/a", "/m"],
                false,
                Some(None),
                Some((h, Case::Here)),
                true,
            ),
            // A follow-up stays in its chat's folder, even when the asker is elsewhere.
            row(
                Some(a),
                Some(h),
                None,
                &["/h", "/a", "/m"],
                false,
                known,
                Some((a, Case::Chat)),
                false,
            ),
            row(
                Some(m),
                Some(h),
                None,
                &["/h", "/m"],
                true,
                known,
                Some((m, Case::Main)),
                true,
            ),
            row(
                Some(h),
                Some(h),
                None,
                &["/h", "/m"],
                true,
                known,
                Some((h, Case::Here)),
                false,
            ),
            // Its folder gone: chosen anew.
            row(
                Some(a),
                Some(h),
                None,
                &["/h", "/m"],
                false,
                known,
                Some((h, Case::Here)),
                false,
            ),
            // The asker stands in the main checkout: --allow-changes refused there too.
            row(
                None,
                Some(m),
                Some(a),
                &["/a", "/m"],
                true,
                known,
                Some((m, Case::Here)),
                true,
            ),
            // No checkout at all.
            row(None, None, None, &[], false, known, None, false),
        ];
        for (i, r) in rows.into_iter().enumerate() {
            let got = choose(r.chat, r.here, r.assigned, Some(m), |p| {
                r.exists.iter().any(|e| Path::new(e) == p)
            });
            let want = r.want.map(|(dir, case)| Place {
                dir: dir.to_owned(),
                case,
            });
            assert_eq!(got, want, "row {i}");
            let Some(p) = got else { continue };
            assert_eq!(
                p.refusal("r1", r.allow, Some(m), r.orca).is_some(),
                r.refused,
                "row {i}"
            );
            assert_eq!(p.text("r1").is_none(), p.case == Case::Here, "row {i}");
        }
    }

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
            "id": "cs_3f9a12bc04", "expertName": "DBA", "expertAgent": "claude", "machine": "m",
            "turns": [{"turn": 1, "at": 1, "asker": "human", "q": "Which index?", "endedAt": 2,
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
