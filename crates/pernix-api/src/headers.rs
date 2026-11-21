//! Security headers on every UI response (R5.10).
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 8"
)]

use axum::http::HeaderMap;

/// CSP, nosniff, Referrer-Policy, X-Frame-Options, Cache-Control.
pub fn apply(headers: &mut HeaderMap) {
    todo!()
}
