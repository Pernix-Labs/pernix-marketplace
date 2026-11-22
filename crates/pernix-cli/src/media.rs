//! Media sniffing and size pre-check for uploads.

use std::path::Path;

use pernix_model::MediaType;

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
    let _ = (path, head, len);
    todo!("task 6")
}
