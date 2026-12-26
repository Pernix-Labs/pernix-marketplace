//! Joins an index that is behind the data branch, so the next commit never drops what the index
//! merely lacks (it_a68b3c28df).
//!
//! A store write only adds a file, appends to a `.jsonl` or raises the `rev` of `item.md`. Only a seal restore deletes, and it leaves the item exactly as it was sealed. Any
//! other difference means the branch moved without the index, or the index was lost or replaced.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::{Millis, SealCheck};

use crate::attach::io_err;
use crate::error::{GitOp, StoreError};
use crate::git::Git;
use crate::item_io;
use crate::layout::{
    ITEM_MD, SEAL, STATE_JSON, project_events, project_experts, quarantine_blob,
    quarantine_manifest,
};
use crate::merge::{self, Ent, Quar, Side, Tree, item_dir, stamp};
use crate::project;
use crate::quarantine::{Why, address};
use crate::seal;
use crate::worktree::{Paths, os_path};

const LOCAL: Duration = Duration::from_secs(30);

type Blobs = HashMap<String, Vec<u8>>;

/// The index was behind and is joined now; the worktree follows it.
pub(crate) struct Joined {
    /// `IndexJoined`, then the reports of the merge plan.
    pub(crate) reports: Vec<StoreError>,
    /// The joined index differs from the branch: there are writes to commit.
    pub(crate) pending: bool,
}

/// Checks the index against `head` and joins both when the index is behind. `None`: every
/// difference is a store write (or there is none).
pub(crate) fn run(
    git: &Git,
    paths: &Paths,
    login: &str,
    head: &str,
    now: Millis,
) -> Result<Option<Joined>, StoreError> {
    let data = paths.data.as_path();
    let args = ["diff-index", "--cached", "-z", "--no-renames", head];
    let out = git.run(GitOp::Commit, data, &args)?;
    let Some((o, t)) = changes(&out) else {
        return Ok(None); // conflict entries: `write-tree` refuses them, so nothing is lost
    };
    let blobs = texts(git, data, &o, &t)?;
    let diff = differing(&o, &t);
    if diff.is_empty() {
        return Ok(None);
    }
    // The store never writes to an item that the branch sealed, but for a restore.
    let seals = seals(git, data, head, &diff)?;
    let early =
        |p: &[u8]| indexable(p) && dir_of(p).is_some_and(|d| seals.contains_key(&seal_of(d)));
    if !diff.iter().any(|p| behind(p, &o, &t, &blobs) || early(p)) {
        return Ok(None);
    }

    // A failure before the `read-tree` below leaves index and files as they are.
    let ours = merge::ls_tree(git, data, head)?;
    let sealed =
        |p: &[u8]| indexable(p) && dir_of(p).is_some_and(|d| ours.contains_key(&seal_of(d)));
    let index_tree = git.run(GitOp::Commit, data, &["write-tree"])?;
    let mut theirs = merge::ls_tree(git, data, &text(&index_tree))?;
    let restored = restored(git, data, &ours, &theirs)?;
    let gaps: Vec<&[u8]> = diff
        .into_iter()
        .filter(|p| behind(p, &o, &t, &blobs) || sealed(p))
        .filter(|p| !dir_of(p).is_some_and(|d| restored.contains(d)))
        .collect();
    if gaps.is_empty() {
        return Ok(None);
    }

    let foreign = adopt(git, paths, &text(&index_tree), &ours, &mut theirs)?;
    let diff = differing(&ours, &theirs);
    let blobs = texts(git, data, &ours, &theirs)?;
    let late: BTreeSet<&[u8]> = diff
        .iter()
        .filter(|p| behind(p, &ours, &theirs, &blobs) || sealed(p))
        .map(|p| dir_of(p).unwrap_or(p))
        .filter(|d| !restored.contains(*d))
        .collect();
    let old = history(git, data, head, &diff, &theirs)?;
    // The base the plan needs: where the index holds an old version, that version, so ours wins.
    // Where it holds a write on top of ours, ours. Else none, so both sides are kept.
    let mut base = ours.clone();
    let (mut strays, mut stray_reports) = (Vec::new(), Vec::new());
    for p in &diff {
        let unit = dir_of(p).unwrap_or(p);
        if !late.contains(unit) {
            continue;
        }
        match theirs.get(*p) {
            Some(e) if old.contains(*p) => base.insert(p.to_vec(), e.clone()),
            // Both hold the same seal, so this is no other version of the item: ours stays.
            Some(e)
                if let Some((d, id)) = item_dir(p)
                    && sealed(p)
                    && ours.get(&seal_of(d)) == theirs.get(&seal_of(d)) =>
            {
                strays.push(Quar {
                    why: Why::LateForSealed,
                    item: Some(id),
                    path: p.to_vec(),
                    oid: e.oid.clone(),
                    side: Side::Theirs,
                });
                stray_reports.push(StoreError::LateForSealed {
                    item: id,
                    paths: [os_path(p)].into(),
                });
                base.insert(p.to_vec(), e.clone())
            }
            // Not an item file nor a log: a staged hand edit, taken as before.
            Some(_) if dir_of(p).is_none() && !p.ends_with(b".jsonl") => continue,
            _ => base.remove(*p),
        };
    }
    let mut plan = merge::plan(&base, &ours, &theirs, &|oid| {
        blobs.get(oid).map_or(&[], Vec::as_slice)
    });
    plan.quarantine.append(&mut strays);
    plan.reports.append(&mut stray_reports);
    let mut changes = plan.changes;
    merge::quarantine(
        git,
        data,
        login,
        &plan.quarantine,
        &mut changes,
        &ours,
        [head, "index"],
        now,
    )?;
    let tree = merge::write_tree(git, paths, head, &changes)?;
    let frozen: BTreeSet<&[u8]> = diff
        .iter()
        .filter_map(|p| dir_of(p))
        .filter(|d| [&ours, &theirs].iter().any(|t| t.contains_key(&seal_of(d))))
        .collect();
    // A kill from here on leaves old files: the next scan puts them back from the index, and for
    // a sealed item it does so because of this record.
    record(paths, &frozen)?;
    git.run(GitOp::Commit, data, &["read-tree", &tree])?;
    let stale: Vec<Vec<u8>> = listed(&git.run(GitOp::Commit, data, &["ls-files", "-z", "-m"])?)
        .into_iter()
        .filter(|p| !foreign.contains(p))
        .collect();
    if !stale.is_empty() {
        let args = ["checkout-index", "-f", "-z", "--stdin"];
        git.run_input(GitOp::Commit, data, &args, &nul(&stale))?;
    }
    let items: BTreeSet<&[u8]> = gaps.iter().filter_map(|p| dir_of(p)).collect();
    let mut reports = vec![StoreError::IndexJoined { items: items.len() }];
    reports.extend(plan.reports);
    Ok(Some(Joined {
        reports,
        pending: !changes.is_empty(),
    }))
}

/// `<common>/pernix/join-intent`: dirs of sealed items whose files a join has yet to make equal to
/// the index. NUL before and after each, so a torn record spoils no later one.
fn record_path(paths: &Paths) -> PathBuf {
    paths.common.join("pernix").join("join-intent")
}

fn record(paths: &Paths, dirs: &BTreeSet<&[u8]>) -> Result<(), StoreError> {
    if dirs.is_empty() {
        return Ok(());
    }
    let path = record_path(paths);
    let body: Vec<u8> = dirs
        .iter()
        .flat_map(|d| [b"\0", *d, b"\0"].concat())
        .collect();
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| f.write_all(&body))
        .map_err(io_err(&path))
}

/// The dirs on record. The scan takes their files that differ from the index as foreign, not as
/// tampered, and then calls `settled`.
pub(crate) fn unsettled(paths: &Paths) -> Result<BTreeSet<Vec<u8>>, StoreError> {
    let path = record_path(paths);
    match fs::read(&path) {
        Ok(b) => Ok(listed(&b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(io_err(&path)(e)),
    }
}

pub(crate) fn settled(paths: &Paths) -> Result<(), StoreError> {
    let path = record_path(paths);
    fs::remove_file(&path).map_err(io_err(&path))
}

/// Both sides of `diff-index` records; `None` when the index holds conflict entries.
fn changes(out: &[u8]) -> Option<(Tree, Tree)> {
    let (mut o, mut t) = (Tree::new(), Tree::new());
    let mut fields = out.split(|&b| b == 0);
    while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
        // `:<old mode> <new mode> <old oid> <new oid> <status>`
        let meta = String::from_utf8_lossy(meta);
        let f: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
        let [om, tm, oo, to, status] = f[..] else {
            continue;
        };
        if status == "U" {
            return None;
        }
        for (side, mode, oid) in [(&mut o, om, oo), (&mut t, tm, to)] {
            if mode != "000000" {
                let (mode, oid) = (mode.into(), oid.into());
                side.insert(path.to_vec(), Ent { mode, oid });
            }
        }
    }
    Some((o, t))
}

/// Paths whose entries differ, in path order.
fn differing<'a>(o: &'a Tree, t: &'a Tree) -> Vec<&'a [u8]> {
    let all: BTreeSet<&Vec<u8>> = o.keys().chain(t.keys()).collect();
    all.into_iter()
        .filter(|p| o.get(*p) != t.get(*p))
        .map(Vec::as_slice)
        .collect()
}

fn dir_of(p: &[u8]) -> Option<&[u8]> {
    item_dir(p).map(|(d, _)| d)
}

fn seal_of(dir: &[u8]) -> Vec<u8> {
    [dir, b"/", SEAL.as_bytes()].concat()
}

fn md_of(dir: &[u8]) -> Vec<u8> {
    [dir, b"/", ITEM_MD.as_bytes()].concat()
}

/// The seals `head` has in the dirs of `diff`. `ls-tree` reads no blob, so an unreadable seal
/// object still counts (DATA-19), and it lists only these paths, not the whole branch.
fn seals(git: &Git, data: &Path, head: &str, diff: &[&[u8]]) -> Result<merge::Tree, StoreError> {
    let names: BTreeSet<Vec<u8>> = diff
        .iter()
        .filter(|p| indexable(p))
        .filter_map(|p| dir_of(p))
        .map(seal_of)
        .collect();
    let names: Vec<OsString> = names.into_iter().map(|n| os_path(&n).into()).collect();
    let mut tree = merge::Tree::new();
    // Chunks keep each command line short, also on Windows.
    for chunk in names.chunks(200) {
        let args = [
            &["ls-tree".into(), "-z".into(), head.into(), "--".into()],
            chunk,
        ]
        .concat();
        tree.extend(merge::parse_tree(&git.run(GitOp::Commit, data, &args)?));
    }
    Ok(tree)
}

fn name(p: &[u8]) -> &[u8] {
    p.rsplit(|&b| b == b'/').next().unwrap_or(p)
}

/// Bytes of the differing logs, `item.md` and `state.json` files: all that `behind` and the merge
/// plan read.
fn texts(git: &Git, data: &Path, o: &Tree, t: &Tree) -> Result<Blobs, StoreError> {
    let oids = differing(o, t)
        .into_iter()
        .filter(|p| {
            p.ends_with(b".jsonl")
                || [ITEM_MD, STATE_JSON]
                    .iter()
                    .any(|n| name(p) == n.as_bytes())
        })
        .flat_map(|p| [o.get(p), t.get(p)])
        .flatten()
        .map(|e| e.oid.to_string())
        .collect();
    merge::cat(git, data, &oids)
}

/// git takes `p` into an index: no `.`, `..` or `.git` part.
fn indexable(p: &[u8]) -> bool {
    !p.split(|&b| b == b'/')
        .any(|c| matches!(c, b"" | b"." | b"..") || c.eq_ignore_ascii_case(b".git"))
}

/// `t` cannot be a store write on top of `o` at `p`.
fn behind(p: &[u8], o: &Tree, t: &Tree, blobs: &Blobs) -> bool {
    let (Some(o), t) = (o.get(p), t.get(p)) else {
        return false; // a new file
    };
    let Some(t) = t else {
        return indexable(p);
    };
    let bytes = |e: &Ent| blobs.get(&*e.oid).map_or(&[][..], Vec::as_slice);
    if o == t || name(p) == STATE_JSON.as_bytes() {
        false // a changed `state.json` always comes with a new `item.md`
    } else if is_log(p) || name(p) == ITEM_MD.as_bytes() {
        !on_top(p, bytes(o), bytes(t))
    } else {
        true
    }
}

fn is_log(p: &[u8]) -> bool {
    p.ends_with(b".jsonl")
}

/// `t` can be a store write on top of `o` at `p`: a log only grows and `item.md` raises its `rev`.
/// Every other file is taken as one.
pub(crate) fn on_top(p: &[u8], o: &[u8], t: &[u8]) -> bool {
    if is_log(p) {
        t.starts_with(o)
    } else if name(p) == ITEM_MD.as_bytes() {
        // Not `wrote`: a clock can step back. The same stamp is a staged hand edit, taken as before.
        let (o, t) = (stamp(o), stamp(t));
        t == o || t.1 > o.1
    } else {
        true
    }
}

/// Entries of `t` under `dir`.
fn under<'a>(t: &'a Tree, dir: &[u8]) -> BTreeMap<&'a [u8], &'a Ent> {
    t.range(dir.to_vec()..)
        .take_while(|(p, _)| p.starts_with(dir))
        .filter(|(p, _)| dir_of(p) == Some(dir))
        .map(|(p, e)| (p.as_slice(), e))
        .collect()
}

/// Dirs of differing items whose index holds exactly the sealed tree: a seal restore, with its
/// deletions, that waits for its commit.
fn restored(
    git: &Git,
    data: &Path,
    ours: &Tree,
    theirs: &Tree,
) -> Result<HashSet<Vec<u8>>, StoreError> {
    let mut found = HashSet::new();
    let dirs: BTreeSet<&[u8]> = differing(ours, theirs)
        .iter()
        .filter_map(|p| dir_of(p))
        .collect();
    for dir in dirs {
        let index = under(theirs, dir);
        if !index.contains_key(seal_of(dir).as_slice()) {
            continue;
        }
        let rel = String::from_utf8_lossy(dir);
        if let Some(sealed) = seal::source(git, data, &rel)?
            && under(&merge::ls_tree(git, data, &sealed)?, dir) == index
        {
            found.insert(dir.to_vec());
        }
    }
    Ok(found)
}

/// Adds to `theirs` the store writes that are on disk and no longer in the index: files of an
/// item the mismatch touches, when the item loads and its `item.md` is the one in the index or a
/// later write, and the quarantine's own files. Returns the paths whose disk bytes were not taken;
/// the scan quarantines them as any foreign edit.
fn adopt(
    git: &Git,
    paths: &Paths,
    index_tree: &str,
    ours: &Tree,
    theirs: &mut Tree,
) -> Result<HashSet<Vec<u8>>, StoreError> {
    let data = paths.data.as_path();
    let dir = paths.common.join("pernix");
    fs::create_dir_all(&dir).map_err(io_err(&dir))?;
    let ix = dir.join("join.index");
    // Left by a kill; the store lock is held, so no live git uses them.
    for f in [&ix, &dir.join("join.index.lock")] {
        match fs::remove_file(f) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_err(f)(e)),
            _ => {}
        }
    }
    let run = |args: &[&str], input: Option<&[u8]>| {
        git.exec(GitOp::Commit, data, args, input, Some(&ix), LOCAL)
    };
    run(&["read-tree", index_tree], None)?;
    let found: BTreeSet<Vec<u8>> = listed(&run(&["ls-files", "-z", "-m", "-o"], None)?)
        .into_iter()
        .filter(|p| fs::symlink_metadata(data.join(os_path(p))).is_ok_and(|m| m.is_file()))
        .collect();
    let oids = found
        .iter()
        .filter(|p| p.ends_with(b".jsonl") || name(p) == ITEM_MD.as_bytes())
        .filter_map(|p| theirs.get(p))
        .map(|e| e.oid.to_string())
        .collect();
    let blobs = merge::cat(git, data, &oids)?;
    // Disk bytes of `p` against the index version of `p`.
    let newer = |p: &[u8], ok: fn(&[u8], &[u8]) -> bool| {
        theirs.get(p).is_none_or(|e| {
            let index = blobs.get(&*e.oid).map_or(&[][..], Vec::as_slice);
            fs::read(data.join(os_path(p))).is_ok_and(|disk| ok(&disk, index))
        })
    };
    let mut buf = Vec::new();
    let mut fits = HashMap::new();
    let mut take = Vec::new();
    for p in &found {
        // The store writes no dot files under a login; its temp files are dot files too.
        if p.split(|&b| b == b'/').any(|c| c.starts_with(b".")) {
            continue;
        }
        let ok = if let Some(d) = dir_of(p) {
            *fits.entry(d).or_insert_with(|| {
                let (o, t) = (under(ours, d), under(theirs, d));
                let (md, seal) = (md_of(d), seal_of(d));
                let full = data.join(os_path(d));
                // A sealed dir is taken only whole, as it was sealed.
                let indexed = t.contains_key(seal.as_slice());
                let whole = !indexed && !full.join(SEAL).exists()
                    || !(indexed && found.contains(&seal))
                        && seal::check(&full, true, &mut buf).is_ok_and(|c| c == SealCheck::Match);
                (o != t || o.is_empty())
                    && !o.contains_key(seal.as_slice())
                    && whole
                    && (!found.contains(&md) || newer(&md, |d, i| stamp(d) > stamp(i)))
                    && item_io::load_dir(&full, &mut buf).is_ok()
            }) && (!theirs.contains_key(p)
                || p.ends_with(b".jsonl")
                || name(p) == ITEM_MD.as_bytes()
                // The store writes `state.json` only with a new `item.md`, other files only once.
                || name(p) == STATE_JSON.as_bytes() && found.contains(&md_of(d)))
        } else {
            let login = p.split(|&b| b == b'/').next().unwrap_or_default();
            let login = String::from_utf8_lossy(login);
            let full = data.join(os_path(p));
            let (o, t) = (ours.get(p), theirs.get(p));
            (o != t || o.is_none())
                && fs::read(&full).is_ok_and(|b| {
                    if *p == project_events(&login).into_bytes()
                        || *p == project_experts(&login).into_bytes()
                    {
                        project::read_file(&full, &b).is_ok()
                    } else if *p == quarantine_manifest(&login).into_bytes() {
                        b.ends_with(b"\n")
                    } else {
                        *p == quarantine_blob(&login, &address(&b)).into_bytes()
                    }
                })
        };
        if ok && (!p.ends_with(b".jsonl") || newer(p, |d, i| d.starts_with(i))) {
            take.push(p.clone());
        }
    }
    if !take.is_empty() {
        let args = ["update-index", "--add", "-z", "--stdin"];
        run(&args, Some(&nul(&take)))?;
        let tree = run(&["write-tree"], None)?;
        *theirs = merge::ls_tree(git, data, &text(&tree))?;
    }
    fs::remove_file(&ix).map_err(io_err(&ix))?;
    Ok(found.into_iter().filter(|p| !take.contains(p)).collect())
}

/// The paths of `diff` whose version in `theirs` was on the branch before.
fn history<'a>(
    git: &Git,
    data: &Path,
    head: &str,
    diff: &[&'a [u8]],
    theirs: &Tree,
) -> Result<HashSet<&'a [u8]>, StoreError> {
    let want: HashMap<&[u8], (&'a [u8], &str)> = diff
        .iter()
        .filter_map(|p| Some((*p, (*p, &*theirs.get(*p)?.oid))))
        .collect();
    let commits = git.run(GitOp::Commit, data, &["rev-list", head])?;
    // shortcut: reads every change the branch ever had into memory; page it if boards outgrow that.
    let args = [
        "diff-tree",
        "--stdin",
        "-r",
        "-m",
        "--root",
        "--no-commit-id",
        "--no-renames",
        "-z",
    ];
    let out = git.run_input(GitOp::Commit, data, &args, &commits)?;
    let mut found = HashSet::new();
    let mut fields = out.split(|&b| b == 0);
    while let Some(meta) = fields.next() {
        if !meta.starts_with(b":") {
            continue;
        }
        let oid = meta.split(|&b| b == b' ').nth(3).unwrap_or_default();
        if let Some((p, want)) = fields.next().and_then(|p| want.get(p))
            && oid == want.as_bytes()
        {
            found.insert(*p);
        }
    }
    Ok(found)
}

/// NUL-separated paths of a git listing.
fn listed(out: &[u8]) -> BTreeSet<Vec<u8>> {
    out.split(|&b| b == 0)
        .filter(|p| !p.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

fn nul(paths: &[Vec<u8>]) -> Vec<u8> {
    paths
        .iter()
        .flat_map(|p| [&p[..], b"\0"].concat())
        .collect()
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out.trim_ascii_end()).into_owned()
}
