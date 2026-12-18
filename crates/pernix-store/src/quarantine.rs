//! Content-addressed quarantine: bytes plus manifest line (D10).

use std::fs;
use std::io;
use std::path::Path;

use pernix_model::{ItemId, Millis};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use crate::attach::io_err;
use crate::error::StoreError;
use crate::layout::{QUARANTINE_DIR, TMP_PREFIX, quarantine_blob, quarantine_manifest};
use crate::text::{Hex, TimeText};

/// Why bytes went to quarantine (manifest `why`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    ForeignEdit,
    LateForSealed,
    KeptBoth,
}

impl Why {
    const fn name(self) -> &'static str {
        match self {
            Self::ForeignEdit => "foreign-edit",
            Self::LateForSealed => "late-for-sealed",
            Self::KeptBoth => "kept-both",
        }
    }
}

#[derive(Serialize)]
struct Line<'a> {
    at: String,
    why: &'a str,
    item: Option<String>,
    path: &'a str,
    blob: &'a str,
    src: &'a str,
}

/// 32 hex chars of SHA-256 of `bytes`: the content address.
pub(crate) fn address(bytes: &[u8]) -> String {
    let h = Sha256::digest(bytes);
    Hex(h.get(..16).unwrap_or_default()).to_string()
}

/// One manifest line, LF-terminated. `src` is `worktree` or a commit sha.
pub(crate) fn manifest_line(
    now: Millis,
    why: Why,
    item: Option<ItemId>,
    rel_path: &str,
    hex: &str,
    src: &str,
) -> Vec<u8> {
    let line = Line {
        at: TimeText(now).to_string(),
        why: why.name(),
        item: item.map(|i| i.to_string()),
        path: rel_path,
        blob: hex,
        src,
    };
    let mut out = serde_json::to_vec(&line).expect("manifest line serializes");
    out.push(b'\n');
    out
}

/// Writes `bytes` to `<login>/quarantine/<32 hex>.bin` under `data`, tmp + rename; returns the hex.
pub(crate) fn keep(data: &Path, login: &str, bytes: &[u8]) -> Result<String, StoreError> {
    let hex = address(bytes);
    let blob = data.join(quarantine_blob(login, &hex));
    let dir = data.join(login).join(QUARANTINE_DIR);
    fs::create_dir_all(&dir).map_err(io_err(&dir))?;
    // Identical bytes share one file (D10).
    if !blob.exists() {
        let tmp = dir.join(format!("{TMP_PREFIX}{hex}"));
        fs::write(&tmp, bytes).map_err(io_err(&tmp))?;
        fs::rename(&tmp, &blob).map_err(io_err(&blob))?;
    }
    Ok(hex)
}

/// Writes `bytes` to `<login>/quarantine/<32 hex>.bin` and appends a manifest line to
/// `<login>/quarantine.jsonl` under `data`, both tmp + rename. Returns the relative paths
/// written, for the caller's `update-index` (D3, D10).
#[allow(clippy::too_many_arguments)] // the D10 manifest fields, one each
pub(crate) fn add(
    data: &Path,
    login: &str,
    why: Why,
    item: Option<ItemId>,
    rel_path: &str,
    bytes: &[u8],
    src: &str,
    now: Millis,
) -> Result<Vec<String>, StoreError> {
    let hex = keep(data, login, bytes)?;
    let blob_rel = quarantine_blob(login, &hex);
    let man_rel = quarantine_manifest(login);
    let man = data.join(&man_rel);
    let tmp = data.join(login).join(format!("{TMP_PREFIX}quarantine"));
    let mut body = match fs::read(&man) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(io_err(&man)(e)),
    };
    if !body.is_empty() && !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    body.extend(manifest_line(now, why, item, rel_path, &hex, src));
    fs::write(&tmp, &body).map_err(io_err(&tmp))?;
    fs::rename(&tmp, &man).map_err(io_err(&man))?;
    Ok(vec![blob_rel, man_rel])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Scratch;

    #[test]
    fn add_writes_blob_and_manifest_once_per_content() {
        let s = Scratch::new();
        let data = s.root.join("data");
        let item = ItemId::parse("it_0123456789").unwrap();
        let p = "ab/items/it_0123456789/item.md";
        let w = add(
            &data,
            "ab",
            Why::ForeignEdit,
            Some(item),
            p,
            b"x\n",
            "worktree",
            Millis(0),
        );
        let w = w.unwrap();
        let hex = address(b"x\n");
        assert_eq!(hex.len(), 32);
        assert_eq!(
            w,
            [
                format!("ab/quarantine/{hex}.bin"),
                "ab/quarantine.jsonl".into()
            ]
        );
        assert_eq!(fs::read(data.join(&w[0])).unwrap(), b"x\n");
        add(
            &data,
            "ab",
            Why::KeptBoth,
            None,
            "f",
            b"x\n",
            "worktree",
            Millis(1),
        )
        .unwrap();
        let man = fs::read_to_string(data.join(&w[1])).unwrap();
        assert_eq!(
            man,
            format!(
                "{{\"at\":\"1970-01-01T00:00:00.000Z\",\"why\":\"foreign-edit\",\"item\":\"it_0123456789\",\"path\":\"{p}\",\"blob\":\"{hex}\",\"src\":\"worktree\"}}\n\
                 {{\"at\":\"1970-01-01T00:00:00.001Z\",\"why\":\"kept-both\",\"item\":null,\"path\":\"f\",\"blob\":\"{hex}\",\"src\":\"worktree\"}}\n"
            )
        );
        let names: Vec<_> = fs::read_dir(data.join("ab/quarantine")).unwrap().collect();
        assert_eq!(names.len(), 1, "one blob, no tmp left");
        assert!(!fs::read_dir(data.join("ab")).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(TMP_PREFIX)
        }));
    }
}
