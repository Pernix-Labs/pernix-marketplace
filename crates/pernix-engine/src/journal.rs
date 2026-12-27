//! Watch journal `<data>/watch.jsonl` (design DW5, "Journal lines", gate C3): append-only JSONL
//! of watch state ops, folded in order at load, compacted by temp file + fsync + rename.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use pernix_model::wire::{BoardQuery, EventIdent};
use pernix_model::{Handle, IdemKey, ItemId, Millis, ProjectKey, RepoKey, ThreadId};
use pernix_orca::bell::Mailbox;
use serde_json::Value;

const DAY: i64 = 24 * 60 * 60 * 1000;
/// Keys unused this long are dropped at compaction.
pub const KEY_TTL: Millis = Millis(30 * DAY);

/// What load moved aside: when, and how many bytes (system status shows it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage {
    pub at: Millis,
    pub bytes: u64,
}

/// `Some` when load found a damaged journal (R5.9): the readable prefix is kept, the rest moved aside.
pub type Reset = Option<Damage>;

/// Delivered identities of one item for one key: sorted by key text then group, no duplicates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivered {
    Ids(Vec<(IdemKey, u16)>),
    Complete,
    /// `Complete` except these identities a merge brought in (sorted as `Ids`), not yet acked.
    Reopened(Vec<(IdemKey, u16)>),
}

/// Cap of `Bell.fails`: the wait before a retry stops growing there.
pub const RETRIES: u8 = 5;

/// Orca's answer to a doorbell, as journaled (`rang.out`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Accepted,
    Held,
    NotFound,
    Unknown,
}

impl Out {
    fn as_str(self) -> &'static str {
        match self {
            Out::Accepted => "ok",
            Out::Held => "held",
            Out::NotFound => "nf",
            Out::Unknown => "unknown",
        }
    }

    fn parse(s: &str) -> Option<Out> {
        Some(match s {
            "ok" => Out::Accepted,
            "held" => Out::Held,
            "nf" => Out::NotFound,
            "unknown" => Out::Unknown,
            _ => return None,
        })
    }
}

/// Doorbell cycle of one key (doorbell design "Doorbell state machine"). Equality compares
/// the journaled fields only, so a reloaded fold equals the live one.
#[derive(Clone, Debug, Default)]
pub struct Bell {
    /// Cycle start; `None` = no cycle.
    pub since: Option<Millis>,
    /// Matches counted this cycle (saturating).
    pub events: u32,
    /// In memory, cap 64: identities owed this cycle.
    pub owed: Vec<EventIdent>,
    /// `owed` incomplete (overflow, restart): the cycle ends only on a completed drain.
    pub blind: bool,
    /// Mailbox of the last send this cycle.
    pub to: Option<Mailbox>,
    /// Last send (any outcome).
    pub sent_at: Option<Millis>,
    /// First accepted or held send of the cycle.
    pub first_at: Option<Millis>,
    /// Sends to `to` this cycle that Orca answered (<= 2); 0 after an Orca change moved the
    /// mailbox. A failed or timed-out send is not one: it is tried again.
    pub sends: u8,
    /// Failed or timed-out sends in a row, at most `RETRIES`: sets the wait before the next.
    pub fails: u8,
    /// First failed or not-found send of the failing run; `None` once one is accepted or held,
    /// or the agent arms.
    pub failing: Option<Millis>,
    /// In memory: the daemon log has the "not reached" line of this failing run.
    pub told: bool,
    /// Every mailbox that answered this cycle: sends to it and whether it was not-found (R3.3,
    /// R4.3 under a flapping mailbox, R1-F2). At most `watch::MAILBOXES` entries.
    pub tried: Vec<(Mailbox, u8, bool)>,
    pub out: Option<Out>,
    pub rerung: bool,
    /// In memory: a send is running.
    pub inflight: bool,
    /// In memory: nothing to send until the next Orca change (no mailbox, or nothing more to
    /// this one).
    pub park: bool,
    /// In memory: `owed` overflowed after the last drain's marker, so `caughtUp` keeps `blind`
    /// (R2-F1).
    pub over: bool,
    /// In memory: an event was owed while a send ran, so an unconfirmed answer rearms (R3-2).
    pub fresh: bool,
}

impl PartialEq for Bell {
    fn eq(&self, o: &Bell) -> bool {
        // `sends` too may differ after a rewrite (an earlier send rewrites as one to `to`), and
        // `fails` and `failing` after an Orca change or an arm.
        self.since == o.since
            && self.to == o.to
            && self.sent_at == o.sent_at
            && self.first_at == o.first_at
            && self.out == o.out
            && self.rerung == o.rerung
    }
}

impl Eq for Bell {}

/// One watcher key (design "Engine state"; live streams stay in `watch`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub pane: Option<Box<str>>,
    pub pty: Option<Box<str>>,
    /// Handles this key owns now.
    pub handles: Vec<Handle>,
    /// Join time of each handle in `handles` (owner interval start).
    pub joined: Vec<(Handle, Millis)>,
    /// Past owner intervals `[since, until)`: handles seen on another terminal at `until`.
    pub closed: Vec<(Handle, Millis, Millis)>,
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
    /// Board matches journaled while the key had no stream (R3.5): replayed exactly these.
    pub hits: HashMap<ItemId, Vec<(IdemKey, u16)>>,
    /// Undelivered attention notices and wait lines (doorbell DB6, wait-permission D17):
    /// `(dispatch or wt- key, group, at)` per item.
    pub notes: HashMap<ItemId, Vec<(IdemKey, u16, Millis)>>,
    pub bell: Bell,
    /// Last doorbell send of the key, any cycle (R4.1, R1-F1): kept through `quiet`.
    pub last_ring: Option<Millis>,
    /// In memory only: key created after a reset, `StateReset` not yet sent.
    pub reset: bool,
    /// `key` op time.
    pub created: Millis,
    /// Last `used` op time (last arm).
    pub used: Option<Millis>,
    /// The last `used` op came with a live stream: the key was in use until the daemon stopped.
    pub live: bool,
}

impl Key {
    fn new(at: Millis, reset: bool) -> Self {
        Self {
            pane: None,
            pty: None,
            handles: Vec::new(),
            joined: Vec::new(),
            closed: Vec::new(),
            human: false,
            wt: None,
            orphan_of: None,
            orphaned: false,
            items: HashMap::new(),
            threads: Vec::new(),
            board: None,
            delivered: HashMap::new(),
            hits: HashMap::new(),
            notes: HashMap::new(),
            bell: Bell::default(),
            last_ring: None,
            reset,
            created: at,
            used: None,
            live: false,
        }
    }

    /// Whether `(k, g)` of `item` was acked or the item is `Complete`.
    pub fn is_delivered(&self, item: ItemId, k: &IdemKey, g: u16) -> bool {
        match self.delivered.get(&item) {
            Some(Delivered::Complete) => true,
            Some(Delivered::Ids(ids)) => ids.binary_search_by(|e| cmp_id(e, k, g)).is_ok(),
            Some(Delivered::Reopened(v)) => v.binary_search_by(|e| cmp_id(e, k, g)).is_err(),
            None => false,
        }
    }

    /// Whether event identity `(k, g)` of `item` is a journaled board hit.
    pub fn is_hit(&self, item: ItemId, k: &IdemKey, g: u16) -> bool {
        self.hits
            .get(&item)
            .is_some_and(|v| v.binary_search_by(|e| cmp_id(e, k, g)).is_ok())
    }

    /// Whether `h` was this key's handle at `at`.
    pub fn owned(&self, h: Handle, at: Millis) -> bool {
        self.joined.iter().any(|j| j.0 == h && j.1 <= at)
            || self
                .closed
                .iter()
                .any(|c| c.0 == h && c.1 <= at && at < c.2)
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
    /// Handle `h` joins the key at `at` (owner interval start).
    Handle {
        w: u32,
        h: Handle,
        at: Millis,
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
    Ack {
        w: u32,
        item: ItemId,
        k: IdemKey,
        g: u16,
    },
    Done {
        w: u32,
        item: ItemId,
    },
    /// `Complete` item got new history by merge: its delivered set becomes ids again (acks
    /// follow). Read for older journals; `Fresh` replaced it.
    Open {
        w: u32,
        item: ItemId,
    },
    /// Merge brought identity `(k, g)` into a `Complete` item: only it becomes deliverable.
    Fresh {
        w: u32,
        item: ItemId,
        k: IdemKey,
        g: u16,
    },
    /// Board match of an event while the key had no stream.
    Hit {
        w: u32,
        item: ItemId,
        k: IdemKey,
        g: u16,
    },
    /// Handle `h` seen on another terminal at `at`: no longer this key's.
    Close {
        w: u32,
        h: Handle,
        at: Millis,
    },
    /// `live`: a stream of the key is open (arm, compaction).
    Used {
        w: u32,
        at: Millis,
        live: bool,
    },
    /// Doorbell cycle start.
    Bell {
        w: u32,
        at: Millis,
    },
    /// A doorbell send to `to` at `at` and its answer.
    Rang {
        w: u32,
        to: &'a Mailbox,
        at: Millis,
        out: Out,
    },
    /// Doorbell cycle end; `at` = the key's last send (rewrite only, R1-F1).
    Quiet {
        w: u32,
        at: Option<Millis>,
    },
    /// Durable attention notice or wait line `(item, dispatch or wt- key k, group g)` (DB6).
    Note {
        w: u32,
        item: ItemId,
        k: IdemKey,
        g: u16,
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
                add_handle(key, *h, *at);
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
            Op::Handle { h, at, .. } => add_handle(key, *h, *at),
            Op::Item { item, at, .. } => {
                key.items.entry(*item).or_insert(*at);
            }
            Op::Thread { item, th, at, .. } => {
                if !key.threads.iter().any(|t| t.0 == *item && t.1 == *th) {
                    key.threads.push((*item, *th, *at));
                }
            }
            Op::Board { q, at, .. } => key.board = q.map(|q| (q.clone(), *at)),
            Op::Ack { item, k, g, .. } => {
                let d = key
                    .delivered
                    .entry(*item)
                    .or_insert_with(|| Delivered::Ids(Vec::new()));
                match d {
                    Delivered::Ids(ids) => {
                        if let Err(at) = ids.binary_search_by(|e| cmp_id(e, k, *g)) {
                            ids.insert(at, (*k, *g));
                        }
                    }
                    Delivered::Reopened(v) => {
                        if let Ok(i) = v.binary_search_by(|e| cmp_id(e, k, *g)) {
                            v.remove(i);
                        }
                        if v.is_empty() {
                            *d = Delivered::Complete;
                        }
                    }
                    Delivered::Complete => {}
                }
                if let Some(v) = key.hits.get_mut(item)
                    && let Ok(i) = v.binary_search_by(|e| cmp_id(e, k, *g))
                {
                    v.remove(i);
                }
                if let Some(v) = key.notes.get_mut(item) {
                    v.retain(|n| n.0 != *k || n.1 != *g);
                }
            }
            Op::Done { item, .. } => {
                key.delivered.insert(*item, Delivered::Complete);
                key.hits.remove(item);
                key.notes.remove(item);
            }
            Op::Open { item, .. } => {
                if let Some(d @ Delivered::Complete) = key.delivered.get_mut(item) {
                    *d = Delivered::Ids(Vec::new());
                }
            }
            Op::Fresh { item, k, g, .. } => match key.delivered.get_mut(item) {
                Some(d @ Delivered::Complete) => *d = Delivered::Reopened(vec![(*k, *g)]),
                Some(Delivered::Reopened(v)) => {
                    if let Err(at) = v.binary_search_by(|e| cmp_id(e, k, *g)) {
                        v.insert(at, (*k, *g));
                    }
                }
                Some(Delivered::Ids(_)) | None => {}
            },
            Op::Hit { item, k, g, .. } => {
                if !key.is_delivered(*item, k, *g) {
                    let v = key.hits.entry(*item).or_default();
                    if let Err(at) = v.binary_search_by(|e| cmp_id(e, k, *g)) {
                        v.insert(at, (*k, *g));
                    }
                }
            }
            Op::Close { h, at, .. } => {
                if let Some(i) = key.handles.iter().position(|x| x == h) {
                    key.handles.remove(i);
                    let since = key.joined.iter().position(|j| j.0 == *h);
                    let since = since.map_or(Millis(0), |j| key.joined.remove(j).1);
                    key.closed.push((*h, since, *at));
                }
            }
            Op::Used { at, live, .. } => {
                key.used = Some(*at);
                key.live = *live;
            }
            Op::Bell { at, .. } => {
                let b = &mut key.bell;
                if b.since.is_none() {
                    // Loaded: owed unknown until a completed drain (the live owe clears it).
                    *b = Bell {
                        since: Some(*at),
                        blind: true,
                        inflight: b.inflight,
                        ..Bell::default()
                    };
                }
            }
            Op::Rang { to, at, out, .. } => {
                key.last_ring = key.last_ring.max(Some(*at));
                let b = &mut key.bell;
                b.sent_at = Some(*at);
                b.out = Some(*out);
                if *out == Out::Unknown {
                    // It may never have arrived: it uses up no send.
                    b.sends = b.tried.iter().find(|t| t.0 == **to).map_or(0, |t| t.1);
                    b.to = Some((*to).clone());
                    b.fails = (b.fails + 1).min(RETRIES);
                    b.failing = b.failing.or(Some(*at));
                    return;
                }
                b.fails = 0;
                let i = match b.tried.iter().position(|t| t.0 == **to) {
                    Some(i) => i,
                    None => {
                        b.tried.push(((*to).clone(), 0, false));
                        b.tried.len() - 1
                    }
                };
                let t = &mut b.tried[i];
                t.1 = t.1.saturating_add(1);
                t.2 |= *out == Out::NotFound;
                b.sends = t.1;
                b.to = Some((*to).clone());
                if *out == Out::NotFound {
                    b.failing = b.failing.or(Some(*at));
                } else {
                    (b.failing, b.told) = (None, false);
                    b.rerung |= b.first_at.is_some();
                    b.first_at = b.first_at.or(Some(*at));
                }
            }
            Op::Quiet { at, .. } => {
                key.last_ring = key.last_ring.max(*at);
                key.bell = Bell {
                    inflight: key.bell.inflight,
                    ..Bell::default()
                };
            }
            Op::Note { item, k, g, at, .. } => {
                if !key.is_delivered(*item, k, *g) {
                    let v = key.notes.entry(*item).or_default();
                    if !v.iter().any(|n| n.0 == *k && n.1 == *g) {
                        v.push((*k, *g, *at));
                    }
                }
            }
        }
    }

    /// Retention (design "Journal lines"): keys unused for `KEY_TTL` (never-armed from `created`,
    /// orphaned ones alike), delivered records and hits of items `keep` rejects. Records of
    /// foreman messages and pause lines (`NO_ITEM`) always stay.
    pub fn compact(&mut self, now: Millis, keep: impl Fn(ItemId) -> bool) {
        let keep = |id| id == crate::watch::NO_ITEM || keep(id);
        let key_cut = now.saturating_sub(KEY_TTL);
        self.keys
            .retain(|_, k| k.used.unwrap_or(k.created) >= key_cut);
        let live: Vec<u32> = self.keys.keys().copied().collect();
        for k in self.keys.values_mut() {
            if k.orphan_of.is_some_and(|p| live.binary_search(&p).is_err()) {
                k.orphan_of = None;
            }
            k.delivered.retain(|item, _| keep(*item));
            k.hits.retain(|item, v| !v.is_empty() && keep(*item));
            k.notes.retain(|item, v| !v.is_empty() && keep(*item));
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
                    h: None,
                    wt: k.wt.as_deref(),
                    human: k.human,
                    at: k.created,
                },
            );
            // A past interval: added at its start, then closed; current handles after.
            for &(h, since, until) in &k.closed {
                encode(buf, &Op::Handle { w, h, at: since });
                encode(buf, &Op::Close { w, h, at: until });
            }
            for &(h, at) in &k.joined {
                encode(buf, &Op::Handle { w, h, at });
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
                encode(
                    buf,
                    &Op::Used {
                        w,
                        at,
                        live: k.live,
                    },
                );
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
            for (&item, v) in &k.hits {
                for &(ik, g) in v {
                    encode(buf, &Op::Hit { w, item, k: ik, g });
                }
            }
            for (&item, v) in &k.notes {
                for &(ik, g, at) in v {
                    encode(
                        buf,
                        &Op::Note {
                            w,
                            item,
                            k: ik,
                            g,
                            at,
                        },
                    );
                }
            }
            // The last send, also of an ended cycle (R4.1); before `bell`, as `quiet` resets.
            if k.last_ring.is_some() {
                encode(buf, &Op::Quiet { w, at: k.last_ring });
            }
            // An open cycle: `bell`, then per mailbox rung its sends (`to` last): earlier sends
            // as accepted at `first_at`, the last with its answer, so `first_at`, `rerung`, the
            // per-mailbox counts and the not-found marks survive. Then the failing run.
            let b = &k.bell;
            if let Some(at) = b.since {
                encode(buf, &Op::Bell { w, at });
                if let (Some(to), Some(sent), Some(out)) = (&b.to, b.sent_at, b.out) {
                    let early = b.first_at.unwrap_or(at);
                    let past = b.tried.iter().filter(|t| t.0 != *to);
                    for (mb, n, nf) in past {
                        for i in 1..=*n {
                            let last_nf = *nf && i == *n;
                            let (t, out) = if last_nf {
                                (b.failing.unwrap_or(at), Out::NotFound)
                            } else {
                                (early, Out::Accepted)
                            };
                            encode(
                                buf,
                                &Op::Rang {
                                    w,
                                    to: mb,
                                    at: t,
                                    out,
                                },
                            );
                        }
                    }
                    let n = b.tried.iter().find(|t| t.0 == *to).map_or(0, |t| t.1);
                    let failed = out == Out::Unknown;
                    for _ in 0..if failed { n } else { n.saturating_sub(1) } {
                        let out = Out::Accepted;
                        encode(
                            buf,
                            &Op::Rang {
                                w,
                                to,
                                at: early,
                                out,
                            },
                        );
                    }
                    // A not-found answer that did not start the failing run: an unknown one did.
                    if out == Out::NotFound
                        && let Some(at) = b.failing.filter(|f| *f != sent)
                    {
                        let out = Out::Unknown;
                        encode(buf, &Op::Rang { w, to, at, out });
                    }
                    for i in 1..=if failed { b.fails.max(1) } else { 1 } {
                        let first = b.failing.filter(|_| failed && i < b.fails);
                        let at = first.unwrap_or(sent);
                        encode(buf, &Op::Rang { w, to, at, out });
                    }
                }
            }
            for (&item, d) in &k.delivered {
                match d {
                    Delivered::Complete => encode(buf, &Op::Done { w, item }),
                    Delivered::Reopened(v) => {
                        encode(buf, &Op::Done { w, item });
                        for &(k, g) in v {
                            encode(buf, &Op::Fresh { w, item, k, g });
                        }
                    }
                    Delivered::Ids(ids) => {
                        for &(ik, g) in ids {
                            encode(buf, &Op::Ack { w, item, k: ik, g });
                        }
                    }
                }
            }
        }
    }

    /// Line holding a short write followed by a whole op (a failed append whose cut-back
    /// failed too): folds the op after the fragment. Ops are found by `{"op":"`, which a
    /// JSON string value can never contain unescaped.
    fn fold_glued(&mut self, line: &[u8]) -> bool {
        const OP: &[u8] = b"{\"op\":\"";
        let Some(at) = line.windows(OP.len()).rposition(|w| w == OP) else {
            return false;
        };
        at > 0 && self.fold_line(line.get(at..).unwrap_or_default()).is_some()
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
                // Lines before owner intervals had no time: owned from the start.
                at: at().unwrap_or(Millis(0)),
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
            // Mail ops of journals before the doorbell (R7.3): ignored, dropped at rewrite.
            "mail" | "pend" | "mack" => {}
            "ack" => self.apply(&Op::Ack {
                w,
                item: item()?,
                k: IdemKey::new(v.get("k")?.as_str()?)?,
                g: u16::try_from(v.get("g")?.as_u64()?).ok()?,
            }),
            "done" => self.apply(&Op::Done { w, item: item()? }),
            "open" => self.apply(&Op::Open { w, item: item()? }),
            "fresh" => self.apply(&Op::Fresh {
                w,
                item: item()?,
                k: IdemKey::new(v.get("k")?.as_str()?)?,
                g: u16::try_from(v.get("g")?.as_u64()?).ok()?,
            }),
            "hit" => self.apply(&Op::Hit {
                w,
                item: item()?,
                k: IdemKey::new(v.get("k")?.as_str()?)?,
                g: u16::try_from(v.get("g")?.as_u64()?).ok()?,
            }),
            "hclose" => self.apply(&Op::Close {
                w,
                h: Handle::new(v.get("h")?.as_str()?)?,
                at: at()?,
            }),
            "used" => self.apply(&Op::Used {
                w,
                at: at()?,
                live: v.get("live").and_then(Value::as_bool) == Some(true),
            }),
            "bell" => self.apply(&Op::Bell { w, at: at()? }),
            "rang" => {
                let to = v.get("to")?.as_str()?;
                let to = match to.strip_prefix("run:") {
                    Some(id) => Mailbox::run(id)?,
                    None => Mailbox::term(to)?,
                };
                self.apply(&Op::Rang {
                    w,
                    to: &to,
                    at: at()?,
                    out: Out::parse(v.get("out")?.as_str()?)?,
                });
            }
            "quiet" => self.apply(&Op::Quiet { w, at: at() }),
            "note" => self.apply(&Op::Note {
                w,
                item: item()?,
                k: IdemKey::new(v.get("k")?.as_str()?)?,
                g: u16::try_from(v.get("g")?.as_u64()?).ok()?,
                at: at()?,
            }),
            // A later daemon's op (downgrade): skipped, not damage (dropped at rewrite).
            _ => {}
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
            | Op::Ack { w, .. }
            | Op::Done { w, .. }
            | Op::Open { w, .. }
            | Op::Fresh { w, .. }
            | Op::Hit { w, .. }
            | Op::Close { w, .. }
            | Op::Used { w, .. }
            | Op::Bell { w, .. }
            | Op::Rang { w, .. }
            | Op::Quiet { w, .. }
            | Op::Note { w, .. } => *w,
        }
    }
}

/// `h` joins `key` at `at` (kept: an earlier join of a current handle).
fn add_handle(key: &mut Key, h: Handle, at: Millis) {
    if !key.handles.contains(&h) {
        key.handles.push(h);
        key.joined.push((h, at));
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
        Op::Ack { .. } => "ack",
        Op::Done { .. } => "done",
        Op::Open { .. } => "open",
        Op::Fresh { .. } => "fresh",
        Op::Hit { .. } => "hit",
        Op::Close { .. } => "hclose",
        Op::Used { .. } => "used",
        Op::Bell { .. } => "bell",
        Op::Rang { .. } => "rang",
        Op::Quiet { .. } => "quiet",
        Op::Note { .. } => "note",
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
        Op::Handle { h, at, .. } => {
            put!(buf, "h", h);
            put!(buf, "at", at);
        }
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
        Op::Ack { item, k, g, .. } | Op::Hit { item, k, g, .. } | Op::Fresh { item, k, g, .. } => {
            put!(buf, "item", item);
            put!(buf, "k", k);
            put!(buf, "g", g);
        }
        Op::Done { item, .. } | Op::Open { item, .. } => put!(buf, "item", item),
        Op::Close { h, at, .. } => {
            put!(buf, "h", h);
            put!(buf, "at", at);
        }
        Op::Used { at, live, .. } => {
            put!(buf, "at", at);
            put!(buf, "live", live);
        }
        Op::Bell { at, .. } => put!(buf, "at", at),
        Op::Rang { to, at, out, .. } => {
            put!(buf, "to", to.as_str());
            put!(buf, "at", at);
            put!(buf, "out", out.as_str());
        }
        Op::Quiet { at: None, .. } => {}
        Op::Quiet { at: Some(at), .. } => put!(buf, "at", at),
        Op::Note { item, k, g, at, .. } => {
            put!(buf, "item", item);
            put!(buf, "k", k);
            put!(buf, "g", g);
            put!(buf, "at", at);
        }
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
    /// Test seam: the next append writes half its bytes, then fails.
    #[cfg(feature = "seams")]
    fail_next: bool,
}

impl Journal {
    /// Deletes a leftover `watch.jsonl.tmp`, then folds `path` in order. A torn last line is
    /// ignored and cut off; a short write glued to the next line is skipped. Any other
    /// unparseable line moves it and the rest of the file to `watch.jsonl.bad-<now>`: the
    /// readable prefix stays, every key is marked `reset`, and the damage is returned.
    pub fn load(path: &Path, now: Millis) -> io::Result<(State, Reset)> {
        remove_if_exists(&tmp_path(path))?;
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((State::default(), None)),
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
            if state.fold_line(line).is_some() || complete && state.fold_glued(line) {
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
            open_mode(&bad, OpenOptions::new().write(true).truncate(true))?.write_all(rest)?;
            OpenOptions::new()
                .write(true)
                .open(path)?
                .set_len(start as u64)?;
            state.reset = true;
            for k in state.keys.values_mut() {
                k.reset = true;
            }
            let bytes = u64::try_from(rest.len()).unwrap_or(u64::MAX);
            return Ok((state, Some(Damage { at: now, bytes })));
        }
        Ok((state, None))
    }

    /// Opens `path` for appending (created 0600).
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.to_path_buf(),
            file: open_mode(path, OpenOptions::new().append(true))?,
            buf: Vec::new(),
            #[cfg(feature = "seams")]
            fail_next: false,
        })
    }

    /// Test seam: the next `append` fails after writing half its line bytes.
    #[cfg(feature = "seams")]
    pub fn fail_next_append(&mut self) {
        self.fail_next = true;
    }

    fn write_buf(&mut self) -> io::Result<()> {
        #[cfg(feature = "seams")]
        if std::mem::take(&mut self.fail_next) {
            let half = self.buf.get(..self.buf.len() / 2).unwrap_or_default();
            self.file.write_all(half)?;
            return Err(io::Error::other("seam: short write"));
        }
        self.file.write_all(&self.buf)
    }

    /// Writes `ops` as complete lines in one `write` from the reused buffer; a failed write is
    /// cut back so no partial line stays in the file.
    pub fn append(&mut self, ops: &[Op<'_>]) -> io::Result<()> {
        self.buf.clear();
        for op in ops {
            encode(&mut self.buf, op);
        }
        let len = self.file.metadata()?.len();
        self.write_buf().inspect_err(|_| {
            // Best effort: a fragment left anyway is skipped at load (`fold_glued`).
            #[cfg(not(windows))]
            let _ = self.file.set_len(len);
            // A Windows append handle lacks FILE_WRITE_DATA, which `set_len` needs.
            #[cfg(windows)]
            let _ = OpenOptions::new()
                .write(true)
                .open(&self.path)
                .and_then(|f| f.set_len(len));
        })
    }

    /// Replaces the journal with the fold of `state`: tmp, fsync, rename (0600). Returns the
    /// new file size.
    pub fn rewrite(&mut self, state: &State) -> io::Result<u64> {
        self.rewrite_until(state, None)
    }

    /// `rewrite` that returns right after the step `at` (crash tests).
    #[cfg(feature = "seams")]
    pub fn rewrite_crash(&mut self, state: &State, at: CrashAt) -> io::Result<u64> {
        self.rewrite_until(state, Some(at))
    }

    fn rewrite_until(&mut self, state: &State, stop: Option<CrashAt>) -> io::Result<u64> {
        let tmp = tmp_path(&self.path);
        remove_if_exists(&tmp)?;
        // The tmp handle becomes the journal handle: nothing to reopen after the rename.
        let mut f = open_mode(&tmp, OpenOptions::new().append(true))?;
        self.buf.clear();
        state.encode(&mut self.buf);
        let len = u64::try_from(self.buf.len()).unwrap_or(u64::MAX);
        f.write_all(&self.buf)?;
        if stop == Some(CrashAt::TmpWritten) {
            return Ok(len);
        }
        f.sync_all()?;
        if stop == Some(CrashAt::Synced) {
            return Ok(len);
        }
        fs::rename(&tmp, &self.path)?;
        self.file = f;
        Ok(len)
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
