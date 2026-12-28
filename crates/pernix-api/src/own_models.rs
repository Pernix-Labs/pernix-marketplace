//! Saved names of own-model agents (custom-models D20): `GET|POST|DELETE /api/settings/models`.

use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::response::Response;
use bytes::Bytes;
use pernix_model::wire;

use crate::errors::ApiError;
use crate::routes::{Conn, Gate, JSON_MAX, Who, json_body, to_json, with_core};

/// Saved names of every own-model agent: any actor reads them.
pub async fn get(_g: Gate, State(c): State<Conn>, _who: Who) -> Result<Response, ApiError> {
    with_core(&c.app, |core, _| Ok(to_json(&core.own_models_view()))).await
}

/// Saves a name: the human, or the foreman with the human's quote.
pub async fn post(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: wire::OwnModelChange = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|_| ApiError::BadRequest("model"))?;
    let r = with_core(&c.app, move |core, _| {
        Ok(to_json(&core.set_own_model(&req, &who.actor)?))
    })
    .await;
    c.app.wake.notify_one();
    r
}

/// Forgets a saved name: the human, or the foreman with the human's quote.
pub async fn delete(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: wire::OwnModelChange = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|_| ApiError::BadRequest("model"))?;
    let r = with_core(&c.app, move |core, _| {
        Ok(to_json(&core.remove_own_model(&req, &who.actor)?))
    })
    .await;
    c.app.wake.notify_one();
    r
}
