//! Agent per built-in role (it_59e90fcbf6): `GET|PUT /api/settings/role-agents`.

use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::response::Response;
use bytes::Bytes;
use pernix_model::wire;

use crate::errors::ApiError;
use crate::routes::{Conn, Gate, JSON_MAX, Who, json_body, to_json, with_core};

/// Global entries and their history: any actor reads them.
pub async fn get(_g: Gate, State(c): State<Conn>, _who: Who) -> Result<Response, ApiError> {
    with_core(&c.app, |core, _| Ok(to_json(&core.role_agents_global()))).await
}

/// Sets a global entry: the human, or the foreman with the human's quote.
pub async fn put(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: wire::SetRoleAgent = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|_| ApiError::BadRequest("role"))?;
    let r = with_core(&c.app, move |core, _| {
        Ok(to_json(&core.set_role_agent_global(req, &who.actor)?))
    })
    .await;
    c.app.wake.notify_one();
    r
}
