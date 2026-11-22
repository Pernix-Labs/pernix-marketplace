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

use crate::board;
use crate::core::CoreError;
use crate::events::{self, ActorKey, Audience, Meta, Parts};
use crate::journal::{Delivered, Journal, Key, MailFilter, Op, State};
use crate::verify::TermIndex;

/// Frames a stream channel holds before the stream counts as stalled and is dropped (R11.5).
pub const CHANNEL: usize = 64;
/// Time after which an `arm_slice` stops, after the item that crossed it (gate C2).
pub const SLICE: Duration = Duration::from_millis(4);
/// Recently sent identities per stream (two clones publish one identity twice, R5.4).
const SENT: usize = 256;
/// T0 inbox read size (`{"limit":10}`).
const INBOX_LIMIT: usize = 10;
/// Journal size that triggers compaction after an ack.
const COMPACT_AT: u64 = 8 << 20;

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
        held: Vec<(EventIdent, Bytes)>,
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
}

#[derive(Default)]
pub struct Watch {
    state: State,
    journal: Option<Journal>,
    path: PathBuf,
    live: Vec<Live>,
    /// Every stream id handed out this boot -> its key (acks of a replaced stream still count).
    sids: HashMap<u64, u32>,
    next_sid: u64,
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

/// `Meta` of history event `ix`, as `EventLog::append` builds it.
pub fn meta(item: &Item, ix: usize) -> Meta {
    let ev = &item.history.as_slice()[ix];
    Meta {
        id: EventIdent {
            item: item.id,
            key: ev.key,
            group: events::group(item, ix),
        },
        actor: events::actor_key(item, ev.actor),
        thread: events::thread(&ev.op),
        audience: events::audience(item, ix),
        at: ev.at,
    }
}

/// Design "Match" 1-4: audience, not self, a subscription started by `m.at`, not delivered.
pub fn matches(k: &Key, m: &Meta, index: &Index, e: &Entry) -> bool {
    if m.audience != Audience::All {
        return false;
    }
    match m.actor {
        ActorKey::Agent(h) if k.handles.contains(&h) => return false,
        ActorKey::Human if k.human => return false,
        _ => {}
    }
    let item = m.id.item;
    let sub = k.items.get(&item).is_some_and(|s| *s <= m.at)
        || m.thread.is_some_and(|t| {
            k.threads
                .iter()
                .any(|x| x.0 == item && x.1 == t && x.2 <= m.at)
        })
        || k.board
            .as_ref()
            .is_some_and(|(q, s)| *s <= m.at && board::matches(index, e, q));
    sub && !k.is_delivered(item, &m.id.key, m.id.group)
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

/// Watcher key resolver (design "Watcher key", DW4): pane key, then pty id, then handle whose
/// stored pane/pty are absent or equal. `h: None` = the human key.
fn resolve<'a>(
    state: &mut State,
    h: Option<Handle>,
    pane: Option<&'a str>,
    pty: Option<&'a str>,
    wt: Option<&'a str>,
    at: Millis,
    ops: &mut Vec<Op<'a>>,
) -> u32 {
    let Some(h) = h else {
        if let Some((&w, _)) = state.keys.iter().find(|(_, k)| k.human) {
            return w;
        }
        let w = state.next_key();
        let op = Op::Key {
            w,
            pane: None,
            pty: None,
            h: None,
            wt: None,
            human: true,
            at,
        };
        put(state, ops, op);
        return w;
    };
    let same = |a: Option<&str>, b: &Option<Box<str>>| a.is_some() && a == b.as_deref();
    let fits =
        |a: Option<&str>, b: &Option<Box<str>>| a.is_none() || b.is_none() || a == b.as_deref();
    let agents = || state.keys.iter().filter(|(_, k)| !k.human);
    let found = agents()
        .find(|(_, k)| same(pane, &k.pane))
        .or_else(|| agents().find(|(_, k)| same(pty, &k.pty)))
        .or_else(|| {
            agents()
                .find(|(_, k)| k.handles.contains(&h) && fits(pane, &k.pane) && fits(pty, &k.pty))
        })
        .map(|(&w, k)| (w, k));
    match found {
        Some((w, k)) => {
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
                put(state, ops, Op::Handle { w, h });
            }
            w
        }
        None => {
            let w = state.next_key();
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
            w
        }
    }
}

impl Watch {
    /// Loads `path` (journal fold), compacts it with `keep` = items still in the index, rewrites it.
    pub fn load(path: &Path, now: Millis, keep: impl Fn(ItemId) -> bool) -> Watch {
        let (mut state, loaded) = match Journal::load(path, now) {
            Ok((s, _)) => (s, true),
            Err(e) => {
                eprintln!("pernix: watch journal {}: {e}", path.display());
                (State::default(), false)
            }
        };
        state.compact(now, keep);
        let journal = Journal::open(path).and_then(|mut j| {
            // An unreadable journal is never overwritten.
            if loaded {
                j.rewrite(&state)?;
            }
            Ok(j)
        });
        let journal = journal
            .map_err(|e| eprintln!("pernix: watch journal {}: {e}", path.display()))
            .ok();
        Watch {
            state,
            journal,
            path: path.to_path_buf(),
            next_sid: u64::try_from(now.0).unwrap_or(0) << 16,
            ..Watch::default()
        }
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

    fn flush(&mut self, ops: &[Op<'_>]) {
        if ops.is_empty() {
            return;
        }
        if let Some(j) = &mut self.journal
            && let Err(e) = j.append(ops)
        {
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
    /// `Replaying` over the sorted candidates. Returns hello and state frames.
    pub fn arm_begin(
        &mut self,
        k: KeyRef<'_>,
        a: &WatchArgs,
        ctx: &ArmCtx<'_>,
        tx: mpsc::Sender<Bytes>,
    ) -> Armed {
        let t0 = Instant::now();
        let now = ctx.now;
        let none = TermIndex::default();
        let (snap, terms) = ctx.orca.map_or((None, &none), |(s, t)| (Some(s), t));
        let mut ops = Vec::new();
        let h = match k.actor {
            Actor::Agent(a) => Some(a.handle),
            Actor::Human | Actor::System => None,
        };
        let w = resolve(&mut self.state, h, k.pane, k.pty, k.wt, now, &mut ops);
        let mut first = Vec::with_capacity(4);
        let sid = self.next_sid;
        self.next_sid += 1;
        first.push(frame!("hello", WatchHello { watch: sid }));

        // One live stream per key (R2.4).
        if let Some(i) = self.live.iter().position(|l| l.key == w) {
            let old = self.live.swap_remove(i);
            let _ = old.tx.try_send(state_frame(&WatchState::Replaced));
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
        add.push(Op::Used { w, at: now });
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
                put(&mut self.state, &mut ops, Op::Pend { w, m: view(m) });
            }
        }

        let key = self.state.keys.get_mut(&w).expect("resolved key");
        if key.reset {
            key.reset = false;
            first.insert(1, state_frame(&WatchState::StateReset));
        }

        // Candidates (design "Replay" 1).
        let mut todo: Vec<ItemId> = key
            .items
            .keys()
            .copied()
            .chain(key.threads.iter().map(|t| t.0))
            .collect();
        if let Some((q, _)) = &key.board {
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
        self.live.push(Live {
            key: w,
            sid,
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
        Armed { sid, first }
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
        let Mode::Replaying { todo, got, .. } = &mut live.mode else {
            return false;
        };
        let Some(key) = self.state.keys.get(&w) else {
            return false;
        };
        let mut done = Vec::new();
        let mut parts = Parts::default();
        while let Some(id) = todo.pop_front() {
            let e = ctx.index.index(id).map(|ix| ctx.index.get(ix));
            if let (Some(item), Some(e)) = (load(id), e) {
                let n = got.len();
                for ix in 0..item.history.len() {
                    let m = meta(&item, ix);
                    if matches(key, &m, ctx.index, e) {
                        let v = events::view(&item, ix, 0, ctx.boot, &mut parts);
                        let f = ev_frame(ctx.boot, &v);
                        got.push((m.at, id, u32::try_from(ix).unwrap_or(u32::MAX), m.id, f));
                    }
                }
                // Terminal items take no writes (P2): nothing left to deliver, ever.
                if item.status.is_terminal() && got.len() == n {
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
        got.retain(|g| fresh(&g.3));
        got.sort_by_key(|g| (g.0, g.1, g.2));
        let mut out = Vec::with_capacity(got.len() + held.len() + 1);
        for g in got {
            push_sent(&mut live.sent, g.3);
            out.push(g.4);
        }
        for (id, f) in held {
            if fresh(&id) {
                push_sent(&mut live.sent, id);
                out.push(f);
            }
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
                    // Still in `todo`: its slice loads it from disk with this event.
                    if !todo.contains(&m.id.item)
                        && !got.iter().any(|g| g.3 == m.id)
                        && !held.iter().any(|x| x.0 == m.id)
                    {
                        held.push((m.id, frame.clone()));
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
    }

    /// Mail (design "Mail", R7) on an Orca change: pending rows for mail keys, frames to live mail
    /// streams, gap flag. Keeps `terms` for auto-watch.
    pub fn mail(&mut self, snap: &Arc<Snapshot>, terms: &Arc<TermIndex>) {
        self.terms = Arc::clone(terms);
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
            put(&mut self.state, &mut ops, Op::Pend { w, m: view(m) });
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

    /// Records the CLI's ack (R5.3): event identities into delivered sets, mail ids out of pending.
    /// `keep` = items still in the index, for compaction past 8 MiB.
    pub fn ack(
        &mut self,
        a: &WatchAck<'_>,
        now: Millis,
        keep: impl Fn(ItemId) -> bool,
    ) -> Result<(), CoreError> {
        let w = *self.sids.get(&a.watch).ok_or(CoreError::NoWatch)?;
        if !self.state.keys.contains_key(&w) {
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
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() > COMPACT_AT) {
            self.state.compact(now, keep);
            if let Some(j) = &mut self.journal
                && let Err(e) = j.rewrite(&self.state)
            {
                eprintln!("pernix: watch journal {}: {e}", self.path.display());
            }
        }
        Ok(())
    }
}
