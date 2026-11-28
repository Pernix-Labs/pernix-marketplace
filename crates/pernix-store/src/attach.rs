//! Attachment staging, size limits, SHA-256, markdown line count (R4.1, R4.2).
//!
//! Staged bytes live at `<staging>/<sha256 hex>` until a save moves them into the item dir.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pernix_model::{ContentHash, FILE_MAX, IMAGE_MAX, MediaType};
use sha2::{Digest as _, Sha256};

use crate::error::StoreError;
use crate::layout::TMP_PREFIX;
use crate::repo::Staged;
use crate::text::Hex;

pub(crate) fn io_err(path: &Path) -> impl FnOnce(io::Error) -> StoreError + '_ {
    move |e| StoreError::Io {
        path: path.to_path_buf(),
        kind: e.kind(),
    }
}

/// Size limit for `media` (R4.2).
pub(crate) const fn limit(media: &MediaType) -> u64 {
    if media.is_image() {
        IMAGE_MAX
    } else {
        FILE_MAX
    }
}

/// Number of `\n`, plus 1 when the last line has no `\n`.
pub(crate) fn line_count(bytes: &[u8]) -> u32 {
    let n = bytes.iter().filter(|&&b| b == b'\n').count()
        + usize::from(bytes.last().is_some_and(|&b| b != b'\n'));
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `<staging>/<sha256 hex>`.
pub(crate) fn staged_path(staging: &Path, hash: &ContentHash) -> PathBuf {
    staging.join(Hex(&hash.0).to_string())
}

/// `stage` without the write: the limit check, hash and markdown line count.
pub(crate) fn measure(bytes: &[u8], media: &MediaType) -> Result<Staged, StoreError> {
    let (limit, size) = (limit(media), bytes.len() as u64);
    if size > limit {
        return Err(StoreError::TooLarge { limit, size });
    }
    Ok(Staged {
        size,
        lines: matches!(media, MediaType::Markdown).then(|| line_count(bytes)),
        hash: ContentHash(Sha256::digest(bytes).into()),
    })
}

/// Checks the limit, hashes, counts markdown lines and writes the bytes to the staging dir
/// (tmp + rename; already staged identical bytes are kept). Over the limit writes nothing.
pub(crate) fn stage(staging: &Path, bytes: &[u8], media: &MediaType) -> Result<Staged, StoreError> {
    let staged = measure(bytes, media)?;
    let hash = staged.hash;
    let dest = staged_path(staging, &hash);
    if !dest.is_file() {
        fs::create_dir_all(staging).map_err(io_err(staging))?;
        let tmp = staging.join(format!("{TMP_PREFIX}{}", Hex(&hash.0)));
        fs::write(&tmp, bytes).map_err(io_err(&tmp))?;
        fs::rename(&tmp, &dest).map_err(io_err(&dest))?;
    } else {
        // A fresh upload restarts the sweep clock of kept bytes.
        fs::File::options()
            .write(true)
            .open(&dest)
            .and_then(|f| f.set_modified(SystemTime::now()))
            .map_err(io_err(&dest))?;
    }
    // What the upload checks saw; a command's `NewAttachment` must match it (R9.1, R9.2).
    let meta = meta_path(staging, &hash);
    let json = serde_json::to_vec(&(media, staged.size, staged.lines)).unwrap_or_default();
    fs::write(&meta, json).map_err(io_err(&meta))?;
    Ok(staged)
}

/// `<staging>/<sha256 hex>.media`: media, size and lines of the last upload of those bytes.
fn meta_path(staging: &Path, hash: &ContentHash) -> PathBuf {
    staging.join(format!("{}.media", Hex(&hash.0)))
}

/// Media and shape recorded when `hash` was staged; `None` if the record is unreadable.
pub(crate) fn staged(
    staging: &Path,
    hash: &ContentHash,
) -> Result<Option<(MediaType, Staged)>, StoreError> {
    let meta = meta_path(staging, hash);
    let json = fs::read(&meta).map_err(io_err(&meta))?;
    Ok(
        serde_json::from_slice::<(MediaType, u64, Option<u32>)>(&json)
            .ok()
            .map(|(media, size, lines)| {
                (
                    media,
                    Staged {
                        size,
                        hash: *hash,
                        lines,
                    },
                )
            }),
    )
}

/// Moves staged bytes to `dest` (rename; copy + rename + remove across devices).
pub(crate) fn take(staging: &Path, hash: &ContentHash, dest: &Path) -> Result<(), StoreError> {
    let src = staged_path(staging, hash);
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(io_err(dir))?;
    }
    match fs::rename(&src, dest) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            let mut name = std::ffi::OsString::from(TMP_PREFIX);
            name.push(dest.file_name().unwrap_or_default());
            let tmp = dest.with_file_name(name);
            fs::copy(&src, &tmp).map_err(io_err(&tmp))?;
            fs::rename(&tmp, dest).map_err(io_err(dest))?;
            fs::remove_file(&src).map_err(io_err(&src))
        }
        r => r.map_err(io_err(&src)),
    }
}

/// Deletes staged files (and leftover temp files) last modified before `older_than`.
/// A missing staging dir is empty. Returns how many files were removed.
pub(crate) fn sweep(staging: &Path, older_than: SystemTime) -> Result<usize, StoreError> {
    let entries = match fs::read_dir(staging) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        r => r.map_err(io_err(staging))?,
    };
    let mut removed = 0;
    for e in entries {
        let e = e.map_err(io_err(staging))?;
        let path = e.path();
        let meta = e.metadata().map_err(io_err(&path))?;
        if meta.is_file() && meta.modified().map_err(io_err(&path))? < older_than {
            fs::remove_file(&path).map_err(io_err(&path))?;
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::testutil::Scratch;

    #[test]
    fn line_counts() {
        assert_eq!(line_count(b""), 0);
        assert_eq!(line_count(b"a"), 1);
        assert_eq!(line_count(b"a\n"), 1);
        assert_eq!(line_count(b"a\nb"), 2);
        assert_eq!(line_count(b"\n\n"), 2);
        assert_eq!(line_count(b"a\r\nb\r\n"), 2);
        assert_eq!(line_count(b"a\rb\r"), 1);
    }

    #[test]
    fn limits_at_and_over() {
        let s = Scratch::new();
        let dir = s.root.join("staging");
        for (media, max) in [
            (MediaType::Png, IMAGE_MAX),
            (MediaType::Webp, IMAGE_MAX),
            (MediaType::Markdown, FILE_MAX),
            (MediaType::Other("application/pdf".into()), FILE_MAX),
        ] {
            let at = vec![b'\n'; usize::try_from(max).unwrap()];
            let staged = stage(&dir, &at, &media).unwrap();
            assert_eq!(staged.size, max);
            assert_eq!(
                fs::read(staged_path(&dir, &staged.hash)).unwrap().len() as u64,
                max
            );
            let over = vec![b'x'; usize::try_from(max + 1).unwrap()];
            assert_eq!(
                stage(&dir, &over, &media),
                Err(StoreError::TooLarge {
                    limit: max,
                    size: max + 1
                })
            );
        }
        // Only the two distinct at-limit contents and their records were written; no temp files.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
    }

    #[test]
    fn stage_hashes_counts_and_takes() {
        let s = Scratch::new();
        let dir = s.root.join("staging");
        let md = stage(&dir, b"# t\nbody", &MediaType::Markdown).unwrap();
        assert_eq!(md.size, 8);
        assert_eq!(md.lines, Some(2));
        let abc = stage(&dir, b"abc", &MediaType::Png).unwrap();
        assert_eq!(abc.lines, None);
        assert_eq!(
            Hex(&abc.hash.0).to_string(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Restaging identical bytes is a no-op.
        assert_eq!(stage(&dir, b"abc", &MediaType::Png), Ok(abc.clone()));
        let dest = s.root.join("w/u/items/it_x/attachments/at_y.png");
        take(&dir, &abc.hash, &dest).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"abc");
        assert!(!staged_path(&dir, &abc.hash).exists());
        assert!(matches!(
            take(&dir, &abc.hash, &dest),
            Err(StoreError::Io {
                kind: io::ErrorKind::NotFound,
                ..
            })
        ));
    }

    #[test]
    fn sweep_removes_only_old_files() {
        let s = Scratch::new();
        let dir = s.root.join("staging");
        assert_eq!(sweep(&dir, SystemTime::now()), Ok(0));
        let a = stage(&dir, b"a", &MediaType::Markdown).unwrap();
        let past = SystemTime::now() - Duration::from_secs(3600);
        assert_eq!(sweep(&dir, past), Ok(0));
        assert!(staged_path(&dir, &a.hash).exists());
        let future = SystemTime::now() + Duration::from_secs(3600);
        assert_eq!(sweep(&dir, future), Ok(2)); // bytes and their `.media` record
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn restage_refreshes_mtime() {
        let s = Scratch::new();
        let dir = s.root.join("staging");
        let a = stage(&dir, b"a", &MediaType::Markdown).unwrap();
        let old = SystemTime::now() - Duration::from_secs(48 * 3600);
        for p in [staged_path(&dir, &a.hash), meta_path(&dir, &a.hash)] {
            fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        stage(&dir, b"a", &MediaType::Markdown).unwrap();
        let day_ago = SystemTime::now() - Duration::from_secs(24 * 3600);
        assert_eq!(sweep(&dir, day_ago), Ok(0));
    }
}
