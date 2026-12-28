//! `GET /api/agents` and the CLI-only start flow route `POST /api/items/{id}/start`
//! (assignee-start C8). The daemon plans and records; the CLI spawns.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use pernix_engine::CoreError;
use pernix_engine::item_experts;
use pernix_engine::lease::LeaseRef;
use pernix_engine::orca::Published;
use pernix_engine::prompt::start_prompt;
use pernix_engine::rules::matrix::Matrix;
use pernix_engine::verify::NotVerified;
use pernix_model::error::RuleError;
use pernix_model::text::{Handle, parse_handle};
use pernix_model::wire::{
    Placement, RoleStartPlan, RoleStartRequest, StartFlowRequest, StartPhase, StartPlan,
    StartReceipt, VerifyReason,
};
use pernix_model::{
    Actor, Item, ItemType, RoleAgent, RoleAgentLevel, RoleAgentView, models, own_model,
};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::routes::{Conn, Gate, JSON_MAX, Who, item_id, json_bytes, only, parse, renderer};
use crate::routes::{json, to_json, with_core};

/// Record phase wait for the receipt's worker or terminal row (D10).
const RECORD_WAIT: Duration = Duration::from_secs(3);
/// Longest Orca reason code kept, as the Orca reader caps it (`ID`).
const REASON_MAX: usize = 256;

/// Orca's blocked reason as stored: one short code with no space or control char, else
/// `unknown`, so the `<role> <reason> <terminal>` line splits (CTR-2).
fn reason_code(r: &str) -> &str {
    let code = !r.is_empty() && r.len() <= REASON_MAX && r.bytes().all(|b| b.is_ascii_graphic());
    if code { r } else { "unknown" }
}

/// The core's matrix as JSON (C14).
pub async fn agents(_g: Gate, State(c): State<Conn>, _who: Who) -> Result<Response, ApiError> {
    let body = with_core(&c.app, |core, _| Ok(core.agents_json())).await?;
    Ok(json_bytes(body))
}

pub async fn start(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let id = item_id(&id)?;
    let req: StartFlowRequest = parse(body, JSON_MAX)?;
    let app = &c.app;
    // The spawn names the caller as `--from`: a verified terminal only, after `may_spawn` (C8).
    let Actor::Agent(caller) = who.actor else {
        let actor = who.actor;
        with_core(app, move |core, _| Ok(core.start_may_spawn(id, &actor)?)).await?;
        return Err(ApiError::NotVerified(NotVerified {
            reason: VerifyReason::InOrcaTerminalWithoutClaim { handle: None },
            data_age_ms: None,
            moved: false,
        }));
    };
    match req.phase {
        StartPhase::Check => {
            let p = app.published();
            let (cap, cause, once) = (req.capacity_override, req.restart_cause, req.once);
            with_core(app, move |core, _| {
                let r = core.start_check(
                    id,
                    &who.actor,
                    cap.as_deref(),
                    cause.as_deref(),
                    once.as_ref(),
                )?;
                if let Err(e) = model_known(&r.entry.entry) {
                    core.lease_release(id, LeaseRef::Token(&r.lease));
                    return Err(CoreError::Rule(e).into());
                }
                let (placement, base_branch) = placement(&p, caller.handle.as_str(), &r.repo);
                let from = current(&p, caller.handle.as_str());
                let standards = core.standards(id);
                let (experts, _) = core.start_lines(id, None)?;
                Ok(to_json(&plan(
                    core.matrix(),
                    standards.as_deref(),
                    &r.item,
                    r.entry,
                    r.lease,
                    r.path.to_string_lossy().into(),
                    placement,
                    base_branch,
                    from,
                    &experts,
                )))
            })
            .await
        }
        StartPhase::Abort {
            lease,
            reason,
            blocked,
            terminal,
            dispatch,
        } => {
            eprintln!("pernixd: start of {id} aborted by the CLI: {reason:?}");
            with_core(app, move |core, _| {
                // An older CLI sends no terminal: no start-blocked line (wait-permission D13).
                match (blocked, terminal) {
                    (Some(r), Some(t)) => {
                        core.abort_blocked_start(id, &lease, reason_code(&r), t, dispatch);
                    }
                    _ => core.lease_release(id, LeaseRef::Token(&lease)),
                }
                Ok(())
            })
            .await?;
            Ok(StatusCode::NO_CONTENT.into_response())
        }
        StartPhase::Record { lease, receipt } => {
            let Some(worktree) = resolve_worktree(&c, &receipt).await else {
                with_core(app, move |core, _| {
                    match &lease {
                        Some(t) => core.lease_release(id, LeaseRef::Token(t)),
                        None => core.lease_release(id, LeaseRef::Holder(&caller.handle)),
                    }
                    Ok(())
                })
                .await?;
                return Err(ApiError::Unavailable("worktree"));
            };
            let (key, cap, cause, once) =
                (req.key, req.capacity_override, req.restart_cause, req.once);
            let r = with_core(app, move |core, cache| {
                let mut out = Vec::new();
                core.start_record(
                    id,
                    key,
                    cap,
                    cause,
                    &receipt,
                    worktree,
                    &who.actor,
                    lease.as_deref(),
                    once,
                    &mut renderer(cache),
                    &mut out,
                )?;
                Ok(json(out))
            })
            .await;
            app.wake.notify_one();
            r
        }
    }
}

/// `pernix role start`: the rights, the role's agent and the caller's worktree. Records nothing:
/// the CLI starts the agent, as any worker the Coordinator starts.
pub async fn role_start(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let id = item_id(&id)?;
    let req: RoleStartRequest = parse(body, JSON_MAX)?;
    let actor = who.actor;
    let part = item_experts::role_part(req.role);
    let (entry, (experts, experts_unread)) = with_core(&c.app, move |core, _| {
        let entry = core.role_start_check(id, &req, &actor)?;
        model_known(&entry).map_err(CoreError::Rule)?;
        Ok((entry, core.start_lines(id, part)?))
    })
    .await?;
    // Only an agent passes the check: the Coordinator, verified by its Orca terminal.
    let own = match &who.actor {
        Actor::Agent(a) => own_worktree(&c.app.published(), a.handle.as_str()),
        Actor::Human | Actor::System => None,
    };
    let (handle, worktree, worktree_path) = own.ok_or(ApiError::Unavailable("worktree"))?;
    Ok(to_json(&RoleStartPlan {
        entry,
        worktree,
        worktree_path,
        from: parse_handle(&handle).ok(),
        experts,
        experts_unread,
    }))
}

/// Current handle, Orca id and path of the worktree the terminal of `handle` runs in.
fn own_worktree(p: &Published, handle: &str) -> Option<(Box<str>, Box<str>, Box<str>)> {
    let t = p.terms.at(handle)?;
    Some((
        t.handle.clone(),
        t.worktree_id.clone(),
        worktree_path(p, &t.worktree_id)?,
    ))
}

/// The caller's current handle: the row of `handle`, else its agent's (C5).
fn current(p: &Published, handle: &str) -> Option<Handle> {
    parse_handle(&p.terms.at(handle)?.handle).ok()
}

/// D2 inputs from the item, its Coordinator entry and the matrix (C14, D21, R12.8, R12.13).
#[allow(clippy::too_many_arguments, reason = "the plan's inputs")]
fn plan(
    matrix: &Matrix,
    standards: Option<&str>,
    item: &Item,
    chosen: RoleAgentView,
    lease: Box<str>,
    repo_path: Box<str>,
    placement: Placement,
    base_branch: Option<Box<str>>,
    from: Option<Handle>,
    experts: &[Box<str>],
) -> StartPlan {
    let entry = chosen.entry;
    let agent = entry.agent.as_str();
    let model = entry.model.as_ref().map_or("", |m| m.as_str());
    let (worker_model, pass_effort) = worker_args(matrix, &chosen);
    let effort_note = match entry.effort {
        Some(_) if !pass_effort && !matrix.model_required(agent) => {
            Some(format!("{agent} offers no model/effort choice").into())
        }
        Some(_) if model.is_empty() => Some(format!("no model set for {agent}").into()),
        Some(_) if !pass_effort => Some(format!("not in the last Orca list for {model}").into()),
        _ => None,
    };
    StartPlan {
        item: item.id,
        lease,
        agent: agent.into(),
        model: model.into(),
        worker_model,
        effort: entry.effort,
        pass_effort,
        effort_note,
        repo_path,
        placement,
        base_branch,
        from,
        name: format!("{}-{}", item.id, item.assignments.len() + 1).into(),
        task_title: format!("{} {}", item.id, item.title).into(),
        prompt: start_prompt(item, standards, experts).into(),
        // A Spec's or Task's assignee is its Coordinator; a Spike's has no role.
        role: (item.ty != ItemType::Spike).then(|| "coordinator".into()),
    }
}

/// `--model` of the CLI's single start call, and whether `--effort` goes with it. A default goes as given,
/// also for an alias Orca does not list (`opus`, it_59e90fcbf6 Q2); the item's own effort only
/// when listed for its model (assignee-start R12.13).
fn worker_args(matrix: &Matrix, chosen: &RoleAgentView) -> (Option<Box<str>>, bool) {
    let e = &chosen.entry;
    // An own-model agent passes its model always, and its effort when in its set, also when Orca
    // lists no models (custom-models D10, K2, K3).
    if let Some(row) = own_model::of(e.agent.as_str()) {
        let model = e.model.as_ref().map(|m| m.as_str().into());
        let pass = e.effort.is_some_and(|x| row.efforts.contains(&x.as_str()));
        return (model, pass);
    }
    let models = matrix
        .agent(e.agent.as_str())
        .map_or(&[][..], |a| &a.models);
    let Some(model) = e.model.as_ref().filter(|_| !models.is_empty()) else {
        return (None, false);
    };
    let listed = models.iter().find(|m| m.id.as_str() == model.as_str());
    let pass = e.effort.is_some_and(|x| {
        chosen.level != RoleAgentLevel::Item || listed.is_some_and(|m| m.efforts.contains(&x))
    });
    (Some(model.as_str().into()), pass)
}

/// A model the start cannot name yet: a token with no dictionary line on this computer (custom-models
/// D6, R8). Refused before the plan, so the start names it instead of dropping it.
fn model_known(entry: &RoleAgent) -> Result<(), RuleError> {
    match entry.model.as_ref() {
        Some(m) if models::is_token(m.as_str()) => Err(RuleError::ModelNotKnown {
            token: m.as_str().into(),
        }),
        _ => Ok(()),
    }
}

/// Caller in a worktree of the item's repo with a known main branch: `new-child` from that
/// branch; else `new-top-level` (D2).
fn placement(p: &Published, caller: &str, repo: &str) -> (Placement, Option<Box<str>>) {
    let s = &p.snap;
    let wt = |id: &str| s.worktrees.rows.iter().find(|w| *w.id == *id);
    let same_repo = p
        .terms
        .at(caller)
        .and_then(|t| wt(&t.worktree_id))
        .is_some_and(|w| *w.repo_id == *repo);
    let base = s
        .worktrees
        .rows
        .iter()
        .find(|w| *w.repo_id == *repo && w.main == Some(true))
        .and_then(|w| w.branch.as_deref())
        .map(|b| b.strip_prefix("refs/heads/").unwrap_or(b));
    match base {
        Some(b) if same_repo => (Placement::NewChild, Some(b.into())),
        _ => (Placement::NewTopLevel, None),
    }
}

/// Worktree path of the receipt: worker row by dispatch, else terminal row by handle; the
/// worktree row's path, else the part after `::` of its id. Waits for a fresh read (D10).
async fn resolve_worktree(c: &Conn, r: &StartReceipt) -> Option<Box<str>> {
    let app = &c.app;
    let mut p = app.published();
    if let Some(w) = worktree_of(&p, r) {
        return Some(w);
    }
    app.orca.read_now.store(true, Ordering::Release);
    app.orca.thread.unpark();
    let t0 = tokio::time::Instant::now();
    while t0.elapsed() < RECORD_WAIT {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let next = app.published();
        if !Arc::ptr_eq(&p, &next) {
            p = next;
            if let Some(w) = worktree_of(&p, r) {
                return Some(w);
            }
        }
    }
    None
}

fn worktree_of(p: &Published, r: &StartReceipt) -> Option<Box<str>> {
    let s = &p.snap;
    let id = s
        .workers
        .rows
        .iter()
        .find(|w| *w.dispatch_id == *r.dispatch.as_str())
        .and_then(|w| w.worktree_id.as_deref())
        .or_else(|| {
            s.terminals
                .rows
                .iter()
                .find(|t| *t.handle == *r.terminal.as_str())
                .map(|t| &*t.worktree_id)
        })?;
    worktree_path(p, id)
}

fn worktree_path(p: &Published, id: &str) -> Option<Box<str>> {
    match p.snap.worktrees.rows.iter().find(|w| *w.id == *id) {
        Some(w) => Some(w.path.clone()),
        None => id.split_once("::").map(|(_, path)| path.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::{AgentRole, RoleAgent};

    /// The placeholder lists `opus-5.5`, not the alias `opus`.
    #[test]
    fn default_effort_passes_for_an_unlisted_alias() {
        let args = |level| {
            let view = RoleAgentView {
                role: AgentRole::Coordinator,
                entry: RoleAgent::builtin(),
                level,
            };
            worker_args(&Matrix::placeholder(), &view)
        };
        assert_eq!(args(RoleAgentLevel::BuiltIn), (Some("opus".into()), true));
        assert_eq!(args(RoleAgentLevel::Global), (Some("opus".into()), true));
        assert_eq!(args(RoleAgentLevel::Item), (Some("opus".into()), false));
    }
}
