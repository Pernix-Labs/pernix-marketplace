//! Seal compute and check (D9, R12.1, R12.2, R12.5, R12.7).

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use pernix_model::SealCheck;
use sha2::{Digest as _, Sha256};

use crate::attach::io_err;
use crate::error::StoreError;
use crate::layout::{SEAL, TMP_PREFIX};
use crate::text::{Hex, decode_hex};

/// Read buffer size for content hashing (K18).
const BUF: usize = 64 * 1024;

/// SHA-256 over every file under `dir` except the top-level `seal`, sorted by relative
/// path bytes (`/` separators): `path`, `0x00`, 32-byte content SHA-256 (D9).
/// `buf` is the reused read buffer. Symlinks are hashed by their target text, never followed.
pub(crate) fn compute(dir: &Path, buf: &mut Vec<u8>) -> Result<[u8; 32], StoreError> {
    let mut paths = Vec::new();
    walk(dir, &mut Vec::new(), &mut paths)?;
    paths.retain(|(rel, _)| rel != SEAL.as_bytes());
    paths.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    buf.resize(BUF, 0);
    let mut seal = Sha256::new();
    for (rel, path) in &paths {
        let mut h = Sha256::new();
        let meta = fs::symlink_metadata(path).map_err(io_err(path))?;
        if meta.file_type().is_symlink() {
            let t = fs::read_link(path).map_err(io_err(path))?;
            h.update(t.as_os_str().as_encoded_bytes());
        } else {
            let mut f = File::open(path).map_err(io_err(path))?;
            loop {
                match f.read(buf) {
                    Ok(0) => break,
                    Ok(n) => h.update(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(io_err(path)(e)),
                }
            }
        }
        seal.update(rel);
        seal.update([0]);
        seal.update(h.finalize());
    }
    Ok(seal.finalize().into())
}

/// Collects (relative path bytes, full path) of all non-directory entries under `dir`.
fn walk(
    dir: &Path,
    prefix: &mut Vec<u8>,
    out: &mut Vec<(Vec<u8>, PathBuf)>,
) -> Result<(), StoreError> {
    for e in fs::read_dir(dir).map_err(io_err(dir))? {
        let e = e.map_err(io_err(dir))?;
        let ty = e.file_type().map_err(io_err(&e.path()))?;
        let len = prefix.len();
        if len > 0 {
            prefix.push(b'/');
        }
        prefix.extend_from_slice(e.file_name().as_encoded_bytes());
        if ty.is_dir() {
            walk(&e.path(), prefix, out)?;
        } else {
            out.push((prefix.clone(), e.path()));
        }
        prefix.truncate(len);
    }
    Ok(())
}

/// Writes `<dir>/seal` = `sha256:<hex>\n` (tmp + rename).
pub(crate) fn write(dir: &Path, value: &[u8; 32]) -> Result<(), StoreError> {
    let tmp = dir.join(format!("{TMP_PREFIX}{SEAL}"));
    let path = dir.join(SEAL);
    fs::write(&tmp, format!("sha256:{}\n", Hex(value))).map_err(io_err(&tmp))?;
    fs::rename(&tmp, &path).map_err(io_err(&path))
}

/// D9 check. Non-terminal without `seal`: nothing sealed, `Match`. Non-terminal with
/// `seal`, terminal without `seal`, malformed `seal`, or any differing, added or removed
/// file: `Mismatch`.
pub(crate) fn check(
    dir: &Path,
    terminal: bool,
    buf: &mut Vec<u8>,
) -> Result<SealCheck, StoreError> {
    let path = dir.join(SEAL);
    let text = match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(if terminal {
                SealCheck::Mismatch
            } else {
                SealCheck::Match
            });
        }
        r => r.map_err(io_err(&path))?,
    };
    let mut want = [0; 32];
    let ok = terminal
        && text
            .strip_prefix(b"sha256:")
            .and_then(|t| t.strip_suffix(b"\n"))
            .is_some_and(|hex| decode_hex(hex, &mut want));
    Ok(if ok && compute(dir, buf)? == want {
        SealCheck::Match
    } else {
        SealCheck::Mismatch
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Scratch;

    fn item(s: &Scratch) -> std::path::PathBuf {
        let d = s.root.join("it_x");
        fs::create_dir_all(d.join("attachments")).unwrap();
        fs::create_dir_all(d.join("threads")).unwrap();
        fs::write(d.join("item.md"), "---\nid: it_x\n---\n").unwrap();
        fs::write(d.join("history.jsonl"), "{\"k\":1}\n").unwrap();
        fs::write(d.join("attachments/at_a.png"), [0u8, 1, 2]).unwrap();
        fs::write(d.join("threads/th_a.jsonl"), "{}\n").unwrap();
        d
    }

    fn sealed(s: &Scratch) -> std::path::PathBuf {
        let d = item(s);
        let v = compute(&d, &mut Vec::new()).unwrap();
        write(&d, &v).unwrap();
        d
    }

    type Edit = fn(&Path);

    fn check_now(d: &Path, terminal: bool) -> SealCheck {
        check(d, terminal, &mut Vec::new()).unwrap()
    }

    #[test]
    fn value_matches_d9_definition() {
        let s = Scratch::new();
        let d = item(&s);
        let mut want = Sha256::new();
        let mut files = [
            ("attachments/at_a.png", &[0u8, 1, 2][..]),
            ("history.jsonl", b"{\"k\":1}\n"),
            ("item.md", b"---\nid: it_x\n---\n"),
            ("threads/th_a.jsonl", b"{}\n"),
        ];
        files.sort_unstable();
        for (p, bytes) in files {
            want.update(p);
            want.update([0]);
            want.update(Sha256::digest(bytes));
        }
        let want: [u8; 32] = want.finalize().into();
        let mut buf = Vec::new();
        assert_eq!(compute(&d, &mut buf).unwrap(), want);
        // `seal` itself is outside the hashed set.
        write(&d, &want).unwrap();
        assert_eq!(compute(&d, &mut buf).unwrap(), want);
        assert_eq!(
            fs::read_to_string(d.join(SEAL)).unwrap(),
            format!("sha256:{}\n", Hex(&want))
        );
        assert!(!d.join(format!("{TMP_PREFIX}{SEAL}")).exists());
    }

    #[test]
    fn match_and_mismatch_cases() {
        let s = Scratch::new();
        let d = sealed(&s);
        assert_eq!(check_now(&d, true), SealCheck::Match);
        // Sealed but non-terminal.
        assert_eq!(check_now(&d, false), SealCheck::Mismatch);

        let cases: [(&str, Edit); 6] = [
            ("changed file", |d| {
                fs::write(d.join("item.md"), "x").unwrap()
            }),
            ("history appended", |d| {
                fs::write(d.join("history.jsonl"), "{\"k\":1}\n{\"k\":2}\n").unwrap();
            }),
            ("added file", |d| {
                fs::write(d.join("notes.jsonl"), "").unwrap()
            }),
            ("added nested file", |d| {
                fs::write(d.join("attachments/at_b.md"), "").unwrap();
            }),
            ("removed file", |d| {
                fs::remove_file(d.join("threads/th_a.jsonl")).unwrap()
            }),
            ("missing seal", |d| fs::remove_file(d.join(SEAL)).unwrap()),
        ];
        for (name, edit) in cases {
            let s = Scratch::new();
            let d = sealed(&s);
            edit(&d);
            assert_eq!(check_now(&d, true), SealCheck::Mismatch, "{name}");
        }
        for bad in [
            "",
            "sha256:00\n",
            "sha256:{}",
            "SHA256:{}\n",
            "sha256:{}\n\n",
        ] {
            let s = Scratch::new();
            let d = sealed(&s);
            let v = compute(&d, &mut Vec::new()).unwrap();
            fs::write(d.join(SEAL), bad.replace("{}", &Hex(&v).to_string())).unwrap();
            assert_eq!(check_now(&d, true), SealCheck::Mismatch, "{bad:?}");
        }
    }

    #[test]
    fn unsealed_open_item_matches() {
        let s = Scratch::new();
        let d = item(&s);
        assert_eq!(check_now(&d, false), SealCheck::Match);
        assert_eq!(check_now(&d, true), SealCheck::Mismatch);
    }

    #[test]
    fn independent_of_dir_location() {
        let a = Scratch::new();
        let b = Scratch::new();
        let (da, db) = (item(&a), item(&b));
        fs::rename(&db, b.root.join("elsewhere")).unwrap();
        assert_eq!(
            compute(&da, &mut Vec::new()).unwrap(),
            compute(&b.root.join("elsewhere"), &mut Vec::new()).unwrap()
        );
    }
}
