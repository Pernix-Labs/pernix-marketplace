//! Project routes (project-store D8): view, history, commands on both listeners, migrate on the
//! CLI listener only. Every route takes the stored key as `?project=` (D1 "Key on the wire").

use std::sync::Arc;

use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::response::Response;
use bytes::Bytes;
use pernix_model::wire::{MigrateStatus, ProjectCommand, ProjectMigrateRequest, ProjectQuery};
use pernix_model::{Action, ItemId};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::markdown::Cache;
use crate::routes::{
    Conn, Gate, Idem, JSON_MAX, Who, json, only, parse, renderer, to_json, with_core,
};

/// A charter belongs to no item: image routes of this id never resolve.
const NO_ITEM: ItemId = ItemId::from_raw([0; 5]);

/// Absent or unparseable `project=` (or `retired=`) -> `bad-request` field `project` (D1).
fn query(q: Result<Query<ProjectQuery>, QueryRejection>) -> Result<ProjectQuery, ApiError> {
    q.map(|Query(q)| q)
        .map_err(|_| ApiError::BadRequest("project"))
}

/// Charter markdown through the item renderer and its sanitizer (R1.7).
fn charter_html(cache: &Cache) -> impl FnMut(&str) -> Arc<str> + '_ {
    let mut r = renderer(cache);
    move |src| r(src, NO_ITEM)
}

/// `GET /api/project?project=<key>[&retired=true]`.
pub async fn view(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    q: Result<Query<ProjectQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        let retired = q.retired.unwrap_or(false);
        core.project_view(&q.project, retired, &mut charter_html(cache), &mut out)?;
        Ok(json(out))
    })
    .await
}

/// `GET /api/project/history?project=<key>`.
pub async fn history(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    q: Result<Query<ProjectQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        core.project_history(&q.project, &mut charter_html(cache), &mut out)?;
        Ok(json(out))
    })
    .await
}

/// `POST /api/project/commands?project=<key>` with `Idempotency-Key`.
pub async fn commands(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(k): Idem,
    q: Result<Query<ProjectQuery>, QueryRejection>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    let cmd: ProjectCommand = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        let r = core.project_command(&q.project, &cmd, k, &who.actor, who.channel)?;
        Ok(to_json(&r))
    })
    .await;
    // Appends ride the commit debounce.
    c.app.wake.notify_one();
    r
}

/// `POST /api/project/migrate?project=<key>`: CLI listener, human only (D7, as `/api/repos/migrate`).
pub async fn migrate(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    q: Result<Query<ProjectQuery>, QueryRejection>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    who?.human_only(Action::Create)?;
    let q = query(q)?;
    let req: ProjectMigrateRequest = parse(body, JSON_MAX)?;
    let dry = req.dry_run;
    let r = with_core(&c.app, move |core, _| {
        Ok(core.project_migrate(&q.project, &req)?)
    })
    .await?;
    if r.result == MigrateStatus::Created && !dry {
        c.app.wake.notify_one();
    }
    Ok(to_json(&r))
}
