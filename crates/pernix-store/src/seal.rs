//! Seal compute and check (D9, R12.1, R12.2, R12.5, R12.7).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use pernix_model::wire::{BlobInfo, SealChange, SealPathDiff, SealPathView};
use pernix_model::{GitSha, SealCheck};
use sha2::{Digest as _, Sha256};

use crate::attach::io_err;
use crate::error::{Corruption, GitOp, StoreError};
use crate::git::Git;
use crate::layout::{SEAL, TMP_PREFIX};
use crate::text::{Hex, decode_hex};
use crate::worktree::BRANCH;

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

/// One path that differs between the sealed tree and the item dir (DS6).
pub(crate) struct Diff {
    /// Item-relative, `/` separators.
    pub path: String,
    /// Blob oid in the sealed tree; `None`: added since.
    pub sealed: Option<String>,
    /// Blob oid of the file on disk; `None`: removed since.
    pub current: Option<String>,
}

impl Diff {
    pub fn change(&self) -> SealChange {
        match (&self.sealed, &self.current) {
            (None, _) => SealChange::Added,
            (_, None) => SealChange::Removed,
            _ => SealChange::Changed,
        }
    }

    pub fn view(&self) -> SealPathView<'static> {
        SealPathView {
            path: self.path.clone().into(),
            change: self.change(),
        }
    }
}

/// Per-path text cap of show changes (DS8).
const TEXT_MAX: u64 = 64 * 1024;
/// Total text cap of show changes (DS8).
const TOTAL_MAX: usize = 512 * 1024;
/// Binary sniff window: a NUL in it means binary (DS8).
const SNIFF: usize = 8 * 1024;

/// DS6: the newest store commit (`Pernix-Store: 1` trailer) on the data branch that added
/// `<rel>/seal`, so a hand re-add (a revert) does not hide it; `None` without one (R4.3).
pub(crate) fn source(git: &Git, data: &Path, rel: &str) -> Result<Option<String>, StoreError> {
    let seal = format!("{rel}/{SEAL}");
    let args = [
        "log",
        "--diff-filter=A",
        "--format=%H %(trailers:key=Pernix-Store,valueonly,separator=%x2C)",
        BRANCH,
        "--",
        &seal,
    ];
    let out = git.run(GitOp::Commit, data, &args)?;
    let text = String::from_utf8_lossy(&out);
    Ok(text.lines().find_map(|l| {
        l.split_once(' ')
            .filter(|(_, trailer)| trailer.trim() == "1")
            .map(|(sha, _)| sha.to_owned())
    }))
}

/// DS6: paths of `<rel>/` differing between the tree of `sealed` and the disk, `seal` included
/// so a tampered seal is restored, sorted by path bytes. A sealed path with an empty, `.` or `..`
/// component is refused: restore writes only under the item dir (R4.8).
pub(crate) fn paths(
    git: &Git,
    data: &Path,
    rel: &str,
    sealed: &str,
) -> Result<Vec<Diff>, StoreError> {
    let prefix = format!("{rel}/");
    let out = git.run(
        GitOp::Commit,
        data,
        &["ls-tree", "-r", "-z", sealed, "--", &prefix],
    )?;
    let mut old = BTreeMap::new();
    for rec in out.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        // `<mode> SP <type> SP <oid> TAB <path>`
        let Some(tab) = rec.iter().position(|&b| b == b'\t') else {
            continue;
        };
        let oid = String::from_utf8_lossy(rec[..tab].rsplit(|&b| b == b' ').next().unwrap_or(&[]));
        let path = String::from_utf8_lossy(&rec[tab + 1..]);
        if let Some(p) = path.strip_prefix(&prefix) {
            if p.split('/').any(|c| matches!(c, "" | "." | "..")) {
                // Permanent, so not a retryable git failure (review 2 F8).
                return Err(StoreError::Corrupt {
                    path: PathBuf::from(&*path),
                    line: 0,
                    reason: Corruption::UnsafePath,
                });
            }
            old.insert(p.to_owned(), oid.into_owned());
        }
    }
    let mut files = Vec::new();
    walk(&data.join(rel), &mut Vec::new(), &mut files)?;
    let mut new = hash_files(git, data, &files)?;
    let mut out = Vec::new();
    for (path, oid) in old {
        let current = new.remove(&path);
        if current.as_ref() != Some(&oid) {
            out.push(Diff {
                path,
                sealed: Some(oid),
                current,
            });
        }
    }
    out.extend(new.into_iter().map(|(path, oid)| Diff {
        path,
        sealed: None,
        current: Some(oid),
    }));
    out.sort_unstable_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    Ok(out)
}

/// Blob oids of the walked files, by item-relative path. Symlinks are hashed by their target
/// text, never followed, so nothing outside the item dir is read.
fn hash_files(
    git: &Git,
    data: &Path,
    files: &[(Vec<u8>, PathBuf)],
) -> Result<BTreeMap<String, String>, StoreError> {
    let mut out = BTreeMap::new();
    let (mut input, mut plain) = (Vec::new(), Vec::new());
    for (rel, path) in files {
        let rel = String::from_utf8_lossy(rel).into_owned();
        if fs::symlink_metadata(path)
            .map_err(io_err(path))?
            .file_type()
            .is_symlink()
        {
            let t = fs::read_link(path).map_err(io_err(path))?;
            let oid = git.run_input(
                GitOp::Commit,
                data,
                &["hash-object", "--stdin"],
                t.as_os_str().as_encoded_bytes(),
            )?;
            out.insert(rel, String::from_utf8_lossy(oid.trim_ascii()).into_owned());
        } else {
            input.extend_from_slice(path.as_os_str().as_encoded_bytes());
            input.push(b'\n');
            plain.push(rel);
        }
    }
    if !plain.is_empty() {
        let args = ["hash-object", "--no-filters", "--stdin-paths"];
        let oids = git.run_input(GitOp::Commit, data, &args, &input)?;
        let oids = String::from_utf8_lossy(&oids);
        out.extend(plain.into_iter().zip(oids.lines().map(str::to_owned)));
    }
    Ok(out)
}

/// Sealed blobs of `diffs` by oid, one `cat-file --batch`.
/// shortcut: whole blobs in memory, bounded by the item's size; stream if items grow large.
pub(crate) fn blobs(
    git: &Git,
    data: &Path,
    diffs: &[Diff],
) -> Result<HashMap<String, Vec<u8>>, StoreError> {
    let oids: Vec<&str> = diffs.iter().filter_map(|d| d.sealed.as_deref()).collect();
    if oids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(git
        .cat_batch(GitOp::Commit, data, &oids)?
        .into_iter()
        .collect())
}

/// DS8 show changes: per path a unified diff sealed -> current, or sizes + oids only for binary
/// and over-cap files; total text capped, later paths `truncated`.
pub(crate) fn diff(
    git: &Git,
    data: &Path,
    rel: &str,
    sealed: &str,
    diffs: &[Diff],
) -> Result<Vec<SealPathDiff>, StoreError> {
    let prefix = format!("{rel}/");
    let relative = format!("--relative={prefix}");
    let exclude = format!(":(exclude){prefix}{SEAL}");
    let args = [
        // Unquoted non-ASCII names, so `split_diff` finds their headers (R4.2).
        "-c",
        "core.quotePath=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        // The user's diff.noprefix / diff.mnemonicPrefix would hide every header from `split_diff`.
        "--src-prefix=a/",
        "--dst-prefix=b/",
        &relative,
        "-U3",
        sealed,
        "--",
        &prefix,
        &exclude,
    ];
    let out = git.run(GitOp::Commit, data, &args)?;
    let blocks = split_diff(&out);
    let blobs = blobs(git, data, diffs)?;
    let dir = data.join(rel);
    let (mut total, mut full) = (0, false);
    let mut res = Vec::with_capacity(diffs.len());
    for d in diffs {
        let old = d.sealed.as_ref().map(|o| (o, &blobs[o.as_str()]));
        let new = match &d.current {
            Some(oid) => Some((oid, current(&dir.join(&d.path))?)),
            None => None,
        };
        let small = old.is_none_or(|(_, b)| b.len() as u64 <= TEXT_MAX)
            && new
                .as_ref()
                .is_none_or(|(_, (size, b))| *size <= TEXT_MAX && b.is_some());
        let binary = old.is_some_and(|(_, b)| sniff(b))
            || new
                .as_ref()
                .is_some_and(|(_, (_, b))| b.as_deref().is_some_and(sniff));
        let mut text = (small && !binary)
            .then(|| match blocks.get(d.path.as_str()) {
                Some(b) => Some(String::from_utf8_lossy(b).into_owned()),
                // Untracked added file: git diff never lists it.
                None => new
                    .as_ref()
                    .and_then(|(_, (_, b))| b.as_deref())
                    .filter(|_| old.is_none())
                    .map(|b| added(&d.path, b)),
            })
            .flatten();
        if let Some(t) = &text {
            if full || total + t.len() > TOTAL_MAX {
                full = true;
                text = None;
            } else {
                total += t.len();
            }
        }
        res.push(SealPathDiff {
            path: d.path.as_str().into(),
            change: d.change(),
            text,
            truncated: full,
            sealed: old.map(|(o, b)| blob_info(o, b.len() as u64)).transpose()?,
            current: new
                .as_ref()
                .map(|(o, (size, _))| blob_info(o, *size))
                .transpose()?,
        });
    }
    Ok(res)
}

/// Size and bytes (`None` over `TEXT_MAX`) of a file or symlink on disk, never followed.
fn current(path: &Path) -> Result<(u64, Option<Vec<u8>>), StoreError> {
    let meta = fs::symlink_metadata(path).map_err(io_err(path))?;
    let bytes = if meta.file_type().is_symlink() {
        let t = fs::read_link(path).map_err(io_err(path))?;
        t.as_os_str().as_encoded_bytes().to_vec()
    } else if meta.len() <= TEXT_MAX {
        fs::read(path).map_err(io_err(path))?
    } else {
        return Ok((meta.len(), None));
    };
    Ok((bytes.len() as u64, Some(bytes)))
}

fn sniff(b: &[u8]) -> bool {
    b[..b.len().min(SNIFF)].contains(&0)
}

fn blob_info(oid: &str, size: u64) -> Result<BlobInfo, StoreError> {
    let oid = GitSha::parse(oid).map_err(|_| StoreError::Git {
        op: GitOp::Commit,
        code: None,
        stderr: format!("bad object id {oid}").into(),
    })?;
    Ok(BlobInfo { size, oid })
}

/// `git diff` output split per file, keyed by the item-relative path of its header.
fn split_diff(out: &[u8]) -> HashMap<&str, &[u8]> {
    const HEAD: &[u8] = b"diff --git ";
    let mut starts: Vec<usize> = (0..out.len())
        .filter(|&i| (i == 0 || out[i - 1] == b'\n') && out[i..].starts_with(HEAD))
        .collect();
    starts.push(out.len());
    let mut map = HashMap::new();
    for w in starts.windows(2) {
        let block = &out[w[0]..w[1]];
        let line = block.split(|&b| b == b'\n').next().unwrap_or_default();
        // `diff --git a/<p> b/<p>`: no renames, so both sides name the same path.
        let Ok(names) = std::str::from_utf8(&line[HEAD.len()..]) else {
            continue;
        };
        let n = names.len().saturating_sub(5) / 2;
        if let Some(p) = names
            .get(2..2 + n)
            .filter(|p| names == format!("a/{p} b/{p}"))
        {
            map.insert(p, block);
        }
    }
    map
}

/// An untracked added file as an all-`+` unified diff.
fn added(path: &str, bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut s = format!("--- /dev/null\n+++ b/{path}\n");
    if text.is_empty() {
        return s;
    }
    let _ = writeln!(s, "@@ -0,0 +1,{} @@", text.lines().count());
    for l in text.lines() {
        s.push('+');
        s.push_str(l);
        s.push('\n');
    }
    if !text.ends_with('\n') {
        s.push_str("\\ No newline at end of file\n");
    }
    s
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
