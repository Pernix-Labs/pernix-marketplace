//! `GET` / `PUT /api/limit`: the in-progress item limit and its count (assignee-start C16).
//! Who may set it is `Core::set_limit`'s rule (FD11); a UI session is the human.

use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::response::Response;
use bytes::Bytes;
use pernix_model::wire::SetLimit;

use crate::errors::ApiError;
use crate::routes::{Conn, Gate, JSON_MAX, Who, parse, to_json, with_core};

pub async fn get(_g: Gate, State(c): State<Conn>, _who: Who) -> Result<Response, ApiError> {
    with_core(&c.app, |core, _| Ok(to_json(&core.in_progress_view()))).await
}

pub async fn put(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: SetLimit = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        core.set_limit(req.in_progress_limit, &who.actor)?;
        Ok(to_json(&core.in_progress_view()))
    })
    .await;
    // Planned items' `blocked (capacity)` flags follow the new limit: publish them.
    c.app.wake.notify_one();
    r
}
