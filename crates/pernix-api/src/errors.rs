//! `ApiError` -> status + `wire::Error` (R6.5).
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 8"
)]

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pernix_engine::CoreError;
use pernix_engine::verify::NotVerified;
use pernix_model::ImageReject;
use pernix_model::wire::AuthReason;

#[derive(Debug)]
pub enum ApiError {
    Core(CoreError),
    Auth(AuthReason),
    NotVerified(NotVerified),
    BadRequest(&'static str),
    Image(ImageReject),
    NotFound(Box<str>),
    TooLarge(u64),
    Unavailable(&'static str),
    /// `Host` mismatch: 421, no body.
    Misdirected,
}

impl ApiError {
    pub fn status(&self) -> StatusCode {
        todo!()
    }
}

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> ApiError {
        ApiError::Core(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        todo!()
    }
}
