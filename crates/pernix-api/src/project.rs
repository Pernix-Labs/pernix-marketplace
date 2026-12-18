//! Project routes (project-store D8): view, history, commands on both listeners, migrate on the
//! CLI listener only. Every route takes the stored key as `?project=` (D1 "Key on the wire").

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::response::Response;
use bytes::Bytes;
use pernix_engine::CoreError;
use pernix_model::text::parse_project_key;
use pernix_model::wire::{
    HISTORY_PAGE, HISTORY_PAGE_MAX, MigrateStatus, ProjectCommand, ProjectMigrateRequest,
    ProjectQuery,
};
use pernix_model::{Action, ItemId, ProjectEventId};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::markdown::Cache;
use crate::routes::{
    Conn, Gate, Idem, JSON_MAX, Who, json, only, parse, renderer, to_json, with_core,
};

/// Off for one release (it_3402bde059 BRK-1): a pernixd from before notes fails the whole project
/// file on a note line, so this release only reads notes. The follow-up sets it to `true`.
const NOTE_WRITES: bool = false;
const NOTE_WRITES_OFF: &str = concat!(
    "pernix ",
    env!("CARGO_PKG_VERSION"),
    " reads notes only: adding or changing a note opens in the next release"
);

/// A charter belongs to no item: image routes of this id never resolve.
const NO_ITEM: ItemId = ItemId::from_raw([0; 5]);

type RawQuery = Result<Query<HashMap<String, String>>, QueryRejection>;

/// `bad-request` naming the field: `project` when absent or unparseable (D1), else `retired`,
/// `before` or `limit` (1-200) when that value is bad.
fn query(q: RawQuery) -> Result<ProjectQuery, ApiError> {
    let Query(m) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let field = |name: &'static str| m.get(name).map(String::as_str);
    let bad = |name| move || ApiError::BadRequest(name);
    let project = field("project")
        .and_then(|v| parse_project_key(v).ok())
        .ok_or_else(bad("project"))?;
    let retired = field("retired")
        .map(|v| match v {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
        .map(|v| v.ok_or_else(bad("retired")))
        .transpose()?;
    let before = field("before")
        .map(|v| ProjectEventId::parse(v).map_err(|_| bad("before")()))
        .transpose()?;
    let limit = field("limit")
        .map(|v| {
            v.parse()
                .ok()
                .filter(|n| (1..=HISTORY_PAGE_MAX).contains(n))
                .ok_or_else(bad("limit"))
        })
        .transpose()?;
    Ok(ProjectQuery {
        project,
        retired,
        before,
        limit,
    })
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
    q: RawQuery,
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

/// `GET /api/project/history?project=<key>[&before=<event id>][&limit=<n>]`: newest first.
pub async fn history(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    q: RawQuery,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        let limit = q.limit.unwrap_or(HISTORY_PAGE) as usize;
        core.project_history(
            &q.project,
            q.before,
            limit,
            &mut charter_html(cache),
            &mut out,
        )?;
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
    q: RawQuery,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    let cmd: ProjectCommand = parse(body, JSON_MAX)?;
    if !NOTE_WRITES && matches!(cmd, ProjectCommand::AddNote { .. }) {
        return Err(ApiError::Core(CoreError::BadValue {
            field: "kind",
            reason: NOTE_WRITES_OFF,
        }));
    }
    crate::role_agents::gate(matches!(cmd, ProjectCommand::SetRoleAgent { .. }))?;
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
    q: RawQuery,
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
