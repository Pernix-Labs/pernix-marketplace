//! CLI-only spec DAG routes (spec-engine C8): `POST /api/items/{id}/dag` (check, record,
//! abort) and `GET /api/items/{id}/dag/spec`. The daemon plans, renders and records; the CLI
//! makes every Orca call.

use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use pernix_engine::lease::LeaseRef;
use pernix_engine::verify::NotVerified;
use pernix_model::wire::{DagPhase, DagRequest, VerifyReason};
use pernix_model::{Actor, Coord, GitSha};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::routes::{Conn, Gate, JSON_MAX, Who, item_id, json, only, parse, renderer, with_core};

/// Largest plan answer: what the CLI reads back (`pernix-cli` `http::BODY_MAX`). Every task
/// carries `## All tasks` and the standards file, so a plan outgrows `JSON_MAX` (it_088b21836c).
const PLAN_MAX: u64 = pernix_model::IMAGE_MAX;

pub async fn dag(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let id = item_id(&id)?;
    // The CLI records under its terminal: a verified agent only, as the start route (C8).
    let Actor::Agent(caller) = who.actor else {
        return Err(ApiError::NotVerified(NotVerified {
            reason: VerifyReason::InOrcaTerminalWithoutClaim { handle: None },
            data_age_ms: None,
            moved: false,
        }));
    };
    let DagRequest { key, phase } = parse(body, JSON_MAX)?;
    let app = &c.app;
    let r = match phase {
        DagPhase::Check { op } => {
            with_core(app, move |core, cache| {
                let mut out = Vec::new();
                core.dag_check(id, key, op, &who.actor, &mut renderer(cache), &mut out)?;
                let size = out.len() as u64;
                if size > PLAN_MAX && out.starts_with(br#"{"plan""#) {
                    // A plan the CLI could not read back; a plan commits nothing.
                    eprintln!("pernixd: DAG plan of {id} over {PLAN_MAX} bytes");
                    core.dag_abort(id, LeaseRef::Holder(&caller.handle));
                    return Err(ApiError::PlanTooLarge {
                        size,
                        limit: PLAN_MAX,
                    });
                }
                Ok(json(out))
            })
            .await
        }
        DagPhase::Record { lease, rec } => {
            with_core(app, move |core, cache| {
                let mut out = Vec::new();
                core.dag_record(
                    id,
                    key,
                    &lease,
                    rec,
                    &who.actor,
                    &mut renderer(cache),
                    &mut out,
                )?;
                Ok(json(out))
            })
            .await
        }
        DagPhase::Abort { lease, reason } => {
            eprintln!("pernixd: DAG op on {id} aborted by the CLI: {reason:?}");
            with_core(app, move |core, _| {
                core.dag_abort(id, LeaseRef::Token(&lease));
                Ok(())
            })
            .await?;
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
    };
    app.wake.notify_one();
    r
}

/// `GET /api/items/{id}/dag/spec?coord=<c>[&sha=<sha>[&note=<line>]]`.
#[derive(serde::Deserialize)]
pub struct SpecQuery {
    coord: Coord,
    sha: Option<GitSha>,
    note: Option<Box<str>>,
}

pub async fn spec(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
    q: Result<Query<SpecQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    who?;
    let id = item_id(&id)?;
    let Query(SpecQuery { coord, sha, note }) = q.map_err(|_| ApiError::BadRequest("query"))?;
    if sha.is_none() && note.is_some() {
        return Err(ApiError::BadRequest("note"));
    }
    let text = with_core(&c.app, move |core, _| {
        Ok(core.dag_spec(id, coord, sha.as_ref().map(|s| (s, note.as_deref())))?)
    })
    .await?;
    let mut r = text.into_response();
    r.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    Ok(r)
}
