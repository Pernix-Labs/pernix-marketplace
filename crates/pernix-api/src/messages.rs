//! Foreman messages over HTTP (foreman-messages C5). The web app submits and answers on the UI
//! listener, the foreman asks and finishes on the CLI listener. The engine checks the actor.

use std::io::Read as _;

use axum::body::Body;
use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::Response;
use bytes::Bytes;
use pernix_model::MessageId;
use pernix_model::wire::{AnswerMessage, AskMessage, FinishMessage, SubmitMessage};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::routes::{
    Conn, Gate, JSON_MAX, Who, file_response, idem_key, late_foreman, not_allowed, only, parse,
    renderer, to_json, with_core,
};
use crate::upload;

#[derive(serde::Deserialize)]
pub struct OpenQuery {
    open: Option<u8>,
}

fn message_id(s: &str) -> Result<MessageId, ApiError> {
    MessageId::parse(s).map_err(|_| ApiError::BadRequest("id"))
}

/// `GET /api/messages[?open=1]`: unfinished only with `open=1`, else with the newest done ones.
pub async fn list(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    q: Result<Query<OpenQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let Query(q) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let who = who?;
    let (open, ch) = (q.open == Some(1), who.channel);
    with_core(&c.app, move |core, cache| {
        Ok(to_json(&core.messages(open, ch, &mut renderer(cache))))
    })
    .await
}

/// `GET /api/messages/{id}`: any caller, also for done messages.
pub async fn show(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let who = who?;
    let (id, ch) = (message_id(&id)?, who.channel);
    with_core(&c.app, move |core, cache| {
        Ok(to_json(&core.message(id, ch, &mut renderer(cache))?))
    })
    .await
}

/// `POST /api/messages`: the web app's new message; the engine refuses every other caller.
pub async fn submit(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    let who = who?;
    let key = idem_key(&headers)?;
    let req: SubmitMessage = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, cache| {
        let m = core.message_submit(req, key, &who.actor, who.channel, &mut renderer(cache))?;
        Ok(to_json(&m))
    })
    .await;
    c.app.wake.notify_one();
    r
}

/// `POST /api/messages/{id}/answer`: the web app's answer to the open question.
pub async fn answer(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    let who = who?;
    let key = idem_key(&headers)?;
    let (id, req): (MessageId, AnswerMessage) = (message_id(&id)?, parse(body, JSON_MAX)?);
    let r = with_core(&c.app, move |core, cache| {
        let m =
            core.message_answer(id, &req, key, &who.actor, who.channel, &mut renderer(cache))?;
        Ok(to_json(&m))
    })
    .await;
    c.app.wake.notify_one();
    r
}

/// `POST /api/messages/{id}/ask`: the foreman's question, CLI listener only.
pub async fn ask(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let key = idem_key(&headers)?;
    let (id, req): (MessageId, AskMessage) = (message_id(&id)?, parse(body, JSON_MAX)?);
    let go = |who: Who| {
        let req = req.clone();
        with_core(&c.app, move |core, cache| {
            let m =
                core.message_ask(id, &req, key, &who.actor, who.channel, &mut renderer(cache))?;
            Ok(to_json(&m))
        })
    };
    let mut r = go(who).await;
    if let Some(fm) = late_foreman(&c.app, who, not_allowed(&r)).await {
        r = go(fm).await;
    }
    c.app.wake.notify_one();
    r
}

/// `POST /api/messages/{id}/finish`: the foreman's result, CLI listener only.
pub async fn finish(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let key = idem_key(&headers)?;
    let (id, req): (MessageId, FinishMessage) = (message_id(&id)?, parse(body, JSON_MAX)?);
    let go = |who: Who| {
        let req = req.clone();
        with_core(&c.app, move |core, cache| {
            let m =
                core.message_finish(id, req, key, &who.actor, who.channel, &mut renderer(cache))?;
            Ok(to_json(&m))
        })
    };
    let mut r = go(who).await;
    if let Some(fm) = late_foreman(&c.app, who, not_allowed(&r)).await {
        r = go(fm).await;
    }
    c.app.wake.notify_one();
    r
}

/// `POST /api/messages/uploads`: one image of a message not yet submitted, the body raw.
pub async fn upload(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    who?;
    let media = upload::media(headers.get(CONTENT_TYPE).map(HeaderValue::as_bytes))?;
    let bytes = upload::read_capped(body, upload::cap(&media)).await?;
    with_core(&c.app, move |core, _| {
        upload::check_magic(&media, &bytes).map_err(ApiError::Image)?;
        Ok(to_json(&core.message_stage(&bytes, &media)?))
    })
    .await
}

/// `GET /api/messages/{id}/images/{n}`: image `n` (from 1) of the message, web app only.
pub async fn image(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path((id, n)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    who?;
    let (id, n) = (
        message_id(&id)?,
        n.parse::<u32>().map_err(|_| ApiError::BadRequest("n"))?,
    );
    let (bytes, media) = with_core(&c.app, move |core, _| {
        let (mut f, media) = core.message_image(id, n)?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)
            .map_err(|_| ApiError::Unavailable("message"))?;
        Ok((buf, media))
    })
    .await?;
    Ok(file_response(bytes, &media))
}
