//! Item expert routes (it_6ecb454421 design "Data and wire changes"): `GET` and `POST
//! /api/items/{id}/experts` on both listeners. pernixd checks rights (D11); one line per
//! `Idempotency-Key`.

use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use bytes::Bytes;
use pernix_model::ExpertAssignPost;

use crate::errors::ApiError;
use crate::routes::{Conn, Gate, JSON_MAX, Who, idem_key, item_id, json_body, to_json, with_core};

pub async fn get(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    who?;
    let id = item_id(&id)?;
    let v = with_core(&c.app, move |core, _| Ok(core.item_experts(id)?)).await?;
    Ok(to_json(&v))
}

pub async fn post(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let who = who?;
    let key = idem_key(&headers)?;
    let id = item_id(&id)?;
    let post: ExpertAssignPost = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|e| ApiError::Body(e.to_string().into()))?;
    let v = with_core(&c.app, move |core, _| {
        Ok(core.item_experts_post(id, key, &post, &who.actor, who.channel)?)
    })
    .await?;
    // The line rides the commit debounce, as item commands do.
    c.app.wake.notify_one();
    Ok(to_json(&v))
}
