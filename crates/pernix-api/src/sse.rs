//! `/api/events`: replay from the ring, then the broadcast; keepalive 15 s; lag -> `resync` and close.
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 10"
)]

use std::time::Duration;

use axum::body::Body;
use bytes::Bytes;
use pernix_engine::events::Ev;
use tokio::sync::broadcast;

pub const KEEPALIVE: Duration = Duration::from_secs(15);
pub const KEEPALIVE_FRAME: &[u8] = b":\n\n";
pub const RESYNC_FRAME: &[u8] = b"event: resync\ndata: {}\n\n";

/// `Last-Event-ID` or `?since=`: `<boot hex>-<pos>`.
pub fn parse_since(v: &str) -> Option<(u64, u64)> {
    todo!()
}

/// `replay` frames first (or `resync` when `None`), then live frames for a `Human` UI stream.
pub fn body(replay: Option<Vec<Bytes>>, rx: broadcast::Receiver<Ev>) -> Body {
    todo!()
}
