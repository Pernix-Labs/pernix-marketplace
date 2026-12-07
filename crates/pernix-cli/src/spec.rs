//! `pernix spec …` (spec-engine C9): validate, materialize, events, render, status. The daemon
//! checks, plans, renders and records; every Orca call runs in this process (D2, D3, D8).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::text::{TaskId, parse_agent_name, parse_idem_key, parse_model_name};
use pernix_model::wire::{
    AgentMatrixView, CoordAction, CoordResult, DagOp, DagOutcome, DagPhase, DagRecord, DagRequest,
    DagState, DagStep, DagView, Error, ErrorDetail, MaterializePlan, MintKind, OrphanAction,
    OrphanResult, TasksCheck,
};
use pernix_model::{
    Action, Coord, DagCoord, DagRefusal, IdemKey, IssueLevel, ItemId, Pick, RuleError,
};
use pernix_rules::dag::{Decision, Orphan, decide, decide_orphan, spec_hash};
use pernix_rules::matrix::{AgentEntry, Matrix, MatrixSource, ModelEntry};
use pernix_rules::render::{Phase, phase_spec};
use pernix_rules::tasks;
use serde::Deserialize;
use serde_json::Value;

use crate::cli::{self, Cmd, Global};
use crate::conn;
use crate::exit::{self, Local};
use crate::http::{self, Body, Head, Headers, Method};
use crate::orca_write::{self, CallError, ORCA_CALL_KILL};
use crate::out::{self, Shape};
use crate::start::scrub;
use crate::{Env, sig};

/// `verify-done --requests-file` cap.
pub const REQUESTS_MAX: u64 = pernix_rules::dag::TEXT_MAX as u64;
/// Standards file cap (D10).
const STANDARDS_MAX: u64 = 64 << 10;

pub fn run(
    s: &cli::Spec,
    cmd: &Cmd,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match s {
        cli::Spec::Validate { file } => validate(file, global, env, out, err),
        cli::Spec::Materialize { id, dry_run } => materialize(*id, *dry_run, global, env, out, err),
        cli::Spec::Event(e) => match &e.event {
            cli::Event::Override { coord, .. } => {
                let plan = match crate::build::plan(cmd, global, env) {
                    Ok(p) => p,
                    Err(u) => {
                        let _ = writeln!(err, "{}", u.0);
                        return Local::Usage.code();
                    }
                };
                let code = crate::run::execute(&plan, global, env, out, err);
                if code == 0 && !global.json {
                    let _ = writeln!(
                        out,
                        "next: pernix spec event {} verify-done --coord {coord} --verdict reject --requests-file <file>",
                        e.id
                    );
                }
                code
            }
            ev => event(e.id, ev, global, env, out, err),
        },
        cli::Spec::Render(r) => render(r, global, env, out, err),
        cli::Spec::Status { id } => status(*id, global, env, out, err),
    }
}

// ---- daemon ----

/// The CLI listener, its token and the claim headers, as the start flow.
struct Daemon {
    data: PathBuf,
    listener: PathBuf,
    token: [u8; 64],
    timeout: Duration,
    terminal: Option<Box<str>>,
    agent: Option<Box<str>>,
}

impl Daemon {
    /// `None` = unreachable (printed when `err` is given).
    fn open(global: &Global, env: &Env, err: Option<&mut dyn Write>) -> Option<Daemon> {
        let mut sink = io::sink();
        let err: &mut dyn Write = match err {
            Some(e) => e,
            None => &mut sink,
        };
        let Some(data) = conn::data_dir(global.data_dir.as_deref(), env) else {
            let _ = writeln!(err, "no data dir: set HOME or pass --data-dir");
            return None;
        };
        let listener = match conn::listener(&data) {
            Ok(l) => l,
            Err(e) => {
                conn::unreachable(err, &data, &data.join("run").join("pipe"), &e);
                return None;
            }
        };
        let token = match conn::token(&data) {
            Ok(t) => t,
            Err(e) => {
                conn::unreachable(err, &data, &listener, &e);
                return None;
            }
        };
        Some(Daemon {
            data,
            listener,
            token,
            timeout: Duration::from_secs(global.timeout),
            terminal: crate::build::claim(env),
            agent: crate::build::agent(env),
        })
    }

    /// One request on a fresh connection (Orca calls may outlast a keep-alive); `health`:
    /// `/healthz` first, a protocol mismatch printed by it.
    fn call(
        &self,
        method: Method,
        path: &str,
        body: &[u8],
        health: bool,
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), Local> {
        let mut c = conn::connect(&self.listener, self.timeout).map_err(|_| Local::Unreachable)?;
        // shortcut: no read timeout on a Windows pipe (as `pernix watch`); a hung daemon hangs here there.
        let _ = c.set_read_timeout(Some(self.timeout));
        let h = Headers {
            token: &self.token,
            terminal: self.terminal.as_deref(),
            agent: self.agent.as_deref(),
            key: None,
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

    /// `POST /api/items/{id}/dag`.
    fn dag(
        &self,
        id: ItemId,
        key: IdemKey,
        phase: DagPhase,
        health: bool,
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), Local> {
        // shortcut: these wire types have no fallible serialize path; an error would send an empty body the daemon rejects.
        let body = serde_json::to_vec(&DagRequest { key, phase }).unwrap_or_default();
        self.call(
            Method::Post,
            &format!("/api/items/{id}/dag"),
            &body,
            health,
            err,
        )
    }

    /// Frees the lease; unreachable = it expires on its own.
    fn abort(&self, id: ItemId, key: IdemKey, lease: &str, reason: &str) {
        let phase = DagPhase::Abort {
            lease: lease.into(),
            reason: reason.into(),
        };
        let _ = self.dag(id, key, phase, false, &mut io::sink());
    }

    /// `GET /api/items/{id}` as JSON.
    fn item(&self, id: ItemId, err: &mut dyn Write) -> Result<(Head, Vec<u8>), Local> {
        self.call(Method::Get, &format!("/api/items/{id}"), &[], true, err)
    }

    fn lost(&self, err: &mut dyn Write, l: Local) -> u8 {
        match l {
            Local::Unreachable => {
                conn::unreachable(err, &self.data, &self.listener, &io::Error::other("lost"));
            }
            Local::Protocol => {} // `healthz` printed the mismatch line
            _ => {
                let _ = writeln!(err, "internal: unexpected response from pernixd");
            }
        }
        l.code()
    }
}

/// A fresh check key: a check commits only once per state (replays are state based).
fn fresh_key(global: &Global) -> Option<IdemKey> {
    if let Some(k) = &global.key {
        return parse_idem_key(k).ok();
    }
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).ok()?;
    parse_idem_key(&format!("spec-{:016x}", u64::from_le_bytes(b))).ok()
}

/// Record key: one per lease, so a retried record replays.
fn record_key(lease: &str) -> Option<IdemKey> {
    parse_idem_key(&format!("dag-{lease}")).ok()
}

/// A DAG rule refusal in the design's words; `None` for any other error body.
fn dag_text(id: ItemId, r: &RuleError) -> Option<String> {
    use DagRefusal as D;
    Some(match r {
        RuleError::Dag(d) => match &**d {
            D::Busy { until } => format!(
                "DAG of {id} busy: another pernix spec command holds it (retry after it finishes or after {})",
                out::utc(*until)
            ),
            D::RestartPending => format!("{id} restart in progress; rerun after it records"),
            D::NotMaterialized => format!("{id} has no DAG yet; run pernix spec materialize {id}"),
            D::UnknownCoord { coord } => format!("{id} has no coord {coord}"),
            D::CoordRemoved { coord } => format!("coord {coord} of {id} was removed from Tasks"),
            D::CoordEscalated { coord } => format!(
                "coord {coord} of {id} is escalated; the foreman decides: pernix spec event {id} override --coord {coord} --reason \"<text>\""
            ),
            D::NotEscalated { coord } => format!("coord {coord} of {id} is not escalated"),
            D::NoRound { coord } => {
                format!("coord {coord} of {id} has no verify round; run impl-done first")
            }
            D::RequestsMissing => {
                "a reject needs the verifier's change requests (--requests-file)".into()
            }
            D::VerifyNone { coord } => {
                format!("coord {coord} of {id} has Verify: none; nothing to verify")
            }
            D::TasksInvalid { errors, first } => {
                let mut s = format!("Tasks of {id} is not a valid DAG ({errors} errors)");
                for i in first.iter().filter(|i| i.level == IssueLevel::Error) {
                    s.push_str("\n  ERROR: ");
                    s.push_str(&i.message);
                }
                s
            }
            D::LeaseLost | D::PlanChanged => return None,
        },
        RuleError::WrongStage {
            action: Action::SpecDag,
            status,
        } => format!(
            "pernix spec needs {id} In Progress (now {})",
            out::name(status)
        ),
        RuleError::ActorNotAllowed {
            action: Action::SpecDag,
            ..
        } => format!("only the assignee or the foreman runs pernix spec on {id}"),
        RuleError::ActorNotAllowed {
            action: Action::SpecDagOverride,
            ..
        } => "only the foreman or you may override".into(),
        _ => return None,
    })
}

/// An error answer printed like other commands; returns its exit code.
fn refused(
    id: ItemId,
    head: &Head,
    body: &[u8],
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
    let v: Option<Value> = serde_json::from_slice(body).ok();
    if let Some(e) = v.as_ref().and_then(|v| Error::deserialize(v).ok())
        && let ErrorDetail::Rule(r) = &e.detail
        && let Some(text) = dag_text(id, r)
    {
        let _ = writeln!(err, "{}: {text}", out::name(&e.kind));
        return exit::code(e.kind);
    }
    out::refusal(err, body, Shape::Applied).unwrap_or_else(|l| {
        let _ = writeln!(err, "internal: undecodable error body from pernixd");
        l.code()
    })
}

fn internal(err: &mut dyn Write) -> u8 {
    let _ = writeln!(err, "internal: unexpected response from pernixd");
    Local::Internal.code()
}

// ---- orca ----

/// Per-call kill: 30 s (C10); fake builds take `PERNIX_TEST_KILL_MS` for the timeout test.
fn kill(env: &Env) -> Duration {
    let test = env
        .pernix_test_kill_ms
        .as_deref()
        .and_then(|v| v.to_str()?.parse().ok())
        .filter(|_| cfg!(feature = "fake"));
    test.map_or(ORCA_CALL_KILL, Duration::from_millis)
}

fn orca(env: &Env) -> Option<PathBuf> {
    orca_write::orca_source(cfg!(feature = "fake"), env)
}

/// Orca text for the terminal: token runs scrubbed, then cut at 4 KiB (AS DV33).
fn orca_text(s: &str) -> String {
    const MAX: usize = 4 << 10;
    let s = scrub(s);
    if s.len() <= MAX {
        return s;
    }
    let end = (0..=MAX)
        .rev()
        .find(|&i| s.is_char_boundary(i))
        .unwrap_or(0);
    format!("{} [truncated]", &s[..end])
}

fn call_text(e: &CallError, exe: &Path) -> String {
    match e {
        CallError::NotFound => format!("orca not found: {}", exe.display()),
        CallError::Timeout => "timed out; outcome unknown".into(),
        CallError::Failed(_) if unknown_outcome(e) => "killed by a signal; outcome unknown".into(),
        CallError::Failed(m) => orca_text(m),
    }
}

/// The Orca write may have happened: the child timed out or was killed by a signal (Ctrl-C).
/// shortcut: a signal is read from `orca_write`'s `exit signal:` text; a typed variant there is
/// the upgrade if that text changes.
fn unknown_outcome(e: &CallError) -> bool {
    match e {
        CallError::Timeout => true,
        CallError::Failed(m) => m.starts_with("exit signal:"),
        CallError::NotFound => false,
    }
}

/// `temp_dir()/pernix-spec-<16 hex>.md`, created new, owner-only; deleted after its call.
fn spec_file(text: &str) -> io::Result<PathBuf> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|_| io::Error::other("no entropy"))?;
    let p = std::env::temp_dir().join(format!("pernix-spec-{:016x}.md", u64::from_le_bytes(b)));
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

/// `task-create` with `spec` in an owner-only file deleted after the call.
fn create(exe: &Path, spec: &str, deps: &[TaskId], env: &Env) -> Result<TaskId, CallError> {
    let f = spec_file(spec).map_err(|e| CallError::Failed(format!("spec file: {e}").into()))?;
    let r = orca_write::task_create(exe, &f, deps, kill(env));
    let _ = fs::remove_file(&f);
    r
}

/// The `worker-start` command C runs next for a minted task (D8, R8.4). `models` = false when
/// the agent offers no model choice (Orca lists none for it): no `--model`/`--effort`.
fn dispatch_hint(
    task: &TaskId,
    kind: MintKind,
    coord: Coord,
    n: u16,
    pick: &Pick,
    isolation: bool,
    models: bool,
) -> String {
    let mut s = format!("orca orchestration worker-start --task {task}");
    if kind == MintKind::Rework && isolation {
        let _ = write!(s, " --worktree new-child --name spec-{coord}-rework{n}");
    } else {
        s.push_str(" --worktree current");
    }
    let _ = write!(s, " --agent {}", pick.agent);
    if let Some(m) = pick.model.as_ref().filter(|_| models) {
        let _ = write!(s, " --model {m}");
        if let Some(e) = &pick.effort {
            let _ = write!(s, " --effort {}", out::name(e));
        }
    }
    s.push_str(" --json");
    s
}

// ---- validate ----

/// At most `cap` bytes of `path`; `Err` names the path.
fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let f = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut b = Vec::new();
    f.take(cap + 1)
        .read_to_end(&mut b)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if b.len() as u64 > cap {
        return Err(format!("{}: over {cap} bytes", path.display()));
    }
    Ok(b)
}

/// The daemon's matrix (`GET /api/agents`); `None` when unreachable or unreadable (offline).
fn daemon_matrix(global: &Global, env: &Env) -> Option<Matrix> {
    let d = Daemon::open(global, env, None)?;
    let (h, b) = d
        .call(Method::Get, "/api/agents", &[], false, &mut io::sink())
        .ok()?;
    if h.status != 200 {
        return None;
    }
    let v: Value = serde_json::from_slice(&b).ok()?;
    matrix(&AgentMatrixView::deserialize(&v).ok()?)
}

fn matrix(v: &AgentMatrixView<'_>) -> Option<Matrix> {
    use pernix_model::wire::MatrixSource as W;
    let agents = v
        .agents
        .iter()
        .map(|a| {
            Some(AgentEntry {
                name: parse_agent_name(a.name).ok()?,
                label: a.label.as_ref().into(),
                is_default: a.is_default,
                models: a
                    .models
                    .iter()
                    .map(|x| {
                        Some(ModelEntry {
                            id: parse_model_name(x.id).ok()?,
                            label: x.label.as_ref().into(),
                            is_default: x.is_default,
                            efforts: x.efforts.clone().into(),
                            recommended: x.recommended,
                        })
                    })
                    .collect::<Option<_>>()?,
            })
        })
        .collect::<Option<_>>()?;
    Some(Matrix {
        source: match v.source {
            W::Orca => MatrixSource::Orca,
            W::AgentsOnly => MatrixSource::AgentsOnly,
            W::Stale => MatrixSource::Stale,
            W::Unavailable => MatrixSource::Unavailable,
        },
        read_at: v.read_at,
        reason: v.reason.as_deref().map(Into::into),
        agents,
    })
}

fn validate(
    file: &Path,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let bytes = match read_capped(file, pernix_model::FILE_MAX) {
        Ok(b) => b,
        Err(e) => {
            let _ = writeln!(err, "{e}");
            return Local::Local.code();
        }
    };
    let m = daemon_matrix(global, env);
    let c = match tasks::parse_bytes(&bytes) {
        Ok(p) => tasks::validate(&p, m.as_ref()),
        Err(i) => tasks::Check {
            tasks: 0,
            depth: 0,
            issues: vec![i],
        },
    };
    let code = if c.ok() {
        0
    } else {
        exit::Spec::Invalid.code()
    };
    let check = TasksCheck {
        tasks: c.tasks,
        depth: c.depth,
        issues: c.issues,
    };
    let printed = if global.json {
        serde_json::to_writer(&mut *out, &check)
            .map_err(io::Error::other)
            .and_then(|()| writeln!(out))
    } else {
        validate_text(out, &check)
    };
    if printed.is_err() {
        return Local::Local.code();
    }
    code
}

fn validate_text(out: &mut dyn Write, c: &TasksCheck) -> io::Result<()> {
    for i in &c.issues {
        let level = match i.level {
            IssueLevel::Error => "ERROR",
            IssueLevel::Warn => "WARN",
        };
        writeln!(out, "{level}: {}", i.message)?;
    }
    match c.errors() {
        0 => writeln!(out, "OK: {} task(s), max depth {}.", c.tasks, c.depth),
        n => writeln!(out, "INVALID: {n} error(s)."),
    }
}

// ---- materialize ----

#[derive(Default)]
struct Counts {
    created: u16,
    replaced: u16,
    orphaned: u16,
    unchanged: u16,
    warned: u16,
}

/// The previous record as `decide` reads it (only `spec_hash` and `removed` matter).
fn prev_coord(pc: &pernix_model::wire::PlanCoord, p: &pernix_model::wire::Prev) -> DagCoord {
    DagCoord {
        coord: pc.coord,
        title: pc.title.clone(),
        task: p.task,
        replaced: Box::new([]),
        pick: pc.pick,
        verify: pc.verify.clone(),
        isolation: pc.isolation,
        spec_hash: p.spec_hash,
        removed: p.removed,
        rounds: Vec::new(),
        rework: 0,
        rework_task: None,
        approved: false,
        escalated: None,
        grants: 0,
    }
}

fn warn(out: &mut dyn Write, c: &mut Counts, line: &str) {
    c.warned += 1;
    let _ = writeln!(out, "WARN: {line}");
}

fn status_word(s: Option<&str>) -> String {
    s.map_or_else(
        || "unknown status".into(),
        |s| format!("status {}", orca_text(s)),
    )
}

#[allow(
    clippy::too_many_lines,
    reason = "check, the topo loop, orphans, then record"
)]
fn materialize(
    id: ItemId,
    dry: bool,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let exe = orca(env);
    if exe.is_none() && !dry {
        let _ = writeln!(err, "orca not found: install Orca or put orca on PATH");
        return Local::Local.code();
    }
    let Some(d) = Daemon::open(global, env, Some(&mut *err)) else {
        return Local::Unreachable.code();
    };
    let Some(check_key) = fresh_key(global) else {
        return Local::Local.code();
    };
    let r = d.dag(
        id,
        check_key,
        DagPhase::Check {
            op: DagOp::Materialize { dry_run: dry },
        },
        true,
        err,
    );
    let plan: MaterializePlan = match r {
        Ok((h, b)) if (200..300).contains(&h.status) => {
            match serde_json::from_slice::<DagStep<'_>>(&b).ok() {
                Some(DagStep::Plan(p)) => p,
                _ => return internal(err),
            }
        }
        Ok((h, b)) => return refused(id, &h, &b, global, out, err),
        Err(l) => return d.lost(err, l),
    };
    let lease = plan.lease.clone().unwrap_or_default();
    let abort = |reason: &str| {
        if !dry {
            d.abort(id, check_key, &lease, reason);
        }
    };
    if !dry {
        let _ = sig::install();
    }
    let mut c = Counts::default();

    // Statuses: one `task-list` when any previous task can drift or is orphaned.
    let needed = plan
        .coords
        .iter()
        .any(|pc| pc.prev.is_some_and(|p| !p.removed))
        || !plan.orphans.is_empty();
    let mut statuses: Option<HashMap<TaskId, Box<str>>> = None;
    if needed {
        match exe.as_deref().map(|x| orca_write::task_list(x, kill(env))) {
            Some(Ok(m)) => statuses = Some(m),
            failed => {
                let why = match &failed {
                    Some(Err(e)) => {
                        call_text(e, exe.as_deref().unwrap_or_else(|| Path::new("orca")))
                    }
                    _ => "orca not found".into(),
                };
                if !dry {
                    abort("task-list failed");
                    let _ = writeln!(err, "task-list failed: {why}");
                    return exit::Spec::OrcaFailed.code();
                }
                warn(
                    out,
                    &mut c,
                    &format!("task-list failed: {why}; drift decisions suppressed"),
                );
            }
        }
    }
    let status = |t: &TaskId| statuses.as_ref().and_then(|m| m.get(t)).map(|s| &**s);

    let mut done: HashMap<Coord, TaskId> = HashMap::new();
    let mut results: Vec<CoordResult> = Vec::new();
    let mut created: Vec<(Coord, TaskId)> = Vec::new();
    let mut failed: Option<(Coord, Box<str>)> = None;
    let mut unknown = false;
    let mut interrupted = false;
    let wd = if dry { "would " } else { "" };
    for pc in &plan.coords {
        let deps: Option<Vec<TaskId>> = pc.deps.iter().map(|c| done.get(c).copied()).collect();
        let (deps, hash) = match deps {
            Some(deps) => {
                let h = spec_hash(&pc.spec, &deps);
                (deps, h)
            }
            // A dry run: a dep would get a new task, so this coord's dep ids change (drift).
            None if dry => (Vec::new(), pc.prev.map_or(0, |p| !p.spec_hash)),
            None => break, // unreachable: the loop stops at the first coord left without a task
        };
        let prev = pc.prev.map(|p| prev_coord(pc, &p));
        let st = pc.prev.and_then(|p| status(&p.task));
        let decision = decide(prev.as_ref(), hash, st);
        let (action, blocked) = match decision {
            Decision::Unchanged => (CoordAction::Unchanged, None),
            Decision::Create => (CoordAction::Create, None),
            Decision::Reintroduce => (CoordAction::Reintroduce, None),
            Decision::Replace => (CoordAction::Replace, pc.prev.map(|p| p.task)),
            Decision::WarnCompleted => (CoordAction::WarnCompleted, None),
            Decision::WarnDispatched => (CoordAction::WarnDispatched, None),
            Decision::WarnUnknown => (CoordAction::WarnUnknown, None),
        };
        let coord = pc.coord;
        let mut result = CoordResult {
            coord,
            action,
            task: None,
            deps: deps.clone().into(),
            blocked,
        };
        match (action, pc.prev) {
            (CoordAction::Unchanged, Some(p)) => {
                c.unchanged += 1;
                done.insert(coord, p.task);
            }
            (
                CoordAction::WarnCompleted | CoordAction::WarnDispatched | CoordAction::WarnUnknown,
                Some(p),
            ) => {
                warn(
                    out,
                    &mut c,
                    &format!(
                        "{coord} drifted; task {} has {}, kept",
                        p.task,
                        status_word(st)
                    ),
                );
                done.insert(coord, p.task);
            }
            _ if dry => {
                let verb = match action {
                    CoordAction::Replace => "replace",
                    CoordAction::Reintroduce => "reintroduce",
                    _ => "create",
                };
                let _ = writeln!(out, "{wd}{verb} {coord}");
                if action == CoordAction::Replace {
                    c.replaced += 1;
                } else {
                    c.created += 1;
                }
                continue; // its dependents cannot be planned without a task id
            }
            _ => {
                let Some(x) = exe.as_deref() else { break };
                if let Some(old) = blocked {
                    let r = orca_write::task_update_blocked(x, &old, kill(env));
                    if let Err(e) = r {
                        unknown |= unknown_outcome(&e);
                        failed = Some((coord, call_text(&e, x).into()));
                        break;
                    }
                    if sig::caught().is_some() {
                        interrupted = true;
                        break;
                    }
                }
                match create(x, &pc.spec, &deps, env) {
                    Ok(t) => {
                        result.task = Some(t);
                        done.insert(coord, t);
                        created.push((coord, t));
                        let _ = match blocked {
                            Some(old) => {
                                c.replaced += 1;
                                writeln!(out, "replace {coord}: {old} blocked -> {t}")
                            }
                            None => {
                                c.created += 1;
                                let verb = if action == CoordAction::Reintroduce {
                                    "reintroduce"
                                } else {
                                    "create"
                                };
                                writeln!(out, "{verb} {coord} -> {t}")
                            }
                        };
                    }
                    Err(e) => {
                        unknown |= unknown_outcome(&e);
                        failed = Some((coord, call_text(&e, x).into()));
                        break;
                    }
                }
            }
        }
        results.push(result);
        if !dry && sig::caught().is_some() {
            interrupted = true;
            break;
        }
    }

    let mut orphans: Vec<OrphanResult> = Vec::new();
    if failed.is_none() && !interrupted {
        for &(coord, task) in &plan.orphans {
            let st = status(&task);
            let action = match decide_orphan(st) {
                Orphan::Block => OrphanAction::Block,
                Orphan::KeptCompleted => OrphanAction::KeptCompleted,
                Orphan::WarnDispatched => OrphanAction::WarnDispatched,
                Orphan::WarnUnknown => OrphanAction::WarnUnknown,
            };
            match action {
                OrphanAction::Block => {
                    if let Some(x) = exe.as_deref().filter(|_| !dry)
                        && let Err(e) = orca_write::task_update_blocked(x, &task, kill(env))
                    {
                        unknown |= unknown_outcome(&e);
                        failed = Some((coord, call_text(&e, x).into()));
                        break;
                    }
                    c.orphaned += 1;
                    let _ = writeln!(out, "{wd}orphan {coord}: {task} blocked");
                }
                OrphanAction::KeptCompleted => {
                    c.orphaned += 1;
                    let _ = writeln!(out, "orphan {coord}: {task} completed, kept");
                }
                OrphanAction::WarnDispatched | OrphanAction::WarnUnknown => {
                    warn(
                        out,
                        &mut c,
                        &format!("orphan {coord}: task {task} has {}, kept", status_word(st)),
                    );
                }
            }
            orphans.push(OrphanResult {
                coord,
                task,
                action,
            });
            if !dry && sig::caught().is_some() {
                interrupted = true;
                break;
            }
        }
    }

    let summary = |out: &mut dyn Write, c: &Counts| {
        let _ = writeln!(
            out,
            "materialize: {} created, {} replaced, {} orphaned, {} unchanged, {} warning(s).",
            c.created, c.replaced, c.orphaned, c.unchanged, c.warned
        );
    };
    let warned = if c.warned > 0 {
        exit::Spec::Warnings.code()
    } else {
        0
    };
    if dry {
        summary(out, &c);
        return warned;
    }
    if let Some((coord, e)) = &failed {
        let _ = writeln!(err, "failed at {coord}: {e}");
        // R5-2: a coordinator that skipped its Start has no Run; name the two commands.
        if e.contains("not bound to a Run") {
            let _ = writeln!(
                err,
                "run: orca orchestration run-create --objective \"pernix {id}\" --json, then orca orchestration run-use --id <run> --json; then rerun pernix spec materialize {id}"
            );
        }
        if unknown {
            let _ = writeln!(
                err,
                "check: orca orchestration task-list --json; block a stray task with orca orchestration task-update --id <t> --status blocked"
            );
        }
    }
    if interrupted {
        let _ = writeln!(
            err,
            "interrupted ({}): recording what succeeded",
            sig::name(sig::caught().unwrap_or(sig::SIGINT))
        );
    }
    let stopped = failed.is_some() || interrupted;
    let base = if stopped {
        exit::Spec::OrcaFailed.code()
    } else {
        warned
    };
    let changed = !created.is_empty()
        || orphans
            .iter()
            .any(|o| matches!(o.action, OrphanAction::Block | OrphanAction::KeptCompleted));
    if !changed {
        // Nothing new: no item change (R5.4), the lease freed.
        abort(if stopped {
            "failed before any create"
        } else {
            "unchanged"
        });
        summary(out, &c);
        return base;
    }
    let Some(key) = record_key(&lease) else {
        return internal(err);
    };
    let rec = || DagPhase::Record {
        lease: lease.clone(),
        rec: DagRecord::Materialize {
            results: results.clone(),
            orphans: orphans.clone(),
            failed: failed.clone(),
            interrupted,
        },
    };
    let mut r = d.dag(id, key, rec(), false, err);
    if matches!(r, Err(Local::Unreachable)) {
        r = d.dag(id, key, rec(), false, err);
    }
    match r {
        Ok((h, _)) if (200..300).contains(&h.status) => {
            summary(out, &c);
            base
        }
        r => {
            match &r {
                Ok((h, b)) => {
                    let _ = refused(id, h, b, global, &mut io::sink(), err);
                }
                Err(_) => {
                    let _ = writeln!(err, "connection to pernixd lost");
                }
            }
            let list: Vec<String> = created.iter().map(|(c, t)| format!("{c} -> {t}")).collect();
            let _ = writeln!(err, "Orca tasks created, not recorded: {}", list.join(", "));
            let _ = writeln!(
                err,
                "block or reuse them; rerun pernix spec materialize {id}"
            );
            exit::Spec::NotRecorded.code()
        }
    }
}

// ---- events ----

fn event(
    id: ItemId,
    ev: &cli::Event,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let op = match ev {
        cli::Event::ImplDone { coord, sha, note } => DagOp::ImplDone {
            coord: *coord,
            sha: *sha,
            note: note.as_deref().map(Into::into),
        },
        cli::Event::VerifyDone {
            coord,
            verdict,
            requests_file,
        } => {
            let requests = match requests_file
                .as_deref()
                .map(|f| read_capped(f, REQUESTS_MAX))
            {
                None => None,
                Some(Ok(b)) => match String::from_utf8(b) {
                    Ok(s) => Some(s.into_boxed_str()),
                    Err(_) => {
                        let _ = writeln!(err, "--requests-file: not UTF-8");
                        return Local::Local.code();
                    }
                },
                Some(Err(e)) if e.contains(" over ") => {
                    let _ = writeln!(err, "too-large: {e}");
                    return exit::code(pernix_model::wire::ErrorKind::TooLarge);
                }
                Some(Err(e)) => {
                    let _ = writeln!(err, "{e}");
                    return Local::Local.code();
                }
            };
            DagOp::VerifyDone {
                coord: *coord,
                verdict: *verdict,
                requests,
            }
        }
        cli::Event::Override { .. } => return Local::Internal.code(), // planned in `run`
    };
    let Some(d) = Daemon::open(global, env, Some(&mut *err)) else {
        return Local::Unreachable.code();
    };
    let Some(check_key) = fresh_key(global) else {
        return Local::Local.code();
    };
    let step = match d.dag(id, check_key, DagPhase::Check { op }, true, err) {
        Ok((h, b)) if (200..300).contains(&h.status) => b,
        Ok((h, b)) => return refused(id, &h, &b, global, out, err),
        Err(l) => return d.lost(err, l),
    };
    let Some(v) = serde_json::from_slice::<Value>(&step).ok() else {
        return internal(err);
    };
    let Ok(step) = DagStep::deserialize(&v) else {
        return internal(err);
    };
    match step {
        DagStep::Done { outcome, .. } => {
            if global.json {
                let _ = writeln!(out, "{}", v["done"]["applied"]);
            }
            let coord = match ev {
                cli::Event::ImplDone { coord, .. }
                | cli::Event::VerifyDone { coord, .. }
                | cli::Event::Override { coord, .. } => *coord,
            };
            let (line, code) = match outcome {
                DagOutcome::Approved => (format!("{coord} approved"), 0),
                DagOutcome::ReplayVerify { task } => (
                    format!("{coord} already at this sha: verify task {task}"),
                    0,
                ),
                DagOutcome::ReplayVerdict { verdict } => (
                    format!(
                        "{coord} latest round already judged: {}",
                        out::name(&verdict)
                    ),
                    0,
                ),
                DagOutcome::Escalated { rejects } => (
                    format!(
                        "{coord} escalated after {rejects} rejects; the foreman decides: pernix spec event {id} override --coord {coord} --reason \"<text>\""
                    ),
                    exit::Spec::Escalated.code(),
                ),
            };
            if !global.json {
                let _ = writeln!(out, "{line}");
            }
            code
        }
        DagStep::Mint {
            lease,
            kind,
            coord,
            round,
            spec,
            pick,
            isolation,
        } => {
            let Some(exe) = orca(env) else {
                d.abort(id, check_key, &lease, "orca not found");
                let _ = writeln!(err, "orca not found: install Orca or put orca on PATH");
                return Local::Local.code();
            };
            // Ctrl-C reaches the child too: survive it so the outcome is reported and the lease aborted.
            let _ = sig::install();
            let task = match create(&exe, &spec, &[], env) {
                Ok(t) => t,
                Err(e) => {
                    d.abort(id, check_key, &lease, "task-create failed");
                    let _ = writeln!(
                        err,
                        "task-create failed for {coord}: {}",
                        call_text(&e, &exe)
                    );
                    if matches!(e, CallError::NotFound) {
                        return Local::Local.code();
                    }
                    if unknown_outcome(&e) {
                        let _ = writeln!(
                            err,
                            "check: orca orchestration task-list --json; block a stray task with orca orchestration task-update --id <t> --status blocked"
                        );
                    }
                    return exit::Spec::OrcaFailed.code();
                }
            };
            let Some(key) = record_key(&lease) else {
                return internal(err);
            };
            let rec = || DagPhase::Record {
                lease: lease.clone(),
                rec: DagRecord::Mint { task },
            };
            let mut r = d.dag(id, key, rec(), false, err);
            if matches!(r, Err(Local::Unreachable)) {
                r = d.dag(id, key, rec(), false, err);
            }
            match r {
                Ok((h, b)) if (200..300).contains(&h.status) => {
                    if global.json {
                        let _ = out::json(out, &b);
                    } else {
                        let what = match kind {
                            MintKind::Verify => format!("verify round {round}"),
                            MintKind::Rework => format!("rework {round}"),
                        };
                        let _ = writeln!(out, "{coord} {what}: task {task}");
                        // Unknown agent or no matrix: keep the pick as minted.
                        let models = daemon_matrix(global, env).is_none_or(|m| {
                            m.agent(pick.agent.as_str())
                                .is_none_or(|a| !a.models.is_empty())
                        });
                        let _ = writeln!(
                            out,
                            "dispatch: {}",
                            dispatch_hint(&task, kind, coord, round, &pick, isolation, models)
                        );
                    }
                    0
                }
                r => {
                    match &r {
                        Ok((h, b)) => {
                            let _ = refused(id, h, b, global, &mut io::sink(), err);
                        }
                        Err(_) => {
                            let _ = writeln!(err, "connection to pernixd lost");
                        }
                    }
                    let _ = writeln!(err, "Orca tasks created, not recorded: {coord} -> {task}");
                    let _ = writeln!(err, "block or reuse it; then rerun the event");
                    exit::Spec::NotRecorded.code()
                }
            }
        }
        DagStep::Plan(_) => internal(err),
    }
}

// ---- render ----

/// `<git top>/.claude/orca-spec/standards.md` (D10): git top = the first ancestor of the cwd
/// with a `.git` entry. Empty, all-blank, over 64 KiB or not UTF-8 adds nothing (warned once).
fn local_standards(err: &mut dyn Write) -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let top = cwd.ancestors().find(|d| d.join(".git").exists())?;
    let p = top.join(".claude").join("orca-spec").join("standards.md");
    if !p.exists() {
        return None;
    }
    let text = read_capped(&p, STANDARDS_MAX)
        .and_then(|b| String::from_utf8(b).map_err(|_| format!("{}: not UTF-8", p.display())));
    match text {
        Ok(t) if !t.trim().is_empty() => Some(t),
        Ok(_) => None,
        Err(e) => {
            let _ = writeln!(err, "standards not folded: {e}");
            None
        }
    }
}

/// Query value: every byte outside the URL unreserved set percent-encoded.
fn pct(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            o.push(char::from(b));
        } else {
            let _ = write!(o, "%{b:02X}");
        }
    }
    o
}

fn render(
    r: &cli::SpecRender,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    if let (Some(phase), Some(dir)) = (r.phase.as_deref().and_then(Phase::parse), &r.spec_dir) {
        let std = local_standards(err);
        let mut s = String::new();
        phase_spec(
            phase,
            dir,
            r.templates.as_deref(),
            r.goal.as_deref(),
            std.as_deref(),
            &mut s,
        );
        return match out.write_all(s.as_bytes()) {
            Ok(()) => 0,
            Err(_) => Local::Local.code(),
        };
    }
    let (Some(id), Some(coord)) = (r.id, r.coord) else {
        let _ = writeln!(
            err,
            "spec render needs <id> <coord>, or --phase and --spec-dir"
        );
        return Local::Usage.code();
    };
    let mut q = format!("coord={}", pct(coord.as_str()));
    if let Some(sha) = &r.sha {
        let _ = write!(q, "&sha={sha}");
        if let Some(n) = &r.note {
            let _ = write!(q, "&note={}", pct(n));
        }
    }
    let Some(d) = Daemon::open(global, env, Some(&mut *err)) else {
        return Local::Unreachable.code();
    };
    match d.call(
        Method::Get,
        &format!("/api/items/{id}/dag/spec?{q}"),
        &[],
        true,
        err,
    ) {
        Ok((h, b)) if h.status == 200 => match out.write_all(&b) {
            Ok(()) => 0,
            Err(_) => Local::Local.code(),
        },
        Ok((h, b)) => refused(id, &h, &b, global, out, err),
        Err(l) => d.lost(err, l),
    }
}

// ---- status ----

/// R9.1 state column.
fn state_text(c: &pernix_model::wire::DagCoordView) -> String {
    match c.state {
        DagState::Escalated => "escalated".into(),
        DagState::Approved => "approved".into(),
        _ if c.round == 0 => "awaiting-impl".into(),
        _ => format!(
            "verify-round-{}:{}",
            c.round,
            c.verdict
                .map_or_else(|| "pending".into(), |v| out::name(&v))
        ),
    }
}

fn status(id: ItemId, global: &Global, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let Some(d) = Daemon::open(global, env, Some(&mut *err)) else {
        return Local::Unreachable.code();
    };
    let body = match d.item(id, err) {
        Ok((h, b)) if h.status == 200 => b,
        Ok((h, b)) => return refused(id, &h, &b, global, out, err),
        Err(l) => return d.lost(err, l),
    };
    let Ok(v) = serde_json::from_slice::<Value>(&body) else {
        return internal(err);
    };
    let dag: Option<DagView> = match &v["dag"] {
        Value::Null => None,
        x => match DagView::deserialize(x) {
            Ok(d) => Some(d),
            Err(_) => return internal(err),
        },
    };
    let remains = exit::Spec::WorkRemains.code();
    let complete = dag.as_ref().is_some_and(|d| {
        d.from.is_some() && d.total > 0 && d.approved == d.total && d.lost.is_empty()
    });
    let code = if complete { 0 } else { remains };
    if global.json {
        let r = serde_json::to_writer(&mut *out, &dag)
            .map_err(io::Error::other)
            .and_then(|()| writeln!(out));
        return if r.is_ok() { code } else { Local::Local.code() };
    }
    let printed = (|| -> io::Result<()> {
        let Some(dag) = dag
            .as_ref()
            .filter(|d| d.from.is_some() || !d.lost.is_empty())
        else {
            writeln!(out, "{id} has no DAG yet; run pernix spec materialize {id}")?;
            return writeln!(out, "work remains.");
        };
        for c in dag.coords.iter().filter(|c| !c.removed) {
            writeln!(
                out,
                "{}  {}  rework:{}  {}",
                c.coord,
                state_text(c),
                c.rework,
                c.title
            )?;
        }
        // Ruling (a): a record lost to last-writer-wins is drift the next materialize handles.
        for l in &dag.lost {
            writeln!(
                out,
                "{}  lost: task {} (drift; rerun pernix spec materialize {id})",
                l.coord, l.task
            )?;
        }
        if complete {
            writeln!(out, "all coords approved \u{2014} closeout next.")
        } else {
            writeln!(out, "work remains.")
        }
    })();
    if printed.is_err() {
        return Local::Local.code();
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(n: u32) -> TaskId {
        pernix_model::text::parse_task_id(&format!("task_{n:012x}")).unwrap()
    }

    #[test]
    fn dispatch_hints_per_kind() {
        let pick = Pick {
            agent: parse_agent_name("claude").unwrap(),
            model: Some(parse_model_name("opus-5.5").unwrap()),
            effort: Some(pernix_model::Effort::High),
        };
        let c = pernix_model::parse_coord("2.1").unwrap();
        let t = task(1);
        assert_eq!(
            dispatch_hint(&t, MintKind::Verify, c, 1, &pick, true, true),
            "orca orchestration worker-start --task task_000000000001 --worktree current \
             --agent claude --model opus-5.5 --effort high --json"
        );
        assert_eq!(
            dispatch_hint(&t, MintKind::Rework, c, 2, &pick, true, true),
            "orca orchestration worker-start --task task_000000000001 --worktree new-child \
             --name spec-2.1-rework2 --agent claude --model opus-5.5 --effort high --json"
        );
        let bare = Pick {
            model: None,
            ..pick
        };
        assert_eq!(
            dispatch_hint(&t, MintKind::Rework, c, 1, &bare, false, true),
            "orca orchestration worker-start --task task_000000000001 --worktree current --agent claude --json"
        );
        // F2: an agent Orca lists without models (opencode) gets no --model or --effort.
        let opencode = Pick {
            agent: parse_agent_name("opencode").unwrap(),
            ..pick
        };
        assert_eq!(
            dispatch_hint(&t, MintKind::Verify, c, 1, &opencode, false, false),
            "orca orchestration worker-start --task task_000000000001 --worktree current --agent opencode --json"
        );
    }

    #[test]
    fn busy_text_is_utc() {
        let id = ItemId::parse("it_0123456789").unwrap();
        let r = RuleError::Dag(Box::new(DagRefusal::Busy {
            until: pernix_model::Millis(0),
        }));
        assert_eq!(
            dag_text(id, &r).unwrap(),
            "DAG of it_0123456789 busy: another pernix spec command holds it \
             (retry after it finishes or after 1970-01-01T00:00:00Z)"
        );
    }

    #[test]
    fn keys_are_valid() {
        assert_eq!(
            record_key("0123456789abcdef").unwrap().as_str(),
            "dag-0123456789abcdef"
        );
        let g = Global {
            json: false,
            data_dir: None,
            timeout: 30,
            key: None,
        };
        assert_ne!(fresh_key(&g), fresh_key(&g));
    }

    #[test]
    fn orca_text_scrubs_and_clips() {
        let token = "Ab1x".repeat(10);
        let s = orca_text(&format!("{} {token}", "y ".repeat(3000)));
        assert!(
            !s.contains(&token) && s.ends_with("[truncated]"),
            "{}",
            s.len()
        );
    }
}
