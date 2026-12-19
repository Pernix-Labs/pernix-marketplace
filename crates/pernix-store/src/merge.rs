//! Store-side merge: pure `plan`, `union`, `lww`, and `apply` via `git.rs` (D4, D5, D8).
//! Only plumbing runs; git's own merge machinery never does, so `.pernix/` never holds
//! conflict state (R10.2).

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::text::parse_machine_name;
use pernix_model::{Field, GitSha, ItemId, MachineName, Millis};

use crate::attach::io_err;
use crate::crash::{self, CrashPoint};
use crate::error::{GitOp, StoreError};
use crate::frontmatter::{Reader, Value, split};
use crate::git::Git;
use crate::layout::{
    HISTORY, ITEM_MD, ITEMS_DIR, SEAL, STATE_JSON, quarantine_blob, quarantine_manifest,
};
use crate::lines::{lww_event, write_event};
use crate::quarantine::{Why, address, manifest_line};
use crate::repo::Outcome;
use crate::text::{doc_kind_name, parse_time, stage_name};
use crate::worktree::{BRANCH, Paths};

const LOCAL: Duration = Duration::from_secs(30);
const MODE: &str = "100644";
/// A submodule pointer: no blob to quarantine.
const GITLINK: &str = "160000";

/// One `ls-tree` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ent {
    pub(crate) mode: Box<str>,
    pub(crate) oid: Box<str>,
}

/// Path bytes → entry, from `ls-tree -r -z`.
pub(crate) type Tree = BTreeMap<Vec<u8>, Ent>;

/// Parses `<mode> <type> <oid>\t<path>\0` records.
pub(crate) fn parse_tree(out: &[u8]) -> Tree {
    out.split(|&b| b == 0)
        .filter_map(|rec| {
            let tab = rec.iter().position(|&b| b == b'\t')?;
            let head = core::str::from_utf8(&rec[..tab]).ok()?;
            let mut f = head.split(' ');
            let (mode, _kind, oid) = (f.next()?, f.next()?, f.next()?);
            let ent = Ent {
                mode: mode.into(),
                oid: oid.into(),
            };
            Some((rec[tab + 1..].to_vec(), ent))
        })
        .collect()
}

/// Result of one path, relative to ours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum To {
    Oid(Ent),
    Bytes(Vec<u8>),
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Ours,
    Theirs,
}

/// Bytes `apply` copies into quarantine (D10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Quar {
    pub(crate) why: Why,
    pub(crate) item: Option<ItemId>,
    pub(crate) path: Vec<u8>,
    pub(crate) oid: Box<str>,
    pub(crate) side: Side,
}

/// What the merge does, relative to ours.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// Only paths whose result differs from ours.
    pub(crate) changes: BTreeMap<Vec<u8>, To>,
    pub(crate) quarantine: Vec<Quar>,
    /// `LateForSealed`, `MergeKeptBoth`, `Lww`.
    pub(crate) reports: Vec<StoreError>,
    /// Paths only theirs deleted; kept, reported as `ForeignCommit` by `apply`.
    pub(crate) deleted: Vec<Vec<u8>>,
    /// Items whose files change in ours.
    pub(crate) changed: Vec<ItemId>,
}

/// LWW key of D4 step 3: (`wrote`, `rev`, `item.md` bytes, `state.json` bytes).
type Key<'b> = (Millis, u64, &'b [u8], &'b [u8]);

/// D5 union: every `o` line in order, then `t` lines not byte-equal to an emitted line, in `t` order.
pub(crate) fn union(o: &[u8], t: &[u8]) -> Vec<u8> {
    let lines = |b| -> std::slice::Split<'_, u8, _> { <[u8]>::split(b, |&c| c == b'\n') };
    let mut seen: HashSet<&[u8]> = lines(o).filter(|l| !l.is_empty()).collect();
    let mut out = o.to_vec();
    for l in lines(t).filter(|l| !l.is_empty()) {
        if seen.insert(l) {
            if !out.is_empty() && !out.ends_with(b"\n") {
                out.push(b'\n');
            }
            out.extend_from_slice(l);
            out.push(b'\n');
        }
    }
    out
}

/// (`wrote`, `rev`) of `item.md`; unreadable fields sort first so a valid side wins.
pub(crate) fn stamp(md: &[u8]) -> (Millis, u64) {
    let mut s = (Millis(i64::MIN), 0);
    let Ok((fm, _)) = split(md) else {
        return s;
    };
    for f in Reader::new(fm) {
        let Ok(f) = f else { break };
        let v = f.value.as_str();
        match f.key {
            "rev" => s.1 = v.and_then(|v| v.parse().ok()).unwrap_or(0),
            "wrote" => s.0 = v.and_then(parse_time).unwrap_or(Millis(i64::MIN)),
            _ => {}
        }
    }
    s
}

/// Frontmatter values by key and the description of one `item.md`; `None` if it does not parse.
type Unit<'a> = (HashMap<&'static str, Value<'a>>, &'a [u8]);

fn read_unit(md: &[u8]) -> Option<Unit<'_>> {
    let (fm, desc) = split(md).ok()?;
    let vals = Reader::new(fm)
        .map(|f| f.ok().map(|f| (f.key, f.value)))
        .collect::<Option<_>>()?;
    Some((vals, desc))
}

/// DS12: item fields that differ between winner `w` and loser `l` in `Field::ALL` order (none
/// when a side does not parse; keys without a `Field` are not listed), then each side's machine.
fn lww_diff(w: &[u8], l: &[u8]) -> (Vec<Field>, Option<MachineName>, Option<MachineName>) {
    let (w, l) = (read_unit(w), read_unit(l));
    let machine = |u: &Option<Unit<'_>>| {
        let m = u.as_ref()?.0.get("machine")?.as_str()?;
        parse_machine_name(m).ok()
    };
    // `None` = key absent: unset Auto Approve differs from `[]` on every doc (D16).
    let has = |u: &Unit<'_>, key, name| {
        u.0.get(key)
            .map(|v| matches!(v, Value::List(x) if x.iter().any(|e| e.as_str() == Some(name))))
    };
    let differs = |w: &Unit<'_>, l: &Unit<'_>, f: Field| {
        let key = match f {
            Field::Description => return w.1 != l.1,
            Field::Skip(s) => {
                return has(w, "skips", stage_name(s)) != has(l, "skips", stage_name(s));
            }
            Field::AutoApprove(d) => {
                let d = doc_kind_name(d);
                return has(w, "autoApprove", d) != has(l, "autoApprove", d);
            }
            Field::Type => "type",
            Field::Project => "project",
            Field::Repo => "repo",
            Field::Agent => "agent",
            Field::Model => "model",
            Field::Effort => "effort",
            Field::Assignee => "assignee",
            Field::Title => "title",
            Field::Dependency => "blockedBy",
            Field::AutoMerge => "autoMerge",
            Field::NeedsQa => "needsQa",
            Field::Priority => "priority",
            Field::Size => "size",
            Field::Category => "category",
        };
        w.0.get(key) != l.0.get(key)
    };
    let fields = match (&w, &l) {
        (Some(wu), Some(lu)) => Field::ALL
            .into_iter()
            .filter(|&f| differs(wu, lu, f))
            .collect(),
        _ => Vec::new(),
    };
    (fields, machine(&w), machine(&l))
}

/// `<login>/items/<id>` prefix and id of an item path.
pub(crate) fn item_dir(p: &[u8]) -> Option<(&[u8], ItemId)> {
    let mut it = p.splitn(4, |&b| b == b'/');
    let (login, items, id, rest) = (it.next()?, it.next()?, it.next()?, it.next()?);
    if items != ITEMS_DIR.as_bytes() || rest.is_empty() {
        return None;
    }
    let item = ItemId::parse(core::str::from_utf8(id).ok()?).ok()?;
    Some((&p[..login.len() + items.len() + id.len() + 2], item))
}

fn join(dir: &[u8], name: &str) -> Vec<u8> {
    [dir, b"/", name.as_bytes()].concat()
}

fn rel(p: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(p).into_owned())
}

struct Merger<'a, 'b> {
    base: &'a Tree,
    ours: &'a Tree,
    theirs: &'a Tree,
    blobs: &'a dyn Fn(&str) -> &'b [u8],
    plan: Plan,
}

impl<'b> Merger<'_, 'b> {
    fn bytes(&self, e: Option<&Ent>) -> &'b [u8] {
        e.map_or(&[], |e| (self.blobs)(&e.oid))
    }

    /// Result `to` for `p`; recorded only when it differs from ours.
    fn set(&mut self, p: &[u8], to: Option<&Ent>) {
        if self.ours.get(p) == to {
            self.plan.changes.remove(p);
        } else {
            let to = to.map_or(To::Gone, |e| To::Oid(e.clone()));
            self.plan.changes.insert(p.to_vec(), to);
        }
    }

    fn set_bytes(&mut self, p: &[u8], b: Vec<u8>) {
        let o = self.ours.get(p);
        if o.is_some() && self.bytes(o) == b.as_slice() {
            self.plan.changes.remove(p);
        } else {
            self.plan.changes.insert(p.to_vec(), To::Bytes(b));
        }
    }

    /// Current result bytes of `p`.
    fn current(&self, p: &[u8]) -> Vec<u8> {
        match self.plan.changes.get(p) {
            Some(To::Bytes(b)) => b.clone(),
            Some(To::Oid(e)) => self.bytes(Some(e)).to_vec(),
            Some(To::Gone) => Vec::new(),
            None => self.bytes(self.ours.get(p)).to_vec(),
        }
    }

    fn quar(&mut self, why: Why, item: Option<ItemId>, p: &[u8], e: &Ent, side: Side) {
        self.plan.quarantine.push(Quar {
            why,
            item,
            path: p.to_vec(),
            oid: e.oid.clone(),
            side,
        });
    }

    /// D4 step 2 for one path.
    fn path(&mut self, p: &[u8], item: Option<ItemId>) {
        let (b, o, t) = (self.base.get(p), self.ours.get(p), self.theirs.get(p));
        if o == t || t == b {
            return;
        }
        let Some(te) = t else {
            // Only a foreign commit deletes: keep ours.
            self.plan.deleted.push(p.to_vec());
            return;
        };
        if o == b {
            self.set(p, t);
        } else if p.ends_with(b".jsonl") {
            let u = union(self.bytes(o), self.bytes(t));
            self.set_bytes(p, u);
        } else {
            self.quar(Why::KeptBoth, item, p, te, Side::Theirs);
            self.plan
                .reports
                .push(StoreError::MergeKeptBoth { path: rel(p) });
        }
    }

    /// LWW keys of ours and theirs for the unit of `dir`.
    fn keys(&self, dir: &[u8]) -> (Key<'b>, Key<'b>) {
        let (md, st) = (join(dir, ITEM_MD), join(dir, STATE_JSON));
        let key = |t: &Tree| {
            let (m, s) = (self.bytes(t.get(&md)), self.bytes(t.get(&st)));
            let (wrote, rev) = stamp(m);
            (wrote, rev, m, s)
        };
        (key(self.ours), key(self.theirs))
    }

    fn item(&mut self, dir: &[u8], id: ItemId, ps: &[&[u8]]) {
        let seal = join(dir, SEAL);
        let (so, st) = (
            self.ours.contains_key(&seal),
            self.theirs.contains_key(&seal),
        );
        if so || st {
            let same = |a: &Tree, b: &Tree| ps.iter().all(|p| a.get(*p) == b.get(*p));
            let (o, t, b) = (self.ours, self.theirs, self.base);
            let win = match (so, st) {
                (true, false) => Side::Ours,
                (false, true) => Side::Theirs,
                _ if same(o, t) || same(b, t) => Side::Ours,
                _ if same(b, o) => Side::Theirs,
                _ => {
                    let (ko, kt) = self.keys(dir);
                    if kt > ko { Side::Theirs } else { Side::Ours }
                }
            };
            self.freeze(id, ps, win);
            return;
        }
        let (md, stj) = (join(dir, ITEM_MD), join(dir, STATE_JSON));
        let b = self.base;
        let moved = |t: &Tree| t.get(&md) != b.get(&md) || t.get(&stj) != b.get(&stj);
        let differ = self.ours.get(&md) != self.theirs.get(&md)
            || self.ours.get(&stj) != self.theirs.get(&stj);
        let lww = moved(self.ours) && moved(self.theirs) && differ;
        for p in ps {
            if !(lww && (*p == md.as_slice() || *p == stj.as_slice())) {
                self.path(p, Some(id));
            }
        }
        if lww {
            self.lww(dir, id);
        }
    }

    /// D4 step 1: the sealed (winning) side's dir byte for byte; the other side's own
    /// changes go to quarantine.
    fn freeze(&mut self, id: ItemId, ps: &[&[u8]], win: Side) {
        let (w, l, side) = match win {
            Side::Ours => (self.ours, self.theirs, Side::Theirs),
            Side::Theirs => (self.theirs, self.ours, Side::Ours),
        };
        let mut late = Vec::new();
        for p in ps {
            if win == Side::Theirs {
                self.set(p, w.get(*p));
            }
            if let Some(le) = l.get(*p)
                && w.get(*p) != Some(le)
                && self.base.get(*p) != Some(le)
            {
                self.quar(Why::LateForSealed, Some(id), p, le, side);
                late.push(rel(p));
            }
        }
        if !late.is_empty() {
            self.plan.reports.push(StoreError::LateForSealed {
                item: id,
                paths: late.into(),
            });
        }
    }

    /// D4 step 3 / D8: larger key wins the unit; the loser goes verbatim into one `lww` line.
    fn lww(&mut self, dir: &[u8], id: ItemId) {
        let (ko, kt) = self.keys(dir);
        let (w, l) = if kt > ko { (kt, ko) } else { (ko, kt) };
        if kt > ko {
            for name in [ITEM_MD, STATE_JSON] {
                let p = join(dir, name);
                let to = self.theirs.get(&p);
                self.set(&p, to);
            }
        }
        let (fields, won_on, lost_on) = lww_diff(w.2, l.2);
        let ev = lww_event(
            w.0,
            l.0,
            &String::from_utf8_lossy(l.2),
            &String::from_utf8_lossy(l.3),
            fields,
            won_on,
            lost_on,
        );
        let mut line = Vec::new();
        // System actor and no index fields: rendering cannot fail.
        if write_event(&ev, &[], &[], &[], &mut line).is_ok() {
            let hist = join(dir, HISTORY);
            let u = union(&self.current(&hist), &line);
            self.set_bytes(&hist, u);
        }
        self.plan.reports.push(StoreError::Lww {
            item: id,
            won_at: w.0,
            lost_at: l.0,
        });
    }
}

/// Pure D4 plan over three trees. `blobs` maps an oid to its bytes (empty when unknown).
pub(crate) fn plan<'b>(
    base: &Tree,
    ours: &Tree,
    theirs: &Tree,
    blobs: &dyn Fn(&str) -> &'b [u8],
) -> Plan {
    // Only regular files merge: theirs' symlinks, exec bits and gitlinks never reach ours.
    let mut odd = Vec::new();
    let theirs: Cow<'_, Tree> = if theirs.values().all(|e| &*e.mode == MODE) {
        Cow::Borrowed(theirs)
    } else {
        let mut t = theirs.clone();
        for (p, e) in theirs.iter().filter(|(_, e)| &*e.mode != MODE) {
            match ours.get(p) {
                Some(o) => t.insert(p.clone(), o.clone()),
                None => t.remove(p),
            };
            if ours.get(p) != Some(e) && base.get(p) != Some(e) && &*e.mode != GITLINK {
                odd.push((p.clone(), e.clone()));
            }
        }
        Cow::Owned(t)
    };
    let theirs = &*theirs;
    let mut m = Merger {
        base,
        ours,
        theirs,
        blobs,
        plan: Plan::default(),
    };
    for (p, e) in &odd {
        m.quar(
            Why::KeptBoth,
            item_dir(p).map(|(_, id)| id),
            p,
            e,
            Side::Theirs,
        );
        m.plan
            .reports
            .push(StoreError::MergeKeptBoth { path: rel(p) });
    }
    let all: BTreeSet<&[u8]> = base
        .keys()
        .chain(ours.keys())
        .chain(theirs.keys())
        .map(Vec::as_slice)
        .collect();
    let mut dirs: BTreeMap<&[u8], (ItemId, Vec<&[u8]>)> = BTreeMap::new();
    let mut rest = Vec::new();
    for p in all {
        match item_dir(p) {
            Some((d, id)) => dirs.entry(d).or_insert((id, Vec::new())).1.push(p),
            None => rest.push(p),
        }
    }
    for (dir, (id, ps)) in &dirs {
        m.item(dir, *id, ps);
    }
    for p in rest {
        m.path(p, None);
    }
    let changed: BTreeSet<ItemId> = m
        .plan
        .changes
        .keys()
        .filter_map(|p| item_dir(p).map(|(_, id)| id))
        .collect();
    m.plan.changed = changed.into_iter().collect();
    m.plan
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out.trim_ascii_end()).into_owned()
}

fn intent_path(paths: &Paths) -> PathBuf {
    paths.common.join("pernix").join("merge-intent")
}

pub(crate) fn ls_tree(git: &Git, dir: &Path, rev: &str) -> Result<Tree, StoreError> {
    git.run(GitOp::Merge, dir, &["ls-tree", "-r", "-z", rev])
        .map(|o| parse_tree(&o))
}

/// Commits in `ours..theirs` without the `Pernix-Store: 1` trailer (D4, R17.8).
fn foreign(git: &Git, dir: &Path, ours: &str, theirs: &str) -> Result<Vec<StoreError>, StoreError> {
    let range = format!("{ours}..{theirs}");
    let fmt = "--format=%x01%H%x02%(trailers:key=Pernix-Store,valueonly)%x03";
    let out = git.run(
        GitOp::Merge,
        dir,
        &["log", "-z", "--name-only", fmt, &range],
    )?;
    let mut reports = Vec::new();
    for rec in out.split(|&b| b == 1).skip(1) {
        let mut f = rec.splitn(3, |&b| b == 2 || b == 3);
        let (Some(sha), Some(tr), Some(names)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        if tr.split(|&b| b == b'\n').any(|l| l == b"1") {
            continue;
        }
        let Ok(sha) = GitSha::parse(&String::from_utf8_lossy(sha)) else {
            continue;
        };
        // shortcut: a path holding a newline splits in two; store paths never do.
        let paths: Vec<PathBuf> = names
            .split(|&b| b == 0 || b == b'\n')
            .filter(|n| !n.is_empty())
            .map(rel)
            .collect();
        reports.push(StoreError::ForeignCommit {
            sha,
            paths: paths.into(),
        });
    }
    Ok(reports)
}

/// Merges `theirs` into `ours` on the data branch and fast-forwards the data worktree (D4).
/// The caller holds the store lock and has committed pending writes.
pub(crate) fn apply(
    git: &Git,
    paths: &Paths,
    login: &str,
    ours: &str,
    theirs: &str,
    now: Millis,
    crash_at: Option<CrashPoint>,
) -> Result<Outcome, StoreError> {
    let dir = paths.data.as_path();
    let mut out = Outcome::default();
    if ours == theirs {
        return Ok(out);
    }
    let base = match git.run(GitOp::Merge, dir, &["merge-base", ours, theirs]) {
        Ok(b) => Some(text(&b)),
        // Exit 1, no output: no common history (R10.8).
        Err(StoreError::Git { code: Some(1), .. }) => None,
        Err(e) => return Err(e),
    };
    if base.as_deref() == Some(theirs) {
        return Ok(out);
    }
    out.reports = foreign(git, dir, ours, theirs)?;
    let ff = if base.as_deref() == Some(ours) {
        // `:<old mode> <new mode> <old oid> <new oid> <status>\0<path>\0` records.
        let raw = git.run(GitOp::Merge, dir, &["diff-tree", "-r", "-z", ours, theirs])?;
        let mut recs = raw.split(|&b| b == 0);
        let mut ids = BTreeSet::new();
        let mut regular = true;
        while let (Some(meta), Some(p)) = (recs.next(), recs.next()) {
            regular &= matches!(meta.get(8..14), Some(b"100644" | b"000000"));
            ids.extend(item_dir(p).map(|(_, id)| id));
        }
        regular.then(|| ids.into_iter().collect())
    } else {
        None
    };
    let new = if let Some(changed) = ff {
        out.changed = changed;
        theirs.to_owned()
    } else {
        let bt = match &base {
            Some(b) => ls_tree(git, dir, b)?,
            None => Tree::new(),
        };
        let (ot, tt) = (ls_tree(git, dir, ours)?, ls_tree(git, dir, theirs)?);
        // Dry pass records which blobs the plan reads; byte-dependent choices never
        // change which blobs are read.
        let need = RefCell::new(BTreeSet::new());
        plan(&bt, &ot, &tt, &|oid| {
            need.borrow_mut().insert(oid.to_owned());
            &[]
        });
        let blobs = cat(git, dir, &need.into_inner())?;
        let p = plan(&bt, &ot, &tt, &|oid| {
            blobs.get(oid).map_or(&[], Vec::as_slice)
        });
        out.reports.extend(p.reports);
        out.changed = p.changed;
        if !p.deleted.is_empty()
            && let Ok(sha) = GitSha::parse(theirs)
        {
            let mut paths: BTreeSet<PathBuf> = p.deleted.iter().map(|d| rel(d)).collect();
            // One report per sha: fold into foreign()'s report when the tip is foreign too.
            let prior = out
                .reports
                .iter()
                .position(|r| matches!(r, StoreError::ForeignCommit { sha: s, .. } if *s == sha));
            if let Some(StoreError::ForeignCommit { paths: old, .. }) =
                prior.map(|i| out.reports.remove(i))
            {
                paths.extend(old);
            }
            out.reports.push(StoreError::ForeignCommit {
                sha,
                paths: paths.into_iter().collect(),
            });
        }
        let mut changes = p.changes;
        quarantine(
            git,
            dir,
            login,
            &p.quarantine,
            &mut changes,
            &ot,
            [ours, theirs],
            now,
        )?;
        let tree = write_tree(git, paths, ours, &changes)?;
        let msg = "pernix: merge [skip ci]";
        let c = git.run(
            GitOp::Merge,
            dir,
            &[
                "commit-tree",
                "--no-gpg-sign",
                "-p",
                ours,
                "-p",
                theirs,
                "-m",
                msg,
                "-m",
                "Pernix-Store: 1",
                &tree,
            ],
        )?;
        text(&c)
    };
    let intent = intent_path(paths);
    let parent = paths.common.join("pernix");
    fs::create_dir_all(&parent).map_err(io_err(&parent))?;
    fs::write(&intent, format!("{ours} {new}\n")).map_err(io_err(&intent))?;
    git.run(GitOp::Merge, dir, &["update-ref", BRANCH, &new, ours])?;
    crash::hit(crash_at, CrashPoint::AfterMergeUpdateRef);
    crash::hit(crash_at, CrashPoint::BeforeWorktreeReadTree);
    if let Err(e) = git.run(GitOp::Merge, dir, &["read-tree", "-m", "-u", ours, &new]) {
        // Ref back to ours, so the caller's head stays true; if that fails too, open finishes.
        if git
            .run(GitOp::Merge, dir, &["update-ref", BRANCH, ours, &new])
            .is_ok()
        {
            fs::remove_file(&intent).map_err(io_err(&intent))?;
        }
        return Err(e);
    }
    fs::remove_file(&intent).map_err(io_err(&intent))?;
    Ok(out)
}

pub(crate) fn cat(
    git: &Git,
    dir: &Path,
    oids: &BTreeSet<String>,
) -> Result<HashMap<String, Vec<u8>>, StoreError> {
    if oids.is_empty() {
        return Ok(HashMap::new());
    }
    let refs: Vec<&str> = oids.iter().map(String::as_str).collect();
    Ok(git
        .cat_batch(GitOp::Merge, dir, &refs)?
        .into_iter()
        .collect())
}

/// Adds quarantine blobs and manifest lines for `qs` to `changes` (D10, own login).
#[allow(clippy::too_many_arguments)] // one call site; a struct would only rename these
pub(crate) fn quarantine(
    git: &Git,
    dir: &Path,
    login: &str,
    qs: &[Quar],
    changes: &mut BTreeMap<Vec<u8>, To>,
    ours: &Tree,
    [ours_sha, theirs_sha]: [&str; 2],
    now: Millis,
) -> Result<(), StoreError> {
    if qs.is_empty() {
        return Ok(());
    }
    let man = quarantine_manifest(login).into_bytes();
    let man_oid = match changes.get(&man) {
        Some(To::Oid(e)) => Some(e.oid.to_string()),
        None => ours.get(&man).map(|e| e.oid.to_string()),
        _ => None,
    };
    let blobs = cat(
        git,
        dir,
        &qs.iter()
            .map(|q| q.oid.to_string())
            .chain(man_oid.clone())
            .collect::<BTreeSet<_>>(),
    )?;
    let get = |oid: &str| blobs.get(oid).map_or(&[][..], Vec::as_slice);
    let mut body = match changes.get(&man) {
        Some(To::Bytes(b)) => b.clone(),
        _ => man_oid.as_deref().map(get).unwrap_or_default().to_vec(),
    };
    if !body.is_empty() && !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    for q in qs {
        let bytes = get(&q.oid);
        let hex = address(bytes);
        let p = quarantine_blob(login, &hex).into_bytes();
        if !ours.contains_key(&p) {
            changes.insert(p, To::Bytes(bytes.to_vec()));
        }
        let src = if q.side == Side::Ours {
            ours_sha
        } else {
            theirs_sha
        };
        let path = String::from_utf8_lossy(&q.path);
        body.extend(manifest_line(now, q.why, q.item, &path, &hex, src));
    }
    changes.insert(man, To::Bytes(body));
    Ok(())
}

/// Result tree: ours plus `changes`, through the temp index `<common>/pernix/merge.index`.
pub(crate) fn write_tree(
    git: &Git,
    paths: &Paths,
    ours: &str,
    changes: &BTreeMap<Vec<u8>, To>,
) -> Result<String, StoreError> {
    let dir = paths.data.as_path();
    let zero = "0".repeat(ours.len());
    let mut info = Vec::new();
    for (p, to) in changes {
        let (mode, oid) = match to {
            To::Oid(e) => (e.mode.to_string(), e.oid.to_string()),
            To::Bytes(b) => {
                let args = ["hash-object", "-w", "--stdin"];
                let oid = git.run_input(GitOp::Merge, dir, &args, b)?;
                (MODE.to_owned(), text(&oid))
            }
            To::Gone => ("0".to_owned(), zero.clone()),
        };
        info.extend_from_slice(format!("{mode} {oid}\t").as_bytes());
        info.extend_from_slice(p);
        info.push(0);
    }
    let pdir = paths.common.join("pernix");
    fs::create_dir_all(&pdir).map_err(io_err(&pdir))?;
    let ix = pdir.join("merge.index");
    match fs::remove_file(&ix) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_err(&ix)(e)),
        _ => {}
    }
    let run = |args: &[&str], input: Option<&[u8]>| {
        git.exec(GitOp::Merge, dir, args, input, Some(&ix), LOCAL)
    };
    run(&["read-tree", ours], None)?;
    run(&["update-index", "-z", "--index-info"], Some(&info))?;
    let tree = text(&run(&["write-tree"], None)?);
    fs::remove_file(&ix).map_err(io_err(&ix))?;
    Ok(tree)
}

/// D16: finishes a merge a kill interrupted. `Some(new)` when worktree edits blocked the
/// read-tree (review 2 F1): the ref is back on `old`, the intent is gone, and the caller
/// quarantines the edits and merges `new` again.
pub(crate) fn finish_intent(git: &Git, paths: &Paths) -> Result<Option<String>, StoreError> {
    let f = intent_path(paths);
    let body = match fs::read_to_string(&f) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(&f)(e)),
    };
    let dir = paths.data.as_path();
    let mut redo = None;
    // A torn intent was written before update-ref, so the ref never moved: drop it.
    if let [old, new] = body.split_whitespace().collect::<Vec<_>>()[..] {
        let head = text(&git.run(GitOp::Merge, dir, &["rev-parse", BRANCH])?);
        if head == old {
            git.run(GitOp::Merge, dir, &["update-ref", BRANCH, new, old])?;
        }
        // Two-way, not `--reset`: index entries staged since the ref moved stay.
        let args = ["read-tree", "-m", "-u", old, new];
        if (head == old || head == new) && git.run(GitOp::Merge, dir, &args).is_err() {
            git.run(GitOp::Merge, dir, &["update-ref", BRANCH, old, new])?;
            redo = Some(new.to_owned());
        }
    }
    fs::remove_file(&f).map_err(io_err(&f))?;
    Ok(redo)
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: &str = "ab/items/it_0000000001";

    /// In-memory tree whose oids are the contents themselves.
    fn tree(entries: &[(&str, &str)]) -> Tree {
        entries
            .iter()
            .map(|(p, c)| {
                let e = Ent {
                    mode: MODE.into(),
                    oid: (*c).into(),
                };
                (p.as_bytes().to_vec(), e)
            })
            .collect()
    }

    fn run(b: &Tree, o: &Tree, t: &Tree) -> Plan {
        let m: HashMap<&str, &[u8]> = [b, o, t]
            .iter()
            .flat_map(|t| t.values())
            .map(|e| (&*e.oid, e.oid.as_bytes()))
            .collect();
        plan(b, o, t, &|oid| m.get(oid).copied().unwrap_or_default())
    }

    /// The merged tree as (path, content).
    fn result(o: &Tree, p: &Plan) -> BTreeMap<String, String> {
        let mut r: BTreeMap<String, String> = o
            .iter()
            .map(|(k, e)| (String::from_utf8_lossy(k).into(), e.oid.to_string()))
            .collect();
        for (k, to) in &p.changes {
            let k = String::from_utf8_lossy(k).into_owned();
            match to {
                To::Oid(e) => r.insert(k, e.oid.to_string()),
                To::Bytes(b) => r.insert(k, String::from_utf8_lossy(b).into()),
                To::Gone => r.remove(&k),
            };
        }
        r
    }

    fn p(name: &str) -> String {
        format!("{D}/{name}")
    }

    fn md(wrote: &str, rev: u64, body: &str) -> String {
        format!("---\nrev: {rev}\nwrote: {wrote}\n---\n{body}")
    }

    fn id() -> ItemId {
        ItemId::parse("it_0000000001").unwrap()
    }

    #[test]
    fn tree_parsing_and_stamp() {
        let t = parse_tree(b"100644 blob aa\tx/y\x00100644 blob bb\tz\0");
        assert_eq!(t.len(), 2);
        assert_eq!(t[b"x/y".as_slice()].oid.as_ref(), "aa");
        let m = md("2026-11-17T08:40:02.113Z", 7, "d");
        assert_eq!(stamp(m.as_bytes()).1, 7);
        assert!(stamp(m.as_bytes()).0 > Millis(0));
        assert_eq!(stamp(b"garbage"), (Millis(i64::MIN), 0));
    }

    #[test]
    fn stamp_keeps_rev_above_u32() {
        let big = u64::from(u32::MAX) + 1;
        let m = md("2026-11-17T08:40:02.113Z", big, "d");
        assert_eq!(stamp(m.as_bytes()).1, big);
    }

    #[test]
    fn per_path_classes() {
        let (h, f) = (p("history.jsonl"), p("attachments/at_0000000001.png"));
        let b = tree(&[
            ("pernix.toml", "s1"),
            ("keep", "k"),
            ("ours", "x"),
            ("theirs", "x"),
            ("del", "d"),
            (&h, "l0\n"),
            (&f, "img0"),
        ]);
        let o = tree(&[
            ("pernix.toml", "s1"),
            ("keep", "k"),
            ("ours", "x2"),
            ("theirs", "x"),
            ("del", "d"),
            ("same", "n"),
            (&h, "l0\no1\n"),
            (&f, "imgO"),
        ]);
        let t = tree(&[
            ("pernix.toml", "s1"),
            ("keep", "k"),
            ("ours", "x"),
            ("theirs", "x3"),
            ("same", "n"),
            (&h, "l0\nt1\no1\n"),
            (&f, "imgT"),
        ]);
        let pl = run(&b, &o, &t);
        let r = result(&o, &pl);
        assert_eq!(r["keep"], "k"); // o == t
        assert_eq!(r["ours"], "x2"); // t == b
        assert_eq!(r["theirs"], "x3"); // o == b: take t
        assert_eq!(r["del"], "d"); // only theirs deleted: kept
        assert_eq!(pl.deleted, [b"del".to_vec()]);
        assert_eq!(r["same"], "n");
        assert_eq!(r[&h], "l0\no1\nt1\n"); // union, o order then new t lines
        assert_eq!(r[&f], "imgO"); // both changed binary: keep ours
        assert_eq!(
            pl.quarantine,
            [Quar {
                why: Why::KeptBoth,
                item: Some(id()),
                path: f.clone().into_bytes(),
                oid: "imgT".into(),
                side: Side::Theirs
            }]
        );
        assert_eq!(pl.reports, [StoreError::MergeKeptBoth { path: f.into() }]);
        assert_eq!(pl.changed, [id()]);
        assert!(!pl.changes.contains_key(b"keep".as_slice()));
    }

    #[test]
    fn union_dedupes_and_terminates() {
        assert_eq!(union(b"a\nb", b"b\nc\nc\n"), b"a\nb\nc\n");
        assert_eq!(union(b"", b"x\n"), b"x\n");
        assert_eq!(union(b"a\n", b"a\n"), b"a\n");
    }

    fn unit(wrote: &str, rev: u64, body: &str, st: &str, hist: &str) -> Tree {
        tree(&[
            (&p("item.md"), &md(wrote, rev, body)),
            (&p("state.json"), st),
            (&p("history.jsonl"), hist),
        ])
    }

    #[test]
    fn lww_later_write_wins_and_logs_loser() {
        let b = unit("2026-11-17T00:00:00.000Z", 1, "b", "{}\n", "h0\n");
        let o = unit("2026-11-17T00:00:05.000Z", 2, "o", "{}\n", "h0\nho\n");
        let t = unit(
            "2026-11-17T00:00:09.000Z",
            2,
            "t",
            "{\"x\":1}\n",
            "h0\nht\n",
        );
        let pl = run(&b, &o, &t);
        let r = result(&o, &pl);
        assert_eq!(r[&p("item.md")], md("2026-11-17T00:00:09.000Z", 2, "t"));
        assert_eq!(r[&p("state.json")], "{\"x\":1}\n");
        let hist = &r[&p("history.jsonl")];
        let lines: Vec<&str> = hist.lines().collect();
        assert_eq!(lines[..3], ["h0", "ho", "ht"]);
        assert_eq!(lines.len(), 4);
        assert!(lines[3].contains("\"op\":\"lww\"") && lines[3].contains("\\no"));
        assert!(
            matches!(&pl.reports[..], [StoreError::Lww { item, won_at, lost_at }] if *item == id() && won_at > lost_at)
        );
        // Same wrote: higher rev wins; then bytes.
        let o2 = unit("2026-11-17T00:00:09.000Z", 3, "o", "{}\n", "h0\n");
        assert_eq!(
            result(&o2, &run(&b, &o2, &t))[&p("item.md")],
            md("2026-11-17T00:00:09.000Z", 3, "o")
        );
        let o3 = unit("2026-11-17T00:00:09.000Z", 2, "u", "{}\n", "h0\n");
        assert_eq!(
            result(&o3, &run(&b, &o3, &t))[&p("item.md")],
            md("2026-11-17T00:00:09.000Z", 2, "u")
        );
        // Unit moved on both sides through different files is still one LWW.
        let o4 = unit("2026-11-17T00:00:00.000Z", 1, "b", "{\"y\":2}\n", "h0\n");
        let t4 = unit("2026-11-17T00:00:01.000Z", 2, "t", "{}\n", "h0\n");
        let pl4 = run(&b, &o4, &t4);
        assert_eq!(result(&o4, &pl4)[&p("state.json")], "{}\n");
        assert_eq!(pl4.reports.len(), 1);
        // Disjoint: one side only → no LWW.
        assert!(run(&b, &b, &t).reports.is_empty());
    }

    /// `item.md` in key order from `BASE` with `over` replacing values, plus `machine` and `desc`.
    fn fm(over: &[(&str, &str)], machine: Option<&str>, desc: &str) -> String {
        const BASE: [(&str, &str); 14] = [
            ("type", "spec"),
            ("status", "draft"),
            ("title", "a"),
            ("project", "p"),
            ("repo", "r"),
            ("agent", "claude"),
            ("model", "m"),
            ("effort", "low"),
            ("assignee", "human"),
            ("blockedBy", "[]"),
            ("skips", "[]"),
            ("autoApprove", "[]"),
            ("autoMerge", "false"),
            ("needsQa", "false"),
        ];
        let mut s = String::from("---\n");
        for (k, v) in BASE {
            let v = over.iter().find(|o| o.0 == k).map_or(v, |o| o.1);
            for part in [k, ": ", v, "\n"] {
                s.push_str(part);
            }
        }
        s.push_str("rev: 1\nwrote: 2026-11-17T00:00:00.000Z\n");
        if let Some(m) = machine {
            s = s + "machine: " + m + "\n";
        }
        s + "---\n" + desc
    }

    /// R1.6: unset (no `autoMerge:` key) is a value; a concurrent change to or from it conflicts.
    #[test]
    fn auto_merge_unset_lww_conflict() {
        let unset = fm(&[], Some("mac-7f3a"), "d").replace("autoMerge: false\n", "");
        assert!(!unset.contains("autoMerge"));
        for v in ["true", "false"] {
            let set = fm(&[("autoMerge", v)], Some("linux-09bc"), "d");
            assert_eq!(
                lww_diff(unset.as_bytes(), set.as_bytes()).0,
                [Field::AutoMerge]
            );
            assert_eq!(
                lww_diff(set.as_bytes(), unset.as_bytes()).0,
                [Field::AutoMerge]
            );
        }
        assert_eq!(lww_diff(unset.as_bytes(), unset.as_bytes()).0, []);
    }

    /// auto-approve-default R1.7, D16: unset (no `autoApprove:` key) differs from `[]` and from
    /// every set on every doc; a concurrent change to or from it conflicts.
    #[test]
    fn auto_approve_unset_lww_conflict() {
        use pernix_model::DocKind;
        let unset = fm(&[], Some("mac-7f3a"), "d").replace("autoApprove: []\n", "");
        assert!(!unset.contains("autoApprove"));
        let all = [
            Field::AutoApprove(DocKind::Requirements),
            Field::AutoApprove(DocKind::Design),
            Field::AutoApprove(DocKind::TestCases),
            Field::AutoApprove(DocKind::Tasks),
        ];
        for v in ["[]", "[design]", "[requirements, design, tasks]"] {
            let set = fm(&[("autoApprove", v)], Some("linux-09bc"), "d");
            assert_eq!(lww_diff(unset.as_bytes(), set.as_bytes()).0, all, "{v}");
            assert_eq!(lww_diff(set.as_bytes(), unset.as_bytes()).0, all, "{v}");
        }
        assert_eq!(lww_diff(unset.as_bytes(), unset.as_bytes()).0, []);
    }

    #[test]
    fn lww_diff_fields_in_field_order_and_machines() {
        use pernix_model::{DocKind, Stage};
        let mac = Some("mac-7f3a");
        let w = fm(&[], mac, "d");
        let dep = "[it_3f9a01c210 start 2025-11-17T08:40:02.113Z]";
        for (over, desc, want) in [
            (&[("type", "task")][..], "d", &[Field::Type][..]),
            (&[("project", "q")], "d", &[Field::Project]),
            (&[("repo", "s")], "d", &[Field::Repo]),
            (&[("agent", "codex")], "d", &[Field::Agent]),
            (&[("model", "m2")], "d", &[Field::Model]),
            (&[("effort", "high")], "d", &[Field::Effort]),
            (&[("assignee", "foreman")], "d", &[Field::Assignee]),
            (&[("title", "b")], "d", &[Field::Title]),
            (&[], "e", &[Field::Description]),
            (&[("blockedBy", dep)], "d", &[Field::Dependency]),
            (
                &[("skips", "[code-review]")],
                "d",
                &[Field::Skip(Stage::CodeReview)],
            ),
            (&[("skips", "[qa]")], "d", &[Field::Skip(Stage::Qa)]),
            (&[("skips", "[pr]")], "d", &[Field::Skip(Stage::Pr)]),
            (
                &[("autoApprove", "[requirements]")],
                "d",
                &[Field::AutoApprove(DocKind::Requirements)],
            ),
            (
                &[("autoApprove", "[design]")],
                "d",
                &[Field::AutoApprove(DocKind::Design)],
            ),
            (
                &[("autoApprove", "[tasks]")],
                "d",
                &[Field::AutoApprove(DocKind::Tasks)],
            ),
            (&[("autoMerge", "true")], "d", &[Field::AutoMerge]),
            (&[("needsQa", "true")], "d", &[Field::NeedsQa]),
            // Keys without a `Field` are not listed.
            (&[("status", "planned")], "d", &[]),
            (
                &[
                    ("autoMerge", "true"),
                    ("skips", "[qa, pr]"),
                    ("title", "b"),
                    ("type", "task"),
                    ("needsQa", "true"),
                ],
                "e",
                &[
                    Field::Type,
                    Field::Title,
                    Field::Description,
                    Field::Skip(Stage::Qa),
                    Field::Skip(Stage::Pr),
                    Field::AutoMerge,
                    Field::NeedsQa,
                ],
            ),
        ] {
            let l = fm(over, Some("linux-09bc"), desc);
            let (fields, won, lost) = lww_diff(w.as_bytes(), l.as_bytes());
            assert_eq!(fields, want, "{over:?} {desc}");
            assert_eq!(won.as_ref().map(|m| m.as_str()), mac);
            assert_eq!(lost.as_ref().map(|m| m.as_str()), Some("linux-09bc"));
        }
        let l = fm(&[("title", "b")], None, "d");
        assert_eq!(
            lww_diff(w.as_bytes(), l.as_bytes()),
            (
                vec![Field::Title],
                parse_machine_name("mac-7f3a").ok(),
                None
            )
        );
        let w0 = fm(&[], None, "d");
        assert_eq!(
            lww_diff(w0.as_bytes(), l.as_bytes()),
            (vec![Field::Title], None, None)
        );
        // Unparseable side: no fields; the other side's machine is still read.
        for bad in [
            "",
            "no frontmatter",
            "---\nbogus: 1\n---\n",
            "---\ntitle: a\n",
        ] {
            let (f, won, lost) = lww_diff(w.as_bytes(), bad.as_bytes());
            assert!(f.is_empty() && lost.is_none(), "{bad:?}");
            assert_eq!(won.as_ref().map(|m| m.as_str()), mac);
            let (f, won, lost) = lww_diff(bad.as_bytes(), w.as_bytes());
            assert!(f.is_empty() && won.is_none(), "{bad:?}");
            assert_eq!(lost.as_ref().map(|m| m.as_str()), mac);
        }
    }

    #[test]
    fn lww_line_carries_fields_and_machines() {
        let unit = |md: &str| {
            tree(&[
                (&p("item.md"), md),
                (&p("state.json"), "{}\n"),
                (&p("history.jsonl"), "h0\n"),
            ])
        };
        let b = unit(&fm(&[], None, "d"));
        let o = unit(&fm(&[("title", "o")], Some("linux-09bc"), "d").replace(
            "wrote: 2026-11-17T00:00:00.000Z",
            "wrote: 2026-11-17T00:00:05.000Z",
        ));
        let t = unit(&fm(&[("skips", "[qa]")], Some("mac-7f3a"), "d").replace(
            "wrote: 2026-11-17T00:00:00.000Z",
            "wrote: 2026-11-17T00:00:09.000Z",
        ));
        let r = result(&o, &run(&b, &o, &t));
        let last = r[&p("history.jsonl")].lines().last().unwrap().to_owned();
        assert!(
            last.ends_with(
                r#","fields":["title","skip-qa"],"wonOn":"mac-7f3a","lostOn":"linux-09bc"}"#
            ),
            "{last}"
        );
    }

    #[test]
    fn identical_lww_lines_from_two_clones() {
        let b = unit("2026-11-17T00:00:00.000Z", 1, "b", "{}\n", "h0\n");
        let a = unit("2026-11-17T00:00:05.000Z", 2, "a", "{}\n", "h0\na1\n");
        let c = unit("2026-11-17T00:00:09.000Z", 2, "c", "{}\n", "h0\nc1\n");
        let ra = result(&a, &run(&b, &a, &c));
        let rc = result(&c, &run(&b, &c, &a));
        let last = |r: &BTreeMap<String, String>| {
            r[&p("history.jsonl")].lines().last().unwrap().to_owned()
        };
        assert_eq!(last(&ra), last(&rc));
        assert_eq!(ra[&p("item.md")], rc[&p("item.md")]);
        assert_eq!(ra[&p("state.json")], rc[&p("state.json")]);
        // Criss-cross: the two merges meet with the first base; nothing duplicates.
        let ma = tree(
            &ra.iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect::<Vec<_>>(),
        );
        let mc = tree(
            &rc.iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect::<Vec<_>>(),
        );
        let pl = run(&a, &ma, &mc);
        let h = &result(&ma, &pl)[&p("history.jsonl")];
        let lines: Vec<&str> = h.lines().collect();
        assert_eq!(lines.len(), 4, "h0, a1, c1, one lww: {h}");
        assert_eq!(lines[..3], ["h0", "a1", "c1"]);
        assert!(pl.reports.is_empty(), "units equal: no second LWW");
    }

    #[test]
    fn sealed_one_side_freezes_and_quarantines_late_data() {
        let (md_, h, s, att) = (
            p("item.md"),
            p("history.jsonl"),
            p("seal"),
            p("attachments/at_0000000002.png"),
        );
        let b = tree(&[(&md_, "m0"), (&h, "h0\n")]);
        let sealed = tree(&[(&md_, "m-done"), (&h, "h0\nhd\n"), (&s, "sha256:x\n")]);
        let late = tree(&[(&md_, "m0"), (&h, "h0\nhl\n"), (&att, "png")]);
        // Ours sealed.
        let pl = run(&b, &sealed, &late);
        assert_eq!(result(&sealed, &pl), result(&sealed, &Plan::default()));
        let q: Vec<_> = pl
            .quarantine
            .iter()
            .map(|q| (String::from_utf8_lossy(&q.path).into_owned(), q.side, q.why))
            .collect();
        assert_eq!(
            q,
            [
                (att.clone(), Side::Theirs, Why::LateForSealed),
                (h.clone(), Side::Theirs, Why::LateForSealed)
            ]
        );
        assert_eq!(
            pl.reports,
            [StoreError::LateForSealed {
                item: id(),
                paths: vec![PathBuf::from(&att), PathBuf::from(&h)].into()
            }]
        );
        assert!(pl.changed.is_empty());
        // Theirs sealed: their dir byte for byte, ours to quarantine.
        let pl = run(&b, &late, &sealed);
        assert_eq!(result(&late, &pl), result(&sealed, &Plan::default()));
        assert!(pl.quarantine.iter().all(|q| q.side == Side::Ours));
        assert_eq!(pl.quarantine.len(), 2);
        assert_eq!(pl.changed, [id()]);
    }

    #[test]
    fn sealed_both_sides() {
        let (m, s) = (p("item.md"), p("seal"));
        let b = tree(&[(&m, &md("2026-11-17T00:00:00.000Z", 1, "b"))]);
        let x = tree(&[(&m, &md("2026-11-17T00:00:05.000Z", 2, "x")), (&s, "sx")]);
        let y = tree(&[(&m, &md("2026-11-17T00:00:09.000Z", 2, "y")), (&s, "sy")]);
        // Identical: nothing to do.
        let pl = run(&b, &x, &x);
        assert!(pl.changes.is_empty() && pl.reports.is_empty());
        // Different: later sealed side wins, loser's files quarantined.
        let pl = run(&b, &x, &y);
        assert_eq!(result(&x, &pl), result(&y, &Plan::default()));
        assert_eq!(pl.quarantine.len(), 2);
        assert!(matches!(
            &pl.reports[..],
            [StoreError::LateForSealed { .. }]
        ));
        let pl = run(&b, &y, &x);
        assert!(pl.changes.is_empty());
        assert!(pl.quarantine.iter().all(|q| q.side == Side::Theirs));
    }

    #[test]
    fn unrelated_base_merges_like_diverged() {
        let o = tree(&[
            ("pernix.toml", "s"),
            (".gitattributes", "g"),
            (&p("item.md"), "m"),
        ]);
        let t = tree(&[
            ("pernix.toml", "s"),
            (".gitattributes", "g"),
            ("cd/items/it_0000000002/item.md", "n"),
        ]);
        let pl = run(&Tree::new(), &o, &t);
        assert!(pl.reports.is_empty());
        assert_eq!(pl.changes.len(), 1);
        assert_eq!(pl.changed, [ItemId::parse("it_0000000002").unwrap()]);
    }

    #[test]
    fn fast_forward_side_takes_union_byte_for_byte() {
        let h = p("history.jsonl");
        let (a, bb) = (
            "{\"k\":\"a\",\"n\":1}\n{\"k\":\"a\",\"n\":2}\n",
            "{\"k\":\"b\",\"n\":1}\n{\"k\":\"b\",\"n\":2}\n",
        );
        let base = Tree::new();
        let ta = tree(&[(&h, a)]);
        let tb = tree(&[(&h, bb)]);
        // A merges B and pushes.
        let ma = result(&ta, &run(&base, &ta, &tb));
        let merged = ma[&h].clone();
        assert_eq!(merged, format!("{a}{bb}"));
        // B fast-forwards: base is its own tip, so it takes A's file as is.
        let tm = tree(&[(&h, &merged)]);
        let rb = result(&tb, &run(&tb, &tb, &tm));
        assert_eq!(rb[&h], merged);
        let keys: Vec<&str> = merged.lines().map(|l| &l[6..7]).collect();
        assert_eq!(
            keys,
            ["a", "a", "b", "b"],
            "order [a1,a2,b1,b2], groups adjacent"
        );
        let set: HashSet<&str> = merged.lines().collect();
        assert_eq!(set.len(), 4, "no duplicates");
    }

    mod git {
        use super::super::*;
        use super::{D, id};
        use crate::git::GitEnv;
        use crate::testutil::Scratch;
        use crate::worktree::{bootstrap, locate};

        struct Fx {
            s: Scratch,
            git: Git,
            paths: Paths,
        }

        fn fx() -> Fx {
            let s = Scratch::new();
            let repo = s.repo("r");
            let (clear, set) = s.env();
            let env = GitEnv {
                clear,
                set,
                remove: Vec::new(),
                credential_filter: false,
            };
            let mut git = Git::resolve(&env, None).expect("git");
            let mut paths = locate(&git, &repo).expect("locate");
            git.common = Some(paths.common.clone());
            bootstrap(&git, &mut paths, Some("ab")).expect("bootstrap");
            Fx { s, git, paths }
        }

        impl Fx {
            fn sh(&self, dir: &Path, args: &[&str]) -> String {
                self.s.ok(dir, args).trim_end().to_owned()
            }
            fn write(dir: &Path, files: &[(&str, &str)]) {
                for (p, c) in files {
                    let f = dir.join(p);
                    fs::create_dir_all(f.parent().unwrap()).unwrap();
                    fs::write(f, c).unwrap();
                }
            }
            /// Commits `files` in `dir`; store commits carry the trailer.
            fn commit(&self, dir: &Path, files: &[(&str, &str)], store: bool) -> String {
                Self::write(dir, files);
                self.sh(dir, &["add", "-A"]);
                let mut args = vec!["commit", "-q", "-m", "c"];
                if store {
                    args.extend(["-m", "Pernix-Store: 1"]);
                }
                self.sh(dir, &args);
                self.sh(dir, &["rev-parse", "HEAD"])
            }
            /// Second worktree on branch `other` from `at`.
            fn other(&self, at: &str) -> PathBuf {
                let wt = self.s.root.join("other");
                self.sh(
                    &self.paths.data,
                    &[
                        "worktree",
                        "add",
                        "-q",
                        "-b",
                        "other",
                        &wt.to_string_lossy(),
                        at,
                    ],
                );
                wt
            }
            fn assert_clean(&self) {
                let d = &self.paths.data;
                assert_eq!(
                    self.sh(d, &["status", "--porcelain", "--untracked-files=all"]),
                    ""
                );
                assert_eq!(self.sh(d, &["ls-files", "-u"]), "");
                let mh = self.sh(d, &["rev-parse", "--git-path", "MERGE_HEAD"]);
                assert!(!d.join(mh).exists());
                assert!(
                    !self
                        .paths
                        .common
                        .join("pernix")
                        .join("merge-intent")
                        .exists()
                );
                assert!(
                    !self
                        .paths
                        .common
                        .join("pernix")
                        .join("merge.index")
                        .exists()
                );
            }
        }

        #[test]
        fn two_branches_merge_without_conflict_state() {
            let f = fx();
            let d = f.paths.data.clone();
            let init = f.sh(&d, &["rev-parse", "HEAD"]);
            let h = format!("{D}/history.jsonl");
            let att = format!("{D}/attachments/at_0000000001.png");
            let base = f.commit(&d, &[(&h, "h0\n"), (&att, "img0")], true);
            let wt = f.other(&base);
            let theirs = f.commit(
                &wt,
                &[
                    (&h, "h0\nt1\n"),
                    (&att, "imgT"),
                    ("cd/items/it_0000000002/item.md", "n"),
                ],
                false,
            );
            let ours = f.commit(&d, &[(&h, "h0\no1\n"), (&att, "imgO")], true);
            let out =
                apply(&f.git, &f.paths, "ab", &ours, &theirs, Millis(0), None).expect("apply");
            f.assert_clean();
            assert_eq!(fs::read_to_string(d.join(&h)).unwrap(), "h0\no1\nt1\n");
            assert_eq!(fs::read_to_string(d.join(&att)).unwrap(), "imgO");
            assert_eq!(
                fs::read_to_string(d.join("cd/items/it_0000000002/item.md")).unwrap(),
                "n"
            );
            let head = f.sh(&d, &["rev-parse", "HEAD"]);
            assert_eq!(
                f.sh(&d, &["rev-parse", "HEAD^1", "HEAD^2"]),
                format!("{ours}\n{theirs}")
            );
            assert!(
                f.sh(&d, &["log", "-1", "--format=%B"])
                    .ends_with("Pernix-Store: 1")
            );
            // Quarantine blob and manifest are in the commit and the worktree.
            let hex = address(b"imgT");
            let qb = format!("ab/quarantine/{hex}.bin");
            let tree = f.sh(&d, &["ls-tree", "-r", "--name-only", &head]);
            assert!(
                tree.lines().any(|l| l == qb) && tree.lines().any(|l| l == "ab/quarantine.jsonl")
            );
            assert_eq!(fs::read(d.join(&qb)).unwrap(), b"imgT");
            let man = fs::read_to_string(d.join("ab/quarantine.jsonl")).unwrap();
            assert!(
                man.contains("\"why\":\"kept-both\"")
                    && man.contains(&theirs)
                    && man.contains(&hex)
            );
            assert!(
                out.reports
                    .iter()
                    .any(|r| matches!(r, StoreError::MergeKeptBoth { .. }))
            );
            assert!(out.reports.iter().any(|r| matches!(r, StoreError::ForeignCommit { sha, .. } if *sha == GitSha::parse(&theirs).unwrap())));
            let mut want = vec![id(), ItemId::parse("it_0000000002").unwrap()];
            want.sort();
            assert_eq!(out.changed, want);
            assert_ne!(init, head);
            // Merged again: theirs already contained, nothing happens.
            let again = apply(&f.git, &f.paths, "ab", &head, &theirs, Millis(1), None).unwrap();
            assert_eq!(again, Outcome::default());
        }

        #[test]
        fn foreign_tip_deletion_reports_its_commit_once() {
            let f = fx();
            let d = f.paths.data.clone();
            let gone = format!("{D}/attachments/at_0000000001.png");
            let base = f.commit(&d, &[(&gone, "img")], true);
            let wt = f.other(&base);
            f.sh(&wt, &["rm", "-q", &gone]);
            let theirs = f.commit(&wt, &[("cd/items/it_0000000002/item.md", "n")], false);
            let ours = f.commit(&d, &[(&format!("{D}/history.jsonl"), "o\n")], true);
            let out =
                apply(&f.git, &f.paths, "ab", &ours, &theirs, Millis(0), None).expect("apply");
            let sha = GitSha::parse(&theirs).unwrap();
            let hits: Vec<_> = out
                .reports
                .iter()
                .filter_map(|r| match r {
                    StoreError::ForeignCommit { sha: s, paths } if *s == sha => Some(paths),
                    _ => None,
                })
                .collect();
            assert_eq!(hits.len(), 1, "{:?}", out.reports);
            let mut want = vec![
                PathBuf::from(&gone),
                "cd/items/it_0000000002/item.md".into(),
            ];
            want.sort();
            assert_eq!(*hits[0], want.into_boxed_slice());
        }

        #[test]
        fn unrelated_histories_and_fast_forward() {
            let f = fx();
            let d = f.paths.data.clone();
            let ours = f.sh(&d, &["rev-parse", "HEAD"]);
            // Theirs descends from ours: fast-forward, no merge commit.
            let wt = f.other(&ours);
            let theirs = f.commit(&wt, &[(&format!("{D}/item.md"), "m")], true);
            let out = apply(&f.git, &f.paths, "ab", &ours, &theirs, Millis(0), None).unwrap();
            assert_eq!(f.sh(&d, &["rev-parse", "HEAD"]), theirs);
            assert_eq!(
                out,
                Outcome {
                    changed: vec![id()],
                    reports: vec![]
                }
            );
            f.assert_clean();
            assert_eq!(
                fs::read_to_string(d.join(format!("{D}/item.md"))).unwrap(),
                "m"
            );
            // An independent bootstrap: same root files, no common history (R10.8).
            let root = f.sh(&d, &["ls-tree", "HEAD", "pernix.toml", ".gitattributes"]);
            let mut mk = String::new();
            for l in root.lines() {
                mk.push_str(l);
                mk.push('\n');
            }
            let tree = text(
                &f.git
                    .run_input(GitOp::Merge, &d, &["mktree"], mk.as_bytes())
                    .unwrap(),
            );
            let lone = f.sh(
                &d,
                &["commit-tree", "-m", "x", "-m", "Pernix-Store: 1", &tree],
            );
            let out = apply(&f.git, &f.paths, "ab", &theirs, &lone, Millis(0), None).unwrap();
            assert_eq!(
                out,
                Outcome::default(),
                "identical root files do not conflict"
            );
            assert_eq!(f.sh(&d, &["rev-list", "--count", "HEAD"]), "4");
            f.assert_clean();
        }

        #[test]
        fn finish_intent_completes_a_killed_merge() {
            let f = fx();
            let d = f.paths.data.clone();
            let old = f.sh(&d, &["rev-parse", "HEAD"]);
            let wt = f.other(&old);
            let new = f.commit(&wt, &[("x", "1")], true);
            let intent = f.paths.common.join("pernix").join("merge-intent");
            fs::create_dir_all(intent.parent().unwrap()).unwrap();
            // Killed after update-ref: HEAD == new, worktree still old.
            fs::write(&intent, format!("{old} {new}\n")).unwrap();
            f.sh(&d, &["update-ref", BRANCH, &new, &old]);
            assert_eq!(finish_intent(&f.git, &f.paths).unwrap(), None);
            assert_eq!(fs::read_to_string(d.join("x")).unwrap(), "1");
            f.assert_clean();
            // Killed before update-ref: HEAD == old.
            let newer = f.commit(&wt, &[("x", "2")], true);
            fs::write(&intent, format!("{new} {newer}\n")).unwrap();
            assert_eq!(finish_intent(&f.git, &f.paths).unwrap(), None);
            assert_eq!(f.sh(&d, &["rev-parse", "HEAD"]), newer);
            assert_eq!(fs::read_to_string(d.join("x")).unwrap(), "2");
            f.assert_clean();
            assert_eq!(finish_intent(&f.git, &f.paths).unwrap(), None);
        }

        /// F1: saves staged after the ref moved survive finishing the intent.
        #[test]
        fn finish_intent_keeps_saves_staged_after_the_ref_moved() {
            let f = fx();
            let d = f.paths.data.clone();
            let old = f.sh(&d, &["rev-parse", "HEAD"]);
            let wt = f.other(&old);
            let new = f.commit(&wt, &[("x", "1")], true);
            let intent = f.paths.common.join("pernix").join("merge-intent");
            fs::create_dir_all(intent.parent().unwrap()).unwrap();
            fs::write(&intent, format!("{old} {new}\n")).unwrap();
            f.sh(&d, &["update-ref", BRANCH, &new, &old]);
            Fx::write(&d, &[("y", "saved")]);
            f.sh(&d, &["add", "y"]);
            assert_eq!(finish_intent(&f.git, &f.paths).unwrap(), None);
            assert_eq!(fs::read_to_string(d.join("x")).unwrap(), "1");
            assert_eq!(fs::read_to_string(d.join("y")).unwrap(), "saved");
            assert_eq!(f.sh(&d, &["ls-files", "y"]), "y");
        }

        /// F4: a symlink in theirs never lands in the data worktree, even on fast-forward.
        #[cfg(unix)]
        #[test]
        fn symlink_from_theirs_is_quarantined() {
            let f = fx();
            let d = f.paths.data.clone();
            let ours = f.sh(&d, &["rev-parse", "HEAD"]);
            let wt = f.other(&ours);
            let link = "cd/items/it_0000000002";
            fs::create_dir_all(wt.join("cd/items")).unwrap();
            std::os::unix::fs::symlink(&f.s.root, wt.join(link)).unwrap();
            let theirs = f.commit(&wt, &[], true);
            let out = apply(&f.git, &f.paths, "ab", &ours, &theirs, Millis(0), None).unwrap();
            assert!(fs::symlink_metadata(d.join(link)).is_err());
            let man = fs::read_to_string(d.join("ab/quarantine.jsonl")).unwrap();
            assert!(man.contains(link), "{man}");
            assert!(!out.reports.is_empty());
            f.assert_clean();
        }
    }

    /// F4: theirs entries that are not regular files are quarantined, never merged.
    #[test]
    fn foreign_modes_from_theirs_are_quarantined() {
        let (m, x) = (p("item.md"), "ab/run.sh".to_owned());
        let b = tree(&[(&m, "m0")]);
        let o = b.clone();
        let mut t = b.clone();
        let ent = |mode: &str, oid: &str| Ent {
            mode: mode.into(),
            oid: oid.into(),
        };
        t.insert(m.clone().into_bytes(), ent("120000", "/etc"));
        t.insert(x.clone().into_bytes(), ent("100755", "sh"));
        let pl = run(&b, &o, &t);
        assert!(pl.changes.is_empty(), "{:?}", pl.changes);
        let q: Vec<_> = pl
            .quarantine
            .iter()
            .map(|q| (String::from_utf8_lossy(&q.path).into_owned(), q.side))
            .collect();
        assert_eq!(q, [(m, Side::Theirs), (x, Side::Theirs)]);
    }
}
