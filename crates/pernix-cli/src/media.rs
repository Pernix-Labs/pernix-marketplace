//! Media sniffing and size pre-check for uploads.

use std::path::Path;

use pernix_model::{FILE_MAX, IMAGE_MAX, MediaType};

/// Content type for files that are neither image nor markdown (R8.1).
pub const OCTET: &str = "application/octet-stream";

/// Bytes of the file head [`sniff`] needs.
pub const HEAD: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Svg,
    /// `--image` whose bytes are no supported image.
    NotImage,
    TooLarge {
        limit: u64,
    },
}

/// Magic bytes of `head` (first bytes of the file), `.md` -> markdown, else octet-stream;
/// `len` checked against `IMAGE_MAX` / `FILE_MAX`.
pub fn sniff(path: &Path, head: &[u8], len: u64) -> Result<MediaType, Refused> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let media = if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        MediaType::Png
    } else if head.starts_with(b"\xFF\xD8\xFF") {
        MediaType::Jpeg
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        MediaType::Gif
    } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        MediaType::Webp
    } else if ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("svgz") || is_svg(head) {
        return Err(Refused::Svg);
    } else if ext.eq_ignore_ascii_case("md") {
        MediaType::Markdown
    } else {
        MediaType::Other(OCTET.into())
    };
    let limit = if media.is_image() {
        IMAGE_MAX
    } else {
        FILE_MAX
    };
    if len > limit {
        return Err(Refused::TooLarge { limit });
    }
    Ok(media)
}

/// [`sniff`] for `--image`: one of the four image types or refused.
pub fn image(path: &Path, head: &[u8], len: u64) -> Result<MediaType, Refused> {
    match sniff(path, head, len)? {
        m if m.is_image() => Ok(m),
        _ => Err(Refused::NotImage),
    }
}

/// `Content-Type` sent for `media`.
pub fn content_type(media: &MediaType) -> &str {
    match media {
        MediaType::Png => "image/png",
        MediaType::Jpeg => "image/jpeg",
        MediaType::Gif => "image/gif",
        MediaType::Webp => "image/webp",
        MediaType::Markdown => "text/markdown",
        MediaType::Other(t) => t,
    }
}

/// `<svg` root, optionally after a BOM, whitespace or an XML declaration.
fn is_svg(head: &[u8]) -> bool {
    let h = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let start = h
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(h.len());
    let h = h.get(start..).unwrap_or_default();
    h.starts_with(b"<svg") || (h.starts_with(b"<?xml") && h.windows(4).any(|w| w == b"<svg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0\0\x10JFIF";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";

    fn p(s: &str) -> &Path {
        Path::new(s)
    }

    #[test]
    fn magic_bytes() {
        assert_eq!(sniff(p("a.bin"), PNG, 10), Ok(MediaType::Png));
        assert_eq!(sniff(p("a"), JPEG, 10), Ok(MediaType::Jpeg));
        assert_eq!(sniff(p("a"), b"GIF87a..", 10), Ok(MediaType::Gif));
        assert_eq!(sniff(p("a"), b"GIF89a..", 10), Ok(MediaType::Gif));
        assert_eq!(sniff(p("a"), WEBP, 10), Ok(MediaType::Webp));
        assert_eq!(
            sniff(p("a"), b"RIFF\0\0\0\0WAVE", 10),
            Ok(MediaType::Other(OCTET.into()))
        );
    }

    #[test]
    fn mismatch_and_markdown() {
        // name says png, bytes do not: a plain file, refused as `--image`.
        assert_eq!(
            sniff(p("x.png"), b"hello", 5),
            Ok(MediaType::Other(OCTET.into()))
        );
        assert_eq!(image(p("x.png"), b"hello", 5), Err(Refused::NotImage));
        assert_eq!(image(p("x.md"), b"# t", 3), Err(Refused::NotImage));
        assert_eq!(image(p("x"), PNG, 5), Ok(MediaType::Png));
        assert_eq!(sniff(p("design.md"), b"# t", 3), Ok(MediaType::Markdown));
        assert_eq!(sniff(p("D.MD"), b"# t", 3), Ok(MediaType::Markdown));
        assert_eq!(content_type(&MediaType::Markdown), "text/markdown");
        assert_eq!(content_type(&MediaType::Other(OCTET.into())), OCTET);
    }

    #[test]
    fn svg_refused() {
        assert_eq!(sniff(p("a.svg"), b"", 0), Err(Refused::Svg));
        assert_eq!(sniff(p("a.txt"), b"  <svg xmlns=", 12), Err(Refused::Svg));
        assert_eq!(
            sniff(p("a"), b"<?xml version=\"1.0\"?><svg>", 26),
            Err(Refused::Svg)
        );
        assert_eq!(image(p("a.png"), b"<svg>", 5), Err(Refused::Svg));
        assert_eq!(
            sniff(p("a.xml"), b"<?xml?><doc/>", 13),
            Ok(MediaType::Other(OCTET.into()))
        );
    }

    #[test]
    fn limits_at_and_over() {
        assert_eq!(sniff(p("a"), PNG, IMAGE_MAX), Ok(MediaType::Png));
        assert_eq!(
            sniff(p("a"), PNG, IMAGE_MAX + 1),
            Err(Refused::TooLarge { limit: IMAGE_MAX })
        );
        assert_eq!(sniff(p("a.md"), b"#", FILE_MAX), Ok(MediaType::Markdown));
        assert_eq!(
            sniff(p("a.md"), b"#", FILE_MAX + 1),
            Err(Refused::TooLarge { limit: FILE_MAX })
        );
        assert!(sniff(p("a.bin"), b"x", FILE_MAX).is_ok());
        assert_eq!(
            sniff(p("a.bin"), b"x", FILE_MAX + 1),
            Err(Refused::TooLarge { limit: FILE_MAX })
        );
    }
}
