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
use pernix_engine::lease::LeaseRef;
use pernix_engine::orca::Published;
use pernix_engine::prompt::start_prompt;
use pernix_engine::rules::matrix::Matrix;
use pernix_engine::verify::NotVerified;
use pernix_model::wire::{
    AgentEntryView, AgentMatrixView, ModelEntryView, Placement, StartFlowRequest, StartPhase,
    StartPlan, StartReceipt, VerifyReason,
};
use pernix_model::{Actor, Item};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::routes::{Conn, Gate, JSON_MAX, Who, item_id, json_bytes, only, parse, renderer};
use crate::routes::{json, to_json, with_core};

/// Record phase wait for the receipt's worker or terminal row (D10).
const RECORD_WAIT: Duration = Duration::from_secs(3);

/// The core's matrix as JSON. Wire unchanged until task 10.3: agent efforts = union of its
/// models' efforts, `workerStart` = model id.
pub async fn agents(_g: Gate, State(c): State<Conn>, _who: Who) -> Result<Response, ApiError> {
    let m = with_core(&c.app, |core, _| Ok(Arc::clone(core.matrix()))).await?;
    let v = AgentMatrixView {
        agents: m
            .agents()
            .iter()
            .map(|a| {
                let mut efforts = Vec::new();
                for e in a.models.iter().flat_map(|m| m.efforts.iter()) {
                    if !efforts.contains(e) {
                        efforts.push(*e);
                    }
                }
                AgentEntryView {
                    name: a.name.as_str(),
                    models: a
                        .models
                        .iter()
                        .map(|m| ModelEntryView {
                            name: m.id.as_str(),
                            worker_start: Some(m.id.as_str()),
                            recommended: m.recommended,
                        })
                        .collect(),
                    pass_effort: !efforts.is_empty(),
                    efforts,
                }
            })
            .collect(),
    };
    Ok(json_bytes(Bytes::from(
        serde_json::to_vec(&v).unwrap_or_default(),
    )))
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
        }));
    };
    match req.phase {
        StartPhase::Check => {
            let p = app.published();
            let (cap, cause) = (req.capacity_override, req.restart_cause);
            with_core(app, move |core, _| {
                let r = core.start_check(id, &who.actor, cap.as_deref(), cause.as_deref())?;
                let (placement, base_branch) = placement(&p, caller.handle.as_str(), &r.repo);
                Ok(to_json(&plan(
                    core.matrix(),
                    &r.item,
                    r.lease,
                    r.path.to_string_lossy().into(),
                    placement,
                    base_branch,
                )))
            })
            .await
        }
        StartPhase::Abort { lease, reason } => {
            eprintln!("pernixd: start of {id} aborted by the CLI: {reason:?}");
            with_core(app, move |core, _| {
                core.lease_release(id, LeaseRef::Token(&lease));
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
            let (key, cap, cause) = (req.key, req.capacity_override, req.restart_cause);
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

/// D2 inputs from the item and the matrix.
fn plan(
    matrix: &Matrix,
    item: &Item,
    lease: Box<str>,
    repo_path: Box<str>,
    placement: Placement,
    base_branch: Option<Box<str>>,
) -> StartPlan {
    let agent = item.agent.as_ref().map_or("", |a| a.as_str());
    let model = item.model.as_ref().map_or("", |m| m.as_str());
    let entry = matrix.agent(agent);
    StartPlan {
        item: item.id,
        lease,
        agent: agent.into(),
        model: model.into(),
        worker_model: entry
            .and_then(|e| e.models.iter().find(|m| m.id.as_str() == model))
            .map(|m| m.id.as_str().into()),
        effort: item.effort,
        pass_effort: entry.is_some_and(|e| e.models.iter().any(|m| !m.efforts.is_empty())),
        repo_path,
        placement,
        base_branch,
        name: format!("{}-{}", item.id, item.assignments.len() + 1).into(),
        task_title: format!("{} {}", item.id, item.title).into(),
        prompt: start_prompt(item).into(),
    }
}

/// Caller in a worktree of the item's repo with a known main branch: `new-child` from that
/// branch; else `new-top-level` (D2).
fn placement(p: &Published, caller: &str, repo: &str) -> (Placement, Option<Box<str>>) {
    let s = &p.snap;
    let wt = |id: &str| s.worktrees.rows.iter().find(|w| *w.id == *id);
    let same_repo = s
        .terminals
        .rows
        .iter()
        .find(|t| *t.handle == *caller)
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
    match s.worktrees.rows.iter().find(|w| *w.id == *id) {
        Some(w) => Some(w.path.clone()),
        None => id.split_once("::").map(|(_, path)| path.into()),
    }
}
