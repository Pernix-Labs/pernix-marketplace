//! Watch registry inside `Core` (design DW1-DW4, DW7, DW11, "Algorithms"): watcher keys,
//! subscriptions, self-exclusion, delivered sets, replay in bounded slices, mail.

use std::collections::{HashMap, VecDeque};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use pernix_model::wire::{
    BoardQuery, EventIdent, EventView, MailView, WatchAck, WatchHello, WatchState,
};
use pernix_model::{Actor, ActorRef, Assignee, Handle, Item, ItemId, Millis, Op as HOp, Status};
use pernix_orca::{Message, Snapshot};
use pernix_store::{Entry, Index};
use tokio::sync::mpsc;

use crate::Entropy;
use crate::board;
use crate::core::CoreError;
use crate::events::{self, ActorKey, Audience, Meta, Parts};
use crate::journal::{Damage, Delivered, Journal, Key, MailFilter, Op, State};
use crate::verify::TermIndex;

/// Stream channel capacity: 64 frames before the stream counts as stalled and is dropped
/// (R11.5), plus one slot reserved at arm for `Replaced` (R2.4).
pub const CHANNEL: usize = 65;
/// Time after which an `arm_slice` stops, after the item that crossed it (gate C2).
pub const SLICE: Duration = Duration::from_millis(4);
/// Recently sent identities per stream (two clones publish one identity twice, R5.4).
const SENT: usize = 256;
/// T0 inbox read size (`{"limit":10}`).
const INBOX_LIMIT: usize = 10;
/// Journal size that triggers compaction after an ack (or twice the last compacted size).
const COMPACT_AT: u64 = 8 << 20;

/// Whether a journal of `len` bytes is due for compaction, `base` = size after the last one.
fn compact_due(len: u64, base: u64) -> bool {
    len > COMPACT_AT.max(base.saturating_mul(2))
}

/// The arming caller: `Who` plus the verified `TermIndex::row`.
#[derive(Clone, Copy, Debug)]
pub struct KeyRef<'a> {
    pub actor: &'a Actor,
    pub pane: Option<&'a str>,
    pub pty: Option<&'a str>,
    pub wt: Option<&'a str>,
}

/// Parsed arm query (design "Arm query").
#[derive(Clone, Debug, Default)]
pub struct WatchArgs {
    pub items: Vec<ItemId>,
    pub threads: Vec<(ItemId, pernix_model::ThreadId)>,
    pub board: BoardArg,
    /// `mail=1`; the stored filter is replaced by this one.
    pub mail: Option<MailFilter>,
}

#[derive(Clone, Debug, Default)]
pub enum BoardArg {
    #[default]
    Keep,
    Clear,
    Set(BoardQuery),
}

/// What an arm step reads of `Core`.
pub struct ArmCtx<'a> {
    pub index: &'a Index,
    pub boot: u64,
    pub now: Millis,
    /// The request's Orca state (`Published.{snap, terms}`); `arm_begin` reads it, slices do not.
    pub orca: Option<(&'a Snapshot, &'a TermIndex)>,
    /// `Config.entropy`: stream ids (`arm_begin`).
    pub entropy: &'a dyn Entropy,
}

/// `arm_begin` result: the stream id and its first frames (hello, state lines).
#[derive(Debug)]
pub struct Armed {
    pub sid: u64,
    pub first: Vec<Bytes>,
}

/// Collected replay frame: `(at, item, file ix, identity, frame)`.
type Got = (Millis, ItemId, u32, EventIdent, Bytes);

enum Mode {
    Replaying {
        todo: VecDeque<ItemId>,
        got: Vec<Got>,
        held: Vec<(Millis, EventIdent, Bytes)>,
    },
    Streaming,
}

struct Live {
    key: u32,
    sid: u64,
    tx: mpsc::Sender<Bytes>,
    mail: bool,
    sent: VecDeque<EventIdent>,
    mode: Mode,
    /// Channel slot reserved for `Replaced`: a full channel still learns it was replaced.
    replaced: Option<mpsc::OwnedPermit<Bytes>>,
}

#[derive(Default)]
pub struct Watch {
    state: State,
    journal: Option<Journal>,
    path: PathBuf,
    live: Vec<Live>,
    /// Every stream id handed out this boot -> its key (acks of a replaced stream still count).
    sids: HashMap<u64, u32>,
    /// What load moved aside (system status).
    damage: Option<Damage>,
    /// Journal size after the last compaction.
    base: u64,
    /// The last journal write failed: the next flush rewrites the fold.
    dirty: bool,
    /// Reused `board_hits` op buffer (no allocation per dispatch once grown).
    hit_ops: Vec<Op<'static>>,
    /// Newest inbox `sequence` seen this boot (not persisted).
    newest: Option<i64>,
    terms: Arc<TermIndex>,
    /// Longest single `arm_*` step (gate C2 perf test).
    #[cfg(feature = "seams")]
    pub max_hold: Duration,
}

/// `event: <name>\ndata: <json>\n\n`. A macro: the engine names no `serde` trait.
macro_rules! frame {
    ($name:literal, $v:expr) => {{
        let mut b = Vec::with_capacity(128);
        b.extend_from_slice(concat!("event: ", $name, "\ndata: ").as_bytes());
        // Wire views hold only serializable data and a `Vec` writer cannot fail.
        let _ = serde_json::to_writer(&mut b, &$v);
        b.extend_from_slice(b"\n\n");
        Bytes::from(b)
    }};
}

/// Replay frame: the live frame's shape at pos 0.
fn ev_frame(boot: u64, v: &EventView<'_>) -> Bytes {
    let mut b = Vec::with_capacity(512);
    let _ = write!(b, "id: {boot:016x}-0\nevent: ev\ndata: ");
    let _ = serde_json::to_writer(&mut b, v);
    b.extend_from_slice(b"\n\n");
    Bytes::from(b)
}

fn state_frame(s: &WatchState<'_>) -> Bytes {
    frame!("state", s)
}

fn mail_frame(m: &MailView<'_>) -> Bytes {
    frame!("mail", m)
}

/// `Meta` of history event `ix` (its `group` given), as `EventLog::append` builds it.
pub fn meta(item: &Item, ix: usize, group: u16) -> Meta {
    let ev = &item.history.as_slice()[ix];
    Meta {
        id: EventIdent {
            item: item.id,
            key: ev.key,
            group,
        },
        actor: events::actor_key(item, ev.actor),
        thread: events::thread(&ev.op),
        audience: events::audience(item, ix),
        at: ev.at,
    }
}

/// Design "Match" 1 and 2: audience, not self (handles owned at `m.at`).
fn for_key(k: &Key, m: &Meta) -> bool {
    m.audience == Audience::All
        && match m.actor {
            ActorKey::Agent(h) => !k.owned(h, m.at),
            ActorKey::Human => !k.human,
            ActorKey::System => true,
        }
}

/// Item or thread subscription started by `m.at`.
fn subscribed(k: &Key, m: &Meta) -> bool {
    let item = m.id.item;
    k.items.get(&item).is_some_and(|s| *s <= m.at)
        || m.thread.is_some_and(|t| {
            k.threads
                .iter()
                .any(|x| x.0 == item && x.1 == t && x.2 <= m.at)
        })
}

/// Board subscription started by `m.at` matching entry `e` now (at event time when live).
fn board_now(k: &Key, m: &Meta, index: &Index, e: &Entry) -> bool {
    k.board
        .as_ref()
        .is_some_and(|(q, s)| *s <= m.at && board::matches(index, e, q))
}

/// Design "Match" 1-4 for a live event: audience, not self, a subscription started by `m.at`,
/// not delivered.
pub fn matches(k: &Key, m: &Meta, index: &Index, e: &Entry) -> bool {
    for_key(k, m)
        && (subscribed(k, m) || board_now(k, m, index, e))
        && !k.is_delivered(m.id.item, &m.id.key, m.id.group)
}

/// `matches` for replay: the board part is the journaled hits, not the entry now (R3.5). An
/// event in the board start's own millisecond came before the key could record it: it matches
/// by the entry at that arm.
fn replays(k: &Key, m: &Meta, index: &Index, e: &Entry) -> bool {
    let (item, key, g) = (m.id.item, &m.id.key, m.id.group);
    let at_start = || {
        k.board
            .as_ref()
            .is_some_and(|(q, s)| *s == m.at && board::matches(index, e, q))
    };
    for_key(k, m)
        && (subscribed(k, m) || k.is_hit(item, key, g) || at_start())
        && !k.is_delivered(item, key, g)
}

fn wants(f: &MailFilter, kind: &str) -> bool {
    kind != "heartbeat"
        && match f {
            MailFilter::Default => true,
            MailFilter::Types(t) => t.iter().any(|x| **x == *kind),
        }
}

/// Whether `to` is a mailbox of `k` (DW7): a current handle, `run:` it coordinates, `dispatch:` it runs.
pub fn addressed(k: &Key, snap: &Snapshot, terms: &TermIndex, to: &str) -> bool {
    k.handles
        .iter()
        .map(Handle::as_str)
        .filter(|h| terms.row(h).is_some())
        .any(|h| {
            to == h
                || to.strip_prefix("run:").is_some_and(|r| {
                    snap.runs
                        .rows
                        .iter()
                        .any(|x| *x.id == *r && x.coordinator_handle.as_deref() == Some(h))
                })
                || to.strip_prefix("dispatch:").is_some_and(|d| {
                    // shortcut: every listed worker counts, not only active ones; filter by status if stale dispatches get mail.
                    snap.workers
                        .rows
                        .iter()
                        .any(|x| *x.dispatch_id == *d && x.terminal_handle.as_deref() == Some(h))
                })
        })
}

fn view(m: &Message) -> MailView<'_> {
    MailView {
        id: (&*m.id).into(),
        kind: (&*m.kind).into(),
        from: m.from.as_deref().map(Into::into),
        to: m.to.as_deref().unwrap_or("").into(),
        subject: m.subject.as_deref().unwrap_or("").into(),
        sequence: m.sequence,
    }
}

fn push_sent(sent: &mut VecDeque<EventIdent>, id: EventIdent) {
    if sent.len() == SENT {
        sent.pop_front();
    }
    sent.push_back(id);
}

/// Applies `op` to the fold now and queues it for the journal.
fn put<'a>(state: &mut State, ops: &mut Vec<Op<'a>>, op: Op<'a>) {
    state.apply(&op);
    ops.push(op);
}

/// Existing key of a caller (design "Watcher key", DW4, R2.2): pane key, then pty id, then
/// handle whose stored pane/pty are absent or equal. `h: None` = the human key.
fn find(state: &State, h: Option<Handle>, pane: Option<&str>, pty: Option<&str>) -> Option<u32> {
    let Some(h) = h else {
        return state.keys.iter().find(|(_, k)| k.human).map(|(&w, _)| w);
    };
    let same = |a: Option<&str>, b: &Option<Box<str>>| a.is_some() && a == b.as_deref();
    let fits =
        |a: Option<&str>, b: &Option<Box<str>>| a.is_none() || b.is_none() || a == b.as_deref();
    let agents = || state.keys.iter().filter(|(_, k)| !k.human);
    agents()
        .find(|(_, k)| same(pane, &k.pane))
        .or_else(|| agents().find(|(_, k)| same(pty, &k.pty)))
        .or_else(|| {
            agents()
                .find(|(_, k)| k.handles.contains(&h) && fits(pane, &k.pane) && fits(pty, &k.pty))
        })
        .map(|(&w, _)| w)
}

fn handle_of(a: &Actor) -> Option<Handle> {
    match a {
        Actor::Agent(a) => Some(a.handle),
        Actor::Human | Actor::System => None,
    }
}

/// `find`, or a new key (journaled).
fn resolve<'a>(
    state: &mut State,
    h: Option<Handle>,
    pane: Option<&'a str>,
    pty: Option<&'a str>,
    wt: Option<&'a str>,
    at: Millis,
    ops: &mut Vec<Op<'a>>,
) -> u32 {
    match (find(state, h, pane, pty), h) {
        (Some(w), None) => w,
        (Some(w), Some(h)) => {
            let k = &state.keys[&w];
            let row = pane.is_some() || pty.is_some() || wt.is_some();
            let moved =
                pane != k.pane.as_deref() || pty != k.pty.as_deref() || wt != k.wt.as_deref();
            let new_handle = !k.handles.contains(&h);
            if row && moved {
                let op = Op::Key {
                    w,
                    pane,
                    pty,
                    h: Some(h),
                    wt,
                    human: false,
                    at,
                };
                put(state, ops, op);
            } else if new_handle {
                put(state, ops, Op::Handle { w, h, at });
            }
            w
        }
        (None, h) => {
            let w = state.next_key();
            let op = Op::Key {
                w,
                pane: if h.is_some() { pane } else { None },
                pty: if h.is_some() { pty } else { None },
                h,
                wt: if h.is_some() { wt } else { None },
                human: h.is_none(),
                at,
            };
            put(state, ops, op);
            w
        }
    }
}

/// 64 random bits: a stream id is the ack capability. `None` = no entropy.
fn random_sid(e: &dyn Entropy) -> Option<u64> {
    let mut b = [0u8; 8];
    e.try_fill(&mut b).then(|| u64::from_le_bytes(b))
}

impl Watch {
    /// Loads `path` (journal fold), compacts it with `keep` = items whose records stay, rewrites
    /// it. An unreadable journal is moved aside (or, failing that, never written) and every key
    /// starts with `StateReset` (R5.9).
    pub fn load(path: &Path, now: Millis, keep: impl Fn(ItemId) -> bool) -> Watch {
        let warn = |e: &std::io::Error| eprintln!("pernix: watch journal {}: {e}", path.display());
        let (mut state, damage, usable) = match Journal::load(path, now) {
            Ok((s, d)) => (s, d, true),
            Err(e) => {
                warn(&e);
                let bytes = std::fs::metadata(path).map_or(0, |m| m.len());
                let bad = path.with_file_name(format!(
                    "{}.bad-{}",
                    path.file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_default(),
                    now.0
                ));
                let moved = std::fs::rename(path, bad).inspect_err(warn).is_ok();
                let state = State {
                    reset: true,
                    ..State::default()
                };
                (state, Some(Damage { at: now, bytes }), moved)
            }
        };
        if let Some(d) = damage {
            eprintln!(
                "pernix: watch journal {}: {} damaged bytes moved aside",
                path.display(),
                d.bytes
            );
        }
        // A key whose stream was open when the daemon stopped was in use until then (F16).
        for k in state.keys.values_mut().filter(|k| k.live) {
            k.used = Some(now);
            k.live = false;
        }
        state.compact(now, keep);
        let mut base = 0;
        let journal = usable
            .then(|| {
                let mut j = Journal::open(path)?;
                base = j.rewrite(&state)?;
                Ok(j)
            })
            .and_then(|r: std::io::Result<Journal>| r.inspect_err(warn).ok());
        Watch {
            state,
            journal,
            path: path.to_path_buf(),
            damage,
            base,
            ..Watch::default()
        }
    }

    /// Journal damage found at load: when, and the bytes moved aside (system status).
    pub fn journal_damage(&self) -> Option<Damage> {
        self.damage
    }

    /// Key an ack caller resolves to (R2.2 order: pane key, pty id, handle); never creates one.
    pub fn ack_key(&self, k: KeyRef<'_>) -> Option<u32> {
        find(&self.state, handle_of(k.actor), k.pane, k.pty)
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Whether stream `sid` is registered (not replaced, stalled or closed).
    pub fn is_live(&self, sid: u64) -> bool {
        self.live.iter().any(|l| l.sid == sid)
    }

    /// Key of stream `sid`.
    pub fn key_of(&self, sid: u64) -> Option<u32> {
        self.sids.get(&sid).copied()
    }

    /// Journals `ops` (already in the fold). After a failed write the next flush rewrites the
    /// whole fold instead, so what the failed one held reaches disk.
    fn flush(&mut self, ops: &[Op<'_>]) {
        if ops.is_empty() && !self.dirty {
            return;
        }
        let Some(j) = &mut self.journal else { return };
        let r = if self.dirty {
            j.rewrite(&self.state).map(|n| self.base = n)
        } else {
            j.append(ops)
        };
        self.dirty = r.is_err();
        if let Err(e) = r {
            eprintln!("pernix: watch journal {}: {e}", self.path.display());
        }
    }

    /// Drops stream `sid` if its receiver is gone; `true` = dropped.
    fn drop_closed(&mut self, sid: u64) -> bool {
        let i = self
            .live
            .iter()
            .position(|l| l.sid == sid && l.tx.is_closed());
        i.map(|i| self.live.swap_remove(i)).is_some()
    }

    #[cfg(feature = "seams")]
    fn held(&mut self, t0: Instant) {
        self.max_hold = self.max_hold.max(t0.elapsed());
    }
    #[cfg(not(feature = "seams"))]
    fn held(&mut self, _t0: Instant) {}

    /// Design "Replay" step 1: resolve the key, apply args, journal, register the stream
    /// `Replaying` over the sorted candidates. Returns hello and state frames, or
    /// `Unavailable("entropy")` (nothing changed) when no stream id can be drawn.
    pub fn arm_begin(
        &mut self,
        k: KeyRef<'_>,
        a: &WatchArgs,
        ctx: &ArmCtx<'_>,
        tx: mpsc::Sender<Bytes>,
    ) -> Result<Armed, CoreError> {
        let t0 = Instant::now();
        let sid = loop {
            let s = random_sid(ctx.entropy).ok_or(CoreError::Unavailable("entropy"))?;
            if !self.sids.contains_key(&s) {
                break s;
            }
        };
        let now = ctx.now;
        let none = TermIndex::default();
        let (snap, terms) = ctx.orca.map_or((None, &none), |(s, t)| (Some(s), t));
        let mut ops = Vec::new();
        let h = handle_of(k.actor);
        let w = resolve(&mut self.state, h, k.pane, k.pty, k.wt, now, &mut ops);
        let mut first = Vec::with_capacity(4);
        first.push(frame!("hello", WatchHello { watch: sid }));

        // One live stream per key (R2.4): the reserved slot always takes `Replaced`.
        if let Some(i) = self.live.iter().position(|l| l.key == w) {
            let old = self.live.swap_remove(i);
            if let Some(p) = old.replaced {
                p.send(state_frame(&WatchState::Replaced));
            }
        }

        // Orphaned predecessor (gate C6): first arm of an agent key in a known worktree.
        let key = &self.state.keys[&w];
        if h.is_some()
            && key.used.is_none()
            && let Some(wt) = k.wt
        {
            let rows = snap.map_or(&[][..], |s| &s.terminals.rows[..]);
            let gone = |p: &Key| {
                !p.handles.iter().any(|h| terms.row(h.as_str()).is_some())
                    && !rows.iter().any(|t| {
                        p.pane.as_deref() == Some(&*t.pane_key)
                            || p.pty.is_some() && p.pty.as_deref() == t.pty_id.as_deref()
                    })
            };
            let live = &self.live;
            let pred = self
                .state
                .keys
                .iter()
                .filter(|&(&p, pk)| {
                    p != w
                        && !pk.human
                        && !pk.orphaned
                        && pk.wt.as_deref() == Some(wt)
                        && !live.iter().any(|l| l.key == p && !l.tx.is_closed())
                        && (!pk.items.is_empty() || !pk.threads.is_empty() || pk.board.is_some())
                        && gone(pk)
                })
                .max_by_key(|(_, pk)| pk.used.unwrap_or(pk.created))
                .map(|(&p, pk)| {
                    let mut sample: Vec<ItemId> = pk.items.keys().copied().collect();
                    sample.sort_unstable();
                    sample.truncate(5);
                    let st = WatchState::Resumed {
                        since: pk.used.unwrap_or(pk.created),
                        items: u32::try_from(pk.items.len()).unwrap_or(u32::MAX),
                        threads: u32::try_from(pk.threads.len()).unwrap_or(u32::MAX),
                        board: pk.board.is_some(),
                        sample: sample.into(),
                    };
                    (p, state_frame(&st))
                });
            if let Some((prev, f)) = pred {
                put(&mut self.state, &mut ops, Op::Succ { w, prev });
                first.push(f);
            }
        }

        // Arm args (R3.4-R3.6); an existing subscription keeps its start.
        let key = &self.state.keys[&w];
        let mut add: Vec<Op<'_>> = Vec::new();
        for &item in &a.items {
            if !key.items.contains_key(&item)
                && !add
                    .iter()
                    .any(|o| matches!(o, Op::Item { item: i, .. } if *i == item))
            {
                add.push(Op::Item { w, item, at: now });
            }
        }
        for &(item, th) in &a.threads {
            if !key.threads.iter().any(|t| t.0 == item && t.1 == th) {
                add.push(Op::Thread {
                    w,
                    item,
                    th,
                    at: now,
                });
            }
        }
        match &a.board {
            BoardArg::Keep => {}
            BoardArg::Clear if key.board.is_some() => add.push(Op::Board {
                w,
                q: None,
                at: now,
            }),
            BoardArg::Clear => {}
            BoardArg::Set(q) if key.board.as_ref().is_some_and(|b| b.0 == *q) => {}
            BoardArg::Set(q) => add.push(Op::Board {
                w,
                q: Some(q),
                at: now,
            }),
        }
        let types: Option<Vec<&str>> = match &a.mail {
            Some(MailFilter::Types(t)) => Some(t.iter().map(|s| &**s).collect()),
            _ => None,
        };
        if let Some(f) = &a.mail
            && key.mail.as_ref() != Some(f)
        {
            add.push(Op::Mail {
                w,
                types: types.as_deref(),
            });
        }
        add.push(Op::Used {
            w,
            at: now,
            live: true,
        });
        for op in add {
            put(&mut self.state, &mut ops, op);
        }

        // First mail arm: unread rows already in the window (R7.5, probe c).
        let key = &self.state.keys[&w];
        if let (Some(f), Some(s)) = (&key.mail, snap)
            && a.mail.is_some()
            && key.mail_done.is_empty()
            && key.pending.is_empty()
        {
            let unread: Vec<&Message> = s
                .inbox
                .rows
                .rows
                .iter()
                .filter(|m| {
                    m.read == Some(false)
                        && wants(f, &m.kind)
                        && m.to
                            .as_deref()
                            .is_some_and(|to| addressed(key, s, terms, to))
                })
                .collect();
            for m in unread {
                put(
                    &mut self.state,
                    &mut ops,
                    Op::Pend {
                        w,
                        m: view(m),
                        at: now,
                    },
                );
            }
        }

        let key = self.state.keys.get_mut(&w).expect("resolved key");
        if key.reset {
            key.reset = false;
            first.insert(1, state_frame(&WatchState::StateReset));
        }

        // Candidates (design "Replay" 1): subscriptions and board hits.
        let mut todo: Vec<ItemId> = key
            .items
            .keys()
            .copied()
            .chain(key.threads.iter().map(|t| t.0))
            .chain(key.hits.keys().copied())
            .collect();
        if let Some((q, s)) = &key.board
            && *s == now
        {
            // Board started by this arm: its start-millisecond events (`replays`).
            let ix = ctx.index;
            todo.extend(
                (0..ix.len())
                    .map(|i| ix.get(i))
                    .filter(|e| board::matches(ix, e, q))
                    .map(|e| e.id),
            );
        }
        todo.sort_unstable();
        todo.dedup();
        todo.retain(|i| !matches!(key.delivered.get(i), Some(Delivered::Complete)));

        self.flush(&ops);
        drop(ops);
        self.sids.insert(sid, w);
        let replaced = tx.clone().try_reserve_owned().ok();
        self.live.push(Live {
            key: w,
            sid,
            replaced,
            tx,
            mail: a.mail.is_some(),
            sent: VecDeque::with_capacity(SENT),
            mode: Mode::Replaying {
                todo: todo.into(),
                got: Vec::new(),
                held: Vec::new(),
            },
        });
        self.held(t0);
        Ok(Armed { sid, first })
    }

    /// Design "Replay" step 2: loads whole candidates until `budget` has passed; `true` = more left.
    pub fn arm_slice(
        &mut self,
        sid: u64,
        ctx: &ArmCtx<'_>,
        load: &mut dyn FnMut(ItemId) -> Option<Item>,
        budget: Duration,
    ) -> bool {
        let t0 = Instant::now();
        if self.drop_closed(sid) {
            return false;
        }
        let Some(live) = self.live.iter_mut().find(|l| l.sid == sid) else {
            return false;
        };
        let w = live.key;
        let Mode::Replaying { todo, got, held } = &mut live.mode else {
            return false;
        };
        let Some(key) = self.state.keys.get(&w) else {
            return false;
        };
        let mut done = Vec::new();
        let mut parts = Parts::default();
        while let Some(id) = todo.pop_front() {
            let e = ctx.index.index(id).map(|ix| ctx.index.get(ix));
            // An item gone from the index is skipped.
            if let (Some(item), Some(e)) = (load(id), e) {
                let n = got.len();
                for (ix, g) in events::groups(&item).into_iter().enumerate() {
                    let m = meta(&item, ix, g);
                    if replays(key, &m, ctx.index, e) && !held.iter().any(|x| x.1 == m.id) {
                        let v = events::view_in(&item, ix, g, 0, ctx.boot, &mut parts);
                        let f = ev_frame(ctx.boot, &v);
                        got.push((m.at, id, u32::try_from(ix).unwrap_or(u32::MAX), m.id, f));
                    }
                }
                // Terminal items take no writes (P2): nothing left to deliver, ever. Held
                // events of it (a close during replay) are still to deliver.
                if item.status.is_terminal()
                    && got.len() == n
                    && !held.iter().any(|x| x.1.item == id)
                {
                    done.push(id);
                }
            }
            if t0.elapsed() >= budget {
                break;
            }
        }
        let left = !todo.is_empty();
        let mut ops = Vec::with_capacity(done.len());
        for item in done {
            put(&mut self.state, &mut ops, Op::Done { w, item });
        }
        self.flush(&ops);
        self.held(t0);
        left
    }

    /// Design "Replay" step 3: replay (now-delivered dropped, sorted), held live frames, pending
    /// mail, gap; the stream turns `Streaming`.
    pub fn arm_finish(&mut self, sid: u64) -> Vec<Bytes> {
        let t0 = Instant::now();
        if self.drop_closed(sid) {
            return Vec::new();
        }
        let Some(live) = self.live.iter_mut().find(|l| l.sid == sid) else {
            return Vec::new();
        };
        let Mode::Replaying { mut got, held, .. } =
            std::mem::replace(&mut live.mode, Mode::Streaming)
        else {
            return Vec::new();
        };
        let Some(key) = self.state.keys.get_mut(&live.key) else {
            return Vec::new();
        };
        let fresh = |id: &EventIdent| !key.is_delivered(id.item, &id.key, id.group);
        got.sort_by_key(|g| (g.0, g.1, g.2));
        // Held frames join in event-time order (R5.1); the stable sort keeps ties in place.
        let mut all: Vec<(Millis, EventIdent, Bytes)> = got
            .into_iter()
            .map(|g| (g.0, g.3, g.4))
            .chain(held)
            .collect();
        all.retain(|g| fresh(&g.1));
        all.sort_by_key(|g| g.0);
        let mut out = Vec::with_capacity(all.len() + 1);
        for (_, id, f) in all {
            push_sent(&mut live.sent, id);
            out.push(f);
        }
        if live.mail {
            let mut p: Vec<_> = key.pending.iter().collect();
            p.sort_by_key(|m| m.sequence);
            out.extend(p.into_iter().map(|m| mail_frame(&m.view())));
            if key.gap {
                key.gap = false;
                out.push(state_frame(&WatchState::MailGap));
            }
        }
        self.held(t0);
        out
    }

    /// Auto-watch (design "Auto-watch", R3.1-R3.3, R3.7, Q1) for history `from..` of a saved command.
    pub fn auto(&mut self, item: &Item, from: usize, actor: &Actor, now: Millis) {
        let h = item.history.as_slice();
        if from >= h.len() {
            return;
        }
        let terms = Arc::clone(&self.terms);
        let agent = |r: ActorRef| match r {
            ActorRef::Agent(i) => item.actors.get(usize::from(i)).map(|a| a.handle),
            ActorRef::Human | ActorRef::System => None,
        };
        let at = |i: u16| item.actors.get(usize::from(i)).map(|a| a.handle);
        let mut ops = Vec::new();
        let mut sub = |state: &mut State, h: Option<Handle>| {
            let Some(h) = h else { return };
            let row = terms.row(h.as_str());
            let w = resolve(
                state,
                Some(h),
                row.map(|r| &*r.pane_key),
                row.and_then(|r| r.pty_id.as_deref()),
                row.map(|r| &*r.worktree_id),
                now,
                &mut ops,
            );
            if !state.keys[&w].items.contains_key(&item.id) {
                put(
                    state,
                    &mut ops,
                    Op::Item {
                        w,
                        item: item.id,
                        at: now,
                    },
                );
            }
        };
        if let Actor::Agent(a) = actor {
            sub(&mut self.state, Some(a.handle));
        }
        for ev in &h[from..] {
            match &ev.op {
                HOp::Assignee {
                    to: Assignee::Agent(i),
                    ..
                } => sub(&mut self.state, at(*i)),
                HOp::AssignmentStarted { index } => {
                    let a = item.assignments.get(usize::from(*index));
                    sub(&mut self.state, a.and_then(|a| at(a.actor)));
                }
                HOp::ThreadOpened { .. } | HOp::Post { .. } | HOp::ChangesRequested { .. } => {
                    if let Assignee::Agent(i) = item.assignee {
                        sub(&mut self.state, at(i));
                    }
                    if let Some(r) = item.review.rounds.last()
                        && r.verdict.is_none()
                    {
                        sub(&mut self.state, r.reviewer.and_then(agent));
                    }
                    if item.status == Status::Qa {
                        sub(&mut self.state, item.qa.case_author.and_then(agent));
                        sub(
                            &mut self.state,
                            item.qa.case_review.and_then(|c| agent(c.0)),
                        );
                        sub(
                            &mut self.state,
                            item.qa.runs.last().and_then(|r| agent(r.by)),
                        );
                    }
                }
                _ => {}
            }
        }
        self.flush(&ops);
    }

    /// Live dispatch of one published event (design "Match" 1-5, "Replay" boundary). No allocation
    /// for a `Streaming` stream; a full or closed channel drops the stream (R11.5).
    pub fn dispatch(&mut self, index: &Index, e: &Entry, m: &Meta, frame: &Bytes) {
        let state = &self.state;
        self.live.retain_mut(|l| {
            // A `Replaying` stream never sends, so a gone receiver is only seen here.
            if l.tx.is_closed() {
                return false;
            }
            let Some(k) = state.keys.get(&l.key) else {
                return false;
            };
            if l.sent.contains(&m.id) || !matches(k, m, index, e) {
                return true;
            }
            match &mut l.mode {
                Mode::Replaying { todo, got, held } => {
                    // Still in `todo` and subscribed: its slice loads it from disk with this
                    // event. A board match is no journaled hit while live, so it is held.
                    let slice_finds = todo.contains(&m.id.item)
                        && (subscribed(k, m) || k.board.as_ref().is_some_and(|b| b.1 == m.at));
                    if !slice_finds
                        && !got.iter().any(|g| g.3 == m.id)
                        && !held.iter().any(|x| x.1 == m.id)
                    {
                        held.push((m.at, m.id, frame.clone()));
                    }
                    true
                }
                Mode::Streaming => match l.tx.try_send(frame.clone()) {
                    Ok(()) => {
                        push_sent(&mut l.sent, m.id);
                        true
                    }
                    Err(_) => false,
                },
            }
        });
        // After the drops above: a stream that just stalled or closed missed this event too.
        self.board_hits(index, e, m);
    }

    /// Non-history line (dead-worker `attention`, Q7 a2): only `Streaming` streams whose key
    /// passes audience, not self and a subscription (item, thread or board now). No delivered
    /// check, no hit journal, no replay: a key without a live stream misses it.
    pub fn notice(&mut self, index: &Index, e: &Entry, m: &Meta, frame: &Bytes) {
        let state = &self.state;
        self.live.retain_mut(|l| {
            if l.tx.is_closed() {
                return false;
            }
            let Some(k) = state.keys.get(&l.key) else {
                return false;
            };
            if !matches!(l.mode, Mode::Streaming)
                || !for_key(k, m)
                || !(subscribed(k, m) || board_now(k, m, index, e))
            {
                return true;
            }
            l.tx.try_send(frame.clone()).is_ok()
        });
    }

    /// Board matches, live stream or not, journaled as hits (R3.5: match at event time); the
    /// ack removes a hit, so replay is the hits not yet delivered (Q2, R5.5).
    fn board_hits(&mut self, index: &Index, e: &Entry, m: &Meta) {
        let mut ops = std::mem::take(&mut self.hit_ops);
        ops.clear();
        for (&w, k) in &self.state.keys {
            if board_now(k, m, index, e)
                && for_key(k, m)
                && !k.is_delivered(m.id.item, &m.id.key, m.id.group)
            {
                ops.push(Op::Hit {
                    w,
                    item: m.id.item,
                    k: m.id.key,
                    g: m.id.group,
                });
            }
        }
        for op in &ops {
            self.state.apply(op);
        }
        self.flush(&ops);
        self.hit_ops = ops;
    }

    /// Merge brought history events `fresh` (`(ix, group)`) into `item`: a key holding it
    /// `Complete` gets them as `Fresh`, so only they replay (R5.4); O(fresh) per key.
    pub fn reopen(&mut self, item: &Item, fresh: &[(usize, u16)]) {
        let id = item.id;
        let h = item.history.as_slice();
        let mut ops = Vec::new();
        for (&w, k) in &self.state.keys {
            if matches!(
                k.delivered.get(&id),
                Some(Delivered::Complete | Delivered::Reopened(_))
            ) {
                for &(ix, g) in fresh {
                    if let Some(ev) = h.get(ix) {
                        ops.push(Op::Fresh {
                            w,
                            item: id,
                            k: ev.key,
                            g,
                        });
                    }
                }
            }
        }
        for op in &ops {
            self.state.apply(op);
        }
        self.flush(&ops);
    }

    /// Mail (design "Mail", R7) on an Orca change: handles seen on another terminal leave their
    /// old key, pending rows for mail keys, frames to live mail streams, gap flag. Keeps `terms`
    /// for auto-watch.
    pub fn mail(&mut self, snap: &Arc<Snapshot>, terms: &Arc<TermIndex>, now: Millis) {
        self.terms = Arc::clone(terms);
        self.close_moved(terms, now);
        let rows = &snap.inbox.rows.rows;
        let prev = self.newest;
        let newest = rows.iter().map(|m| m.sequence).max();
        if newest > prev {
            self.newest = newest;
        }
        // First read this boot: unread rows only (a restart must not replay taken mail).
        let fresh = |m: &Message| prev.map_or_else(|| m.read == Some(false), |p| m.sequence > p);
        let gap =
            prev.is_some_and(|p| rows.len() >= INBOX_LIMIT && rows.iter().all(|m| m.sequence > p));
        let mut hits: Vec<(u32, &Message)> = Vec::new();
        for (&w, k) in &mut self.state.keys {
            let Some(f) = &k.mail else { continue };
            for m in rows.iter().filter(|m| fresh(m)) {
                if wants(f, &m.kind)
                    && m.to
                        .as_deref()
                        .is_some_and(|to| addressed(k, snap, terms, to))
                    && !k.mail_done.contains_key(&m.id)
                    && !k.pending.iter().any(|p| p.id == m.id)
                {
                    hits.push((w, m));
                }
            }
            if gap {
                k.gap = true;
            }
        }
        let mut ops = Vec::with_capacity(hits.len());
        for &(w, m) in &hits {
            let op = Op::Pend {
                w,
                m: view(m),
                at: now,
            };
            put(&mut self.state, &mut ops, op);
        }
        self.flush(&ops);
        let state = &mut self.state;
        self.live.retain_mut(|l| {
            if !l.mail || !matches!(l.mode, Mode::Streaming) {
                return true;
            }
            let mut ok = hits
                .iter()
                .filter(|h| h.0 == l.key)
                .all(|h| l.tx.try_send(mail_frame(&view(h.1))).is_ok());
            if let Some(k) = state.keys.get_mut(&l.key)
                && ok
                && k.gap
            {
                k.gap = false;
                ok = l.tx.try_send(state_frame(&WatchState::MailGap)).is_ok();
            }
            ok
        });
    }

    /// Closes, for its key, every handle whose terminal row is now on another pane and pty
    /// (F13 owner interval): mail to it and events by it no longer count as this key's.
    fn close_moved(&mut self, terms: &TermIndex, now: Millis) {
        let mut ops = Vec::new();
        for (&w, k) in &self.state.keys {
            if k.human || k.pane.is_none() && k.pty.is_none() {
                continue;
            }
            for &h in &k.handles {
                let Some(row) = terms.row(h.as_str()) else {
                    continue;
                };
                let pane = k.pane.as_deref() == Some(&*row.pane_key);
                let pty = k.pty.is_some() && k.pty.as_deref() == row.pty_id.as_deref();
                if !pane && !pty {
                    ops.push(Op::Close { w, h, at: now });
                }
            }
        }
        for op in &ops {
            self.state.apply(op);
        }
        self.flush(&ops);
    }

    /// Records the CLI's ack (R5.3) for key `w`, the caller's verified key: event identities into
    /// delivered sets, mail ids out of pending. A sid of another key is `NoWatch` (the sid is the
    /// capability). `keep` = items whose records stay, for compaction.
    pub fn ack(
        &mut self,
        w: u32,
        a: &WatchAck<'_>,
        now: Millis,
        keep: impl Fn(ItemId) -> bool,
    ) -> Result<(), CoreError> {
        if self.sids.get(&a.watch) != Some(&w) || !self.state.keys.contains_key(&w) {
            return Err(CoreError::NoWatch);
        }
        let mut ops = Vec::new();
        for id in a.events.iter() {
            if !self.state.keys[&w].is_delivered(id.item, &id.key, id.group) {
                let op = Op::Ack {
                    w,
                    item: id.item,
                    k: id.key,
                    g: id.group,
                };
                put(&mut self.state, &mut ops, op);
            }
        }
        for id in a.mail.iter().map(|m| &**m) {
            let k = &self.state.keys[&w];
            if !k.mail_done.contains_key(id) || k.pending.iter().any(|p| *p.id == *id) {
                put(&mut self.state, &mut ops, Op::Mack { w, id, at: now });
            }
        }
        self.flush(&ops);
        drop(ops);
        if std::fs::metadata(&self.path).is_ok_and(|m| compact_due(m.len(), self.base)) {
            self.compact(now, keep);
        }
        Ok(())
    }

    /// Test seam: the next journal append fails mid-line.
    #[cfg(feature = "seams")]
    pub fn fail_next_append(&mut self) {
        if let Some(j) = &mut self.journal {
            j.fail_next_append();
        }
    }

    /// Retention and rewrite; a key with a live stream is used now, so never dropped (F16).
    #[cfg(feature = "seams")]
    pub fn compact_now(&mut self, now: Millis, keep: impl Fn(ItemId) -> bool) {
        self.compact(now, keep);
    }

    fn compact(&mut self, now: Millis, keep: impl Fn(ItemId) -> bool) {
        for k in self.state.keys.values_mut() {
            k.live = false;
        }
        for l in &self.live {
            let op = Op::Used {
                w: l.key,
                at: now,
                live: true,
            };
            self.state.apply(&op);
        }
        self.state.compact(now, keep);
        if let Some(j) = &mut self.journal {
            match j.rewrite(&self.state) {
                Ok(n) => {
                    self.base = n;
                    self.dirty = false;
                }
                Err(e) => {
                    self.dirty = true;
                    eprintln!("pernix: watch journal {}: {e}", self.path.display());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn compact_due_doubles() {
        use super::{COMPACT_AT, compact_due};
        assert!(!compact_due(COMPACT_AT, 0));
        assert!(compact_due(COMPACT_AT + 1, 0));
        // A fold past 8 MiB does not rewrite on every ack.
        assert!(!compact_due(COMPACT_AT + 1, COMPACT_AT));
        assert!(compact_due(2 * COMPACT_AT + 1, COMPACT_AT));
    }
}
