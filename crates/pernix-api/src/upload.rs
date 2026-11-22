//! Upload body: cap read, media from `Content-Type`, magic bytes, `Core::stage` (R9.1, R9.2).

use axum::body::Body;
use bytes::Bytes;
use http_body_util::BodyExt as _;
use pernix_engine::Core;
use pernix_model::wire::Staged;
use pernix_model::{FILE_MAX, IMAGE_MAX, ImageReject, ItemId, MediaType};

use crate::errors::ApiError;

/// Media from `Content-Type`.
pub fn media(content_type: Option<&[u8]>) -> Result<MediaType, ApiError> {
    let raw = content_type.ok_or(ApiError::BadRequest("content-type"))?;
    let raw = std::str::from_utf8(raw).map_err(|_| ApiError::BadRequest("content-type"))?;
    let essence = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if essence.is_empty() {
        return Err(ApiError::BadRequest("content-type"));
    }
    Ok(match essence.as_str() {
        "image/png" => MediaType::Png,
        "image/jpeg" => MediaType::Jpeg,
        "image/gif" => MediaType::Gif,
        "image/webp" => MediaType::Webp,
        "text/markdown" | "text/x-markdown" => MediaType::Markdown,
        _ => MediaType::Other(essence.into()),
    })
}

/// `IMAGE_MAX` for images, `FILE_MAX` otherwise.
pub fn cap(media: &MediaType) -> u64 {
    if media.is_image() {
        IMAGE_MAX
    } else {
        FILE_MAX
    }
}

/// Reads at most `cap + 1` bytes; over cap -> `too-large`.
pub async fn read_capped(body: Body, cap: u64) -> Result<Bytes, ApiError> {
    let mut body = body;
    let mut buf = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| ApiError::BadRequest("body"))?;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        if (buf.len() + data.len()) as u64 > cap {
            return Err(ApiError::TooLarge(cap));
        }
        buf.extend_from_slice(&data);
    }
    Ok(buf.into())
}

/// Leading bytes must match the declared image type; SVG is never an image.
pub fn check_magic(media: &MediaType, bytes: &[u8]) -> Result<(), ImageReject> {
    let ok = match media {
        MediaType::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        MediaType::Jpeg => bytes.starts_with(b"\xff\xd8\xff"),
        MediaType::Gif => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        MediaType::Webp => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        MediaType::Other(t) => !t.starts_with("image/svg"),
        MediaType::Markdown => true,
    };
    if ok {
        Ok(())
    } else {
        Err(ImageReject::MediaType)
    }
}

/// Magic check then `Core::stage`.
pub fn stage(
    core: &mut Core,
    item: ItemId,
    media: &MediaType,
    bytes: &[u8],
) -> Result<Staged, ApiError> {
    check_magic(media, bytes).map_err(ApiError::Image)?;
    Ok(core.stage(item, bytes, media)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";
    const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";

    fn m(ct: &str) -> MediaType {
        media(Some(ct.as_bytes())).unwrap()
    }

    #[test]
    fn media_from_content_type() {
        assert_eq!(m("image/png"), MediaType::Png);
        assert_eq!(m("IMAGE/JPEG"), MediaType::Jpeg);
        assert_eq!(m("image/gif"), MediaType::Gif);
        assert_eq!(m("image/webp"), MediaType::Webp);
        assert_eq!(m("text/markdown; charset=utf-8"), MediaType::Markdown);
        assert_eq!(
            m("application/pdf"),
            MediaType::Other("application/pdf".into())
        );
        for bad in [None, Some(&b""[..]), Some(&b" ; x"[..]), Some(&b"\xff"[..])] {
            assert!(matches!(
                media(bad),
                Err(ApiError::BadRequest("content-type"))
            ));
        }
    }

    #[test]
    fn magic_bytes_per_type() {
        let cases = [
            (MediaType::Png, PNG),
            (MediaType::Jpeg, JPEG),
            (MediaType::Gif, GIF),
            (MediaType::Webp, WEBP),
        ];
        for (media, ok) in &cases {
            assert_eq!(check_magic(media, ok), Ok(()), "{media:?}");
            // Mismatch: every other image's bytes, and empty.
            for (other, bytes) in &cases {
                if other != media {
                    assert_eq!(check_magic(media, bytes), Err(ImageReject::MediaType));
                }
            }
            assert_eq!(check_magic(media, b""), Err(ImageReject::MediaType));
            assert_eq!(check_magic(media, SVG), Err(ImageReject::MediaType));
        }
        assert_eq!(
            check_magic(&MediaType::Webp, b"RIFF\0\0\0\0WAVE"),
            Err(ImageReject::MediaType)
        );
    }

    #[test]
    fn svg_rejected() {
        assert_eq!(
            check_magic(&m("image/svg+xml"), SVG),
            Err(ImageReject::MediaType)
        );
        assert_eq!(check_magic(&m("application/pdf"), b"%PDF-1.7"), Ok(()));
        assert_eq!(check_magic(&MediaType::Markdown, b"# t"), Ok(()));
    }

    #[test]
    fn caps() {
        assert_eq!(cap(&MediaType::Png), IMAGE_MAX);
        assert_eq!(cap(&MediaType::Markdown), FILE_MAX);
        assert_eq!(cap(&m("application/zip")), FILE_MAX);
    }

    #[tokio::test]
    async fn read_at_and_over_cap() {
        let at = vec![7u8; 64];
        assert_eq!(read_capped(Body::from(at.clone()), 64).await.unwrap(), at);
        assert!(matches!(
            read_capped(Body::from(vec![7u8; 65]), 64).await,
            Err(ApiError::TooLarge(64))
        ));
        // Real caps, cap + 1.
        let over = vec![0u8; usize::try_from(FILE_MAX).unwrap() + 1];
        assert!(matches!(
            read_capped(Body::from(over), FILE_MAX).await,
            Err(ApiError::TooLarge(FILE_MAX))
        ));
        let at = vec![0u8; usize::try_from(IMAGE_MAX).unwrap()];
        assert_eq!(
            read_capped(Body::from(at), IMAGE_MAX).await.unwrap().len() as u64,
            IMAGE_MAX
        );
    }
}
