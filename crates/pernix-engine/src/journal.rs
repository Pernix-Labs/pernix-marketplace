//! Watch journal `<data>/watch.jsonl` (design DW5, "Journal lines", gate C3): append-only JSONL
//! of watch state ops, folded in order at load, compacted by temp file + fsync + rename.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use pernix_model::wire::{BoardQuery, MailView};
use pernix_model::{Handle, IdemKey, ItemId, Millis, ProjectKey, RepoKey, ThreadId};
use serde_json::Value;

const DAY: i64 = 24 * 60 * 60 * 1000;
/// Keys unused this long are dropped at compaction.
pub const KEY_TTL: Millis = Millis(30 * DAY);
/// Delivered mail ids are kept this long after their `mack`.
pub const MAIL_TTL: Millis = Millis(7 * DAY);

/// `true` when load found a corrupt journal and started empty (R5.9).
pub type Reset = bool;

/// Mail type filter of a key: `Default` = every type except `heartbeat`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailFilter {
    Default,
    Types(Vec<Box<str>>),
}

/// Owned inbox row not yet delivered (`MailView` fields).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mail {
    pub id: Box<str>,
    pub kind: Box<str>,
    pub from: Option<Box<str>>,
    pub to: Box<str>,
    pub subject: Box<str>,
    pub sequence: i64,
}

impl Mail {
    pub fn view(&self) -> MailView<'_> {
        MailView {
            id: (&*self.id).into(),
            kind: (&*self.kind).into(),
            from: self.from.as_deref().map(Into::into),
            to: (&*self.to).into(),
            subject: (&*self.subject).into(),
            sequence: self.sequence,
        }
    }

    pub fn of(m: &MailView<'_>) -> Self {
        Self {
            id: (&*m.id).into(),
            kind: (&*m.kind).into(),
            from: m.from.as_deref().map(Into::into),
            to: (&*m.to).into(),
            subject: (&*m.subject).into(),
            sequence: m.sequence,
        }
    }
}

/// Delivered identities of one item for one key: sorted by key text then group, no duplicates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivered {
    Ids(Vec<(IdemKey, u16)>),
    Complete,
}

/// One watcher key (design "Engine state"; live streams stay in `watch`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub pane: Option<Box<str>>,
    pub pty: Option<Box<str>>,
    pub handles: Vec<Handle>,
    pub human: bool,
    pub wt: Option<Box<str>>,
    /// Predecessor this key resumed after (gate C6).
    pub orphan_of: Option<u32>,
    /// Some successor already resumed after this key.
    pub orphaned: bool,
    pub items: HashMap<ItemId, Millis>,
    pub threads: Vec<(ItemId, ThreadId, Millis)>,
    pub board: Option<(BoardQuery, Millis)>,
    pub delivered: HashMap<ItemId, Delivered>,
    pub mail: Option<MailFilter>,
    /// Delivered message id -> `mack` time.
    pub mail_done: HashMap<Box<str>, Millis>,
    pub pending: Vec<Mail>,
    /// In memory only: set by the mail reader, cleared once reported.
    pub gap: bool,
    /// In memory only: key created after a reset, `StateReset` not yet sent.
    pub reset: bool,
    /// `key` op time.
    pub created: Millis,
    /// Last `used` op time (last arm).
    pub used: Option<Millis>,
}

impl Key {
    fn new(at: Millis, reset: bool) -> Self {
        Self {
            pane: None,
            pty: None,
            handles: Vec::new(),
            human: false,
            wt: None,
            orphan_of: None,
            orphaned: false,
            items: HashMap::new(),
            threads: Vec::new(),
            board: None,
            delivered: HashMap::new(),
            mail: None,
            mail_done: HashMap::new(),
            pending: Vec::new(),
            gap: false,
            reset,
            created: at,
            used: None,
        }
    }

    /// Whether `(k, g)` of `item` was acked or the item is `Complete`.
    pub fn is_delivered(&self, item: ItemId, k: &IdemKey, g: u16) -> bool {
        match self.delivered.get(&item) {
            Some(Delivered::Complete) => true,
            Some(Delivered::Ids(ids)) => ids.binary_search_by(|e| cmp_id(e, k, g)).is_ok(),
            None => false,
        }
    }
}

fn cmp_id(e: &(IdemKey, u16), k: &IdemKey, g: u16) -> std::cmp::Ordering {
    (e.0.as_str(), e.1).cmp(&(k.as_str(), g))
}

/// The fold of a journal: every key by its number in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub keys: BTreeMap<u32, Key>,
    /// The journal was corrupt at load; every key created afterwards carries `reset`.
    pub reset: bool,
}

/// One journal line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op<'a> {
    /// New key, or pane/pty/worktree update of an existing one (handle added).
    Key {
        w: u32,
        pane: Option<&'a str>,
        pty: Option<&'a str>,
        h: Option<Handle>,
        wt: Option<&'a str>,
        human: bool,
        at: Millis,
    },
    Succ {
        w: u32,
        prev: u32,
    },
    Handle {
        w: u32,
        h: Handle,
    },
    Item {
        w: u32,
        item: ItemId,
        at: Millis,
    },
    Thread {
        w: u32,
        item: ItemId,
        th: ThreadId,
        at: Millis,
    },
    /// `q: None` = clear.
    Board {
        w: u32,
        q: Option<&'a BoardQuery>,
        at: Millis,
    },
    /// `types: None` = default filter.
    Mail {
        w: u32,
        types: Option<&'a [&'a str]>,
    },
    Pend {
        w: u32,
        m: MailView<'a>,
    },
    Ack {
        w: u32,
        item: ItemId,
        k: IdemKey,
        g: u16,
    },
    Mack {
        w: u32,
        id: &'a str,
        at: Millis,
    },
    Done {
        w: u32,
        item: ItemId,
    },
    Used {
        w: u32,
        at: Millis,
    },
}

impl State {
    /// Number for the next new key.
    pub fn next_key(&self) -> u32 {
        self.keys.last_key_value().map_or(0, |(w, _)| w + 1)
    }

    /// Folds one op; ops on unknown keys are ignored.
    pub fn apply(&mut self, op: &Op<'_>) {
        if let Op::Key {
            w,
            pane,
            pty,
            h,
            wt,
            human,
            at,
        } = op
        {
            let reset = self.reset;
            let key = self.keys.entry(*w).or_insert_with(|| Key::new(*at, reset));
            key.pane = pane.map(Into::into);
            key.pty = pty.map(Into::into);
            key.wt = wt.map(Into::into);
            key.human = *human;
            if let Some(h) = h {
                add_handle(key, *h);
            }
            return;
        }
        if let Op::Succ { w, prev } = op {
            if !self.keys.contains_key(w) {
                return;
            }
            if let Some(p) = self.keys.get_mut(prev) {
                p.orphaned = true;
            }
            // `w == prev`: compaction form of an orphaned key whose successor was dropped.
            if w == prev {
                return;
            }
            if let Some(k) = self.keys.get_mut(w) {
                k.orphan_of = Some(*prev);
            }
            return;
        }
        let Some(key) = self.keys.get_mut(&op.w()) else {
            return;
        };
        match op {
            Op::Key { .. } | Op::Succ { .. } => {}
            Op::Handle { h, .. } => add_handle(key, *h),
            Op::Item { item, at, .. } => {
                key.items.entry(*item).or_insert(*at);
            }
            Op::Thread { item, th, at, .. } => {
                if !key.threads.iter().any(|t| t.0 == *item && t.1 == *th) {
                    key.threads.push((*item, *th, *at));
                }
            }
            Op::Board { q, at, .. } => key.board = q.map(|q| (q.clone(), *at)),
            Op::Mail { types, .. } => {
                key.mail = Some(match types {
                    None => MailFilter::Default,
                    Some(t) => MailFilter::Types(t.iter().map(|s| (*s).into()).collect()),
                });
            }
            Op::Pend { m, .. } => {
                if !key.mail_done.contains_key(&*m.id)
                    && !key.pending.iter().any(|p| *p.id == *m.id)
                {
                    key.pending.push(Mail::of(m));
                }
            }
            Op::Ack { item, k, g, .. } => {
                let d = key
                    .delivered
                    .entry(*item)
                    .or_insert_with(|| Delivered::Ids(Vec::new()));
                if let Delivered::Ids(ids) = d
                    && let Err(at) = ids.binary_search_by(|e| cmp_id(e, k, *g))
                {
                    ids.insert(at, (*k, *g));
                }
            }
            Op::Mack { id, at, .. } => {
                key.pending.retain(|p| *p.id != **id);
                key.mail_done.entry((*id).into()).or_insert(*at);
            }
            Op::Done { item, .. } => {
                key.delivered.insert(*item, Delivered::Complete);
            }
            Op::Used { at, .. } => key.used = Some(*at),
        }
    }

    /// Retention (design "Journal lines"): keys unused for `KEY_TTL` (never-armed from `created`,
    /// orphaned ones alike), delivered records of items `keep` rejects, mail ids past `MAIL_TTL`.
    pub fn compact(&mut self, now: Millis, keep: impl Fn(ItemId) -> bool) {
        let key_cut = now.saturating_sub(KEY_TTL);
        let mail_cut = now.saturating_sub(MAIL_TTL);
        self.keys
            .retain(|_, k| k.used.unwrap_or(k.created) >= key_cut);
        let live: Vec<u32> = self.keys.keys().copied().collect();
        for k in self.keys.values_mut() {
            if k.orphan_of.is_some_and(|p| live.binary_search(&p).is_err()) {
                k.orphan_of = None;
            }
            k.delivered.retain(|item, _| keep(*item));
            k.mail_done.retain(|_, at| *at >= mail_cut);
        }
    }

    /// The fold as minimal ops, in an order that folds back to `self` (in-memory flags aside).
    fn encode(&self, buf: &mut Vec<u8>) {
        for (&w, k) in &self.keys {
            encode(
                buf,
                &Op::Key {
                    w,
                    pane: k.pane.as_deref(),
                    pty: k.pty.as_deref(),
                    h: k.handles.first().copied(),
                    wt: k.wt.as_deref(),
                    human: k.human,
                    at: k.created,
                },
            );
            for &h in k.handles.iter().skip(1) {
                encode(buf, &Op::Handle { w, h });
            }
        }
        for (&w, k) in &self.keys {
            if let Some(prev) = k.orphan_of {
                encode(buf, &Op::Succ { w, prev });
            }
            if k.orphaned && !self.keys.values().any(|s| s.orphan_of == Some(w)) {
                encode(buf, &Op::Succ { w, prev: w });
            }
            if let Some(at) = k.used {
                encode(buf, &Op::Used { w, at });
            }
            for (&item, &at) in &k.items {
                encode(buf, &Op::Item { w, item, at });
            }
            for &(item, th, at) in &k.threads {
                encode(buf, &Op::Thread { w, item, th, at });
            }
            if let Some((q, at)) = &k.board {
                encode(
                    buf,
                    &Op::Board {
                        w,
                        q: Some(q),
                        at: *at,
                    },
                );
            }
            match &k.mail {
                None => {}
                Some(MailFilter::Default) => encode(buf, &Op::Mail { w, types: None }),
                Some(MailFilter::Types(t)) => {
                    let t: Vec<&str> = t.iter().map(|s| &**s).collect();
                    encode(buf, &Op::Mail { w, types: Some(&t) });
                }
            }
            for m in &k.pending {
                encode(buf, &Op::Pend { w, m: m.view() });
            }
            for (&item, d) in &k.delivered {
                match d {
                    Delivered::Complete => encode(buf, &Op::Done { w, item }),
                    Delivered::Ids(ids) => {
                        for &(ik, g) in ids {
                            encode(buf, &Op::Ack { w, item, k: ik, g });
                        }
                    }
                }
            }
            for (id, &at) in &k.mail_done {
                encode(buf, &Op::Mack { w, id, at });
            }
        }
    }

    /// Folds one line; `None` = unparseable.
    fn fold_line(&mut self, line: &[u8]) -> Option<()> {
        let v: Value = serde_json::from_slice(line).ok()?;
        let w = u32::try_from(v.get("w")?.as_u64()?).ok()?;
        let at = || v.get("at").and_then(Value::as_i64).map(Millis);
        let item = || {
            v.get("item")
                .and_then(Value::as_str)
                .and_then(|s| ItemId::parse(s).ok())
        };
        match v.get("op")?.as_str()? {
            "key" => self.apply(&Op::Key {
                w,
                pane: opt_str(&v, "pane")?,
                pty: opt_str(&v, "pty")?,
                h: opt_str(&v, "h")?
                    .map(Handle::new)
                    .map_or(Some(None), |h| h.map(Some))?,
                wt: opt_str(&v, "wt")?,
                human: v.get("human")?.as_bool()?,
                at: at()?,
            }),
            "succ" => self.apply(&Op::Succ {
                w,
                prev: u32::try_from(v.get("prev")?.as_u64()?).ok()?,
            }),
            "handle" => self.apply(&Op::Handle {
                w,
                h: Handle::new(v.get("h")?.as_str()?)?,
            }),
            "item" => self.apply(&Op::Item {
                w,
                item: item()?,
                at: at()?,
            }),
            "thread" => self.apply(&Op::Thread {
                w,
                item: item()?,
                th: ThreadId::parse(v.get("th")?.as_str()?).ok()?,
                at: at()?,
            }),
            "board" if v.get("clear").and_then(Value::as_bool) == Some(true) => {
                self.apply(&Op::Board {
                    w,
                    q: None,
                    at: Millis(0),
                });
            }
            "board" => {
                let q = BoardQuery {
                    project: opt_str(&v, "project")?
                        .map(ProjectKey::new)
                        .map_or(Some(None), |p| p.map(Some))?,
                    repo: opt_str(&v, "repo")?
                        .map(RepoKey::new)
                        .map_or(Some(None), |r| r.map(Some))?,
                };
                self.apply(&Op::Board {
                    w,
                    q: Some(&q),
                    at: at()?,
                });
            }
            "mail" => match v.get("types")? {
                Value::Null => self.apply(&Op::Mail { w, types: None }),
                t => {
                    let t: Option<Vec<&str>> = t.as_array()?.iter().map(Value::as_str).collect();
                    self.apply(&Op::Mail {
                        w,
                        types: Some(&t?),
                    });
                }
            },
            "pend" => {
                let m = v.get("m")?;
                let s = |f: &str| m.get(f).and_then(Value::as_str);
                self.apply(&Op::Pend {
                    w,
                    m: MailView {
                        id: s("id")?.into(),
                        kind: s("kind")?.into(),
                        from: opt_str(m, "from")?.map(Into::into),
                        to: s("to")?.into(),
                        subject: s("subject")?.into(),
                        sequence: m.get("sequence")?.as_i64()?,
                    },
                });
            }
            "ack" => self.apply(&Op::Ack {
                w,
                item: item()?,
                k: IdemKey::new(v.get("k")?.as_str()?)?,
                g: u16::try_from(v.get("g")?.as_u64()?).ok()?,
            }),
            "mack" => self.apply(&Op::Mack {
                w,
                id: v.get("id")?.as_str()?,
                at: at()?,
            }),
            "done" => self.apply(&Op::Done { w, item: item()? }),
            "used" => self.apply(&Op::Used { w, at: at()? }),
            _ => return None,
        }
        Some(())
    }
}

impl Op<'_> {
    fn w(&self) -> u32 {
        match self {
            Op::Key { w, .. }
            | Op::Succ { w, .. }
            | Op::Handle { w, .. }
            | Op::Item { w, .. }
            | Op::Thread { w, .. }
            | Op::Board { w, .. }
            | Op::Mail { w, .. }
            | Op::Pend { w, .. }
            | Op::Ack { w, .. }
            | Op::Mack { w, .. }
            | Op::Done { w, .. }
            | Op::Used { w, .. } => *w,
        }
    }
}

fn add_handle(key: &mut Key, h: Handle) {
    if !key.handles.contains(&h) {
        key.handles.push(h);
    }
}

/// Absent or null -> `Some(None)`; a string -> `Some(Some(s))`; anything else -> `None`.
fn opt_str<'v>(v: &'v Value, f: &str) -> Option<Option<&'v str>> {
    match v.get(f) {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s)),
        Some(_) => None,
    }
}

/// `,"name":<json>` into `buf` without allocating.
macro_rules! put {
    ($buf:expr, $name:literal, $v:expr) => {{
        $buf.extend_from_slice(concat!(",\"", $name, "\":").as_bytes());
        let _ = serde_json::to_writer(&mut *$buf, $v);
    }};
}

/// One complete line for `op`.
fn encode(buf: &mut Vec<u8>, op: &Op<'_>) {
    let name = match op {
        Op::Key { .. } => "key",
        Op::Succ { .. } => "succ",
        Op::Handle { .. } => "handle",
        Op::Item { .. } => "item",
        Op::Thread { .. } => "thread",
        Op::Board { .. } => "board",
        Op::Mail { .. } => "mail",
        Op::Pend { .. } => "pend",
        Op::Ack { .. } => "ack",
        Op::Mack { .. } => "mack",
        Op::Done { .. } => "done",
        Op::Used { .. } => "used",
    };
    let _ = write!(buf, "{{\"op\":\"{name}\",\"w\":{}", op.w());
    match op {
        Op::Key {
            pane,
            pty,
            h,
            wt,
            human,
            at,
            ..
        } => {
            put!(buf, "pane", pane);
            put!(buf, "pty", pty);
            put!(buf, "h", h);
            put!(buf, "wt", wt);
            put!(buf, "human", human);
            put!(buf, "at", at);
        }
        Op::Succ { prev, .. } => put!(buf, "prev", prev),
        Op::Handle { h, .. } => put!(buf, "h", h),
        Op::Item { item, at, .. } => {
            put!(buf, "item", item);
            put!(buf, "at", at);
        }
        Op::Thread { item, th, at, .. } => {
            put!(buf, "item", item);
            put!(buf, "th", th);
            put!(buf, "at", at);
        }
        Op::Board { q: None, .. } => put!(buf, "clear", &true),
        Op::Board { q: Some(q), at, .. } => {
            put!(buf, "project", &q.project);
            put!(buf, "repo", &q.repo);
            put!(buf, "at", at);
        }
        Op::Mail { types, .. } => put!(buf, "types", types),
        Op::Pend { m, .. } => put!(buf, "m", m),
        Op::Ack { item, k, g, .. } => {
            put!(buf, "item", item);
            put!(buf, "k", k);
            put!(buf, "g", g);
        }
        Op::Mack { id, at, .. } => {
            put!(buf, "id", id);
            put!(buf, "at", at);
        }
        Op::Done { item, .. } => put!(buf, "item", item),
        Op::Used { at, .. } => put!(buf, "at", at),
    }
    buf.extend_from_slice(b"}\n");
}

/// Compaction step a crash test stops after (test seam, like P3 `CrashPoint`).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashAt {
    TmpWritten,
    Synced,
    Renamed,
}

/// Append handle on `watch.jsonl`; `buf` is reused for every write.
pub struct Journal {
    path: PathBuf,
    file: File,
    buf: Vec<u8>,
}

impl Journal {
    /// Deletes a leftover `watch.jsonl.tmp`, then folds `path` in order. A torn last line is
    /// ignored and cut off; an unparseable line elsewhere renames the file to
    /// `watch.jsonl.bad-<now>` and returns an empty state with the reset flag.
    pub fn load(path: &Path, now: Millis) -> io::Result<(State, Reset)> {
        remove_if_exists(&tmp_path(path))?;
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((State::default(), false)),
            Err(e) => return Err(e),
        };
        let mut state = State::default();
        let mut start = 0;
        while start < bytes.len() {
            let rest = bytes.get(start..).unwrap_or_default();
            let (line, complete) = match rest.iter().position(|b| *b == b'\n') {
                Some(n) => (rest.get(..n).unwrap_or_default(), true),
                None => (rest, false),
            };
            if state.fold_line(line).is_some() {
                if !complete {
                    // Whole op whose LF was lost: restore it so the next append starts a line.
                    OpenOptions::new()
                        .append(true)
                        .open(path)?
                        .write_all(b"\n")?;
                }
                start += line.len() + 1;
                continue;
            }
            if !complete {
                // Torn write: the daemon died in it, no 204 went out, the CLI resends.
                OpenOptions::new()
                    .write(true)
                    .open(path)?
                    .set_len(start as u64)?;
                break;
            }
            let bad = path.with_file_name(format!("{}.bad-{}", file_name(path), now.0));
            fs::rename(path, bad)?;
            return Ok((
                State {
                    keys: BTreeMap::new(),
                    reset: true,
                },
                true,
            ));
        }
        Ok((state, false))
    }

    /// Opens `path` for appending (created 0600).
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.to_path_buf(),
            file: open_mode(path, OpenOptions::new().append(true))?,
            buf: Vec::new(),
        })
    }

    /// Writes `ops` as complete lines in one `write` from the reused buffer.
    pub fn append(&mut self, ops: &[Op<'_>]) -> io::Result<()> {
        self.buf.clear();
        for op in ops {
            encode(&mut self.buf, op);
        }
        self.file.write_all(&self.buf)
    }

    /// Replaces the journal with the fold of `state`: tmp, fsync, rename (0600).
    pub fn rewrite(&mut self, state: &State) -> io::Result<()> {
        self.rewrite_until(state, None)
    }

    /// `rewrite` that returns right after the step `at` (crash tests).
    #[cfg(feature = "seams")]
    pub fn rewrite_crash(&mut self, state: &State, at: CrashAt) -> io::Result<()> {
        self.rewrite_until(state, Some(at))
    }

    fn rewrite_until(&mut self, state: &State, stop: Option<CrashAt>) -> io::Result<()> {
        let tmp = tmp_path(&self.path);
        remove_if_exists(&tmp)?;
        let mut f = open_mode(&tmp, OpenOptions::new().write(true))?;
        self.buf.clear();
        state.encode(&mut self.buf);
        f.write_all(&self.buf)?;
        if stop == Some(CrashAt::TmpWritten) {
            return Ok(());
        }
        f.sync_all()?;
        if stop == Some(CrashAt::Synced) {
            return Ok(());
        }
        fs::rename(&tmp, &self.path)?;
        if stop == Some(CrashAt::Renamed) {
            return Ok(());
        }
        self.file = open_mode(&self.path, OpenOptions::new().append(true))?;
        Ok(())
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn tmp_path(path: &Path) -> PathBuf {
    path.with_file_name(format!("{}.tmp", file_name(path)))
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn open_mode(path: &Path, o: &mut OpenOptions) -> io::Result<File> {
    o.create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(o, 0o600);
    o.open(path)
}
