//! The axum `Router` (design "Routes") and the `Who` / `Idem` extractors.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 10"
)]

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use bytes::Bytes;
use pernix_engine::Core;
use pernix_engine::orca::Shared;
use pernix_model::{Actor, Channel, IdemKey};

use crate::auth::{CliToken, OpenTokens, Sessions};
use crate::errors::ApiError;
use crate::listen::ConnInfo;
use crate::markdown::Cache;

/// Daemon-wide state shared by every connection.
pub struct App {
    pub core: Arc<Mutex<Core>>,
    pub orca: Arc<Shared>,
    pub cli_token: CliToken,
    pub open: Mutex<OpenTokens>,
    pub sessions: Mutex<Sessions>,
    pub markdown: Cache,
    /// Pre-encoded `/healthz` body, rebuilt when the `ui` state changes.
    pub health: Mutex<Bytes>,
    pub ui_port: u16,
}

/// Router state: the app plus this connection's facts.
#[derive(Clone)]
pub struct Conn {
    pub app: Arc<App>,
    pub info: ConnInfo,
}

/// Every route of both listeners; `/api/*` need auth.
pub fn router() -> Router<Conn> {
    todo!()
}

/// Actor and channel of a request (design "Actor resolution").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Who {
    pub actor: Actor,
    pub channel: Channel,
}

impl FromRequestParts<Conn> for Who {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Conn) -> Result<Who, ApiError> {
        todo!()
    }
}

/// `Idempotency-Key`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Idem(pub IdemKey);

impl FromRequestParts<Conn> for Idem {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Conn) -> Result<Idem, ApiError> {
        todo!()
    }
}
