//! In-memory index from a cold scan of every `item.md` frontmatter (R14).

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use pernix_model::text::{parse_agent_name, parse_model_name, parse_project_key, parse_repo_key};
use pernix_model::{
    Actor, Assignee, Category, Dependency, Id, Item, ItemId, ItemType, Millis, Priority,
    ProjectKey, RepoKey, SealCheck, Size, Skips, Status,
};

use crate::attach::io_err;
use crate::error::{Corruption, StoreError};
use crate::frontmatter::{self, FmError, Reader, Value};
use crate::layout::{HISTORY, ITEM_MD, ITEMS_DIR, validate_login};
use crate::repo::Repo;
use crate::seal;
use crate::text::{
    LEGACY_ONE_OFF, legacy_one_off, parse_actor, parse_category, parse_item_type, parse_priority,
    parse_size, parse_stage, parse_status, parse_time, parse_until,
};

/// Board summary of every item of every opened repo.
#[derive(Debug)]
pub struct Index {
    entries: Vec<Entry>,
    by_id: HashMap<ItemId, u32>,
    /// Data dir of each scanned repo, by position in the `scan` slice.
    dirs: Vec<PathBuf>,
    /// Scan position of the repo holding each entry, parallel to `entries`.
    src: Vec<u16>,
    repos: Vec<RepoKey>,
    projects: Vec<ProjectKey>,
    /// Logins, agent handles, agent names, model names.
    names: Vec<Box<str>>,
    /// Empty key (never valid) for unreadable entries.
    unknown: RepoKey,
    /// (target, source) of every `relatesTo` link, sorted; outside `Entry` to keep it at 112 B.
    related: Vec<(ItemId, ItemId)>,
}

/// One indexed item. `repo`, `project`, `login`, `agent`, `model` and agent handles are interned.
/// Unreadable items carry `error`, `Task`, `Draft`, `Open` and `u16::MAX` repo and project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: ItemId,
    /// `Index::repo_key`.
    pub repo: u16,
    /// `Index::project`.
    pub project: u16,
    /// `Index::name`.
    pub login: u16,
    pub ty: ItemType,
    pub status: Status,
    pub skips: Skips,
    pub seal: SealState,
    pub assignee: Who,
    /// `Index::name`; `u16` (a handful of agents and models) keeps the entry at 112 B.
    pub agent: Option<u16>,
    pub model: Option<u16>,
    pub priority: Option<Priority>,
    /// Resolved size (`Item::size_resolved`): a Task without a stored size reads as Tiny.
    pub size: Option<Size>,
    pub category: Option<Category>,
    pub status_since: Millis,
    pub wrote: Millis,
    pub rev: u32,
    pub title: Box<str>,
    pub deps: Box<[Dependency]>,
    /// Unreadable item (R13.4).
    pub error: Option<Box<StoreError>>,
}

/// Seal state of an indexed item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SealState {
    /// Non-terminal, no `seal` file.
    Open,
    /// Sealed, not yet verified.
    Unchecked,
    Checked(SealCheck, Millis),
}

/// `Assignee` with an interned agent handle (`Index::name`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    None,
    Human,
    Agent(u32),
}

/// An entry and its `relatesTo` targets.
type Parsed = (Entry, Box<[ItemId]>);

/// Reused scan state: one path, one 8 KiB head buffer (K18).
struct Scan {
    path: PathBuf,
    buf: Vec<u8>,
    /// `frontmatter::Reader` canonical-check buffer.
    scratch: Vec<u8>,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            by_id: HashMap::new(),
            dirs: Vec::new(),
            src: Vec::new(),
            repos: Vec::new(),
            projects: Vec::new(),
            names: Vec::new(),
            unknown: RepoKey::new("").unwrap_or_else(|| unreachable!()),
            related: Vec::new(),
        }
    }
}

impl Index {
    /// R14.1, R14.5: frontmatter of every item of every login dir; the first repo wins a
    /// duplicate id.
    pub fn scan(repos: &[&Repo]) -> (Self, Vec<StoreError>) {
        let mut ix = Self::default();
        let mut errs = Vec::new();
        let mut s = Scan {
            path: PathBuf::with_capacity(256),
            buf: Vec::with_capacity(8 * 1024),
            scratch: Vec::with_capacity(512),
        };
        for repo in repos {
            let src = ix.slot(repo);
            s.path.clear();
            s.path.push(repo.data_dir());
            let logins = match fs::read_dir(&s.path) {
                Ok(r) => r,
                Err(e) => {
                    errs.push(io_err(&s.path)(e));
                    continue;
                }
            };
            for login in logins.filter_map(Result::ok) {
                let name = login.file_name();
                let Some(name) = name.to_str() else { continue };
                if validate_login(name).as_deref() != Ok(name) {
                    continue;
                }
                let login = short(intern(&mut ix.names, name));
                s.path.push(name);
                s.path.push(ITEMS_DIR);
                ix.scan_login(src, login, &mut s, &mut errs);
                s.path.pop();
                s.path.pop();
            }
        }
        ix.related.sort_unstable();
        ix.related.dedup();
        (ix, errs)
    }

    /// Every item dir under `s.path` (`<data>/<login>/items`).
    fn scan_login(&mut self, src: u16, login: u16, s: &mut Scan, errs: &mut Vec<StoreError>) {
        let dirs = match fs::read_dir(&s.path) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => return errs.push(io_err(&s.path)(e)),
        };
        for d in dirs {
            let d = match d {
                Ok(d) => d,
                Err(e) => {
                    errs.push(io_err(&s.path)(e));
                    continue;
                }
            };
            let name = d.file_name();
            let Some(id) = name.to_str().and_then(|n| Id::parse(n).ok()) else {
                continue; // temp or stray entry: the repo's foreign scan reports it
            };
            s.path.push(&name);
            let (e, rel) = self.read(login, id, s);
            s.path.pop();
            if self.insert(src, e, errs) {
                self.related.extend(rel.iter().map(|&t| (t, id))); // sorted once by `scan`
            }
        }
    }

    /// Entry and `relatesTo` of the item dir at `s.path`; parse failures become an unreadable entry.
    fn read(&mut self, login: u16, id: ItemId, s: &mut Scan) -> (Entry, Box<[ItemId]>) {
        s.path.push(ITEM_MD);
        let r = File::open(&s.path)
            .and_then(|mut f| frontmatter::scan_head(&mut f, &mut s.buf))
            .map_err(io_err(&s.path))
            .and_then(|()| {
                self.parse(&s.buf, &mut s.scratch)
                    .map_err(|(line, reason)| StoreError::Corrupt {
                        path: s.path.clone(),
                        line,
                        reason,
                    })
            });
        s.path.pop();
        let (mut e, rel) = r.unwrap_or_else(|err| {
            let e = Entry {
                id,
                repo: u16::MAX,
                project: u16::MAX,
                login,
                ty: ItemType::Task,
                status: Status::Draft,
                skips: Skips::NONE,
                seal: SealState::Open,
                assignee: Who::None,
                agent: None,
                model: None,
                priority: None,
                size: None,
                category: None,
                status_since: Millis(0),
                wrote: Millis(0),
                rev: 0,
                title: Box::default(),
                deps: Box::default(),
                error: Some(Box::new(err)),
            };
            (e, Box::default())
        });
        (e.id, e.login) = (id, login);
        if e.priority == Some(Priority::Medium) && !medium_line(&s.path.join(HISTORY)) {
            e.priority = None; // `legacy_priority` in item_io, from the history file
        }
        (e, rel)
    }

    /// Parses the head block; borrows from `buf`, copies out only title and deps.
    /// `scratch` is the reader's canonical-check buffer, reused across items (K18).
    fn parse(&mut self, buf: &[u8], scratch: &mut Vec<u8>) -> Result<Parsed, (u32, Corruption)> {
        let (head, _) =
            frontmatter::split(buf).map_err(|(l, e)| (l, Corruption::Frontmatter(e)))?;
        let close =
            u32::try_from(head.iter().filter(|&&b| b == b'\n').count()).unwrap_or(u32::MAX) + 2;
        let mut r = Reader::with_scratch(head, std::mem::take(scratch));
        let out = self.fields(&mut r, close);
        *scratch = r.into_scratch();
        out
    }

    #[allow(clippy::too_many_lines)] // one arm per key, as `item_io::read_md`
    fn fields(&mut self, r: &mut Reader<'_>, close: u32) -> Result<Parsed, (u32, Corruption)> {
        let fm = |e| Corruption::Frontmatter(e);
        let (mut ty, mut status, mut since, mut title) = (None, None, None, None);
        let (mut legacy, mut related) = (false, Box::default());
        let (mut project, mut repo, mut deps, mut skips) = (None, None, None, None);
        let (mut agent, mut model, mut assignee) = (None, None, Who::None);
        let (mut priority, mut size, mut category) = (None, None, None);
        let (mut rev, mut wrote) = (None, None);
        for f in r.by_ref() {
            let f = f.map_err(|(l, e)| (l, fm(e)))?;
            let line = f.line;
            let at = |r: Corruption| (line, r);
            let s = f.value.as_str().unwrap_or_default();
            let time = |s: &str| parse_time(s).ok_or((line, Corruption::Time));
            let list = || match &f.value {
                Value::List(l) => Ok(*l),
                _ => Err(at(fm(FmError::BadScalar))),
            };
            match f.key {
                "type" => {
                    legacy = s == LEGACY_ONE_OFF;
                    ty = Some(named(line, parse_item_type(s))?);
                }
                "status" => status = Some(named(line, parse_status(s))?),
                "statusSince" => since = Some(time(s)?),
                "title" => {
                    pernix_model::text::check_title(s).map_err(|e| at(Corruption::Value(e)))?;
                    title = Some(Box::<str>::from(s));
                }
                "project" => {
                    let k = parse_project_key(s).map_err(|e| at(Corruption::Value(e)))?;
                    project = Some(intern_key(&mut self.projects, k));
                }
                "repo" => {
                    let k = parse_repo_key(s).map_err(|e| at(Corruption::Value(e)))?;
                    repo = Some(intern_key(&mut self.repos, k));
                }
                "agent" => {
                    let a = parse_agent_name(s).map_err(|e| at(Corruption::Value(e)))?;
                    agent = Some(short(intern(&mut self.names, a.as_str())));
                }
                "model" => {
                    let m = parse_model_name(s).map_err(|e| at(Corruption::Value(e)))?;
                    model = Some(short(intern(&mut self.names, m.as_str())));
                }
                "priority" => priority = Some(named(line, parse_priority(s))?),
                "size" => size = Some(named(line, parse_size(s))?),
                "category" => category = Some(named(line, parse_category(s))?),
                "assignee" => {
                    assignee = match parse_actor(s).map_err(|e| at(Corruption::Value(e)))? {
                        Actor::Human => Who::Human,
                        Actor::Agent(a) => Who::Agent(intern(&mut self.names, a.handle.as_str())),
                        Actor::System => return Err(at(Corruption::Name)),
                    };
                }
                "blockedBy" => {
                    let l = list()?;
                    let mut v = Vec::with_capacity(l.len()); // exact: one allocation, none when empty
                    for e in l.iter() {
                        let mut p = e.as_str().unwrap_or_default().split(' ');
                        let (Some(t), Some(u), Some(a), None) =
                            (p.next(), p.next(), p.next(), p.next())
                        else {
                            return Err(at(Corruption::Name));
                        };
                        v.push(Dependency {
                            target: Id::parse(t).map_err(|e| at(Corruption::Id(e)))?,
                            until: named(line, parse_until(u))?,
                            added_at: time(a)?,
                        });
                    }
                    deps = Some(v.into_boxed_slice());
                }
                "skips" => {
                    let mut v = Skips::NONE;
                    for e in list()?.iter() {
                        v = v.with(named(line, parse_stage(e.as_str().unwrap_or_default()))?);
                    }
                    skips = Some(v);
                }
                "relatesTo" => {
                    let ids = list()?
                        .iter()
                        .map(|e| Id::parse(e.as_str().unwrap_or_default()));
                    related = ids
                        .collect::<Result<_, _>>()
                        .map_err(|e| at(Corruption::Id(e)))?;
                }
                "rev" => rev = Some(s.parse::<u32>().map_err(|_| at(fm(FmError::BadScalar)))?),
                "wrote" => wrote = Some(time(s)?),
                _ => {}
            }
        }
        let missing = (close, fm(FmError::MissingKey));
        let status: Status = status.ok_or(missing)?;
        let skips = skips.ok_or(missing)?;
        let mut ty = ty.ok_or(missing)?;
        if legacy {
            ty = legacy_one_off(skips, status).0;
        }
        let e = Entry {
            id: ItemId::from_raw([0; 5]), // set by the caller from the dir name
            repo: repo.ok_or(missing)?,
            project: project.ok_or(missing)?,
            login: 0,
            ty,
            status,
            skips,
            seal: if status.is_terminal() {
                SealState::Unchecked
            } else {
                SealState::Open
            },
            assignee,
            agent,
            model,
            priority,
            size: size.or_else(|| (ty == ItemType::Task).then_some(Size::Tiny)),
            category,
            status_since: since.ok_or(missing)?,
            wrote: wrote.ok_or(missing)?,
            rev: rev.ok_or(missing)?,
            title: title.ok_or(missing)?,
            deps: deps.ok_or(missing)?,
            error: None,
        };
        Ok((e, related))
    }

    /// Scan position of `repo`, added when new.
    fn slot(&mut self, repo: &Repo) -> u16 {
        let d = repo.data_dir();
        let i = self.dirs.iter().position(|x| x == d).unwrap_or_else(|| {
            self.dirs.push(d.to_path_buf());
            self.dirs.len() - 1
        });
        short(u32::try_from(i).unwrap_or(u32::MAX))
    }

    /// Appends `e`, or reports `DuplicateItem` (`false`) when another repo already holds its id.
    fn insert(&mut self, src: u16, e: Entry, errs: &mut Vec<StoreError>) -> bool {
        if let Some(&ix) = self.by_id.get(&e.id) {
            errs.push(StoreError::DuplicateItem {
                id: e.id,
                repos: Box::new([self.src[ix as usize], src]),
            });
            return false;
        }
        let ix = u32::try_from(self.entries.len()).unwrap_or(u32::MAX);
        self.by_id.insert(e.id, ix);
        self.entries.push(e);
        self.src.push(src);
        true
    }

    /// Replaces the links of `source` with `targets`, keeping `related` sorted.
    fn relink(&mut self, source: ItemId, targets: &[ItemId]) {
        self.related.retain(|&(_, s)| s != source);
        for &t in targets {
            if let Err(i) = self.related.binary_search(&(t, source)) {
                self.related.insert(i, (t, source));
            }
        }
    }

    /// Some item's `relatesTo` names `target` (a Spike follow-up, R2.4).
    pub fn related_to(&self, target: ItemId) -> bool {
        let i = self.related.partition_point(|&(t, _)| t < target);
        self.related.get(i).is_some_and(|&(t, _)| t == target)
    }

    /// Seal checks after readiness (NFR): every sealed readable entry gets `Checked`.
    /// An I/O failure leaves the entry `Unchecked` for the next call.
    pub fn verify_seals(&mut self, repos: &[&Repo], now: Millis) {
        let mut buf = Vec::new();
        let mut path = PathBuf::new();
        for (e, &src) in self.entries.iter_mut().zip(&self.src) {
            if e.seal == SealState::Open || e.error.is_some() {
                continue;
            }
            let Some(repo) = repos
                .iter()
                .find(|r| r.data_dir() == self.dirs[usize::from(src)])
            else {
                continue;
            };
            path.clear();
            path.push(repo.data_dir());
            path.push(&*self.names[usize::from(e.login)]);
            path.push(ITEMS_DIR);
            path.push(e.id.to_string());
            if let Ok(c) = seal::check(&path, true, &mut buf) {
                e.seal = SealState::Checked(c, now);
            }
        }
    }

    /// R14.6: re-reads `ids` of `repo` from disk; a deleted item leaves the index.
    /// Ids another repo holds (duplicates) are skipped.
    pub fn refresh(&mut self, repo: &Repo, ids: &[ItemId]) {
        let src = self.slot(repo);
        let mut s = Scan {
            path: PathBuf::new(),
            buf: Vec::new(),
            scratch: Vec::new(),
        };
        for &id in ids {
            let held = self.by_id.get(&id).copied();
            if held.is_some_and(|ix| self.src[ix as usize] != src) {
                continue;
            }
            let Some(dir) = repo.item_dir(id) else {
                if let Some(ix) = held {
                    self.remove(ix);
                    self.relink(id, &[]);
                }
                continue;
            };
            let login = dir
                .parent()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .map_or(0, |n| short(intern(&mut self.names, n)));
            s.path = dir;
            let (e, rel) = self.read(login, id, &mut s);
            self.set(src, held, e);
            self.relink(id, &rel);
        }
    }

    /// After a save, from the saved item; no disk read. `rev` and `wrote` are not on the
    /// `Item`: they stay at the previous entry's values (0 for a new one) until `refresh`.
    /// An id another repo holds (duplicate) is skipped.
    pub fn put(&mut self, repo: &Repo, item: &Item) {
        let src = self.slot(repo);
        let held = self.by_id.get(&item.id).copied();
        if held.is_some_and(|ix| self.src[ix as usize] != src) {
            return;
        }
        let prev = held.map(|ix| &self.entries[ix as usize]);
        let (login, rev, wrote) =
            prev.map_or((None, 0, Millis(0)), |p| (Some(p.login), p.rev, p.wrote));
        let login = login.unwrap_or_else(|| short(intern(&mut self.names, repo.login())));
        let names = &mut self.names;
        let e = Entry {
            id: item.id,
            repo: intern_key(&mut self.repos, item.repo),
            project: intern_key(&mut self.projects, item.project),
            login,
            ty: item.ty,
            status: item.status,
            skips: item.skips,
            seal: if item.status.is_terminal() {
                SealState::Unchecked
            } else {
                SealState::Open
            },
            assignee: match item.assignee {
                Assignee::None => Who::None,
                Assignee::Human => Who::Human,
                Assignee::Agent(i) => item
                    .actors
                    .get(usize::from(i))
                    .map_or(Who::None, |a| Who::Agent(intern(names, a.handle.as_str()))),
            },
            agent: item.agent.map(|a| short(intern(names, a.as_str()))),
            model: item.model.map(|m| short(intern(names, m.as_str()))),
            priority: item.priority,
            size: item.size_resolved(),
            category: item.category,
            status_since: item.status_since,
            wrote,
            rev,
            title: item.title.clone(),
            deps: item.deps.as_slice().into(),
            error: None,
        };
        self.set(src, held, e);
        self.relink(item.id, &item.relates_to);
    }

    /// Replaces entry `held` or appends `e`.
    fn set(&mut self, src: u16, held: Option<u32>, e: Entry) {
        match held {
            Some(ix) => self.entries[ix as usize] = e,
            None => {
                self.insert(src, e, &mut Vec::new());
            }
        }
    }

    /// Drops entry `ix`; the last entry takes its index.
    fn remove(&mut self, ix: u32) {
        let e = self.entries.swap_remove(ix as usize);
        self.src.swap_remove(ix as usize);
        self.by_id.remove(&e.id);
        if let Some(moved) = self.entries.get(ix as usize) {
            self.by_id.insert(moved.id, ix);
        }
    }

    pub fn len(&self) -> u32 {
        u32::try_from(self.entries.len()).unwrap_or(u32::MAX)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Scan position of the repo holding entry `ix` (the engine's `Repo` slot); `ix` in `0..len`.
    pub fn source(&self, ix: u32) -> u16 {
        self.src[ix as usize]
    }

    /// `ix` in `0..len`.
    pub fn get(&self, ix: u32) -> &Entry {
        &self.entries[ix as usize]
    }

    pub fn index(&self, id: ItemId) -> Option<u32> {
        self.by_id.get(&id).copied()
    }

    /// Empty key for an unreadable entry.
    pub fn repo_key(&self, e: &Entry) -> &RepoKey {
        self.repos.get(usize::from(e.repo)).unwrap_or(&self.unknown)
    }

    /// Empty key for an unreadable entry.
    pub fn project(&self, e: &Entry) -> &ProjectKey {
        self.projects
            .get(usize::from(e.project))
            .unwrap_or(&self.unknown)
    }

    /// Interned login, handle, agent or model name.
    pub fn name(&self, ix: u32) -> &str {
        self.names.get(ix as usize).map_or("", |s| s)
    }
}

/// Whether the history at `path` has an `op: priority` line to `medium` (see `legacy_priority`).
fn medium_line(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|t| {
        // The writer is compact serde_json with the tag `op`: a priority line holds this text.
        t.lines().any(|l| {
            l.contains(r#""op":"priority""#)
                && serde_json::from_str::<serde_json::Value>(l)
                    .is_ok_and(|v| v["op"] == "priority" && v["to"] == "medium")
        })
    })
}

fn named<T>(line: u32, v: Option<T>) -> Result<T, (u32, Corruption)> {
    v.ok_or((line, Corruption::Name))
}

/// Linear lookup; first sight copies `s` once.
fn intern(v: &mut Vec<Box<str>>, s: &str) -> u32 {
    let i = v.iter().position(|x| **x == *s).unwrap_or_else(|| {
        v.push(s.into());
        v.len() - 1
    });
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn intern_key(v: &mut Vec<RepoKey>, k: RepoKey) -> u16 {
    let i = v.iter().position(|x| *x == k).unwrap_or_else(|| {
        v.push(k);
        v.len() - 1
    });
    short(u32::try_from(i).unwrap_or(u32::MAX))
}

/// shortcut: more than 65 535 distinct names saturate to one slot; never near that.
fn short(i: u32) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_is_at_most_112_bytes() {
        assert!(size_of::<Entry>() <= 112, "{}", size_of::<Entry>());
    }

    #[test]
    fn scan_reads_a_task_without_size_as_tiny() {
        let head = |ty: &str| {
            format!(
                "---\ntype: {ty}\nstatus: draft\nstatusSince: 1970-01-01T00:00:00.020Z\n\
                 title: Fixture\nproject: pernix\nrepo: pernix\nblockedBy: []\n\
                 skips: []\nrev: 1\nwrote: 1970-01-01T00:00:00.020Z\n---\n"
            )
        };
        let mut ix = Index::default();
        let mut scratch = Vec::new();
        let (task, _) = ix
            .parse(head("task").as_bytes(), &mut scratch)
            .unwrap_or_else(|e| panic!("{e:?}"));
        let (spec, _) = ix
            .parse(head("spec").as_bytes(), &mut scratch)
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(task.size, Some(Size::Tiny));
        assert_eq!(spec.size, None);
    }
}
