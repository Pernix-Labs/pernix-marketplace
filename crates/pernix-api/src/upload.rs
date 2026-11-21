//! Upload body: cap read, media from `Content-Type`, magic bytes, `Core::stage` (R9.1, R9.2).
#![allow(
    unused_variables,
    clippy::unused_async,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 5"
)]

use axum::body::Body;
use bytes::Bytes;
use pernix_engine::Core;
use pernix_model::wire::Staged;
use pernix_model::{ImageReject, ItemId, MediaType};

use crate::errors::ApiError;

/// Media from `Content-Type`.
pub fn media(content_type: Option<&[u8]>) -> Result<MediaType, ApiError> {
    todo!()
}

/// `IMAGE_MAX` for images, `FILE_MAX` otherwise.
pub fn cap(media: &MediaType) -> u64 {
    todo!()
}

/// Reads at most `cap + 1` bytes; over cap -> `too-large`.
pub async fn read_capped(body: Body, cap: u64) -> Result<Bytes, ApiError> {
    todo!()
}

/// Leading bytes must match the declared image type; SVG is never an image.
pub fn check_magic(media: &MediaType, bytes: &[u8]) -> Result<(), ImageReject> {
    todo!()
}

/// Magic check then `Core::stage`.
pub fn stage(
    core: &mut Core,
    item: ItemId,
    media: &MediaType,
    bytes: &[u8],
) -> Result<Staged, ApiError> {
    todo!()
}
