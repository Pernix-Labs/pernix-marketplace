//! `pernix item start <id>` without receipt flags (assignee-start C10): the daemon checks and
//! takes the start lease, this process runs `worker-start`, the daemon records the receipt.
//! Any failure after the check reports `abort`, which frees the lease (R5.7).
//! `pernix role start <id> <role>` runs the same role start in the Coordinator's own worktree.

use std::fs;
use std::io::{self, Read as _, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pernix_model::error::PreFailure;
use pernix_model::text::{DispatchId, TaskId, check_quote, check_reason, parse_idem_key};
use pernix_model::wire::{
    Applied, Error, ErrorDetail, ErrorKind, RoleStartPlan, RoleStartRequest, StartAbort,
    StartFlowRequest, StartPhase, StartPlan, StartReceipt,
};
use pernix_model::{
    Action, AgentName, AgentRole, CommandKind, Effort, IdemKey, ItemId, ModelName, OnceAgent,
    RoleAgent, RuleError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Env;
use crate::cli::{self, Global};
use crate::conn::{self, Conn};
use crate::exit::{self, Local};
use crate::http::{self, Body, Head, Headers, Method};
use crate::opencode_check;
use crate::orca_worker;
use crate::orca_write::{self, Blocked, CallError, ORCA_CALL_KILL, StartError, WorkerStart};
use crate::out::{self, Shape};
use crate::role::{self, Role, RoleError, RoleLaunch};

/// `--json` success: the applied result plus the receipt (R4.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Started<'a> {
    #[serde(borrow)]
    pub applied: Applied<'a>,
    pub receipt: StartReceipt,
}

/// No receipt flag and no `--human`: the start flow; else the record-only forms (R4.1).
pub fn spawns(s: &cli::Start) -> bool {
    !s.human
        && s.dispatch.is_none()
        && s.task.is_none()
        && s.worktree.is_none()
        && s.handle.is_none()
        && s.agent.is_none()
        && s.model.is_none()
}

/// History reason of a bare `--force`.
pub const FORCE_REASON: &str = "in-progress limit overridden (--force)";

/// `capacityOverride` and its flag: `--capacity-override <reason>`, or `--force [--reason]`
/// (FD12 O3).
pub fn capacity_reason(s: &cli::Start) -> Option<(&'static str, &str)> {
    match (&s.capacity_override, s.force) {
        (Some(r), _) => Some(("--capacity-override", r)),
        (None, true) => Some(("--reason", s.reason.as_deref().unwrap_or(FORCE_REASON))),
        (None, false) => None,
    }
}

/// Record key: one per dispatch, so a retried record replays (R4.6, R4.9).
pub fn record_key(d: &DispatchId) -> Option<IdemKey> {
    parse_idem_key(&format!("start-{d}")).ok()
}

/// Runs of 32+ `[A-Za-z0-9_-]` (token-shaped) -> `<redacted>`. Ids and paths keep their
/// shorter runs.
pub fn scrub(s: &str) -> String {
    const RUN: usize = 32;
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() >= RUN && !uuid(run.strip_prefix("term_").unwrap_or(run)) {
            out.push_str("<redacted>");
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// A bare uuid: kept by the scrub, as a terminal handle (`term_<uuid>`) is, for cleanup.
fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Echoed Orca text past 4 KiB is cut at a char boundary and marked; runs after the scrub,
/// so no token survives the cut in part.
pub(crate) fn clip(s: &str) -> std::borrow::Cow<'_, str> {
    const MAX: usize = 4 << 10;
    if s.len() <= MAX {
        return s.into();
    }
    let end = (0..=MAX)
        .rev()
        .find(|&i| s.is_char_boundary(i))
        .unwrap_or(0);
    format!("{} [truncated]", &s[..end]).into()
}

/// The CLI listener, its token and the claim headers.
struct Daemon<'a> {
    listener: PathBuf,
    token: [u8; 64],
    timeout: Duration,
    terminal: Option<Box<str>>,
    agent: Option<Box<str>>,
    env: &'a Env,
}

impl Daemon<'_> {
    /// The caller's environment handle: `worker-start --from` when the plan has no `from`.
    fn caller(&self) -> &str {
        let h = self.env.orca_terminal_handle.as_deref();
        h.and_then(|h| h.to_str()).unwrap_or_default()
    }

    /// One request on a fresh connection (a `worker-start` may outlast a keep-alive).
    /// `health`: `/healthz` first, a protocol mismatch printed by it.
    fn call(
        &self,
        method: Method,
        path: &str,
        body: &[u8],
        health: bool,
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), Local> {
        self.call_key(method, path, body, None, health, err)
    }

    fn call_key(
        &self,
        method: Method,
        path: &str,
        body: &[u8],
        key: Option<&str>,
        health: bool,
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), Local> {
        let mut c: Conn =
            conn::connect(&self.listener, self.timeout).map_err(|_| Local::Unreachable)?;
        // shortcut: no read timeout on a Windows pipe (as `pernix watch`); a hung daemon hangs here there.
        let _ = c.set_read_timeout(Some(self.timeout));
        let h = Headers {
            token: &self.token,
            terminal: self.terminal.as_deref(),
            agent: self.agent.as_deref(),
            key,
        };
        if health && let Some(r) = http::healthz(&mut c, &h, err)? {
            return Ok(r);
        }
        let b = if body.is_empty() {
            Body::Empty
        } else {
            Body::Json(body)
        };
        let head = http::request(&mut c, method, path, &h, b)?;
        let body = http::read_body(&mut c, &head)?;
        Ok((head, body))
    }
}

fn request(
    key: &IdemKey,
    cap: Option<&str>,
    cause: Option<&str>,
    once: Option<&OnceAgent>,
    phase: StartPhase,
) -> Vec<u8> {
    let r = StartFlowRequest {
        key: *key,
        capacity_override: cap.map(Into::into),
        restart_cause: cause.map(Into::into),
        once: once.cloned(),
        phase,
    };
    // shortcut: these wire types have no fallible serialize path; an error would send an empty body the daemon rejects.
    serde_json::to_vec(&r).unwrap_or_default()
}

/// ` --flag=value` with the value shell-quoted (`line::quote`). `=`: a value may start with `-`,
/// which clap takes for a flag as its own word.
fn flag_value(flag: &str, value: &str) -> String {
    let mut b = Vec::new();
    crate::line::quote(&mut b, value);
    format!(" {flag}={}", String::from_utf8_lossy(&b))
}

/// The one-start flags of a printed retry line.
fn choice_flags(once: Option<&OnceAgent>) -> String {
    use std::fmt::Write as _;
    let Some(o) = once else {
        return String::new();
    };
    let mut f = String::new();
    let _ = write!(f, " --use-agent {}", o.entry.agent.as_str());
    if let Some(m) = o.entry.model {
        let _ = write!(f, " --use-model {}", m.as_str());
    }
    if let Some(e) = o.entry.effort {
        let _ = write!(f, " --use-effort {}", out::name(&e));
    }
    if let Some(q) = &o.quote {
        f.push_str(&flag_value("--quote", q));
    }
    f
}

/// The capacity flags as given: a printed retry line keeps them (`--force` and `--reason`
/// together, or `--capacity-override`).
fn capacity_flags(s: &cli::Start) -> String {
    if let Some(r) = &s.capacity_override {
        return flag_value("--capacity-override", r);
    }
    if !s.force {
        return String::new();
    }
    let reason = s
        .reason
        .as_deref()
        .map_or_else(String::new, |r| flag_value("--reason", r));
    format!(" --force{reason}")
}

/// The daemon of `global`'s data dir, and that dir; an error is printed and is the exit code.
fn connect<'a>(
    global: &Global,
    env: &'a Env,
    err: &mut dyn Write,
) -> Result<(Daemon<'a>, PathBuf), u8> {
    let Some(data) = conn::data_dir(global.data_dir.as_deref(), env) else {
        let _ = writeln!(err, "no data dir: set HOME or pass --data-dir");
        return Err(Local::Unreachable.code());
    };
    let listener = conn::listener(&data).map_err(|e| {
        conn::unreachable(err, &data, &data.join("run").join("pipe"), &e);
        Local::Unreachable.code()
    })?;
    let token = conn::token(&data).map_err(|e| {
        conn::unreachable(err, &data, &listener, &e);
        Local::Unreachable.code()
    })?;
    let d = Daemon {
        listener,
        token,
        timeout: Duration::from_secs(global.timeout),
        terminal: crate::build::claim(env),
        agent: crate::build::agent(env),
        env,
    };
    Ok((d, data))
}

/// `--use-agent`, `--use-model`, `--use-effort` and `--quote`: one unit for this start.
fn once_agent(
    agent: Option<AgentName>,
    model: Option<ModelName>,
    effort: Option<Effort>,
    quote: Option<&str>,
    err: &mut dyn Write,
) -> Result<Option<OnceAgent>, u8> {
    if let Some(Err(e)) = quote.map(check_quote) {
        let _ = writeln!(err, "invalid value for '--quote': {e:?}");
        return Err(Local::Usage.code());
    }
    Ok(agent.map(|agent| OnceAgent {
        entry: RoleAgent {
            agent,
            model,
            effort,
        },
        quote: quote.map(Into::into),
    }))
}

pub fn run(
    s: &cli::Start,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let cap = match capacity_reason(s)
        .map(|(flag, r)| check_reason(r).map_err(|e| (flag, e)))
        .transpose()
    {
        Ok(c) => c,
        Err((flag, e)) => {
            let _ = writeln!(err, "invalid value for '{flag}': {e:?}");
            return Local::Usage.code();
        }
    };
    let cause = match s.cause.as_deref().map(check_reason).transpose() {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(err, "invalid value for '--cause': {e:?}");
            return Local::Usage.code();
        }
    };
    // `--use-agent`: this start only, as one unit (it_59e90fcbf6).
    let quote = s.quote.as_deref();
    let once = match once_agent(s.use_agent, s.use_model, s.use_effort, quote, err) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let once = once.as_ref();
    let (d, data) = match connect(global, env, err) {
        Ok(x) => x,
        Err(code) => return code,
    };
    let Some(check_key) = parse_idem_key("start-check").ok() else {
        return Local::Internal.code();
    };
    let path = format!("/api/items/{}/start", s.id);

    // 1. Check: rules + lease; nothing spawned on a refusal (R4.3, R5.4).
    let body = request(&check_key, cap, cause, once, StartPhase::Check);
    let plan: StartPlan = match d.call(Method::Post, &path, &body, true, err) {
        Ok((h, b)) if (200..300).contains(&h.status) => match serde_json::from_slice(&b) {
            Ok(p) => p,
            Err(_) => return internal(err),
        },
        Ok((h, b)) => {
            return check_refused(&d, s.id, cause.is_some(), once, &h, &b, global, out, err);
        }
        Err(l) => return lost(err, l, &data, &d.listener),
    };
    // Every step of a role start ends inside the lease the check took (D: lease).
    let until = Instant::now() + ROLE_BUDGET;
    let abort = |reason: StartAbort, blocked: Option<&Blocked>| {
        let phase = StartPhase::Abort {
            lease: plan.lease.clone(),
            reason,
            blocked: blocked.map(|b| b.reason.clone()),
            terminal: blocked.and_then(|b| b.terminal),
            dispatch: blocked.and_then(|b| b.dispatch),
        };
        // Unreachable: the lease expires on its own (design Error Handling 3).
        let _ = d.call(
            Method::Post,
            &path,
            &request(&check_key, cap, cause, once, phase),
            false,
            &mut io::sink(),
        );
    };

    // 2. Spawn in this process (R4.4, R4.5).
    let Some(exe) = orca_write::orca_source(cfg!(feature = "fake"), env) else {
        abort(StartAbort::OrcaMissing, None);
        let _ = writeln!(err, "orca not found: install Orca or put orca on PATH");
        return Local::Local.code();
    };
    let spec = match prompt_file(&plan.prompt) {
        Ok(p) => p,
        Err(e) => {
            abort(StartAbort::PromptFile, None);
            let _ = writeln!(err, "prompt file: {e}");
            return Local::Local.code();
        }
    };
    let effort = plan.effort.map(|e| out::name(&e));
    // A role start launches the agent itself, so it takes the item's model and effort as set.
    let model = (!plan.model.is_empty()).then_some(&*plan.model);
    // OpenCode's single call drops the model, so its start with a model fails instead (D8).
    let own = model.filter(|_| plan.agent.as_ref() == "opencode");
    let launch = match launch_for(&plan, model, effort.as_deref()) {
        Ok(l) => l,
        // The ruling: an agent without a role launch keeps the single call.
        Err(e @ (RoleError::Agent(_) | RoleError::Shell)) if own.is_none() => {
            let _ = writeln!(err, "{} starts without its role: {e}", plan.agent);
            None
        }
        Err(e) => {
            let line = match own {
                Some(m) => format!("{} with model {m} cannot start here: {e}", plan.agent),
                None => e.to_string(),
            };
            abort(StartAbort::Failed, None);
            let _ = fs::remove_file(&spec);
            let _ = writeln!(err, "{line}");
            return exit::Start::StartFailed.code();
        }
    };
    if launch.is_none()
        && let (Some(e), Some(note)) = (plan.effort, plan.effort_note.as_deref())
    {
        let _ = writeln!(err, "effort {} not passed: {note}", e.as_str());
    }
    // An agent Orca lists no models for gets no `--model`: the start says so (it_2bee73ab1e).
    if launch.is_none() && plan.worker_model.is_none() && !plan.model.is_empty() {
        let _ = writeln!(
            err,
            "model {} not passed: {} offers no model choice",
            plan.model, plan.agent
        );
    }
    let from = plan
        .from
        .as_ref()
        .map_or_else(|| d.caller(), |h| h.as_str());
    let base = plan
        .base_branch
        .as_deref()
        .map(|b| remote_base(env, &plan.repo_path, b, err));
    let w = WorkerStart {
        agent: &plan.agent,
        model: plan.worker_model.as_deref(),
        effort: effort.as_deref().filter(|_| plan.pass_effort),
        from,
        repo_path: &plan.repo_path,
        placement: plan.placement,
        base_branch: base.as_deref(),
        name: &plan.name,
        task_title: &plan.task_title,
        spec_file: &spec,
    };
    let started = match &launch {
        None => {
            let sent_at = sent_at(env);
            orca_write::worker_start(&exe, &w, kill_after(env))
                .map(|r| (first_turn(&exe, r, w.agent, sent_at, until, err), None))
                .map_err(|e| {
                    let (reason, code, line, blocked) = with_blocked(e, &exe);
                    (
                        reason,
                        code,
                        format!("{line}{}", agent_note(w.agent, model)),
                        blocked,
                    )
                })
        }
        Some(l) => {
            let r = RoleStart {
                launch: l,
                place: Place::New(&w),
                dir: Path::new(&*plan.repo_path),
                from,
                spec_file: &spec,
            };
            role_start(&exe, &r, until, env, err).map(|(r, wt)| (r, Some(wt)))
        }
    };
    let _ = fs::remove_file(&spec);
    let (receipt, created_worktree) = match started {
        Ok(r) => r,
        Err((reason, code, line, blocked)) => {
            abort(reason, blocked.as_ref());
            let _ = writeln!(err, "{line}");
            return code;
        }
    };
    if let Some(wt) = &created_worktree
        && let Err(e) = crate::worker::record_created(&data, receipt.dispatch.as_str(), wt)
    {
        let _ = writeln!(
            err,
            "could not record worktree {} as created: {e}; remove it by hand once merged",
            scrub(wt)
        );
    }
    let state = state_note(&receipt.state, err);

    // 3. Record (R4.6); a transport loss is retried once with the same key (R4.9).
    let rec = StartReceipt {
        dispatch: receipt.dispatch,
        task: receipt.task,
        terminal: receipt.terminal,
        state,
        role: launch.and_then(|_| plan.role.clone()),
        created_worktree,
    };
    let Some(key) = record_key(&rec.dispatch) else {
        return internal(err);
    };
    let phase = || StartPhase::Record {
        lease: Some(plan.lease.clone()),
        receipt: rec.clone(),
    };
    let mut r = d.call(
        Method::Post,
        &path,
        &request(&key, cap, cause, once, phase()),
        false,
        err,
    );
    if matches!(r, Err(Local::Unreachable)) {
        r = d.call(
            Method::Post,
            &path,
            &request(&key, cap, cause, once, phase()),
            false,
            err,
        );
    }
    match r {
        Ok((h, b)) if (200..300).contains(&h.status) => {
            if global.json {
                let _ = out.write_all(b"{\"applied\":");
                let _ = out.write_all(&b);
                let _ = out.write_all(b",\"receipt\":");
                let _ = serde_json::to_writer(&mut *out, &rec);
                let _ = out.write_all(b"}\n");
            } else {
                let _ = writeln!(
                    out,
                    "started {}: {} {} worker {} dispatch {}",
                    s.id, plan.agent, plan.model, rec.terminal, rec.dispatch
                );
                if rec.created_worktree.is_some() {
                    let _ = writeln!(
                        out,
                        "role {}, worktree created; once merged: pernix worker rm-worktree {}",
                        plan.role.as_deref().unwrap_or_default(),
                        rec.dispatch
                    );
                }
            }
            0
        }
        r => {
            let (unavailable, full) = match &r {
                Ok((h, b)) => {
                    let _ = refused(h, b, Shape::Applied, global, out, err);
                    (
                        error_kind(b) == Some(ErrorKind::Unavailable),
                        rule_is(b, |r| {
                            matches!(r, RuleError::Preconditions(p)
                                if matches!(p.primary, PreFailure::CapacityFull { .. }))
                        }),
                    )
                }
                Err(_) => {
                    let _ = writeln!(err, "connection to pernixd lost");
                    (false, false)
                }
            };
            let restart = cause.map_or_else(String::new, |c| {
                format!(" --restart{}", flag_value("--cause", c))
            });
            // The limit was lowered after the check (D17): the retry needs `--force`, unless
            // the start already carries a capacity flag.
            let capacity = capacity_flags(s);
            let force = if full && capacity.is_empty() {
                " --force"
            } else {
                ""
            };
            let base = format!(
                "pernix item start {} --dispatch {} --task {} --handle {}",
                s.id, rec.dispatch, rec.task, rec.terminal
            );
            // The one-start choice rebuilds the same `OnceAgent`, so the record replays (D8).
            let choice = choice_flags(once);
            let retry = format!("{base}{choice}{restart}{capacity}{force}");
            let _ = writeln!(
                err,
                "worker started, not recorded: dispatch {} task {} terminal {}\nrecord it with: {retry}",
                rec.dispatch, rec.task, rec.terminal
            );
            if unavailable {
                let _ = writeln!(
                    err,
                    "or, while Orca does not show its worktree: {retry} --worktree <path> --agent {} --model {}",
                    plan.agent,
                    // The name the record phase stores for no model (`Core::start_record`).
                    model.unwrap_or("default")
                );
            }
            exit::Start::StartedNotRecorded.code()
        }
    }
}

/// The receipt's state, with a note for one that is not `ready`.
fn state_note(state: &str, err: &mut dyn Write) -> Box<str> {
    // Orca's own string: scrubbed before it is printed or echoed in `--json`.
    let state: Box<str> = scrub(state).into();
    // Recorded as started, never retried here (D3, R-3c).
    if &*state != "ready" {
        let _ = writeln!(
            err,
            "worker started, first turn not seen yet (state {state})"
        );
    }
    if &*state == "outcome_unknown" {
        let _ = writeln!(
            err,
            "worker start outcome unknown: the worker may not exist; \
             check orca orchestration worker-list before starting again"
        );
    }
    state
}

/// `pernix role start <id> <role>`: the Coordinator starts a role in its own worktree and Run.
pub fn run_role(
    s: &cli::RoleStart,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let quote = s.quote.as_deref();
    let once = match once_agent(s.use_agent, s.use_model, s.use_effort, quote, err) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let mut text = String::new();
    let read = if s.spec_file.as_os_str() == "-" {
        io::stdin().lock().read_to_string(&mut text)
    } else {
        fs::File::open(&s.spec_file).and_then(|mut f| f.read_to_string(&mut text))
    };
    if let Err(e) = read {
        let _ = writeln!(err, "{}: {e}", s.spec_file.display());
        return Local::Local.code();
    }
    // A failed `pernix spec render | pernix role start` pipes nothing.
    if text.trim().is_empty() {
        let _ = writeln!(err, "invalid value for '--spec-file': empty");
        return Local::Usage.code();
    }
    let (d, data) = match connect(global, env, err) {
        Ok(x) => x,
        Err(code) => return code,
    };

    // 1. Rights, the role's agent and the caller's worktree; nothing started on a refusal.
    // shortcut: these wire types have no fallible serialize path; an error would send an empty body the daemon rejects.
    let body = serde_json::to_vec(&RoleStartRequest {
        role: s.role,
        once: once.clone(),
    })
    .unwrap_or_default();
    let path = format!("/api/items/{}/role-start", s.id);
    let plan: RoleStartPlan = match d.call(Method::Post, &path, &body, true, err) {
        Ok((h, b)) if (200..300).contains(&h.status) => match serde_json::from_slice(&b) {
            Ok(p) => p,
            Err(_) => return internal(err),
        },
        Ok((h, b)) => return refused(&h, &b, Shape::Applied, global, out, err),
        Err(l) => return lost(err, l, &data, &d.listener),
    };

    // 2. Start in this process.
    let until = Instant::now() + ROLE_BUDGET;
    let Some(exe) = orca_write::orca_source(cfg!(feature = "fake"), env) else {
        let _ = writeln!(err, "orca not found: install Orca or put orca on PATH");
        return Local::Local.code();
    };
    // The experts' lines end the coordinator's text (R5.1); an unreadable file adds none (R5.4).
    if plan.experts_unread {
        let _ = writeln!(
            err,
            "experts of {} can't be read: started without expert lines",
            s.id
        );
    }
    if !plan.experts.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in &plan.experts {
        text.push_str(line);
    }
    let agent = plan.entry.agent.as_str();
    let model = plan.entry.model.as_ref().map(|m| m.as_str());
    let effort = plan.entry.effort.map(|e| out::name(&e));
    let launch = match launch_of(s.role, agent, model, effort.as_deref()) {
        Ok(l) => l,
        Err(e) => {
            let _ = writeln!(err, "{e}");
            return exit::Start::StartFailed.code();
        }
    };
    let spec = match prompt_file(&text) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(err, "prompt file: {e}");
            return Local::Local.code();
        }
    };
    let r = RoleStart {
        launch: &launch,
        place: Place::Own {
            wt: &plan.worktree,
            data: &data,
            item: s.id,
            role: s.role,
        },
        dir: Path::new(&*plan.worktree_path),
        from: plan
            .from
            .as_ref()
            .map_or_else(|| d.caller(), |h| h.as_str()),
        spec_file: &spec,
    };
    let started = role_start(&exe, &r, until, env, err);
    let _ = fs::remove_file(&spec);
    let receipt = match started {
        Ok((r, _)) => r,
        Err((_, code, line, _)) => {
            let _ = writeln!(err, "{line}");
            return code;
        }
    };
    let state = state_note(&receipt.state, err);
    let rec = StartReceipt {
        dispatch: receipt.dispatch,
        task: receipt.task,
        terminal: receipt.terminal,
        state,
        role: Some(s.role.as_str().into()),
        created_worktree: None,
    };

    // 3. A one-start agent goes into the item's history, once it runs.
    let recorded = once.is_none_or(|o| record_once(&d, s, o, &rec.dispatch, err));
    if global.json {
        let v = serde_json::json!({ "entry": plan.entry, "receipt": rec });
        let _ = writeln!(out, "{v}");
    } else {
        let _ = writeln!(
            out,
            "started {} for {}: {agent} {} {} worker {} dispatch {}",
            s.role.as_str(),
            s.id,
            model.unwrap_or("-"),
            effort.as_deref().unwrap_or("-"),
            rec.terminal,
            rec.dispatch
        );
    }
    if recorded {
        0
    } else {
        exit::Start::StartedNotRecorded.code()
    }
}

/// History of a one-start agent; a transport loss is retried once with the same key.
fn record_once(
    d: &Daemon<'_>,
    s: &cli::RoleStart,
    once: OnceAgent,
    dispatch: &DispatchId,
    err: &mut dyn Write,
) -> bool {
    let kind = CommandKind::SetRoleAgent {
        role: s.role,
        entry: Some(once.entry),
        quote: once.quote,
        once: true,
    };
    let body = serde_json::to_vec(&kind).unwrap_or_default();
    let path = format!("/api/items/{}/commands", s.id);
    let key = record_key(dispatch);
    let key = key.as_ref().map(|k| k.as_str());
    let mut post = || d.call_key(Method::Post, &path, &body, key, false, err);
    let mut r = post();
    if matches!(r, Err(Local::Unreachable)) {
        r = post();
    }
    match r {
        Ok((h, _)) if (200..300).contains(&h.status) => return true,
        Ok((h, b)) => {
            // On stderr with `--json` too: stdout holds the receipt.
            if out::refusal(err, &b, Shape::Applied).is_err() {
                let _ = writeln!(err, "internal: HTTP {} from pernixd", h.status);
            }
        }
        Err(_) => {
            let _ = writeln!(err, "connection to pernixd lost");
        }
    }
    let _ = writeln!(
        err,
        "{} started, its one-start agent is not in the item's history: do not start it again",
        s.role.as_str()
    );
    false
}

/// Fetches `origin <branch>` in `repo` and returns `origin/<branch>`, so the item's worktree
/// starts at the remote head, never a stale local branch (assignee-start R4.4). A failed fetch
/// keeps the local branch and says so.
fn remote_base(env: &Env, repo: &str, branch: &str, err: &mut dyn Write) -> String {
    use std::ffi::OsStr;
    let sock = std::env::var_os("SSH_AUTH_SOCK");
    let args = ["-C", repo, "fetch", "--quiet", "origin", branch].map(OsStr::new);
    let mut add = vec![("GIT_TERMINAL_PROMPT", OsStr::new("0"))];
    if let Some(s) = &sock {
        add.push(("SSH_AUTH_SOCK", s.as_os_str()));
    }
    let git =
        |args: &[&OsStr]| crate::spawn::run(crate::spawn::Prog::Git, args, &add, FETCH_KILL, env);
    let why = match git(&args) {
        Ok(o) if o.status.success() => {
            // Local commits the remote base leaves out: say so, the start still goes on.
            let range = format!("origin/{branch}..{branch}");
            let count = ["-C", repo, "rev-list", "--count", &range].map(OsStr::new);
            let ahead = git(&count).ok().filter(|o| o.status.success());
            let n = ahead.and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .parse::<u32>()
                    .ok()
            });
            if let Some(n @ 1..) = n {
                let _ = writeln!(
                    err,
                    "local {branch} has {n} commit(s) not on origin/{branch}: the worktree starts at origin/{branch} without them"
                );
            }
            return format!("origin/{branch}");
        }
        Ok(o) => String::from_utf8_lossy(o.stderr.trim_ascii()).into_owned(),
        Err(e) => e.to_string(),
    };
    let _ = writeln!(
        err,
        "git fetch origin {branch} failed ({}): basing the worktree on local {branch}",
        scrub(&why)
    );
    branch.to_owned()
}

/// The start lease (`pernix_engine::lease::START_LEASE`, 180 s) less 10 s for the record call.
const ROLE_BUDGET: Duration = Duration::from_secs(170);
/// A role start step needs at least this much of the budget, else it is not begun.
const STEP_MIN: Duration = Duration::from_secs(15);
/// Our kill of the idle wait comes this long after Orca's own `--timeout-ms`.
const MARGIN: Duration = Duration::from_secs(10);
/// Orca's wait for the agent's idle prompt (spike it_577f0dd62a, step 4).
const IDLE_WAIT: Duration = Duration::from_secs(60);
/// Orca's wait for the first turn in `worker-start`, as `orca_write::ORCA_WAIT_MS`.
const START_WAIT: Duration = Duration::from_secs(120);
/// Kill bound of each cleanup call after a failed step; steps leave two of them before `until`.
const UNDO_KILL: Duration = Duration::from_secs(10);

/// What a start types into its terminal: `cmd`, run as `agent` with `model`. `role` is set for a
/// role's launch; none for OpenCode's own agent with a model, a Spike with no role (D8).
struct Launch<'a> {
    role: Option<Role>,
    agent: &'a str,
    model: Option<&'a str>,
    cmd: String,
}

/// The role's launch: agent, model and effort, checked by the launch rules.
fn launch_of<'a>(
    role: Role,
    agent: &'a str,
    model: Option<&'a str>,
    effort: Option<&'a str>,
) -> Result<Launch<'a>, RoleError> {
    let l = RoleLaunch {
        role,
        agent,
        model,
        effort,
    };
    // Tests never read the live Orca's settings.
    let orca = (!cfg!(feature = "fake")).then(pernix_orca::Config::from_env);
    let cmd = role::launch_command(&l, orca.as_ref())?;
    Ok(Launch {
        role: Some(role),
        agent,
        model,
        cmd,
    })
}

/// The launch of a start with a terminal: a role's, or for OpenCode with a model its own agent
/// (D8). `None` keeps the single `worker-start` call.
fn launch_for<'a>(
    plan: &'a StartPlan,
    model: Option<&'a str>,
    effort: Option<&'a str>,
) -> Result<Option<Launch<'a>>, RoleError> {
    let agent = &*plan.agent;
    if plan.role.is_some() {
        return launch_of(Role::Coordinator, agent, model, effort).map(Some);
    }
    let Some(m) = model.filter(|_| agent == "opencode") else {
        return Ok(None);
    };
    let cmd = role::opencode_spike(m, effort, cfg!(windows))?;
    Ok(Some(Launch {
        role: None,
        agent,
        model: Some(m),
        cmd,
    }))
}

/// The agent and model of a failed Antigravity start (R6.5): its own refusal of a model shows in
/// its line only, so the line names both.
fn agent_note(agent: &str, model: Option<&str>) -> String {
    match model {
        Some(m) if agent == "antigravity" => format!(" (agent antigravity, model {m})"),
        _ => String::new(),
    }
}

/// Abort reason, exit code, the line, and the blocked answer of a failed `worker-start`.
type Failure = (StartAbort, u8, String, Option<Blocked>);

/// Where a role starts.
enum Place<'a> {
    /// A new worktree, created from these fields and removed when the start fails.
    New(&'a WorkerStart<'a>),
    /// The caller's own worktree (Orca id), never removed. `data` holds the role start record of
    /// `role` on `item`.
    Own {
        wt: &'a str,
        data: &'a Path,
        item: ItemId,
        role: AgentRole,
    },
}

struct RoleStart<'a> {
    launch: &'a Launch<'a>,
    place: Place<'a>,
    /// Where the role must be installed.
    dir: &'a Path,
    /// Caller terminal handle.
    from: &'a str,
    spec_file: &'a Path,
}

/// Two-step start (spike it_577f0dd62a section 3): role check, worktree, terminal running the role
/// launch `cmd`, idle wait, task, `worker-start --terminal`. Returns the receipt and the worktree
/// it ran in. A failure removes only what this start created, never with `--force`; after a
/// `worker-start` without an answer nothing is removed.
fn role_start(
    exe: &Path,
    r: &RoleStart<'_>,
    until: Instant,
    env: &Env,
    err: &mut dyn Write,
) -> Result<(orca_write::Receipt, Box<str>), Failure> {
    let fail = |line: String| {
        (
            StartAbort::Failed,
            exit::Start::StartFailed.code(),
            line,
            None,
        )
    };
    // Kill bound of the next step: at most `cap`, ending before the cleanup reserve at `until`.
    let left = |step: &str, cap: Duration| {
        let t = until
            .saturating_duration_since(Instant::now())
            .saturating_sub(2 * UNDO_KILL)
            .min(cap);
        (t >= STEP_MIN)
            .then_some(t)
            .ok_or_else(|| format!("{step} not begun: the start would run out of time"))
    };
    let text = |e: CallError| match e {
        CallError::NotFound => "orca not found".to_owned(),
        CallError::Timeout => "no answer from orca".to_owned(),
        CallError::Failed(m) | CallError::BadReceipt(m) => clip(&scrub(&m)).into_owned(),
    };

    // OpenCode with a model: its own list first, nothing created on a refusal (D9).
    if r.launch.agent == "opencode"
        && let Some(m) = r.launch.model
    {
        opencode_check::listed(m, r.dir, env).map_err(fail)?;
    }
    if let Some(role) = r.launch.role {
        role::check_role(role, r.launch.agent, r.dir, env).map_err(|e| fail(e.to_string()))?;
    }
    let wt: Box<str> = match r.place {
        Place::Own { wt, .. } => wt.into(),
        Place::New(w) => {
            let t = left("worktree create", ORCA_CALL_KILL).map_err(fail)?;
            orca_write::worktree_create(exe, w, t).map_err(|e| {
                let maybe = if orca_write::unknown_outcome(&e) {
                    " (it may exist: orca worktree list)"
                } else {
                    ""
                };
                fail(format!("worktree create failed{maybe}: {}", text(e)))
            })?
        }
    };
    let wts = scrub(&wt);
    let undo = |term: Option<&str>, task: Option<&TaskId>| {
        // Never past `until`: a call with no time left is skipped and reported as not done.
        let kill = || {
            until
                .saturating_duration_since(Instant::now())
                .min(UNDO_KILL)
        };
        let run = |f: &dyn Fn(Duration) -> bool| {
            let k = kill();
            !k.is_zero() && f(k)
        };
        let closed = term.is_none_or(|h| run(&|k| orca_worker::terminal_close(exe, h, k)));
        let close = match term {
            Some(h) if !closed => {
                format!("\nterminal {h} not closed: orca terminal close --terminal {h}")
            }
            _ => String::new(),
        };
        if matches!(r.place, Place::Own { .. }) {
            // Left ready in its own Run, the Coordinator would give the task to another worker.
            let Some(task) = task else { return close };
            let state = if run(&|k| orca_write::task_update_blocked(exe, task, k).is_ok()) {
                "blocked"
            } else {
                "left ready: do not start it"
            };
            return format!("{close}\ntask {task} {state}");
        }
        let rm = if run(&|k| orca_worker::worktree_rm(exe, &wt, false, k)) {
            format!("\nworktree {wts} removed")
        } else {
            format!("\nworktree {wts} kept: orca worktree rm --worktree \"id:{wts}\"")
        };
        close + &rm
    };
    let step = |name: &str, cap: Duration, term: Option<&str>, task: Option<&TaskId>| {
        left(name, cap).map_err(|e| fail(format!("{e}{}", undo(term, task))))
    };

    let t = step("terminal create", ORCA_CALL_KILL, None, None)?;
    let h = orca_write::terminal_create(exe, &wt, &r.launch.cmd, None, true, t).map_err(|e| {
        // A new worktree takes its terminals with it; in the caller's own one it stays.
        let maybe = if orca_write::unknown_outcome(&e) && matches!(r.place, Place::Own { .. }) {
            " (it may exist: orca terminal list)"
        } else {
            ""
        };
        fail(format!(
            "terminal create failed{maybe}: {}{}",
            text(e),
            undo(None, None)
        ))
    })?;
    let h = h.as_str();

    let t = step("idle wait", IDLE_WAIT + MARGIN, Some(h), None)?;
    match orca_write::terminal_wait(exe, h, (t - MARGIN).as_millis(), t) {
        // expert-agents D9a: opencode reports idle before its input box takes an Enter.
        Ok(None) => {
            orca_write::pause(r.launch.agent, || {
                std::thread::sleep(Duration::from_millis(100));
                false
            });
        }
        Ok(Some(why)) => {
            let _ = writeln!(
                err,
                "agent waits on a prompt in terminal {h} ({}): a person answers it there; Orca gives it the task once that is answered",
                scrub(&why)
            );
        }
        Err(e) => {
            let screen = left("terminal read", ORCA_CALL_KILL)
                .ok()
                .and_then(|t| orca_write::terminal_screen(exe, h, t))
                .map(|s| format!("\nscreen:\n{}", clip(&scrub(&s))))
                .unwrap_or_default();
            return Err(fail(format!(
                "agent not idle in terminal {h}{}: {}{screen}{}",
                agent_note(r.launch.agent, r.launch.model),
                text(e),
                undo(Some(h), None)
            )));
        }
    }

    let t = step("task-create", ORCA_CALL_KILL, Some(h), None)?;
    let task = orca_write::task_create(exe, r.spec_file, &[], t).map_err(|e| {
        let maybe = if orca_write::unknown_outcome(&e) {
            " (it may exist, do not start it: orca orchestration task-list --ready)"
        } else {
            ""
        };
        fail(format!(
            "task-create failed{maybe}: {}{}",
            text(e),
            undo(Some(h), None)
        ))
    })?;

    let t = step("worker-start", kill_after(env), Some(h), Some(&task))?;
    // As the single call Orca waits 120 s, less when the lease leaves less; our kill comes after.
    let wait = (t - MARGIN).min(START_WAIT).as_millis();
    // Before the call: the worker may run even when its answer never comes.
    if let Place::Own {
        data, item, role, ..
    } = r.place
        && let Err(e) = crate::worker::record_role(data, h, item, role)
    {
        let _ = writeln!(
            err,
            "could not record the role start: {e}; pernix worker sweep will close its terminal once its task is done"
        );
    }
    let sent_at = sent_at(env);
    match orca_write::worker_start_in(exe, &task, h, r.from, wait, t) {
        Ok(rc) => Ok((
            first_turn(exe, rc, r.launch.agent, sent_at, until, err),
            wt.clone(),
        )),
        // Killed by a signal before it answered: Orca may have started the worker too.
        Err(
            e @ (StartError::Timeout
            | StartError::BadReceipt(_)
            | StartError::Failed { code: None, .. }),
        ) => {
            let (reason, code, line, blocked) = with_own_terminal(with_blocked(e, exe), h);
            Err((
                reason,
                code,
                format!(
                    "{line}\nnothing removed: worktree {wts} terminal {h} task {task}; \
                     check orca orchestration worker-list before starting again"
                ),
                blocked,
            ))
        }
        Err(e) => {
            let (reason, code, line, blocked) = with_own_terminal(with_blocked(e, exe), h);
            if let Place::Own { data, .. } = r.place {
                let _ = fs::remove_file(crate::worker::role_record(data, h));
            }
            Err((
                reason,
                code,
                format!("{line}{}", undo(Some(h), Some(&task))),
                blocked,
            ))
        }
    }
}

/// `r`, its state changed and the next step told when its turn did not begin (D9a): the task is
/// never typed again here, a second send would run it twice.
fn first_turn(
    exe: &Path,
    mut r: orca_write::Receipt,
    agent: &str,
    sent_at: pernix_model::Millis,
    until: Instant,
    err: &mut dyn Write,
) -> orca_write::Receipt {
    let turn = orca_write::first_turn(exe, &r, agent, sent_at, until, || {
        std::thread::sleep(Duration::from_secs(1));
    });
    let h = r.terminal.as_str();
    let look = format!(
        "look at terminal {h} (orca terminal read --terminal {h} --screen): if the task text \
         stands in its input box, press Enter there. Do not start it again: the task would run twice"
    );
    let (state, line) = match turn {
        orca_write::Turn::Began => return r,
        orca_write::Turn::NotSent => (
            "not_sent",
            format!("task not sent: the agent sits idle and no turn began; {look}"),
        ),
        orca_write::Turn::Waiting(why) => (
            "waiting",
            format!(
                "task not sent yet: the agent waits on a prompt ({}); a person answers it, then {look}",
                scrub(&why)
            ),
        ),
        orca_write::Turn::Unseen => (
            "turn_unobserved",
            format!("first turn not seen: the task may not be sent; {look}"),
        ),
    };
    let _ = writeln!(err, "{line}");
    r.state = state.into();
    r
}

/// The time before a `worker-start` call; fake builds take `PERNIX_TEST_SENT_AT`, so a test
/// needs no 10 s wait for the first-turn rule.
fn sent_at(env: &Env) -> pernix_model::Millis {
    let test = env
        .pernix_test_sent_at
        .as_deref()
        .and_then(|v| v.to_str()?.parse().ok())
        .filter(|_| cfg!(feature = "fake"));
    test.map_or_else(crate::expert_ask::now, pernix_model::Millis)
}

/// Kill bound of the base fetch.
const FETCH_KILL: Duration = Duration::from_secs(60);

/// Kill bound: 150 s (D4); fake builds take `PERNIX_TEST_KILL_MS` for the timeout test.
fn kill_after(env: &Env) -> Duration {
    let test = env
        .pernix_test_kill_ms
        .as_deref()
        .and_then(|v| v.to_str()?.parse().ok())
        .filter(|_| cfg!(feature = "fake"));
    test.map_or(orca_write::KILL_AFTER, Duration::from_millis)
}

/// `temp_dir()/pernix-start-<16 hex>.md`, created new, owner-only (C10).
fn prompt_file(text: &str) -> io::Result<PathBuf> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|_| io::Error::other("no entropy"))?;
    let p = std::env::temp_dir().join(format!("pernix-start-{:016x}.md", u64::from_le_bytes(b)));
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&p)?;
    if let Err(e) = f.write_all(text.as_bytes()) {
        let _ = fs::remove_file(&p);
        return Err(e);
    }
    Ok(p)
}

/// A blocked start with no terminal in Orca's reply: the agent waits in `h`, the start's own
/// terminal (API-3), so the start-blocked line names it.
fn with_own_terminal(f: Failure, h: &str) -> Failure {
    let (reason, code, line, blocked) = f;
    let blocked = blocked.map(|b| Blocked {
        terminal: b
            .terminal
            .or_else(|| pernix_model::text::parse_handle(h).ok()),
        ..b
    });
    (reason, code, line, blocked)
}

/// [`failure`] with the blocked answer of the failed `worker-start`, if Orca gave one.
fn with_blocked(e: StartError, exe: &Path) -> Failure {
    let blocked = match &e {
        StartError::Failed { blocked, .. } => blocked.clone(),
        _ => None,
    };
    let (reason, code, line) = failure(e, exe);
    (reason, code, line, blocked)
}

/// Abort reason, exit code and the stderr line of a failed `worker-start` (D8, R5.1, R5.2).
fn failure(e: StartError, exe: &Path) -> (StartAbort, u8, String) {
    let failed = exit::Start::StartFailed.code();
    match e {
        StartError::NotFound => (
            StartAbort::OrcaMissing,
            Local::Local.code(),
            format!("orca not found: {}", exe.display()),
        ),
        StartError::Spawn(e) => (
            StartAbort::Failed,
            failed,
            format!("worker-start could not run: {e}"),
        ),
        StartError::Timeout => (
            StartAbort::Timeout,
            failed,
            "worker-start timed out; it may have started: check `orca orchestration worker-list`"
                .into(),
        ),
        StartError::Failed { error, .. } => (
            StartAbort::Failed,
            failed,
            clip(&scrub(&error)).into_owned(),
        ),
        StartError::BadReceipt(raw) => (
            StartAbort::BadReceipt,
            failed,
            format!(
                "worker-start receipt not understood: {}",
                clip(&scrub(&raw))
            ),
        ),
    }
}

fn error_kind(body: &[u8]) -> Option<ErrorKind> {
    let v: Value = serde_json::from_slice(body).ok()?;
    Error::deserialize(&v).ok().map(|e| e.kind)
}

/// Whether `body` is a rule refusal matching `f`.
fn rule_is(body: &[u8], f: impl Fn(&RuleError) -> bool) -> bool {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    Error::deserialize(&v).is_ok_and(|e| matches!(&e.detail, ErrorDetail::Rule(r) if f(r)))
}

/// `refused`, plus the request-start command when the caller may not spawn (R4.2).
fn start_refused(
    id: ItemId,
    head: &Head,
    body: &[u8],
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let code = refused(head, body, Shape::Start(id), global, out, err);
    let not_allowed = rule_is(body, |r| {
        matches!(
            r,
            RuleError::ActorNotAllowed {
                action: Action::Start,
                ..
            }
        )
    });
    if not_allowed && !global.json {
        let _ = writeln!(
            err,
            "ask for a start instead: pernix item request-start {id}"
        );
    }
    code
}

/// A check refusal; the lease refusal (`AssignmentOpen`) gets the C10 text. A restart check
/// refuses `AssignmentOpen` only for a lease.
#[allow(clippy::too_many_arguments, reason = "refusal plus the restart bit")]
fn check_refused(
    d: &Daemon<'_>,
    id: ItemId,
    restart: bool,
    once: Option<&OnceAgent>,
    head: &Head,
    body: &[u8],
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let open = rule_is(body, |r| matches!(r, RuleError::AssignmentOpen));
    if !open || global.json {
        let code = start_refused(id, head, body, global, out, err);
        let missing = rule_is(
            body,
            |r| matches!(r, RuleError::Preconditions(p) if p.primary == PreFailure::ModelMissing),
        );
        if missing && !global.json {
            model_fix(d, id, once, err);
        }
        if !global.json
            && out::unlinked(body, Shape::Start(id))
            && let Some(item) = get(d, &format!("/api/items/{id}"))
        {
            out::link_step(err, &item);
        }
        return code;
    }
    let assigned = !restart
        && d.call(Method::Get, &format!("/api/items/{id}"), &[], false, err)
            .ok()
            .filter(|(h, _)| h.status == 200)
            .and_then(|(_, b)| serde_json::from_slice::<Value>(&b).ok())
            .is_some_and(|it| {
                it["assignments"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|r| r["end"].is_null()))
            });
    let _ = if assigned {
        writeln!(err, "rule: {id} is already assigned")
    } else {
        writeln!(
            err,
            "rule: Start already in progress for {id} (another `pernix item start` holds it; \
             retry after it finishes or in 3 min)"
        )
    };
    exit::code(ErrorKind::Rule)
}

/// The JSON body of a 200 answer to `GET <path>`.
fn get(d: &Daemon<'_>, path: &str) -> Option<Value> {
    d.call(Method::Get, path, &[], false, &mut io::sink())
        .ok()
        .filter(|(h, _)| h.status == 200)
        .and_then(|(_, b)| serde_json::from_slice(&b).ok())
}

/// What Orca lists and the one edit that fixes a `ModelMissing` refusal (FD6 O2, R12.12). A
/// one-start choice is what the start checked: its fix is the flag to change in the same call.
fn model_fix(d: &Daemon<'_>, id: ItemId, once: Option<&OnceAgent>, err: &mut dyn Write) {
    let Some(m) = get(d, "/api/agents") else {
        return;
    };
    let (agent, model) = match once {
        Some(o) => (
            serde_json::json!(o.entry.agent.as_str()),
            serde_json::json!(o.entry.model.as_ref().map(|m| m.as_str())),
        ),
        None => {
            let Some(item) = get(d, &format!("/api/items/{id}")) else {
                return;
            };
            (item["agent"].clone(), item["model"].clone())
        }
    };
    let Some(l) = list_fix(&m, &agent, &model, err) else {
        return;
    };
    let (flag, first) = (l.flag, l.first.as_str());
    let fix = match once {
        None => format!("pernix item edit {id} --{flag} {first}"),
        Some(_) if l.empty => format!("drop --use-{flag}"),
        Some(_) if model.is_null() => format!("add --use-{flag} {first}"),
        Some(_) => format!("change to --use-{flag} {first}"),
    };
    let _ = writeln!(err, "fix: {fix}");
}

/// A refused item entry (`item role-agent`, `item edit`) for a `ModelMissing` fix: the command
/// up to its entry flags, the entry as the refused call sent it, and the agents Orca lists.
pub(crate) struct EntryFix {
    pub prefix: String,
    pub agents: Value,
    pub agent: Value,
    pub model: Value,
    /// `Null` where the command takes no effort.
    pub effort: Value,
    /// `Null` where the command takes no quote.
    pub quote: Value,
    /// `item edit`: print only the model to add or change (`Some(true)`: the call had no
    /// `--model`), so no later flag of the call is lost.
    pub delta: Option<bool>,
}

/// A `ModelMissing` refusal of an item's entry: the models or efforts Orca lists, and a fix line
/// with every flag of the refused call, the first listed value in place of the one it changes,
/// or for `item edit` only that flag.
pub(crate) fn entry_fix(f: &EntryFix, err: &mut dyn Write) {
    use std::fmt::Write as _;
    let Some(l) = list_fix(&f.agents, &f.agent, &f.model, err) else {
        return;
    };
    if l.empty {
        return;
    }
    if let Some(no_model) = f.delta {
        // The rule checks the item's stored effort, not the call's `--effort`: no edit line works.
        if l.flag == "effort" {
            return;
        }
        let verb = if no_model { "add" } else { "change to" };
        let _ = writeln!(err, "fix: {verb} --{} {}", l.flag, l.first);
        return;
    }
    let mut line = f.prefix.clone();
    let flags = [
        ("agent", &f.agent),
        ("model", &f.model),
        ("effort", &f.effort),
        ("quote", &f.quote),
    ];
    for (flag, v) in flags {
        let value = if flag == l.flag {
            Some(l.first.as_str())
        } else {
            v.as_str()
        };
        if let Some(value) = value {
            let mut b = Vec::new();
            crate::line::quote(&mut b, value);
            let _ = write!(line, " --{flag} {}", String::from_utf8_lossy(&b));
        }
    }
    let _ = writeln!(err, "fix: {line}");
}

/// The refusal is a `ModelMissing` one.
pub(crate) fn model_missing(body: &[u8]) -> bool {
    rule_is(
        body,
        |r| matches!(r, RuleError::Preconditions(p) if p.primary == PreFailure::ModelMissing),
    )
}

/// What `list_fix` prints: the flag the fix changes (`model` or `effort`), the first listed
/// value, and whether Orca lists none.
pub(crate) struct ListFix {
    flag: &'static str,
    first: String,
    empty: bool,
}

/// Prints the models Orca lists for `agent` (or the efforts for `model` when it is listed).
fn list_fix(agents: &Value, agent: &Value, model: &Value, err: &mut dyn Write) -> Option<ListFix> {
    let a = agents["agents"]
        .as_array()
        .and_then(|v| v.iter().find(|a| a["name"] == *agent))?;
    let models = a["models"].as_array().map_or(&[][..], Vec::as_slice);
    let strs = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|v| {
                v.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (line, effort, listed) = match models.iter().find(|x| x["id"] == *model) {
        None => (
            format!(
                "models Orca lists for {}",
                agent.as_str().unwrap_or_default()
            ),
            false,
            models
                .iter()
                .filter_map(|x| x["id"].as_str().map(str::to_owned))
                .collect(),
        ),
        Some(x) => (
            format!(
                "efforts Orca lists for {}",
                model.as_str().unwrap_or_default()
            ),
            true,
            strs(&x["efforts"]),
        ),
    };
    let first = listed.first().map_or("none", String::as_str);
    let all = if listed.is_empty() {
        "none".into()
    } else {
        listed.join(" ")
    };
    let _ = writeln!(err, "{line}: {all}");
    Some(ListFix {
        flag: if effort { "effort" } else { "model" },
        first: first.to_owned(),
        empty: listed.is_empty(),
    })
}

/// An error answer printed like other commands; returns its exit code.
fn refused(
    head: &Head,
    body: &[u8],
    shape: Shape,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    if !head.json {
        let _ = writeln!(err, "internal: HTTP {} from pernixd", head.status);
        return Local::Internal.code();
    }
    if global.json {
        let code = out::error(&mut io::sink(), body);
        let _ = out::json(out, body);
        return code.unwrap_or_else(|l| l.code());
    }
    out::refusal(err, body, shape).unwrap_or_else(|l| {
        let _ = writeln!(err, "internal: undecodable error body from pernixd");
        l.code()
    })
}

use crate::conn::lost;

fn internal(err: &mut dyn Write) -> u8 {
    let _ = writeln!(err, "internal: unexpected response from pernixd");
    Local::Internal.code()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_hides_token_runs_only() {
        // Built at runtime: no token-shaped literal in the source.
        let hex = "0f".repeat(32);
        let gh = format!("ghp_{}", "Ab1".repeat(12));
        let raw = format!(
            r#"{{"auth":"{hex}","gh":"{gh}","dispatchId":"ctx_000000000001","terminal":"term_00000000-0000-4000-8000-000000000001","path":"/h/u/seg-1"}}"#
        );
        let s = scrub(&raw);
        assert!(!s.contains(&hex) && !s.contains(&gh[4..]), "{s}");
        assert!(s.contains(r#""auth":"<redacted>""#), "{s}");
        assert!(s.contains(r#""gh":"<redacted>""#), "{s}");
        for keep in [
            "ctx_000000000001",
            "term_00000000-0000-4000-8000-000000000001",
            "/h/u/seg-1",
        ] {
            assert!(s.contains(keep), "{keep}: {s}");
        }
        assert_eq!(scrub(&"a".repeat(31)), "a".repeat(31));
        assert_eq!(scrub(""), "");
    }

    /// Review round 1 F4: `_` and `-` join a run, so a dashed or underscored token redacts.
    #[test]
    fn scrub_hides_dashed_tokens() {
        // Built at runtime: no token-shaped literal in the source.
        let dashed = ["Ab1x"; 10].join("-");
        let under = format!("sk_{}", "Zz9_".repeat(9));
        let s = scrub(&format!("a {dashed} b {under} c"));
        assert_eq!(s, "a <redacted> b <redacted> c");
    }

    /// Review round 2: a token straddling the 4 KiB cut shows no part of itself.
    #[test]
    fn token_at_the_cut_is_hidden() {
        // Built at runtime: no token-shaped literal in the source.
        let token = format!("{}{}", "Qw7-".repeat(5), "Er8_".repeat(5));
        assert_eq!(token.len(), 40);
        let echo = format!("{}{token}{}", " ".repeat(4080), " ".repeat(200));
        let exe = Path::new("/x");
        let failed = StartError::Failed {
            code: Some(1),
            error: echo.clone().into(),
            blocked: None,
        };
        for line in [
            failure(failed, exe).2,
            failure(StartError::BadReceipt(echo.into()), exe).2,
        ] {
            assert!(!line.contains("Qw7"), "{line}");
            assert!(line.ends_with("[truncated]"), "{line}");
        }
    }

    /// Review round 1 F4: a terminal handle and a bare uuid survive the scrub.
    #[test]
    fn scrub_keeps_handles_and_uuids() {
        let uuid = "00000000-0000-4000-8000-000000000001";
        let line = format!("residual: terminal term_{uuid}; id {uuid}");
        assert_eq!(scrub(&line), line);
    }

    /// Review round 1 F4: echoed Orca text is cut at 4 KiB (marked) before the scrub.
    #[test]
    fn echoed_orca_text_is_clipped() {
        let long = "x ".repeat(5000);
        let exe = Path::new("/x");
        let failed = StartError::Failed {
            code: Some(1),
            error: long.clone().into(),
            blocked: None,
        };
        for line in [
            failure(failed, exe).2,
            failure(StartError::BadReceipt(long.into()), exe).2,
        ] {
            assert!(line.len() < 4200, "{}", line.len());
            assert!(line.ends_with("[truncated]"), "{line}");
        }
        let short = StartError::Failed {
            code: Some(1),
            error: "short".into(),
            blocked: None,
        };
        assert_eq!(failure(short, exe).2, "short");
    }

    #[test]
    fn record_key_is_per_dispatch() {
        let d = pernix_model::text::parse_dispatch_id("ctx_000000000001").unwrap();
        assert_eq!(record_key(&d).unwrap().as_str(), "start-ctx_000000000001");
    }

    fn start(a: &[&str]) -> cli::Start {
        let argv = ["pernix", "item", "start", "it_0123456789"]
            .iter()
            .chain(a)
            .map(std::ffi::OsString::from);
        match cli::parse(argv).unwrap().cmd {
            cli::Cmd::Item(cli::Item::Start(s)) => s,
            other => panic!("{other:?}"),
        }
    }

    fn rule_body(r: RuleError) -> Vec<u8> {
        serde_json::to_vec(&Error {
            kind: ErrorKind::Rule,
            detail: ErrorDetail::Rule(std::borrow::Cow::Owned(r)),
            message: "refused",
        })
        .unwrap()
    }

    fn start_refusal(r: RuleError, json: bool) -> (u8, String) {
        let head = Head {
            status: 409,
            len: None,
            json: true,
        };
        let global = Global {
            json,
            data_dir: None,
            timeout: 30,
            key: None,
        };
        let id = ItemId::parse("it_0123456789").unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = start_refused(id, &head, &rule_body(r), &global, &mut out, &mut err);
        (code, String::from_utf8(err).unwrap())
    }

    #[test]
    fn not_allowed_refusal_names_request_start() {
        let na = |action| RuleError::ActorNotAllowed {
            role: pernix_model::Role::AS,
            action,
        };
        let (code, err) = start_refusal(na(Action::Start), false);
        assert_eq!(code, exit::code(ErrorKind::Rule));
        assert!(
            err.ends_with("pernix item request-start it_0123456789\n"),
            "{err}"
        );
        for (r, json) in [
            (na(Action::Start), true),
            (na(Action::Override), false),
            (RuleError::ItemTerminal, false),
        ] {
            let (_, err) = start_refusal(r, json);
            assert!(!err.contains("request-start"), "{err}");
        }
    }

    #[test]
    fn spawns_only_without_receipt_flags() {
        assert!(spawns(&start(&[])));
        assert!(spawns(&start(&["--capacity-override", "r"])));
        assert!(spawns(&start(&["--force", "--reason", "urgent"])));
        assert!(spawns(&start(&["--restart", "--cause", "terminal gone"])));
        assert!(!spawns(&start(&["--human"])));
        assert!(!spawns(&start(&["--dispatch", "ctx_000000000001"])));
        assert!(!spawns(&start(&["--model", "opus-5.5"])));
    }
}
