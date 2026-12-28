//! Orca writer (C9, ruling R-W): `orca orchestration worker-start`, and the spec DAG task verbs
//! `task-create`, `task-update --status blocked`, `task-list` (spec-engine C10), from the CLI only.
//! `pernixd` never links this crate, so the daemon cannot start workers (R8.1).

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pernix_model::Millis;
use pernix_model::text::{
    DispatchId, Handle, TaskId, parse_dispatch_id, parse_handle, parse_task_id,
};
use pernix_model::wire::Placement;
use pernix_rules::consult::{AgentRow, RowState};
use serde_json::Value;

use crate::Env;
use crate::spawn;

pub use crate::orca_worker::ORCA_CALL_KILL;

/// Orca's own wait for the first turn, passed as `--timeout-ms` (D4).
pub const ORCA_WAIT_MS: &str = "120000";
/// CLI hard kill: Orca's wait + 30 s (D4).
pub const KILL_AFTER: Duration = Duration::from_secs(150);

/// `worker-start` inputs (D2).
#[derive(Clone, Copy, Debug)]
pub struct WorkerStart<'a> {
    pub agent: &'a str,
    pub model: Option<&'a str>,
    /// Passed only together with `model`.
    pub effort: Option<&'a str>,
    /// Caller terminal handle.
    pub from: &'a str,
    pub repo_path: &'a str,
    pub placement: Placement,
    /// Passed only with [`Placement::NewChild`].
    pub base_branch: Option<&'a str>,
    pub name: &'a str,
    pub task_title: &'a str,
    pub spec_file: &'a Path,
}

/// A parsed `worker-start` receipt (D3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub dispatch: DispatchId,
    pub task: TaskId,
    /// `ready` = first turn seen; anything else is still a started dispatch.
    pub state: Box<str>,
    pub terminal: Handle,
}

/// A failed `worker-start` whose agent waited: Orca's `blockedReason`, and the terminal and
/// dispatch of that start when Orca gives them.
#[derive(Clone, Debug)]
pub struct Blocked {
    pub reason: Box<str>,
    pub terminal: Option<Handle>,
    pub dispatch: Option<DispatchId>,
}

#[derive(Debug)]
pub enum StartError {
    NotFound,
    Spawn(io::Error),
    Timeout,
    /// Non-zero exit or `ok` not `true`. `error`: the CLI lines from Orca's failure fields, else
    /// the raw output (see `failure`). Scrub before printing. `blocked`: Orca's answer that the
    /// agent waited (wait-permission D13).
    Failed {
        code: Option<i32>,
        error: Box<str>,
        blocked: Option<Blocked>,
    },
    /// Exit 0, `ok: true`, receipt failed the shape check: the raw stdout. Scrub before printing.
    BadReceipt(Box<str>),
}

/// The `orca` to run (D7): fake builds take only an absolute `PERNIX_TEST_ORCA` and never read
/// `PATH` or app paths; normal builds resolve like the reader and ignore the injection.
pub fn orca_source(fake: bool, env: &Env) -> Option<PathBuf> {
    if fake {
        return env
            .pernix_test_orca
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
    }
    pernix_orca::resolve_cli(env.path.as_deref(), env.home.as_deref())
}

/// `worker-start` argv (D2), without the program name.
pub fn argv(w: &WorkerStart<'_>) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::with_capacity(24);
    let mut push = |k: &str, v: &OsStr| {
        a.push(k.into());
        a.push(v.into());
    };
    push("orchestration", OsStr::new("worker-start"));
    push("--spec-file", w.spec_file.as_os_str());
    push("--agent", w.agent.as_ref());
    if let Some(m) = w.model {
        push("--model", m.as_ref());
        if let Some(e) = w.effort {
            push("--effort", e.as_ref());
        }
    }
    match w.placement {
        Placement::NewChild => {
            push("--worktree", "new-child".as_ref());
            if let Some(b) = w.base_branch {
                push("--base-branch", b.as_ref());
            }
        }
        Placement::NewTopLevel => push("--worktree", "new-top-level".as_ref()),
    }
    push("--repo", format!("path:{}", w.repo_path).as_ref());
    push("--name", w.name.as_ref());
    push("--task-title", w.task_title.as_ref());
    push("--from", w.from.as_ref());
    push("--timeout-ms", ORCA_WAIT_MS.as_ref());
    a.push("--json".into());
    a
}

/// Runs `worker-start` (caller env inherited, R4.5) and checks the receipt (D3).
pub fn worker_start(
    exe: &Path,
    args: &WorkerStart<'_>,
    timeout: Duration,
) -> Result<Receipt, StartError> {
    start_argv(exe, &argv(args), timeout)
}

/// Step 6 of a role start: `worker-start --task <t> --terminal <h>`, Orca waiting `wait_ms` for
/// the first turn. Same receipt as [`worker_start`].
pub fn worker_start_in(
    exe: &Path,
    task: &TaskId,
    terminal: &str,
    from: &str,
    wait_ms: u128,
    timeout: Duration,
) -> Result<Receipt, StartError> {
    let wait = wait_ms.to_string();
    let argv = [
        "orchestration",
        "worker-start",
        "--task",
        task.as_str(),
        "--terminal",
        terminal,
        "--from",
        from,
        "--timeout-ms",
        &wait,
        "--json",
    ]
    .map(OsString::from);
    start_argv(exe, &argv, timeout)
}

fn start_argv(exe: &Path, argv: &[OsString], timeout: Duration) -> Result<Receipt, StartError> {
    let refs: Vec<&OsStr> = argv.iter().map(OsString::as_os_str).collect();
    let out = spawn::run_inherit(exe, &refs, timeout).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => StartError::NotFound,
        io::ErrorKind::TimedOut => StartError::Timeout,
        _ => StartError::Spawn(e),
    })?;
    let env: Option<Value> = serde_json::from_slice(&out.stdout).ok();
    let ok = env.as_ref().and_then(|v| v["ok"].as_bool()) == Some(true);
    if !out.status.success() || !ok {
        return Err(StartError::Failed {
            code: out.status.code(),
            error: failure(out.status.code(), env.as_ref(), &out.stdout, &out.stderr),
            blocked: env.as_ref().and_then(blocked_of),
        });
    }
    let r = env.as_ref().map(|v| &v["result"]);
    let field = |k: &str| r.and_then(|r| r[k].as_str());
    let parsed = (|| {
        Some(Receipt {
            dispatch: parse_dispatch_id(field("dispatchId")?).ok()?,
            task: parse_task_id(field("taskId")?).ok()?,
            state: field("state")?.into(),
            terminal: parse_handle(field("terminal")?).ok()?,
        })
    })();
    parsed.ok_or_else(|| StartError::BadReceipt(String::from_utf8_lossy(&out.stdout).into()))
}

/// Orca's `blockedReason` in a reply, where Orca puts it (`terminal_wait` and `blocked_of` read it).
fn blocked_reason(v: &Value) -> Option<&str> {
    [
        "/result/wait/blockedReason",
        "/result/blockedReason",
        "/error/blockedReason",
        "/blockedReason",
    ]
    .iter()
    .find_map(|p| v.pointer(p).and_then(Value::as_str))
}

/// The `blockedReason` of a failed `worker-start` reply, read where `terminal_wait` reads it.
/// No `result.terminal`: the `terminal <handle>` entry of `residualResources` (`result.*`, else
/// the top-level key, as `failure` reads it).
fn blocked_of(v: &Value) -> Option<Blocked> {
    let reason = blocked_reason(v)?;
    let residual = || {
        let rs = v
            .pointer("/result/residualResources")
            .or_else(|| v.get("residualResources"));
        rs.and_then(Value::as_array)?
            .iter()
            .find_map(|r| r.as_str()?.strip_prefix("terminal "))
    };
    Some(Blocked {
        reason: reason.into(),
        terminal: v
            .pointer("/result/terminal")
            .and_then(Value::as_str)
            .or_else(residual)
            .and_then(|s| parse_handle(s).ok()),
        dispatch: v
            .pointer("/result/dispatchId")
            .and_then(Value::as_str)
            .and_then(|s| parse_dispatch_id(s).ok()),
    })
}

/// Orca's failure as lines: `worker-start failed at <failedStage>: <lastError>`, Orca's
/// `effects`, one `residual: <entry>` per residual resource (`result.*` of Orca 1.4.278, else
/// the top-level keys); the raw output when none is present (D3).
fn failure(code: Option<i32>, env: Option<&Value>, stdout: &[u8], stderr: &[u8]) -> Box<str> {
    let get = |k: &str| {
        env.and_then(|v| v.get("result").and_then(|r| r.get(k)).or_else(|| v.get(k)))
            .filter(|x| !x.is_null())
    };
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    let stage = get("failedStage").or_else(|| get("stage"));
    let error = get("lastError").or_else(|| get("error"));
    let mut lines = Vec::new();
    if stage.is_some() || error.is_some() {
        lines.push(format!(
            "worker-start failed at {}: {}",
            stage.map_or_else(|| "unknown stage".into(), text),
            error.map_or_else(|| "no error given".into(), text)
        ));
    }
    if let Some(e) = get("effects") {
        lines.push(format!("effects: {e}"));
    }
    match get("residualResources") {
        Some(Value::Array(rs)) => lines.extend(rs.iter().map(|r| format!("residual: {}", text(r)))),
        Some(r) => lines.push(format!("residual: {}", text(r))),
        None => {}
    }
    if !lines.is_empty() {
        return lines.join("\n").into();
    }
    let raw = if stdout.trim_ascii().is_empty() {
        stderr
    } else {
        stdout
    };
    let code = code.map_or_else(|| "signal".into(), |c| c.to_string());
    format!(
        "worker-start failed (exit {code}): {}",
        String::from_utf8_lossy(raw.trim_ascii())
    )
    .into()
}

/// A failed Orca call. `Failed` and `BadReceipt` hold Orca's text: scrub before printing.
#[derive(Debug)]
pub enum CallError {
    NotFound,
    Timeout,
    Failed(Box<str>),
    /// Exit 0 without a refusal, but no readable receipt: the call may have done its work.
    BadReceipt(Box<str>),
}

/// The Orca write may have happened: the child timed out, was killed by a signal (Ctrl-C) or
/// answered with an unreadable receipt.
/// shortcut: a signal is read from [`orca_json`]'s `exit signal:` text; a typed variant is the
/// upgrade if that text changes.
pub(crate) fn unknown_outcome(e: &CallError) -> bool {
    match e {
        CallError::Timeout | CallError::BadReceipt(_) => true,
        CallError::Failed(m) => m.starts_with("exit signal:"),
        CallError::NotFound => false,
    }
}

/// Runs `orca <args>` (caller env, stdin null, killed at `timeout`): the JSON envelope of a
/// zero exit whose `ok` is not `false`.
pub(crate) fn orca_json(
    exe: &Path,
    args: &[&OsStr],
    timeout: Duration,
) -> Result<Value, CallError> {
    let out = spawn::run_inherit(exe, args, timeout).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => CallError::NotFound,
        io::ErrorKind::TimedOut => CallError::Timeout,
        _ => CallError::Failed(format!("could not run orca: {e}").into()),
    })?;
    let env: Option<Value> = serde_json::from_slice(&out.stdout).ok();
    let ok = env.as_ref().and_then(|v| v["ok"].as_bool()) != Some(false);
    if out.status.success()
        && ok
        && let Some(v) = env
    {
        return Ok(v);
    }
    let unreadable = out.status.success() && env.is_none();
    let msg = env.as_ref().and_then(|v| {
        v.pointer("/error/message")
            .or_else(|| v.get("error"))
            .map(|e| e.as_str().map_or_else(|| e.to_string(), str::to_owned))
    });
    let raw = if out.stdout.trim_ascii().is_empty() {
        &out.stderr
    } else {
        &out.stdout
    };
    let code = out
        .status
        .code()
        .map_or_else(|| "signal".into(), |c| c.to_string());
    let text = msg
        .unwrap_or_else(|| format!("exit {code}: {}", String::from_utf8_lossy(raw.trim_ascii())))
        .into();
    Err(if unreadable {
        CallError::BadReceipt(text)
    } else {
        CallError::Failed(text)
    })
}

/// `task-create` argv (C10), without the program name.
pub fn task_create_argv(spec_file: &Path, deps: &[TaskId]) -> Vec<OsString> {
    let mut a: Vec<OsString> = vec![
        "orchestration".into(),
        "task-create".into(),
        "--spec-file".into(),
        spec_file.into(),
    ];
    if !deps.is_empty() {
        a.push("--deps".into());
        // shortcut: task ids always serialize; an error would send `[]`, which Orca refuses or ignores.
        a.push(serde_json::to_string(deps).unwrap_or_default().into());
    }
    a.push("--json".into());
    a
}

/// `orchestration task-create --spec-file <f> [--deps <json>] --json`; the id ladder of the old
/// script: `.result.taskId // .result.task.id // .task.id // .result.id // .id`.
pub fn task_create(
    exe: &Path,
    spec_file: &Path,
    deps: &[TaskId],
    timeout: Duration,
) -> Result<TaskId, CallError> {
    let argv = task_create_argv(spec_file, deps);
    let refs: Vec<&OsStr> = argv.iter().map(OsString::as_os_str).collect();
    let v = orca_json(exe, &refs, timeout)?;
    [
        "/result/taskId",
        "/result/task/id",
        "/task/id",
        "/result/id",
        "/id",
    ]
    .iter()
    .find_map(|p| v.pointer(p).and_then(Value::as_str))
    .and_then(|s| parse_task_id(s).ok())
    .ok_or_else(|| CallError::BadReceipt(format!("task-create receipt has no task id: {v}").into()))
}

/// Step 2 of a role start: `worktree create`; returns the new worktree's Orca id.
pub fn worktree_create(
    exe: &Path,
    w: &WorkerStart<'_>,
    timeout: Duration,
) -> Result<Box<str>, CallError> {
    let repo = format!("path:{}", w.repo_path);
    let mut a = vec!["worktree", "create", "--repo", &repo, "--name", w.name];
    match (w.placement, w.base_branch) {
        (Placement::NewChild, Some(b)) => a.extend(["--base-branch", b]),
        (Placement::NewChild, None) => {}
        (Placement::NewTopLevel, _) => a.push("--no-parent"),
    }
    a.push("--json");
    let a: Vec<&OsStr> = a.into_iter().map(OsStr::new).collect();
    let v = orca_json(exe, &a, timeout)?;
    ["/result/worktree/id", "/result/id", "/worktree/id"]
        .iter()
        .find_map(|p| v.pointer(p).and_then(Value::as_str))
        .map(Into::into)
        .ok_or_else(|| {
            CallError::BadReceipt(format!("worktree create gave no worktree id: {v}").into())
        })
}

/// Step 3: a terminal in worktree `id` running `command`; returns its handle. `keep_open`: a
/// role stays when the caller, itself maybe an Orca worker, closes; an expert's terminal closes
/// with its asker (experts D2). `title`: the tab title, if any.
pub fn terminal_create(
    exe: &Path,
    worktree: &str,
    command: &str,
    title: Option<&str>,
    keep_open: bool,
    timeout: Duration,
) -> Result<Handle, CallError> {
    let wt = format!("id:{worktree}");
    let mut a = vec!["terminal", "create", "--worktree", &wt];
    if let Some(t) = title {
        a.extend(["--title", t]);
    }
    a.extend(["--command", command]);
    if keep_open {
        a.push("--keep-open");
    }
    a.push("--json");
    let a: Vec<&OsStr> = a.into_iter().map(OsStr::new).collect();
    let v = orca_json(exe, &a, timeout)?;
    v.pointer("/result/terminal/handle")
        .and_then(Value::as_str)
        .and_then(|s| parse_handle(s).ok())
        .ok_or_else(|| CallError::BadReceipt(format!("terminal create gave no handle: {v}").into()))
}

/// Step 4: `terminal wait --for tui-idle`. `Ok(Some(reason))`: a prompt blocks the agent
/// (`blockedReason`), Orca types the task in once it is answered.
pub fn terminal_wait(
    exe: &Path,
    handle: &str,
    wait_ms: u128,
    timeout: Duration,
) -> Result<Option<Box<str>>, CallError> {
    let ms = wait_ms.to_string();
    let a = [
        "terminal",
        "wait",
        "--terminal",
        handle,
        "--for",
        "tui-idle",
        "--timeout-ms",
        &ms,
        "--json",
    ];
    match orca_json(exe, &a.map(OsStr::new), timeout) {
        Ok(v) => Ok(blocked_reason(&v).map(Into::into)),
        // orca_json gives a non-zero exit as `exit <code>: <stdout>`: the answer is that stdout.
        Err(CallError::Failed(raw)) => match raw
            .split_once(": ")
            .and_then(|(_, body)| serde_json::from_str::<Value>(body).ok())
            .as_ref()
            .and_then(blocked_reason)
            .map(Into::into)
        {
            Some(r) => Ok(Some(r)),
            None => Err(CallError::Failed(raw)),
        },
        Err(e) => Err(e),
    }
}

/// The terminal's screen, for the error of a failed wait.
pub fn terminal_screen(exe: &Path, handle: &str, timeout: Duration) -> Option<String> {
    let a = [
        "terminal",
        "read",
        "--terminal",
        handle,
        "--screen",
        "--json",
    ];
    let v = orca_json(exe, &a.map(OsStr::new), timeout).ok()?;
    Some(
        ["/result/screen", "/result/text", "/result/output"]
            .iter()
            .find_map(|p| v.pointer(p).and_then(Value::as_str))
            .map_or_else(|| v["result"].to_string(), str::to_owned),
    )
}

/// `orchestration task-update --id <t> --status blocked --json`.
pub fn task_update_blocked(exe: &Path, task: &TaskId, timeout: Duration) -> Result<(), CallError> {
    let args = [
        "orchestration",
        "task-update",
        "--id",
        task.as_str(),
        "--status",
        "blocked",
        "--json",
    ]
    .map(OsStr::new);
    orca_json(exe, &args, timeout).map(drop)
}

/// `orchestration task-list --json`: every object with a task `id` and a `status` string, as the
/// old jq `.. | objects | select(.id and .status)`.
pub fn task_list(exe: &Path, timeout: Duration) -> Result<HashMap<TaskId, Box<str>>, CallError> {
    let args = ["orchestration", "task-list", "--json"].map(OsStr::new);
    let v = orca_json(exe, &args, timeout)?;
    let mut out = HashMap::new();
    let mut stack = vec![&v];
    while let Some(v) = stack.pop() {
        match v {
            Value::Object(m) => {
                if let (Some(id), Some(st)) = (
                    m.get("id").and_then(Value::as_str),
                    m.get("status").and_then(Value::as_str),
                ) && let Ok(t) = parse_task_id(id)
                {
                    out.insert(t, st.into());
                }
                stack.extend(m.values());
            }
            Value::Array(a) => stack.extend(a),
            _ => {}
        }
    }
    Ok(out)
}

// ---- D9a: the first question, shared with role start ----

/// The pause a fresh terminal of `agent` takes after idle, before its first question. No signal
/// says the input box takes text: opencode reports idle and its boot row before the box is
/// ready, and a question sent then is lost. Zero in `fake` builds: no fixed waits in tests.
pub(crate) fn settle(agent: &str) -> Duration {
    crate::role::expert_agent(agent)
        .filter(|_| !cfg!(feature = "fake"))
        .map_or(Duration::ZERO, |a| a.settle)
}

/// The fields of a `worktree ps` agent row the turn rule reads.
pub(crate) struct Row {
    pub(crate) state: String,
    address: String,
    pub(crate) started: i64,
    pub(crate) last: String,
    /// The text of the agent's turn: empty before its first turn, missing in an older Orca.
    prompt: Option<String>,
    kind: Option<String>,
    message: Option<String>,
    /// Orca's id of the worktree the agent's row is listed under.
    pub(crate) worktree: Option<String>,
}

impl Row {
    pub(crate) fn rule(&self) -> AgentRow<'_> {
        AgentRow {
            address: &self.address,
            state: RowState::parse(&self.state),
            state_started_at: Millis(self.started),
            last_assistant_message: &self.last,
            program_kind: self.kind.as_deref(),
            program_message: self.message.as_deref(),
        }
    }
}

/// The `orca worktree ps --json` agent row of terminal `h`; None when absent or unread.
pub(crate) fn ps_row(exe: &Path, h: &str) -> Option<Row> {
    let v = orca_json(
        exe,
        &["worktree", "ps", "--json"].map(OsStr::new),
        ORCA_CALL_KILL,
    )
    .ok()?;
    let rows = v.pointer("/result/worktrees")?.as_array()?;
    let (w, a) = rows.iter().find_map(|w| {
        let a = w["agents"].as_array()?.iter().find(|a| a["address"] == h)?;
        Some((w, a))
    })?;
    let s = |k: &str| a[k].as_str().map(str::to_owned);
    Some(Row {
        state: s("state")?,
        address: h.to_owned(),
        started: a["stateStartedAt"].as_i64().unwrap_or(0),
        last: s("lastAssistantMessage").unwrap_or_default(),
        prompt: s("prompt"),
        kind: a
            .pointer("/programStatus/kind")
            .and_then(Value::as_str)
            .map(Into::into),
        message: a
            .pointer("/programStatus/message")
            .and_then(Value::as_str)
            .map(Into::into),
        worktree: w["worktreeId"].as_str().map(str::to_owned),
    })
}

/// The turn has not begun: the row is still the `done` from before the send at `sent_at`.
pub(crate) fn old_done(row: &Row, sent_at: Millis) -> bool {
    row.state == "done" && row.started <= sent_at.0
}

/// Orca's own wait for the expert's idle prompt, and our kill after it.
pub(crate) const IDLE_MS: u128 = 60_000;
/// The shortest bounded idle wait near `--wait` (review R2-6).
pub(crate) const IDLE_MIN_MS: u128 = 5_000;
/// A turn not begun this long after the send may be a lost question.
pub(crate) const LOST_AFTER_MS: i64 = 10_000;
/// The kill of a `terminal wait` call: its own timeout plus this.
pub(crate) const IDLE_KILL_MARGIN: Duration = Duration::from_secs(10);

/// The [`settle`] pause of `agent`, in steps of the caller's `sleep`, which returns true when the
/// caller is gone; then this returns true at once.
pub(crate) fn pause(agent: &str, mut sleep: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + settle(agent);
    while Instant::now() < until {
        if sleep() {
            return true;
        }
    }
    false
}

pub(crate) enum Lost {
    Yes,
    /// The idle wait names a `blockedReason`: `waiting` as expert-agents D9.
    Waiting(String),
    No,
}

/// The question sent at `sent_at` got lost when, in this order, more than 10 s have passed by
/// `now`, Orca says the agent is idle and nothing blocks it, and its row read again is still an
/// `not_begun` (an old `done` for a reused terminal). Anything unread or unclear goes on.
/// `until`: the caller's `--wait` deadline.
pub(crate) fn lost(
    exe: &Path,
    h: &str,
    sent_at: Millis,
    now: Millis,
    until: Instant,
    not_begun: impl Fn(&Row) -> bool,
) -> Lost {
    if now.0 - sent_at.0 <= LOST_AFTER_MS {
        return Lost::No;
    }
    let left = until.saturating_duration_since(Instant::now()).as_millis();
    let ms = left.clamp(IDLE_MIN_MS, IDLE_MS);
    let kill = Duration::from_millis(u64::try_from(ms).unwrap_or(u64::MAX)) + IDLE_KILL_MARGIN;
    match terminal_wait(exe, h, ms, kill) {
        Ok(None) => {}
        Ok(Some(why)) => return Lost::Waiting(why.into()),
        Err(_) => return Lost::No,
    }
    match ps_row(exe, h) {
        Some(row) if not_begun(&row) => Lost::Yes,
        _ => Lost::No,
    }
}

/// Whether the agent of a new terminal has not begun its first turn: `done` with an empty prompt.
/// The terminal is new on both start paths, so its boot `done` may come after the send. None when
/// the row has no prompt (an older Orca): unknown, never `not_sent`.
fn fresh_idle(row: &Row) -> Option<bool> {
    if row.state != "done" {
        return Some(false);
    }
    row.prompt.as_deref().map(str::is_empty)
}

/// What came of a `ready` start, read with the D9a rule.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Began,
    /// The agent sat idle with no turn begun: the task was not sent.
    NotSent,
    /// A prompt blocks the agent (`blockedReason`).
    Waiting(String),
    /// Not known by `until`, or the agent's row was not readable.
    Unseen,
}

/// Whether the turn of the `ready` start `r` of `agent` began. Orca says `ready` also when it
/// cannot watch the agent's turn start, and its concise receipt does not say so: for an agent
/// with a settle pause (opencode, D9a) the row is read with the D9a rule ([`lost`], [`fresh_idle`])
/// until `until`, `sleep` between reads; every other agent's `ready` stands. `sent_at`: the time
/// before the call. Never types: a second send could run the task twice.
pub(crate) fn first_turn(
    exe: &Path,
    r: &Receipt,
    agent: &str,
    sent_at: Millis,
    until: Instant,
    mut sleep: impl FnMut(),
) -> Turn {
    // The table's own value: `settle` is zero in `fake` builds.
    let unwatched = crate::role::expert_agent(agent).is_some_and(|a| !a.settle.is_zero());
    if &*r.state != "ready" || !unwatched {
        return Turn::Began;
    }
    let h = r.terminal.as_str();
    loop {
        let Some(row) = ps_row(exe, h) else {
            return Turn::Unseen;
        };
        match fresh_idle(&row) {
            None => return Turn::Unseen,
            Some(false) => return Turn::Began,
            Some(true) => {}
        }
        // `lost` waits at least `IDLE_MIN_MS`, then reads a row: too near `until` it would end past
        // it, and past the start lease (review F1).
        let need = Duration::from_millis(IDLE_MIN_MS as u64) + IDLE_KILL_MARGIN + ORCA_CALL_KILL;
        if until.saturating_duration_since(Instant::now()) < need {
            return Turn::Unseen;
        }
        let now = crate::expert_ask::now();
        match lost(exe, h, sent_at, now, until, |r| fresh_idle(r) == Some(true)) {
            Lost::Yes => return Turn::NotSent,
            Lost::Waiting(why) => return Turn::Waiting(why),
            Lost::No => {}
        }
        if Instant::now() >= until {
            return Turn::Unseen;
        }
        sleep();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Scratch;
    use std::fs;
    use std::time::Instant;

    const TERM: &str = "term_00000000-0000-4000-8000-000000000001";

    struct Fake {
        dir: Scratch,
        exe: PathBuf,
        spec: PathBuf,
    }

    /// `fake-orca` linked or copied to a scratch dir as `orca`, answering `key` with `fixture` / `code`.
    fn fake(fixture: &str, code: u8, extra: &str) -> Fake {
        // First, so the guard removes the dir when a later step panics.
        let dir = Scratch::new("orca-write");
        let name = format!("fake-orca{}", std::env::consts::EXE_SUFFIX);
        let built = std::env::current_exe()
            .unwrap()
            .ancestors()
            .skip(1)
            .map(|d| d.join(&name))
            .find(|p| p.is_file())
            .expect(
                "fake-orca not built: cargo build -p pernix-orca --features fake --bin fake-orca",
            );
        let exe = dir.join(format!("orca{}", std::env::consts::EXE_SUFFIX));
        // Hard link, not copy: a parallel test's fork inheriting the copy's write fd makes exec fail
        // with ETXTBSY. Not on macOS: it SIGKILLs some execs of a file that other threads link and
        // unlink, and its copy is a clone without a write fd.
        let _ = fs::remove_file(&exe); // a stale link must not become a copy onto itself
        let copy = || fs::copy(&built, &exe).map(drop);
        if cfg!(target_os = "macos") {
            copy()
        } else {
            fs::hard_link(&built, &exe).or_else(|_| copy())
        }
        .unwrap();
        let spec = dir.join("spec.md");
        fs::write(&spec, "prompt").unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/orca/worker-start")
            .join(fixture);
        let key = argv(&start(&spec))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
            .replace(&*spec.to_string_lossy(), "@SPEC");
        fs::write(
            dir.join("fake-orca.cfg"),
            format!("{extra}{key}\t{}\t{code}\n", fixture.display()),
        )
        .unwrap();
        Fake { dir, exe, spec }
    }

    fn start(spec: &Path) -> WorkerStart<'_> {
        WorkerStart {
            agent: "claude",
            model: Some("opus-5.5"),
            effort: Some("high"),
            from: TERM,
            repo_path: "/repo",
            placement: Placement::NewChild,
            base_branch: Some("main"),
            name: "a1-1",
            task_title: "a1 Do the thing",
            spec_file: spec,
        }
    }

    fn run(f: &Fake) -> Result<Receipt, StartError> {
        worker_start(&f.exe, &start(&f.spec), Duration::from_secs(20))
    }

    fn log(f: &Fake) -> String {
        fs::read_to_string(f.dir.join("fake-orca.log")).unwrap()
    }

    /// wait-permission D13: a reply that names a blocked wait gives its reason, terminal and
    /// dispatch; a reply without one gives none.
    #[test]
    fn blocked_of_reads_reason_terminal_and_dispatch() {
        let v = serde_json::json!({"result": {
            "wait": {"blockedReason": "agent-trust-workspace"},
            "terminal": TERM,
            "dispatchId": "ctx_000000000001",
        }});
        let b = blocked_of(&v).unwrap();
        assert_eq!(&*b.reason, "agent-trust-workspace");
        assert_eq!(b.terminal.unwrap().as_str(), TERM);
        assert_eq!(b.dispatch.unwrap().as_str(), "ctx_000000000001");
        assert!(blocked_of(&serde_json::json!({"ok": false, "error": "x"})).is_none());
    }

    /// Review round 2 API-2 (R4.1): a failed reply without `result.terminal`, as the recorded
    /// sample, gives the terminal of its `residualResources`, for both start paths.
    #[test]
    fn blocked_of_falls_back_to_the_residual_terminal() {
        let mut v: Value = serde_json::from_slice(
            &fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../tests/fixtures/orca/worker-start/failed.json"),
            )
            .unwrap(),
        )
        .unwrap();
        v["result"]["blockedReason"] = "agent-trust-workspace".into();
        let b = blocked_of(&v).unwrap();
        assert_eq!(
            b.terminal.unwrap().as_str(),
            "term_00000000-0000-4000-8000-000000000001"
        );
    }

    #[test]
    fn argv_matches_d2() {
        let spec = Path::new("/s/spec.md");
        let got = |w: &WorkerStart<'_>| -> Vec<String> {
            argv(w)
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            got(&start(spec)).join(" "),
            format!(
                "orchestration worker-start --spec-file /s/spec.md --agent claude --model opus-5.5 \
                 --effort high --worktree new-child --base-branch main --repo path:/repo \
                 --name a1-1 --task-title a1 Do the thing --from {TERM} --timeout-ms 120000 --json"
            )
        );
        // No model: no effort. Top-level: no base branch.
        let bare = WorkerStart {
            model: None,
            placement: Placement::NewTopLevel,
            ..start(spec)
        };
        let a = got(&bare);
        for absent in ["--model", "--effort", "--base-branch"] {
            assert!(!a.iter().any(|x| x == absent), "{absent} in {a:?}");
        }
        assert!(a.windows(2).any(|w| w == ["--worktree", "new-top-level"]));
        assert!(
            a.windows(2)
                .any(|w| w == ["--task-title", "a1 Do the thing"])
        );
    }

    /// D2 (R-3c, probe F4): concise `--json`, never `--full`.
    #[test]
    fn argv_json_without_full() {
        let a = argv(&start(Path::new("/s/spec.md")));
        assert_eq!(
            a.last().map(OsString::as_os_str),
            Some(OsStr::new("--json"))
        );
        assert_eq!(a.iter().filter(|x| *x == "--json").count(), 1);
        assert!(!a.iter().any(|x| x == "--full"), "{a:?}");
    }

    #[test]
    fn ready_receipt_parses() {
        let f = fake("ready.json", 0, "");
        let r = run(&f).unwrap();
        assert_eq!(r.dispatch.as_str(), "ctx_000000000001");
        assert_eq!(r.task.as_str(), "task_000000000001");
        assert_eq!(&*r.state, "ready");
        assert_eq!(r.terminal.as_str(), TERM);
        assert_eq!(
            fs::read_to_string(f.dir.join("fake-orca.spec")).unwrap(),
            "prompt"
        );
        assert!(log(&f).contains("worker-start"));
    }

    #[test]
    fn extra_fields_tolerated_and_other_state_kept() {
        let f = fake("extra-fields.json", 0, "");
        assert_eq!(&*run(&f).unwrap().state, "ready");
        let f = fake("turn-unobserved.json", 0, "");
        assert_eq!(&*run(&f).unwrap().state, "outcome_unknown");
        let f = fake("starting.json", 0, "");
        assert_eq!(&*run(&f).unwrap().state, "starting");
    }

    #[test]
    fn bad_shape_is_bad_receipt() {
        let f = fake("bad-shape.json", 0, "");
        match run(&f) {
            Err(StartError::BadReceipt(raw)) => assert!(raw.contains("task_000000000001"), "{raw}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn failure_fields_reported() {
        for code in [1, 0] {
            let f = fake("failed.json", code, "");
            match run(&f) {
                Err(StartError::Failed { code: c, error, .. }) => {
                    assert_eq!(c, Some(i32::from(code)));
                    assert_eq!(
                        &*error,
                        format!(
                            "worker-start failed at sample-stage: sample error message\n\
                             residual: terminal {TERM}"
                        )
                    );
                }
                other => panic!("{other:?}"),
            }
        }
        // `lastError` not a string: compact JSON. No failure key at all: the raw output.
        let none = Some(1);
        let v: Value = serde_json::from_str(
            r#"{"ok":false,"result":{"failedStage":"s","lastError":{"code":"c"}}}"#,
        )
        .unwrap();
        assert_eq!(
            &*failure(none, Some(&v), b"", b""),
            r#"worker-start failed at s: {"code":"c"}"#
        );
        assert_eq!(
            &*failure(none, None, b"", b" boom\n"),
            "worker-start failed (exit 1): boom"
        );
        // A good receipt with a non-zero exit is still a failure.
        let f = fake("ready.json", 3, "");
        assert!(matches!(
            run(&f),
            Err(StartError::Failed { code: Some(3), .. })
        ));
    }

    #[test]
    fn unknown_argv_raw_output_kept() {
        let f = fake("ready.json", 0, "");
        let other = WorkerStart {
            name: "a1-2",
            ..start(&f.spec)
        };
        match worker_start(&f.exe, &other, Duration::from_secs(20)) {
            Err(StartError::Failed {
                code: Some(2),
                error,
                ..
            }) => {
                assert!(error.contains("unknown argv"), "{error}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn timeout_kills() {
        let f = fake("ready.json", 0, "sleep-ms 10000\n");
        let t = Instant::now();
        let got = worker_start(&f.exe, &start(&f.spec), Duration::from_millis(300));
        assert!(matches!(got, Err(StartError::Timeout)), "{got:?}");
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }

    #[test]
    fn missing_exe_is_not_found() {
        let got = worker_start(
            Path::new("/nonexistent/orca"),
            &start(Path::new("/s")),
            Duration::from_secs(1),
        );
        assert!(matches!(got, Err(StartError::NotFound)), "{got:?}");
    }

    /// `fake-orca` as `orca` in a scratch dir with `cfg`, for the task verbs.
    fn verbs(cfg: &str) -> Fake {
        let f = fake("ready.json", 0, "");
        fs::write(f.dir.join("fake-orca.cfg"), cfg).unwrap();
        f
    }

    fn dag(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pernix-orca/tests/fixtures/dag")
            .join(name)
    }

    fn t(n: u32) -> TaskId {
        parse_task_id(&format!("task_{n:012x}")).unwrap()
    }

    #[test]
    fn task_create_argv_and_id_ladder() {
        let spec = Path::new("/s/spec.md");
        let words = |a: Vec<OsString>| -> String {
            a.iter()
                .map(|x| x.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(
            words(task_create_argv(spec, &[])),
            "orchestration task-create --spec-file /s/spec.md --json"
        );
        assert_eq!(
            words(task_create_argv(spec, &[t(0x101), t(0x102)])),
            r#"orchestration task-create --spec-file /s/spec.md --deps ["task_000000000101","task_000000000102"] --json"#
        );
        // `.result.taskId`, `.result.task.id`, `.task.id`: one fixture per rung.
        for (fixture, want) in [
            ("task-create-1.json", 0x101),
            ("task-create-2.json", 0x102),
            ("task-create-3.json", 0x103),
        ] {
            let key = "orchestration task-create --spec-file @SPEC --json";
            let f = verbs(&format!("{key}\t{}\t0\n", dag(fixture).display()));
            let got = task_create(&f.exe, &f.spec, &[], Duration::from_secs(20)).unwrap();
            assert_eq!(got, t(want), "{fixture}");
        }
        let key = "orchestration task-create --spec-file @SPEC --json";
        let f = verbs(&format!(
            "{key}\t{}\t1\n",
            dag("task-create-failed.json").display()
        ));
        match task_create(&f.exe, &f.spec, &[], Duration::from_secs(20)) {
            Err(CallError::Failed(m)) => assert_eq!(&*m, "sample task-create failure"),
            other => panic!("{other:?}"),
        }
        // `ok: true` with no id rung: an unreadable receipt, named.
        let f = verbs(&format!(
            "{key}\t{}\t0\n",
            dag("worker-release.json").display()
        ));
        match task_create(&f.exe, &f.spec, &[], Duration::from_secs(20)) {
            Err(CallError::BadReceipt(m)) => {
                assert!(m.starts_with("task-create receipt has no task id"), "{m}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn task_list_status_map_and_block() {
        let list = "orchestration task-list --json";
        let block = "orchestration task-update --id task_000000000101 --status blocked --json";
        let f = verbs(&format!(
            "{list}\t{}\t0\n{block}\t{}\t0\n",
            dag("task-list.json").display(),
            dag("task-update.json").display()
        ));
        let m = task_list(&f.exe, Duration::from_secs(20)).unwrap();
        let mut got: Vec<_> = m
            .iter()
            .map(|(k, v)| (k.as_str().to_owned(), v.to_string()))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                ("task_000000000101".into(), "pending".into()),
                ("task_000000000102".into(), "ready".into()),
                ("task_000000000103".into(), "dispatched".into()),
                ("task_000000000104".into(), "completed".into()),
            ]
        );
        task_update_blocked(&f.exe, &t(0x101), Duration::from_secs(20)).unwrap();
        assert!(matches!(
            task_update_blocked(&f.exe, &t(0x102), Duration::from_secs(20)),
            Err(CallError::Failed(_))
        ));
        assert!(matches!(
            task_list(Path::new("/nonexistent/orca"), Duration::from_secs(1)),
            Err(CallError::NotFound)
        ));
    }

    /// The recorded blocked answer of `terminal wait` (exit 1 as Orca gives it, and at exit 0),
    /// and a timeout without a reason.
    #[test]
    fn terminal_wait_reads_blocked_reason() {
        let h = "term_00000000-0000-4000-8000-000000000001";
        let blocked = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/orca/terminal-wait-blocked.json");
        let wait = format!("terminal wait --terminal {h} --for tui-idle --timeout-ms 1000 --json");
        for code in [1, 0] {
            let f = verbs(&format!("{wait}\t{}\t{code}\n", blocked.display()));
            let got = terminal_wait(&f.exe, h, 1000, Duration::from_secs(20));
            assert_eq!(got.unwrap().as_deref(), Some("agent-trust-workspace"));
        }
        let f = verbs("");
        fs::write(
            f.dir.join("timeout.json"),
            r#"{"ok":false,"error":{"code":"timeout","message":"timed out"}}"#,
        )
        .unwrap();
        fs::write(
            f.dir.join("fake-orca.cfg"),
            format!("{wait}\ttimeout.json\t1\n"),
        )
        .unwrap();
        let got = terminal_wait(&f.exe, h, 1000, Duration::from_secs(20));
        assert!(
            matches!(&got, Err(CallError::Failed(m)) if &**m == "timed out"),
            "{got:?}"
        );
    }

    /// Review F1: with less time left than an idle wait and a row read take, the first turn is
    /// `Unseen` at once, without the idle wait.
    #[test]
    fn first_turn_near_deadline_skips_idle_wait() {
        let f = verbs("worktree ps --json\tps.json\t0\n");
        let row = format!(
            r#"{{"ok":true,"result":{{"worktrees":[{{"agents":[{{"address":"{TERM}","state":"done","stateStartedAt":0,"prompt":""}}]}}]}}}}"#
        );
        fs::write(f.dir.join("ps.json"), row).unwrap();
        let r = Receipt {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: t(1),
            state: "ready".into(),
            terminal: parse_handle(TERM).unwrap(),
        };
        let turn = first_turn(&f.exe, &r, "opencode", Millis(0), Instant::now(), || {});
        assert_eq!(turn, Turn::Unseen);
        assert!(log(&f).contains("worktree ps"), "{}", log(&f));
        assert!(!log(&f).contains("terminal wait"), "{}", log(&f));
    }

    /// The foreman's OpenCode rows: a boot `done` after the send with a filled prompt is a turn;
    /// a row without a prompt key (older Orca) is unknown, never `not_sent`.
    #[test]
    fn first_turn_reads_the_prompt() {
        let r = Receipt {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: t(1),
            state: "ready".into(),
            terminal: parse_handle(TERM).unwrap(),
        };
        for (prompt, want) in [
            (r#","prompt":"You are working""#, Turn::Began),
            ("", Turn::Unseen),
        ] {
            let f = verbs("worktree ps --json\tps.json\t0\n");
            let row = format!(
                r#"{{"ok":true,"result":{{"worktrees":[{{"agents":[{{"address":"{TERM}","state":"done","stateStartedAt":5000{prompt}}}]}}]}}}}"#
            );
            fs::write(f.dir.join("ps.json"), row).unwrap();
            let later = Instant::now() + Duration::from_secs(60);
            let turn = first_turn(&f.exe, &r, "opencode", Millis(1000), later, || {});
            assert_eq!(turn, want, "{prompt}");
            assert!(!log(&f).contains("terminal wait"), "{}", log(&f));
        }
    }

    #[test]
    fn kill_bound_is_orca_wait_plus_30s() {
        let wait: u64 = ORCA_WAIT_MS.parse().unwrap();
        assert_eq!(KILL_AFTER, Duration::from_millis(wait + 30_000));
    }
}
