//! Watch registry inside `Core` (design DW1-DW4, DW11, "Algorithms"): watcher keys,
//! subscriptions, self-exclusion, delivered sets, replay in bounded slices, drains, and the
//! doorbell cycle per key (doorbell design "Doorbell state machine", "Mailbox").

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use pernix_model::text::{parse_dispatch_id, parse_idem_key, parse_project_key};
use pernix_model::wire::{
    ActorView, AgentWait, BoardQuery, EventDetail, EventId, EventIdent, EventKind, EventView,
    ForemanState, MessageEvent, NewsEvent, NewsRole, PauseBy, PauseEvent, ProjectPauseChange,
    UPGRADE_NEWS, WatchAck, WatchHello, WatchState,
};
use pernix_model::{
    Actor, ActorRef, Assignee, Channel, FlagReason, Handle, IdemKey, Item, ItemId, MessageId,
    Millis, MissingExperts, Op as HOp, ProjectKey, Status,
};
use pernix_orca::bell::{Code, Mailbox, Outcome, Ring};
use pernix_orca::{Snapshot, Worker};
use pernix_store::{Entry, Index, StoreError};
use tokio::sync::{Notify, mpsc};

use crate::Entropy;
use crate::board;
use crate::core::CoreError;
use crate::events::{self, ActorKey, Audience, Meta, Parts, To};
use crate::journal::{Bell, Damage, Delivered, Journal, Key, Op, Out, RETRIES, State};
use crate::liveness;
use crate::pause::LineBell;
use crate::verify::TermIndex;

/// Item of a foreman-message, pause-line or upgrade-line event, never issued: a message event's
/// key is the message id and its group 0 for the message, `n` for its n-th answer
/// (foreman-messages C3); a pause line's key is `pz<i>`, group 0 (pause-agents C5); an
/// upgrade line's is `up<n>`, group 0.
pub const NO_ITEM: ItemId = ItemId::from_raw([0; 5]);

/// Stream channel capacity: 64 frames before the stream counts as stalled and is dropped
/// (R11.5), plus one slot reserved at arm for `Replaced` (R2.4).
pub const CHANNEL: usize = 65;
/// Time after which an `arm_slice` stops, after the item that crossed it (gate C2).
pub const SLICE: Duration = Duration::from_millis(4);
/// Recently sent identities per stream (two clones publish one identity twice, R5.4).
const SENT: usize = 256;
/// Journal size that triggers compaction after an ack (or twice the last compacted size).
const COMPACT_AT: u64 = 8 << 20;
/// Doorbell settle delay after a cycle starts (R1.1).
const SETTLE: i64 = 2_000;
/// Doorbell spacing per key, any cause (R4.1).
const SPACING: i64 = 60_000;
/// Re-ring after an outstanding doorbell (R4.2).
const RERING: i64 = 30 * 60_000;
/// No send accepted for this long since the first that was not: the agent counts as not reached.
const UNREACHED: i64 = 15 * 60_000;
/// `Bell.owed` cap (DB7): past it the cycle is `blind`.
const OWED: usize = 64;
/// Distinct mailboxes one cycle may ring (R1-F2): bounds a flapping mailbox to 2 sends each.
const MAILBOXES: usize = 4;

/// Worker states that mean the dispatch is over (DA1): never rung (F8). Orca 1.4.285 also
/// settles a dispatch as `circuit_broken` and a terminal as `reclaimable`, `release_pending` or
/// `release_unknown` (its worker-list `terminalState`).
pub const SETTLED: [&str; 14] = [
    "succeeded",
    "completed",
    "failed",
    "stopped",
    "cancelled",
    "exited",
    "released",
    "abandoned",
    "lost",
    "gone",
    "circuit_broken",
    "reclaimable",
    "release_pending",
    "release_unknown",
];
/// Worker states known to be live (DA1): rung without a log line. Orca 1.4.285 adds dispatch
/// `pending`, terminal `active` and `retained` (a worker without an owned worktree, such as
/// `--worktree current`), liveness `unverifiable` and outcome `finished_unverified`.
pub const KNOWN_LIVE: [&str; 13] = [
    "ready",
    "starting",
    "outcome_unknown",
    "in_progress",
    "dispatched",
    "live",
    "working",
    "idle",
    "pending",
    "active",
    "retained",
    "unverifiable",
    "finished_unverified",
];

/// Why a key has no doorbell mailbox now (R2.4, R2.5): the cycle stays un-rung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoMail {
    NoRow,
    OrcaDown,
    InactiveWorker,
}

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
    /// `drain=1`: the stream ends after the replay with `caught-up` (doorbell R5.3).
    pub drain: bool,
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
        /// Candidates that failed to load, and whether the load found them corrupt.
        lost: Vec<(ItemId, bool)>,
    },
    Streaming,
}

struct Live {
    key: u32,
    sid: u64,
    /// `ArmCtx.{boot, now}` of the latest arm step (note frames, drain end).
    boot: u64,
    at: Millis,
    tx: mpsc::Sender<Bytes>,
    drain: bool,
    /// `foreman` with the terms of the arm, then of each Orca change.
    foreman: bool,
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
    /// Every event of every unfinished foreman message (foreman-messages C3).
    messages: Vec<Got3>,
    /// The last pause or resume of each project (pause-agents C5).
    pauses: Vec<PauseLine>,
    /// Open assignment handles of each paused project, set by Core (pause-agents C5).
    pause_audience: HashMap<ProjectKey, Vec<Handle>>,
    /// Upgrade lines with a stored first start, `got.0`.
    news: Vec<(NewsRole, Got3)>,
    /// Handles of every open assignment, set by Core.
    owners: Vec<Handle>,
    /// Line frame of each current agent wait by item and `wt-` key, set by Core from its
    /// `Waits` (wait-permission D17, D18); `None` until Orca was first read up.
    waits: Option<HashMap<(ItemId, IdemKey), Bytes>>,
    /// Every stream id handed out this boot -> its key and whether it was a drain (acks of a
    /// replaced stream still count).
    sids: HashMap<u64, (u32, bool)>,
    /// What load moved aside (system status).
    damage: Option<Damage>,
    /// Journal size after the last compaction.
    base: u64,
    /// The last journal write failed: the next flush rewrites the fold.
    dirty: bool,
    /// Reused `board_hits` op buffer (no allocation per dispatch once grown).
    hit_ops: Vec<Op<'static>>,
    terms: Arc<TermIndex>,
    /// Last Orca snapshot (`orca`), for doorbell mailboxes.
    snap: Option<Arc<Snapshot>>,
    /// Orca was up at the last `orca` (else `NoMail::OrcaDown`).
    up: bool,
    /// Notified when the next doorbell or quiet check may have moved earlier (DB9).
    bell_wake: Arc<Notify>,
    /// Unknown worker state values already logged this boot (DA1).
    logged: Vec<Box<str>>,
    /// The repo-at-cwd refusal was logged this boot.
    root_logged: bool,
    /// Why the last `bell_job` returned nothing, and the key it names (B1 lane log).
    idle: (&'static str, Option<u32>),
    /// Longest single `arm_*` step (gate C2 perf test).
    #[cfg(feature = "seams")]
    pub max_hold: Duration,
    /// Test seam (B1): `bell_wake` is never notified.
    #[cfg(feature = "seams")]
    pub mute_wake: bool,
    /// Test seam (B1): the next ring `bell_job` would take is skipped, returning nothing.
    #[cfg(feature = "seams")]
    pub skip_job: bool,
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

/// Design "Match" 1 and 2: audience, not self (handles owned at `m.at`). A wait line reaches
/// foreman keys only (wait-permission R9.4).
fn for_key(k: &Key, m: &Meta, terms: &TermIndex) -> bool {
    let audience = match m.audience {
        Audience::All => true,
        Audience::Foreman | Audience::Only(To::Foreman) => foreman(k, terms),
        Audience::Only(To::Coordinator(h)) => {
            // Stored under his first handle; Orca may have given him a new one since.
            let now = terms.ids().handles(h.as_str(), terms);
            k.owned(h, m.at) || k.handles.iter().any(|x| now.contains(x))
        }
        Audience::Author(_) => false,
    };
    audience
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
pub fn matches(k: &Key, m: &Meta, index: &Index, e: &Entry, terms: &TermIndex) -> bool {
    for_key(k, m, terms)
        && (subscribed(k, m) || board_now(k, m, index, e))
        && !k.is_delivered(m.id.item, &m.id.key, m.id.group)
}

/// `matches` for replay: the board part is the journaled hits, not the entry now (R3.5). An
/// event in the board start's own millisecond came before the key could record it: it matches
/// by the entry at that arm.
fn replays(k: &Key, m: &Meta, index: &Index, e: &Entry, terms: &TermIndex) -> bool {
    let (item, key, g) = (m.id.item, &m.id.key, m.id.group);
    let at_start = || {
        k.board
            .as_ref()
            .is_some_and(|(q, s)| *s == m.at && board::matches(index, e, q))
    };
    for_key(k, m, terms)
        && (subscribed(k, m) || k.is_hit(item, key, g) || at_start())
        && !k.is_delivered(item, key, g)
}

fn push_sent(sent: &mut VecDeque<EventIdent>, id: EventIdent) {
    if sent.len() == SENT {
        sent.pop_front();
    }
    sent.push_back(id);
}

/// A stream that ended without `Replaced` (closed, stalled, drain end): what it owes (R1.3).
struct Gone {
    key: u32,
    sent: VecDeque<EventIdent>,
    /// Dropped mid-replay with candidates or collected frames left: owed set unknown.
    partial: bool,
}

impl Gone {
    fn of(l: &mut Live) -> Gone {
        let partial = match &l.mode {
            Mode::Replaying {
                todo, got, held, ..
            } => !todo.is_empty() || !got.is_empty() || !held.is_empty(),
            Mode::Streaming => false,
        };
        Gone {
            key: l.key,
            sent: std::mem::take(&mut l.sent),
            partial,
        }
    }
}

/// Opens a doorbell cycle at `now` when none is open (`bell` op); `true` = opened.
fn start_cycle(b: &mut Bell, w: u32, now: Millis, ops: &mut Vec<Op<'_>>) -> bool {
    if b.since.is_some() {
        return false;
    }
    *b = Bell {
        since: Some(now),
        inflight: b.inflight,
        owed: std::mem::take(&mut b.owed),
        ..Bell::default()
    };
    ops.push(Op::Bell { w, at: now });
    true
}

/// Restarts the open cycle's send budget (R3-2); R4.1 spacing still bounds it. Journaled as
/// `quiet` + `bell`, which replay to the same reset.
fn rearm(k: &mut Key, w: u32, ops: &mut Vec<Op<'_>>) {
    let b = &mut k.bell;
    let Some(since) = b.since else { return };
    *b = Bell {
        since: b.since,
        events: b.events,
        owed: std::mem::take(&mut b.owed),
        blind: b.blind,
        over: b.over,
        failing: b.failing,
        told: b.told,
        ..Bell::default()
    };
    ops.push(Op::Quiet { w, at: k.last_ring });
    ops.push(Op::Bell { w, at: since });
}

/// Owes `id` to key `w`, which has no live stream (R1.1, DB7); `true` = a cycle opened.
fn owe(k: &mut Key, w: u32, id: EventIdent, now: Millis, ops: &mut Vec<Op<'_>>) -> bool {
    let b = &mut k.bell;
    let mut opened = start_cycle(b, w, now, ops);
    // Nothing is sent to a mailbox Orca does not know, so no send restarts the run after an arm.
    if b.out == Some(Out::NotFound) {
        b.failing = b.failing.or(Some(now));
    }
    if b.owed.contains(&id) {
        return opened;
    }
    // A new event after a send Orca did not confirm (timeout, failure) restarts the cycle's
    // send budget: the ring may never have arrived (R3-2). During a send `fold_bell` does it.
    if b.inflight {
        b.fresh = true;
    } else if b.out == Some(Out::Unknown) {
        rearm(k, w, ops);
        opened = true;
    }
    let b = &mut k.bell;
    b.events = b.events.saturating_add(1);
    if b.owed.len() >= OWED {
        b.blind = true;
        b.over = true;
    } else {
        if b.owed.capacity() == 0 {
            b.owed.reserve_exact(OWED);
        }
        b.owed.push(id);
    }
    opened
}

/// Earliest time key bell `b` may send (R1.1, R4.1, R4.2); `None` = nothing to send until an
/// owe, an ack or an Orca change. `sends == 0` with a `to` = an Orca change moved the mailbox.
fn due(k: &Key) -> Option<Millis> {
    let b = &k.bell;
    let since = b.since?;
    if b.inflight || b.park {
        return None;
    }
    // R4.1 from the key's last send, of this cycle or an earlier one (R1-F1).
    let spaced = k.last_ring.map(|l| Millis(l.0.saturating_add(SPACING)));
    let Some(sent) = b.sent_at else {
        let settle = Millis(since.0.saturating_add(SETTLE));
        return Some(spaced.map_or(settle, |s| s.max(settle)));
    };
    let spaced = spaced.unwrap_or_else(|| Millis(sent.0.saturating_add(SPACING)));
    if b.out == Some(Out::Unknown) {
        // Tried again until Orca answers or the agent drains: 1, 2, 4, 8, then every 16 min.
        let wait = SPACING << b.fails.saturating_sub(1);
        return Some(spaced.max(Millis(sent.0.saturating_add(wait))));
    }
    if b.sends == 0 {
        return Some(spaced);
    }
    if b.out == Some(Out::NotFound) || b.rerung || b.sends >= 2 {
        return None;
    }
    Some(
        b.first_at
            .map_or(spaced, |f| spaced.max(Millis(f.0.saturating_add(RERING)))),
    )
}

/// When the failing run of `b` reached `UNREACHED`, if it has by `now`.
fn unreached(b: &Bell, now: Millis) -> Option<Millis> {
    b.since?;
    let at = Millis(b.failing?.0.saturating_add(UNREACHED));
    (now >= at).then_some(at)
}

/// Logs an unreached agent once per failing run: the only trace of one with no open assignment,
/// as no item can show its flag.
fn tell(b: &mut Bell, w: u32, now: Millis) {
    if unreached(b, now).is_some() && !std::mem::replace(&mut b.told, true) {
        eprintln!("pernixd: doorbell w{w}: no send accepted for 15 min");
    }
}

/// Whether `b` may ring `mb` at `now` (design "eligible"; spacing is `due`'s).
fn eligible(b: &Bell, mb: &Mailbox, now: Millis) -> bool {
    // Per mailbox this cycle, also after it flapped away and back (R3.3, R4.3, R1-F2).
    let spent = match b.tried.iter().find(|t| t.0 == *mb) {
        Some(t) => t.1 >= 2 || t.2,
        None => b.tried.len() >= MAILBOXES,
    };
    // A failed send holds back nothing but `due`'s wait.
    let same = b.to.as_ref() == Some(mb) && b.out != Some(Out::Unknown);
    !spent
        && !(same
            && (b.sends >= 2
                || b.out == Some(Out::NotFound)
                || b.rerung
                || b.first_at
                    .is_some_and(|f| now.0 < f.0.saturating_add(RERING))))
}

/// Logs an unknown worker state once per distinct value per boot (DA1); `true` = logged now.
fn log_unknown(seen: &mut Vec<Box<str>>, field: &str, value: &str) -> bool {
    let plain = (1..=32).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    let v = if plain { value } else { "?" };
    if seen.iter().any(|s| &**s == v) {
        return false;
    }
    eprintln!("pernixd: doorbell: unknown worker state {field}={v}");
    seen.push(v.into());
    true
}

/// The doorbell mailbox of key `k` (design "Mailbox" steps 1-5). Never `dispatch:`.
pub fn mailbox(k: &Key, snap: &Snapshot, terms: &TermIndex) -> Result<Mailbox, NoMail> {
    mailbox_with(k, snap, terms, &mut |_, _| {})
}

/// `mailbox`; `unknown(field, value)` for a worker state in neither `SETTLED` nor `KNOWN_LIVE`.
fn mailbox_with(
    k: &Key,
    snap: &Snapshot,
    terms: &TermIndex,
    unknown: &mut dyn FnMut(&'static str, &str),
) -> Result<Mailbox, NoMail> {
    // 0: a cut read without the newest handle cannot tell; keep this cycle's choice, neither
    // moved to an older handle nor dropped (orca-reader R4.5). Omitted other hosts cannot hide a
    // key's handle: keys are local callers (P104 D1).
    if crate::verify::cut(snap)
        && let Some(newest) = k.joined.iter().max_by_key(|j| j.1)
        && terms.row(newest.0.as_str()).is_none()
    {
        return k.bell.to.clone().ok_or(NoMail::NoRow);
    }
    // 1: the key's current handle, latest joined; a key without pane and pty takes any row.
    let h = k
        .joined
        .iter()
        .filter(|(h, _)| {
            terms
                .at(h.as_str())
                .is_some_and(|r| match (&k.pane, &k.pty) {
                    (None, None) => true,
                    (pane, pty) => {
                        pane.as_deref() == Some(&*r.pane_key)
                            || pty.is_some() && pty.as_deref() == r.pty_id.as_deref()
                    }
                })
        })
        .max_by_key(|j| j.1)
        .map(|j| j.0)
        .ok_or(NoMail::NoRow)?;
    // The row's handle now: a changed agent rings on its current terminal (R2.1).
    let h = h.as_str();
    let cur = &*terms.at(h).ok_or(NoMail::NoRow)?.handle;
    // 2: coordinator of a run; several -> the last in snapshot order.
    if let Some(r) = snap
        .runs
        .rows
        .iter()
        .rfind(|r| r.coordinator_handle.as_deref() == Some(cur))
    {
        return Mailbox::run(&r.id).ok_or(NoMail::NoRow);
    }
    let hs = terms.ids().handles(h, terms);
    // A run still bound to another handle of the agent: the current terminal, before the worker
    // rows (design, doorbell step 4).
    if snap.runs.rows.iter().any(|r| {
        r.coordinator_handle
            .as_deref()
            .is_some_and(|c| hs.iter().any(|x| x.as_str() == c))
    }) {
        return Mailbox::term(cur).ok_or(NoMail::NoRow);
    }
    // 3: a worker terminal is rung only while some dispatch on it is not settled (DA1). Rows of
    // any handle of the agent count.
    let mut rows = snap
        .workers
        .rows
        .iter()
        .filter(|w| {
            w.terminal_handle
                .as_deref()
                .is_some_and(|t| hs.iter().any(|x| x.as_str() == t))
        })
        .peekable();
    if rows.peek().is_some() {
        let mut active = false;
        for w in rows {
            if over(w) {
                continue;
            }
            active = true;
            for (f, v) in states(w).filter(|(_, v)| !KNOWN_LIVE.contains(v)) {
                unknown(f, v);
            }
        }
        if !active {
            return Err(NoMail::InactiveWorker);
        }
    }
    // 4: a coordinator-less active worker or a plain agent terminal: the bare handle.
    Mailbox::term(cur).ok_or(NoMail::NoRow)
}

/// The state fields Orca sent for worker `w`, with their names.
fn states(w: &Worker) -> impl Iterator<Item = (&'static str, &str)> {
    [
        ("dispatch_status", &w.dispatch_status),
        ("outcome", &w.outcome),
        ("terminal_state", &w.terminal_state),
        ("liveness", &w.liveness),
    ]
    .into_iter()
    .filter_map(|(f, v)| Some((f, v.as_deref()?)))
}

/// Whether the dispatch of worker `w` is over: any state field is in [`SETTLED`].
pub(crate) fn over(w: &Worker) -> bool {
    states(w).any(|(_, v)| SETTLED.contains(&v))
}

/// Whether key `k`, with `mailbox` answer `mb`, is a settled worker. One whose terminal row is
/// gone has no mailbox to say so: its newest handle's worker rows do, unless it coordinates a run
/// or is rung on another mailbox, such as an older handle still listed.
fn settled(k: &Key, snap: &Snapshot, mb: &Result<Mailbox, NoMail>) -> bool {
    if *mb == Err(NoMail::InactiveWorker) {
        return true;
    }
    let Some((h, _)) = k.joined.iter().max_by_key(|j| j.1) else {
        return false;
    };
    if mb
        .as_ref()
        .is_ok_and(|m| Some(m) != Mailbox::term(h.as_str()).as_ref())
    {
        return false;
    }
    let on = |t: &Option<Box<str>>| t.as_deref() == Some(h.as_str());
    let mut rows = snap.workers.rows.iter().filter(|w| on(&w.terminal_handle));
    !snap.runs.rows.iter().any(|r| on(&r.coordinator_handle))
        && rows.next().is_some_and(over)
        && rows.all(over)
}

/// The attention frame of a journaled note (DB6), rebuilt as `liveness::attention_frame` made it.
fn note_frame(boot: u64, item: ItemId, k: IdemKey, g: u16, at: Millis) -> Option<Got3> {
    let d = parse_dispatch_id(k.as_str()).ok()?;
    [
        FlagReason::TerminalGone,
        FlagReason::DispatchFailed,
        FlagReason::DispatchLost,
    ]
    .into_iter()
    .filter_map(|r| liveness::attention_frame(boot, item, r, &d, at))
    .find(|(m, _)| m.id.group == g)
    .map(|(m, f)| (at, m.id, f))
}

/// The foreman's watch line for a new wait (wait-permission D16, D17): identity `(item, wt-
/// key, 0)`, foreman keys only, not history.
pub fn wait_frame(
    boot: u64,
    item: ItemId,
    key: IdemKey,
    w: &AgentWait,
    at: Millis,
) -> (Meta, Bytes) {
    let summary = format!(
        "{} waits for {}",
        crate::kind::wait_role_text(w.role),
        w.kind.text()
    );
    let v = EventView {
        id: EventId {
            item,
            key: key.as_str(),
            group: 0,
        },
        pos: 0,
        boot,
        at,
        actor: ActorView::System,
        channel: Channel::System,
        kind: EventKind::Wait,
        summary: summary.into(),
        detail: EventDetail::Wait { wait: w.clone() },
        thread: None,
    };
    let meta = Meta {
        id: EventIdent {
            item,
            key,
            group: 0,
        },
        actor: ActorKey::System,
        thread: None,
        audience: Audience::Foreman,
        at,
    };
    (meta, ev_frame(boot, &v))
}

/// A wait line's key (`wt-`, wait-permission D16).
fn is_wait(k: &IdemKey) -> bool {
    k.as_str().starts_with("wt-")
}

/// Frame and identity of a foreman-message event.
fn message_frame(ev: &MessageEvent) -> Option<Got3> {
    let id = EventIdent {
        item: NO_ITEM,
        key: message_key(ev.id)?,
        group: u16::try_from(ev.n).unwrap_or(u16::MAX),
    };
    Some((ev.at, id, frame!("msg", ev)))
}

/// A message id always fits the key shape.
fn message_key(id: MessageId) -> Option<IdemKey> {
    parse_idem_key(&id.to_string()).ok()
}

/// Whether `k` is the watcher key of a foreman that runs: a board subscription, and a handle
/// whose terminal is there and coordinates a run (foreman-messages C3).
fn foreman(k: &Key, terms: &TermIndex) -> bool {
    !k.human
        && k.board.is_some()
        && k.handles
            .iter()
            .any(|h| terms.at(h.as_str()).is_some() && terms.is_foreman(h.as_str()))
}

/// A replay frame with its time and identity.
type Got3 = (Millis, EventIdent, Bytes);

/// A live pause or resume line (pause-agents C5). `after`: for a resume, the earlier changes of
/// its project, newest first, each with its `paused`.
#[derive(Clone)]
struct PauseLine {
    got: Got3,
    project: Option<ProjectKey>,
    after: Option<Box<[(bool, EventIdent)]>>,
}

/// Identity `pz<i>` of change `i` of `projectPauses`.
fn pause_ident(i: usize) -> Option<EventIdent> {
    Some(EventIdent {
        item: NO_ITEM,
        key: parse_idem_key(&format!("pz{i}")).ok()?,
        group: 0,
    })
}

/// Frame and identity of change `i` of `list`; a resume needs the pause before it.
fn pause_line(list: &[ProjectPauseChange], i: usize) -> Option<PauseLine> {
    let c = list.get(i)?;
    let after = if c.paused {
        None
    } else {
        let prev: Box<[(bool, EventIdent)]> = (0..i)
            .rev()
            .filter(|&j| list[j].project == c.project)
            .map(|j| Some((list[j].paused, pause_ident(j)?)))
            .collect::<Option<_>>()?;
        prev.iter().any(|p| p.0).then_some(prev)?.into()
    };
    let ev = PauseEvent {
        n: u32::try_from(i).ok()?,
        project: c.project.clone(),
        // The key is the Orca project name (pause-agents D1).
        name: c.project.clone(),
        paused: c.paused,
        reason: c.reason.clone(),
        by: if c.by == Actor::Human {
            PauseBy::Human
        } else {
            PauseBy::Foreman
        },
        at: c.at,
    };
    Some(PauseLine {
        got: (c.at, pause_ident(i)?, frame!("pause", ev)),
        project: parse_project_key(&c.project).ok(),
        after,
    })
}

/// Whether key `k` (`fm`: a foreman) is owed line `p`: a pause goes to foremen and the project's
/// assignees, a resume only to keys whose last delivered change of the project is a pause
/// (pause-agents C5).
fn hears(k: &Key, fm: bool, audience: &HashMap<ProjectKey, Vec<Handle>>, p: &PauseLine) -> bool {
    !k.human
        && match &p.after {
            Some(prev) => prev
                .iter()
                .find(|(_, a)| k.is_delivered(a.item, &a.key, a.group))
                .is_some_and(|(paused, _)| *paused),
            None => {
                fm || p
                    .project
                    .and_then(|pk| audience.get(&pk))
                    .is_some_and(|hs| hs.iter().any(|h| k.handles.contains(h)))
            }
        }
}

/// Whether key `k` (`fm`: a foreman) is owed upgrade line `n`: it was there before the first
/// start with the line, and runs as the line's role.
fn gets_news(k: &Key, fm: bool, owners: &[Handle], (role, got): &(NewsRole, Got3)) -> bool {
    !k.human
        && k.created < got.0
        && match role {
            NewsRole::Foreman => fm,
            NewsRole::Coordinator => owners.iter().any(|h| k.handles.contains(h)),
        }
}

/// The line bell of pause line at `at` owed to key `k` (pause-agents C9); `None` = no send can
/// come (no mailbox, a failing run, not found, both sends used): Orca's row decides.
pub(crate) fn line_bell(
    k: &Key,
    snap: &Snapshot,
    terms: &TermIndex,
    at: Millis,
) -> Option<LineBell> {
    let b = &k.bell;
    if b.failing.is_some()
        || b.out == Some(Out::NotFound)
        || b.sends >= 2
        || mailbox(k, snap, terms).is_err()
    {
        return None;
    }
    let after = |t: Option<Millis>| t.is_some_and(|t| t >= at);
    let ok = matches!(b.out, Some(Out::Accepted | Out::Held));
    Some(if after(b.first_at) || ok && after(b.sent_at) {
        LineBell::Rung(at)
    } else {
        LineBell::Owed
    })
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

    /// Notified when a doorbell or a quiet check may be due earlier than the lane last read (DB9).
    pub fn bell_wake(&self) -> Arc<Notify> {
        Arc::clone(&self.bell_wake)
    }

    /// Earliest doorbell due time over keys with no live stream; a closed stream not yet swept
    /// is due now (its end may owe). O(keys x streams), no allocation.
    pub fn bell_due(&self) -> Option<Millis> {
        if self.live.iter().any(|l| l.tx.is_closed()) {
            return Some(Millis(0));
        }
        self.state
            .keys
            .iter()
            .filter(|(w, k)| !k.human && !self.live.iter().any(|l| l.key == **w))
            .filter_map(|(_, k)| due(k))
            .min()
    }

    /// The next doorbell due by `now`: key, ring and the snapshot it was addressed from (root
    /// guard). Marks the key `inflight`; a key with no mailbox, or nothing more to send to it,
    /// waits for the next Orca change (`park`).
    pub fn bell_job(&mut self, now: Millis) -> Option<(u32, Millis, Ring, Arc<Snapshot>)> {
        self.sweep(now);
        self.idle = ("other", None);
        let mut parked = None;
        loop {
            let live = &self.live;
            let Some((w, _)) = self
                .state
                .keys
                .iter()
                .filter(|(w, k)| !k.human && !live.iter().any(|l| l.key == **w))
                .filter_map(|(w, k)| Some((*w, due(k).filter(|d| *d <= now)?)))
                .min_by_key(|x| x.1)
            else {
                self.idle = parked.map_or_else(|| self.why_none(), |w| ("not eligible", Some(w)));
                return None;
            };
            let k = self.state.keys.get_mut(&w)?;
            let mb = match &self.snap {
                Some(snap) if self.up => {
                    let logged = &mut self.logged;
                    mailbox_with(k, snap, &self.terms, &mut |f, v| {
                        log_unknown(logged, f, v);
                    })
                }
                _ => Err(NoMail::OrcaDown),
            };
            match mb {
                Ok(mb) if eligible(&k.bell, &mb, now) => {
                    #[cfg(feature = "seams")]
                    if std::mem::take(&mut self.skip_job) {
                        self.idle = ("other", Some(w));
                        return None;
                    }
                    k.bell.inflight = true;
                    // The send counts for R4.1 from now, whatever its fold (R1-F3, R1-F4).
                    k.last_ring = Some(now);
                    let events = k.bell.events.max(1);
                    let snap = Arc::clone(self.snap.as_ref()?);
                    let since = k.bell.since?;
                    return Some((w, since, Ring { to: mb, events }, snap));
                }
                _ => {
                    k.bell.park = true;
                    parked = Some(w);
                }
            }
        }
    }

    /// Why no key was due for `bell_job`: a ring in flight, or the earliest due time still ahead
    /// (spacing, settle or re-ring gate); else `other`.
    fn why_none(&self) -> (&'static str, Option<u32>) {
        let keys = self.state.keys.iter().filter(|(w, k)| {
            !k.human && k.bell.since.is_some() && !self.live.iter().any(|l| l.key == **w)
        });
        if let Some((w, _)) = keys.clone().find(|(_, k)| k.bell.inflight) {
            return ("in flight", Some(*w));
        }
        match keys
            .filter_map(|(w, k)| Some((*w, due(k)?)))
            .min_by_key(|x| x.1)
        {
            Some((w, _)) => ("spacing", Some(w)),
            None => ("other", None),
        }
    }

    /// Why the last `bell_job` returned nothing, and the key it names.
    pub fn bell_idle(&self) -> (&'static str, Option<u32>) {
        self.idle
    }

    fn wake(&self) {
        #[cfg(feature = "seams")]
        if self.mute_wake {
            return;
        }
        self.bell_wake.notify_one();
    }

    /// Folds Orca's answer to the ring of key `w` (`rang` op, R3). A send refused because a repo
    /// sits at the send cwd counts as not rung (DB4).
    pub fn fold_bell(&mut self, w: u32, since: Millis, to: &Mailbox, out: &Outcome, now: Millis) {
        let Some(k) = self.state.keys.get_mut(&w) else {
            return;
        };
        k.bell.inflight = false;
        let fresh = std::mem::take(&mut k.bell.fresh);
        // A ring of a cycle that ended meanwhile changes nothing (R1-F3); `bell_job` already
        // set `last_ring`.
        if k.bell.since != Some(since) {
            return;
        }
        let out = match out {
            Outcome::Accepted => Out::Accepted,
            Outcome::Held => Out::Held,
            Outcome::NotFound => Out::NotFound,
            Outcome::Failed(Code::RootRepo) => {
                if !std::mem::replace(&mut self.root_logged, true) {
                    eprintln!("pernixd: doorbell: a repo or worktree is at the send cwd; not sent");
                }
                k.bell.park = true;
                return;
            }
            Outcome::Failed(c) => {
                eprintln!("pernixd: doorbell w{w}: {}", c.as_str());
                Out::Unknown
            }
        };
        let mut ops = Vec::with_capacity(1);
        put(
            &mut self.state,
            &mut ops,
            Op::Rang {
                w,
                to,
                at: now,
                out,
            },
        );
        if let Some(k) = self.state.keys.get_mut(&w) {
            tell(&mut k.bell, w, now);
        }
        // An event owed during a send that ended unconfirmed (R3-2, as in `owe`).
        if fresh
            && out == Out::Unknown
            && let Some(k) = self.state.keys.get_mut(&w)
        {
            rearm(k, w, &mut ops);
        }
        self.flush(&ops);
        self.wake();
    }

    /// Lane recovery after a panic (DA2): no send is running. A ring taken but not folded
    /// counts as failed, so the key waits before the next try (R1-F4).
    pub fn bell_recover(&mut self, now: Millis) {
        for k in self.state.keys.values_mut() {
            let b = &mut k.bell;
            if std::mem::take(&mut b.inflight) && b.since.is_some() {
                // shortcut: in memory only and charged to the open cycle even when the ring was
                // for an ended one; a restart forgets it. Journal it if lane panics become real.
                b.sent_at = Some(now);
                b.out = Some(Out::Unknown);
                b.fails = (b.fails + 1).min(RETRIES);
                b.failing = b.failing.or(Some(now));
            }
        }
        self.wake();
    }

    /// Since when the agent with `handle` counts as not reached: no send to it was accepted for
    /// `UNREACHED`, it has no live stream, and it is not a settled worker (never rung).
    pub fn unreached(&self, handle: &Handle, now: Millis) -> Option<Millis> {
        let (w, k) = self
            .state
            .keys
            .iter()
            .find(|(_, k)| k.handles.contains(handle))?;
        let at = unreached(&k.bell, now)?;
        let snap = self.snap.as_ref()?;
        let quiet = self.live.iter().any(|l| l.key == *w)
            || settled(k, snap, &mailbox(k, snap, &self.terms));
        (!quiet).then_some(at)
    }

    /// Whether stream `sid` is registered (not replaced, stalled or closed).
    pub fn is_live(&self, sid: u64) -> bool {
        self.live.iter().any(|l| l.sid == sid)
    }

    /// Key of stream `sid`.
    pub fn key_of(&self, sid: u64) -> Option<u32> {
        self.sids.get(&sid).map(|s| s.0)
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
    fn drop_closed(&mut self, sid: u64, now: Millis) -> bool {
        let i = self
            .live
            .iter()
            .position(|l| l.sid == sid && l.tx.is_closed());
        let Some(i) = i else { return false };
        let mut l = self.live.swap_remove(i);
        self.ended(vec![Gone::of(&mut l)], now);
        true
    }

    /// Drops every stream whose receiver is gone (closed, R1.3).
    fn sweep(&mut self, now: Millis) {
        let mut gone = Vec::new();
        self.live.retain_mut(|l| {
            if l.tx.is_closed() {
                gone.push(Gone::of(l));
                return false;
            }
            true
        });
        self.ended(gone, now);
    }

    /// Streams that ended (not `Replaced`): their unacked sent events are owed; a replay cut
    /// short opens a `blind` cycle (R1.3).
    fn ended(&mut self, gone: Vec<Gone>, now: Millis) {
        if gone.is_empty() {
            return;
        }
        let mut ops = Vec::new();
        let mut opened = false;
        for g in gone {
            if self.live.iter().any(|l| l.key == g.key) {
                continue;
            }
            let Some(k) = self.state.keys.get_mut(&g.key) else {
                continue;
            };
            if k.human {
                continue;
            }
            for id in g.sent {
                if !k.is_delivered(id.item, &id.key, id.group) {
                    opened |= owe(k, g.key, id, now, &mut ops);
                }
            }
            if g.partial {
                opened |= start_cycle(&mut k.bell, g.key, now, &mut ops);
                k.bell.blind = true;
            }
        }
        self.flush(&ops);
        if opened {
            self.wake();
        }
        // A message that came while the stream replayed was held for its `arm_finish`.
        self.owe_messages(now);
        self.owe_pauses(false, now);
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
        if let Some(k) = self.state.keys.get_mut(&w) {
            (k.bell.failing, k.bell.told) = (None, false); // the agent is awake
        }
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
        add.push(Op::Used {
            w,
            at: now,
            live: true,
        });
        for op in add {
            put(&mut self.state, &mut ops, op);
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
        self.sids.insert(sid, (w, a.drain));
        let replaced = tx.clone().try_reserve_owned().ok();
        let is_foreman = foreman(&self.state.keys[&w], terms);
        self.live.push(Live {
            key: w,
            sid,
            boot: ctx.boot,
            at: now,
            replaced,
            tx,
            drain: a.drain,
            foreman: is_foreman,
            sent: VecDeque::with_capacity(SENT),
            mode: Mode::Replaying {
                todo: todo.into(),
                got: Vec::new(),
                held: Vec::new(),
                lost: Vec::new(),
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
        load: &mut dyn FnMut(ItemId) -> Result<Item, CoreError>,
        budget: Duration,
    ) -> bool {
        self.arm_slice_with(
            sid,
            ctx,
            &mut |id| load(id).map(|i| (i, Vec::new())),
            budget,
        )
    }

    /// `arm_slice` whose `load` also gives the item's missing experts, read now: the latest
    /// submit of a waiting doc names them (required-consult D8).
    pub fn arm_slice_with(
        &mut self,
        sid: u64,
        ctx: &ArmCtx<'_>,
        load: &mut dyn FnMut(ItemId) -> Result<(Item, Vec<MissingExperts>), CoreError>,
        budget: Duration,
    ) -> bool {
        let t0 = Instant::now();
        if self.drop_closed(sid, ctx.now) {
            return false;
        }
        let Some(live) = self.live.iter_mut().find(|l| l.sid == sid) else {
            return false;
        };
        live.at = ctx.now;
        let w = live.key;
        let Mode::Replaying {
            todo,
            got,
            held,
            lost,
        } = &mut live.mode
        else {
            return false;
        };
        let Some(key) = self.state.keys.get(&w) else {
            return false;
        };
        let mut done = Vec::new();
        let mut parts = Parts::default();
        while let Some(id) = todo.pop_front() {
            let e = ctx.index.index(id).map(|ix| ctx.index.get(ix));
            match (load(id), e) {
                (Ok((item, missing)), Some(e)) => {
                    let n = got.len();
                    let h = item.history.as_slice();
                    for (ix, g) in events::groups(&item).into_iter().enumerate() {
                        let m = meta(&item, ix, g);
                        if replays(key, &m, ctx.index, e, &self.terms)
                            && !held.iter().any(|x| x.1 == m.id)
                        {
                            let names = match h[ix].op {
                                HOp::DocSubmitted(d) => missing
                                    .iter()
                                    .find(|x| x.doc == d)
                                    .filter(|_| {
                                        !h[ix + 1..].iter().any(|e| e.op == HOp::DocSubmitted(d))
                                    })
                                    .map_or(&[][..], |x| &x.experts),
                                _ => &[],
                            };
                            let v = events::view_in(&item, ix, g, 0, ctx.boot, names, &mut parts);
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
                // Corrupt, gone from the index, or a transient error: settled in `arm_finish`.
                (r, _) => {
                    let corrupt = matches!(r, Err(CoreError::Store(StoreError::Corrupt { .. })));
                    lost.push((id, corrupt));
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

    /// Design "Replay" step 3: replay (now-delivered dropped, sorted), held live frames,
    /// attention notes (DB6) and a foreman's messages in `at` order; the stream turns
    /// `Streaming`. A drain ends with `caught-up` and leaves `live` (its sid still takes acks),
    /// so the body ends and later events stay undelivered (doorbell R5.3); what it sent is owed
    /// until acked.
    pub fn arm_finish(&mut self, sid: u64) -> Vec<Bytes> {
        let t0 = Instant::now();
        let Some(live) = self.live.iter_mut().find(|l| l.sid == sid) else {
            return Vec::new();
        };
        let (boot, now) = (live.boot, live.at);
        if self.drop_closed(sid, now) {
            return Vec::new();
        }
        let Some(live) = self.live.iter_mut().find(|l| l.sid == sid) else {
            return Vec::new();
        };
        let Mode::Replaying {
            mut got,
            held,
            lost,
            ..
        } = std::mem::replace(&mut live.mode, Mode::Streaming)
        else {
            return Vec::new();
        };
        let w = live.key;
        // Owed events of an item that did not load would be re-owed by the caught-up ack, and the
        // bell would ring for nothing (doorbell R5.1, R1.5). A corrupt item's are acked and
        // reported. Any other failure may pass, so its events leave `owed` undelivered: they
        // replay once the item loads.
        let mut ops = Vec::new();
        let mut lost_frames = Vec::new();
        for (item, corrupt) in lost {
            let Some(k) = self.state.keys.get_mut(&w) else {
                break;
            };
            let owed: Vec<EventIdent> = k
                .bell
                .owed
                .iter()
                .filter(|id| id.item == item)
                .copied()
                .collect();
            if owed.is_empty() {
                continue;
            }
            if !corrupt {
                k.bell.owed.retain(|id| id.item != item);
                continue;
            }
            lost_frames.push(state_frame(&WatchState::Unreadable { item }));
            for id in owed {
                let op = Op::Ack {
                    w,
                    item,
                    k: id.key,
                    g: id.group,
                };
                put(&mut self.state, &mut ops, op);
            }
        }
        self.flush(&ops);
        drop(ops);
        let Some(live) = self.live.iter_mut().find(|l| l.sid == sid) else {
            return Vec::new();
        };
        let Some(key) = self.state.keys.get(&w) else {
            return Vec::new();
        };
        let fresh = |id: &EventIdent| !key.is_delivered(id.item, &id.key, id.group);
        got.sort_by_key(|g| (g.0, g.1, g.2));
        // Held frames join in event-time order (R5.1); the stable sort keeps ties in place.
        let waits = &self.waits;
        let notes = key.notes.iter().flat_map(|(&item, v)| {
            v.iter().filter_map(move |&(k, g, at)| {
                if is_wait(&k) {
                    let f = waits.as_ref()?.get(&(item, k))?.clone();
                    let id = EventIdent {
                        item,
                        key: k,
                        group: g,
                    };
                    return Some((at, id, f));
                }
                note_frame(boot, item, k, g, at)
            })
        });
        let to_foreman = live.foreman || foreman(key, &self.terms);
        let messages = self.messages.iter().filter(|_| to_foreman).cloned();
        let aud = &self.pause_audience;
        let pauses = self
            .pauses
            .iter()
            .filter(|p| hears(key, to_foreman, aud, p))
            .map(|p| p.got.clone());
        let news = self
            .news
            .iter()
            .filter(|n| gets_news(key, to_foreman, &self.owners, n))
            .map(|n| n.1.clone());
        let mut all: Vec<Got3> = got
            .into_iter()
            .map(|g| (g.0, g.3, g.4))
            .chain(held)
            .chain(notes)
            .chain(messages)
            .chain(pauses)
            .chain(news)
            .collect();
        all.retain(|g| fresh(&g.1));
        all.sort_by_key(|g| g.0);
        // An owed `NO_ITEM` event that is not sent (message finished, pause line replaced, or key
        // no longer in its audience) can never be acked: each drain's ack would open the next cycle.
        if let Some(k) = self.state.keys.get_mut(&w) {
            k.bell
                .owed
                .retain(|id| id.item != NO_ITEM || all.iter().any(|g| g.1 == *id));
        }
        let mut out = Vec::with_capacity(all.len() + 1);
        for (_, id, f) in all {
            push_sent(&mut live.sent, id);
            out.push(f);
        }
        out.extend(lost_frames);
        if live.drain {
            out.push(state_frame(&WatchState::CaughtUp));
            let (w, gone) = (live.key, Gone::of(live));
            self.live.retain(|l| l.sid != sid);
            self.ended(vec![gone], now);
            // Overflow so far is pre-marker, which `caughtUp` covers (R2-F1).
            if let Some(k) = self.state.keys.get_mut(&w) {
                k.bell.over = false;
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
            let row = terms.at(h.as_str());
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
    /// for a `Streaming` stream; a full or closed channel drops the stream (R11.5). A matching
    /// key with no live stream owes the event (doorbell R1.1) from its time `m.at`.
    pub fn dispatch(&mut self, index: &Index, e: &Entry, m: &Meta, frame: &Bytes) {
        let (state, terms, now) = (&self.state, &self.terms, m.at);
        let mut gone = Vec::new();
        self.live.retain_mut(|l| {
            // A `Replaying` stream never sends, so a gone receiver is only seen here.
            if l.tx.is_closed() {
                gone.push(Gone::of(l));
                return false;
            }
            let Some(k) = state.keys.get(&l.key) else {
                return false;
            };
            if l.sent.contains(&m.id) || !matches(k, m, index, e, terms) {
                return true;
            }
            match &mut l.mode {
                Mode::Replaying {
                    todo, got, held, ..
                } => {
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
                    Err(_) => {
                        gone.push(Gone::of(l));
                        false
                    }
                },
            }
        });
        self.ended(gone, now);
        // After the drops above: a stream that just stalled or closed missed this event too.
        self.owe_offline(index, e, m, now);
        self.board_hits(index, e, m);
    }

    /// Keys with no live stream, not human, that `matches` the event owe it. No allocation
    /// for keys whose cycle does not change (R4.5).
    fn owe_offline(&mut self, index: &Index, e: &Entry, m: &Meta, now: Millis) {
        let mut ops = std::mem::take(&mut self.hit_ops);
        ops.clear();
        let (live, terms) = (&self.live, &self.terms);
        let mut opened = false;
        for (&w, k) in &mut self.state.keys {
            if k.human || live.iter().any(|l| l.key == w) || !matches(k, m, index, e, terms) {
                continue;
            }
            opened |= owe(k, w, m.id, now, &mut ops);
        }
        self.flush(&ops);
        self.hit_ops = ops;
        if opened {
            self.wake();
        }
    }

    /// Non-history line (dead-worker `attention`, Q7 a2; agent wait, wait-permission D17):
    /// `Streaming` streams whose key passes audience, not self and a subscription (item, thread
    /// or board now) get the frame. Every such key not yet acked journals a `note` (DB6):
    /// replayed at the next arm or drain, and owed (doorbell) by a key with no live stream.
    pub fn notice(&mut self, index: &Index, e: &Entry, m: &Meta, frame: &Bytes) {
        let now = m.at;
        let terms = Arc::clone(&self.terms);
        let wants =
            |k: &Key| for_key(k, m, &terms) && (subscribed(k, m) || board_now(k, m, index, e));
        let id = m.id;
        self.send_live(id, frame, now, |_, k| {
            wants(k) && !k.is_delivered(id.item, &id.key, id.group)
        });
        let (id, live) = (m.id, &self.live);
        let mut ops = Vec::new();
        let mut opened = false;
        for (&w, k) in &mut self.state.keys {
            if !wants(k) || k.is_delivered(id.item, &id.key, id.group) {
                continue;
            }
            ops.push(Op::Note {
                w,
                item: id.item,
                k: id.key,
                g: id.group,
                at: m.at,
            });
            if !k.human && !live.iter().any(|l| l.key == w) {
                opened |= owe(k, w, id, now, &mut ops);
            }
        }
        // `owe` has already applied its own ops.
        for op in ops.iter().filter(|o| matches!(o, Op::Note { .. })) {
            self.state.apply(op);
        }
        self.flush(&ops);
        if opened {
            self.wake();
        }
    }

    /// The current waits of `items` (wait-permission D17): each one not in the last set is a
    /// new question, noticed to foreman keys. A wait that ended sends nothing (R9.3).
    pub(crate) fn waits(
        &mut self,
        index: &Index,
        items: impl Iterator<Item = (ItemId, Vec<(Meta, Bytes)>)>,
    ) {
        for (item, v) in items {
            let cur = self.waits.get_or_insert_default();
            let old: Vec<IdemKey> = cur.keys().filter(|x| x.0 == item).map(|x| x.1).collect();
            cur.retain(|x, _| x.0 != item);
            for (m, f) in &v {
                cur.insert((item, m.id.key), f.clone());
            }
            let Some(ix) = index.index(item) else {
                continue;
            };
            for (m, f) in &v {
                if !old.contains(&m.id.key) {
                    self.notice(index, index.get(ix), m, f);
                }
            }
        }
        self.waits.get_or_insert_default();
    }

    /// Whether `waits` has run once since this pernixd started.
    pub(crate) fn waits_known(&self) -> bool {
        self.waits.is_some()
    }

    /// Items of the current waits.
    pub(crate) fn wait_items(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.waits.iter().flat_map(|m| m.keys().map(|k| k.0))
    }

    /// R9.5 (D18): a `wt-` note of a `held` item (in the index) whose wait is gone is marked
    /// delivered, not sent; a cycle left with nothing owed ends. Nothing before Orca was first
    /// read up. Core runs it before a doorbell job and a replay's last step.
    pub(crate) fn drop_answered(&mut self, held: impl Fn(ItemId) -> bool) {
        let Some(waits) = &self.waits else { return };
        let held = &held;
        let gone: Vec<(u32, ItemId, IdemKey, u16)> = self
            .state
            .keys
            .iter()
            .flat_map(|(&w, k)| {
                k.notes.iter().flat_map(move |(&item, v)| {
                    v.iter()
                        .filter(move |n| {
                            is_wait(&n.0) && !waits.contains_key(&(item, n.0)) && held(item)
                        })
                        .map(move |n| (w, item, n.0, n.1))
                })
            })
            .collect();
        if gone.is_empty() {
            return;
        }
        let mut ops = Vec::new();
        for (w, item, k, g) in gone {
            put(&mut self.state, &mut ops, Op::Ack { w, item, k, g });
            let k = self.state.keys.get_mut(&w).expect("key of a note");
            let mut owed = std::mem::take(&mut k.bell.owed);
            owed.retain(|id| !k.is_delivered(id.item, &id.key, id.group));
            k.bell.owed = owed;
            if k.bell.since.is_some() && !k.bell.blind && k.bell.owed.is_empty() {
                put(&mut self.state, &mut ops, Op::Quiet { w, at: None });
            }
        }
        self.flush(&ops);
    }

    /// Sends `frame` to every `Streaming` stream that `wants` it; a closed or full one ends.
    fn send_live(
        &mut self,
        id: EventIdent,
        frame: &Bytes,
        now: Millis,
        wants: impl Fn(&Live, &Key) -> bool,
    ) {
        let state = &self.state;
        let mut gone = Vec::new();
        self.live.retain_mut(|l| {
            if l.tx.is_closed() {
                gone.push(Gone::of(l));
                return false;
            }
            let Some(k) = state.keys.get(&l.key) else {
                return false;
            };
            if !matches!(l.mode, Mode::Streaming) || !wants(l, k) {
                return true;
            }
            if l.tx.try_send(frame.clone()).is_ok() {
                push_sent(&mut l.sent, id);
                return true;
            }
            gone.push(Gone::of(l));
            false
        });
        self.ended(gone, now);
    }

    /// The events of every unfinished foreman message, after `load`.
    pub(crate) fn set_messages(&mut self, events: impl Iterator<Item = MessageEvent>) {
        self.messages = events.filter_map(|e| message_frame(&e)).collect();
    }

    /// A stored foreman message or answer: a foreman's live stream gets the frame (one still
    /// replaying from `arm_finish`), a foreman key without a stream owes it.
    pub(crate) fn message(&mut self, ev: &MessageEvent) {
        let Some(got) = message_frame(ev) else { return };
        let (at, id, frame) = got.clone();
        self.messages.push(got);
        let terms = Arc::clone(&self.terms);
        self.send_live(id, &frame, at, |l, k| l.foreman || foreman(k, &terms));
        self.owe_to_foremen(&[id], true, at);
    }

    /// Message `id` is finished: nothing of it is delivered any more.
    pub(crate) fn message_done(&mut self, id: MessageId) {
        let key = message_key(id);
        self.messages.retain(|m| Some(m.1.key) != key);
    }

    /// Every undelivered message event, for foreman keys whose cycle is not `blind`: a blind one
    /// ends only on a drain, which brings them all.
    fn owe_messages(&mut self, now: Millis) {
        let ids: Vec<EventIdent> = self.messages.iter().map(|m| m.1).collect();
        self.owe_to_foremen(&ids, false, now);
    }

    /// Foreman keys with no live stream owe each of `ids` not delivered and not owed yet.
    /// Nothing while Orca is down: the change that shows a foreman key owes it.
    fn owe_to_foremen(&mut self, ids: &[EventIdent], blind: bool, now: Millis) {
        if ids.is_empty() || !self.up {
            return;
        }
        let (live, terms) = (&self.live, &self.terms);
        let mut ops = Vec::new();
        let mut opened = false;
        for (&w, k) in &mut self.state.keys {
            if k.bell.blind && !blind || live.iter().any(|l| l.key == w) || !foreman(k, terms) {
                continue;
            }
            for id in ids {
                if !k.is_delivered(id.item, &id.key, id.group) && !k.bell.owed.contains(id) {
                    opened |= owe(k, w, *id, now, &mut ops);
                }
            }
        }
        self.flush(&ops);
        if opened {
            self.wake();
        }
    }

    /// The last change of each project in `list` (`projectPauses`), after `load`.
    pub(crate) fn set_pauses(&mut self, list: &[ProjectPauseChange]) {
        let mut last: HashMap<&str, usize> = HashMap::new();
        for (i, c) in list.iter().enumerate() {
            last.insert(&c.project, i);
        }
        let mut ix: Vec<usize> = last.into_values().collect();
        ix.sort_unstable();
        self.pauses = ix.into_iter().filter_map(|i| pause_line(list, i)).collect();
    }

    /// Open assignment handles of each paused project (pause-agents C5).
    pub(crate) fn set_pause_audience(&mut self, audience: HashMap<ProjectKey, Vec<Handle>>) {
        self.pause_audience = audience;
    }

    /// The upgrade lines by their first start (`upgradeNews`), after `load`.
    pub(crate) fn set_news(&mut self, first: &BTreeMap<u32, Millis>) {
        let line = |(n, role, text): (u32, NewsRole, &str)| {
            let at = *first.get(&n)?;
            let id = EventIdent {
                item: NO_ITEM,
                key: parse_idem_key(&format!("up{n}")).ok()?,
                group: 0,
            };
            let text = text.into();
            Some((role, (at, id, frame!("news", NewsEvent { n, text, at }))))
        };
        self.news = UPGRADE_NEWS.into_iter().filter_map(line).collect();
    }

    /// Handles of every open assignment: coordinators, for the upgrade lines.
    pub(crate) fn set_owners(&mut self, owners: Vec<Handle>) {
        self.owners = owners;
    }

    /// Stored changes `list[from..]` of `projectPauses`: live streams that hear one get its
    /// frame, keys without a stream owe it.
    pub(crate) fn pause(&mut self, list: &[ProjectPauseChange], from: usize, now: Millis) {
        self.set_pauses(list);
        let fresh: Vec<PauseLine> = (from..list.len())
            .filter_map(|i| pause_line(list, i))
            .collect();
        for p in &fresh {
            let (terms, aud) = (Arc::clone(&self.terms), self.pause_audience.clone());
            let (id, frame) = (p.got.1, p.got.2.clone());
            self.send_live(id, &frame, now, |l, k| {
                hears(k, l.foreman || foreman(k, &terms), &aud, p)
            });
        }
        self.owe_pauses(true, now);
    }

    /// Every undelivered live pause line and upgrade line, for keys without a stream that hear
    /// it; a `blind` cycle is skipped unless `blind` (its drain brings them all).
    /// Nothing while Orca is down.
    fn owe_pauses(&mut self, blind: bool, now: Millis) {
        if self.pauses.is_empty() && self.news.is_empty() || !self.up {
            return;
        }
        let (live, terms, aud) = (&self.live, &self.terms, &self.pause_audience);
        let mut ops = Vec::new();
        let mut opened = false;
        for (&w, k) in &mut self.state.keys {
            if k.bell.blind && !blind || live.iter().any(|l| l.key == w) {
                continue;
            }
            let fm = foreman(k, terms);
            let pauses = self.pauses.iter().filter(|p| hears(k, fm, aud, p));
            let news = self
                .news
                .iter()
                .filter(|n| gets_news(k, fm, &self.owners, n));
            let ids: Vec<EventIdent> = pauses
                .map(|p| p.got.1)
                .chain(news.map(|n| n.1.1))
                .filter(|id| {
                    !k.is_delivered(id.item, &id.key, id.group) && !k.bell.owed.contains(id)
                })
                .collect();
            for id in ids {
                opened |= owe(k, w, id, now, &mut ops);
            }
        }
        self.flush(&ops);
        if opened {
            self.wake();
        }
    }

    /// The line bell of each audience key of a live pause line, by each of its handles (pause-agents
    /// C9 "Line bell"): owed and still to be sent, or rung and not yet answered by a drain. A key
    /// owed several lines takes `Owed` over `Rung`. Empty while Orca is down.
    pub(crate) fn pause_bells(&self) -> HashMap<Handle, LineBell> {
        let mut out = HashMap::new();
        let Some(snap) = self.snap.as_ref().filter(|_| self.up) else {
            return out;
        };
        let (terms, aud) = (&self.terms, &self.pause_audience);
        for k in self.state.keys.values() {
            let fm = foreman(k, terms);
            let mut best = None;
            for p in self.pauses.iter().filter(|p| p.after.is_none()) {
                let id = p.got.1;
                if !hears(k, fm, aud, p) || k.is_delivered(id.item, &id.key, id.group) {
                    continue;
                }
                best = match (best, line_bell(k, snap, terms, p.got.0)) {
                    (Some(LineBell::Owed), _) | (_, Some(LineBell::Owed)) => Some(LineBell::Owed),
                    (b, None) | (None, b) => b,
                    (Some(b), Some(_)) => Some(b),
                };
            }
            if let Some(b) = best {
                out.extend(k.handles.iter().map(|h| (*h, b)));
            }
        }
        out
    }

    /// Handles of the foreman keys, and the paused projects whose pause line every foreman key
    /// has delivered (pause-agents C9 `ForemanClear`).
    pub(crate) fn pause_foremen(&self) -> (Vec<Handle>, Vec<ProjectKey>) {
        let fm: Vec<&Key> = self
            .state
            .keys
            .values()
            .filter(|k| foreman(k, &self.terms))
            .collect();
        let heard = self
            .pauses
            .iter()
            .filter(|p| p.after.is_none())
            .filter(|p| {
                let id = p.got.1;
                fm.iter()
                    .all(|k| k.is_delivered(id.item, &id.key, id.group))
            })
            .filter_map(|p| p.project)
            .collect();
        (
            fm.iter().flat_map(|k| k.handles.iter().copied()).collect(),
            heard,
        )
    }

    /// Whether a foreman runs (foreman-messages C4).
    // shortcut: a terminal left open after its agent quit counts until Orca drops the run or the
    // terminal; read agent rows here if that misleads the human.
    pub fn foreman_state(&self) -> ForemanState {
        let Some(snap) = self.snap.as_ref().filter(|_| self.up) else {
            return ForemanState::Unknown;
        };
        if self.state.keys.values().any(|k| foreman(k, &self.terms)) {
            ForemanState::Running
        } else if crate::verify::cut(snap) {
            ForemanState::Unknown
        } else {
            ForemanState::None
        }
    }

    /// Whether a foreman runs that a message can wake (quiet-items R6.6, R9.3).
    pub fn foreman_wakes(&self) -> bool {
        let Some(snap) = self.snap.as_ref().filter(|_| self.up) else {
            return false;
        };
        let reads = |k: &Key| {
            k.handles
                .iter()
                .filter_map(|h| self.terms.at(h.as_str()))
                .filter_map(|r| snap.agents.rows.iter().find(|a| a.pane_key == r.pane_key))
                .all(crate::quiet::row_wakes)
        };
        let mut keys = self.state.keys.values();
        keys.any(|k| foreman(k, &self.terms) && reads(k))
    }

    /// Board matches, live stream or not, journaled as hits (R3.5: match at event time); the
    /// ack removes a hit, so replay is the hits not yet delivered (Q2, R5.5).
    fn board_hits(&mut self, index: &Index, e: &Entry, m: &Meta) {
        let mut ops = std::mem::take(&mut self.hit_ops);
        ops.clear();
        for (&w, k) in &self.state.keys {
            if board_now(k, m, index, e)
                && for_key(k, m, &self.terms)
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

    pub(crate) fn terms(&self) -> &TermIndex {
        &self.terms
    }

    /// Orca change: handles seen on another terminal leave their old key; keeps `terms` for
    /// auto-watch and `snap` for doorbell mailboxes; `up` = Orca reachable. Every open cycle is
    /// re-evaluated; a moved mailbox may ring again (R2.5, R3.5).
    pub fn orca(&mut self, snap: &Arc<Snapshot>, terms: &Arc<TermIndex>, up: bool, now: Millis) {
        self.terms = Arc::clone(terms);
        self.snap = Some(Arc::clone(snap));
        self.up = up;
        self.close_moved(terms, now);
        for l in &mut self.live {
            l.foreman = self
                .state
                .keys
                .get(&l.key)
                .is_some_and(|k| foreman(k, terms));
        }
        self.sweep(now);
        // A foreman seen for the first time, or a message stored just before a crash.
        self.owe_messages(now);
        self.owe_pauses(false, now);
        let mut open = false;
        let (live, logged) = (&self.live, &mut self.logged);
        for (&w, k) in &mut self.state.keys {
            if k.human || k.bell.since.is_none() {
                continue;
            }
            open = true;
            k.bell.park = false;
            if up && let Some(to) = &k.bell.to {
                let mb = mailbox_with(k, snap, terms, &mut |f, v| {
                    log_unknown(logged, f, v);
                });
                if let Ok(mb) = &mb {
                    // Back on `to` after a flap: its sends this cycle count again (R2-F3).
                    k.bell.sends = if mb == to {
                        k.bell.tried.iter().find(|t| t.0 == *mb).map_or(0, |t| t.1)
                    } else {
                        // A new mailbox is rung after the spacing alone (R3.5).
                        k.bell.fails = 0;
                        0
                    };
                }
                // After a not-found answer no later send logs it.
                if !settled(k, snap, &mb) && !live.iter().any(|l| l.key == w) {
                    tell(&mut k.bell, w, now);
                }
            }
        }
        if open {
            self.wake();
        }
    }

    /// Closes, for its key, every handle whose terminal row is now on another pane and pty
    /// (F13 owner interval): events by it no longer count as this key's.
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
    /// delivered sets. A sid of another key is `NoWatch` (the sid is the
    /// capability). `keep` = items whose records stay, for compaction.
    pub fn ack(
        &mut self,
        w: u32,
        a: &WatchAck<'_>,
        now: Millis,
        keep: impl Fn(ItemId) -> bool,
    ) -> Result<(), CoreError> {
        if self.sids.get(&a.watch).map(|s| s.0) != Some(w) || !self.state.keys.contains_key(&w) {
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
        // Doorbell cycle end (R1.5, DB8): acks reached what was owed, or a drain caught up.
        let caught = a.caught_up && self.sids.get(&a.watch).is_some_and(|s| s.1);
        let k = self.state.keys.get_mut(&w).expect("checked above");
        if k.bell.since.is_some() {
            let mut owed = std::mem::take(&mut k.bell.owed);
            owed.retain(|id| !k.is_delivered(id.item, &id.key, id.group));
            let over = k.bell.over;
            if caught {
                k.bell.blind = over;
            }
            if !k.bell.blind && owed.is_empty() {
                put(&mut self.state, &mut ops, Op::Quiet { w, at: None });
            } else if !caught {
                k.bell.owed = owed;
            } else {
                // Events after the drain's marker: a new cycle from now.
                put(&mut self.state, &mut ops, Op::Quiet { w, at: None });
                let b = &mut self.state.keys.get_mut(&w).expect("checked above").bell;
                start_cycle(b, w, now, &mut ops);
                b.events = u32::try_from(owed.len()).unwrap_or(u32::MAX);
                b.owed = owed;
                (b.blind, b.over) = (over, over);
                self.wake();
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
    use std::io;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use pernix_model::{Handle, Millis};
    use pernix_orca::{Path, Run, Snapshot, Terminal, Worker};

    use super::{KNOWN_LIVE, NoMail, SETTLED, log_unknown, mailbox, mailbox_with, settled};
    use crate::core::DataDir;
    use crate::identity::{Caller, Look, Proc, StartOf, load};
    use crate::journal::{Key, Op, State};
    use crate::testutil::Scratch;
    use crate::verify::TermIndex;
    use crate::verify::tests::{NOW, claim, published, term};

    const H: &str = "term_00000000-0000-4000-8000-00000000000a";

    fn key() -> Key {
        let mut s = State::default();
        s.apply(&Op::Key {
            w: 0,
            pane: Some("tab1:leaf1"),
            pty: Some("pty1"),
            h: Handle::new(H),
            wt: Some("wt1"),
            human: false,
            at: Millis(1),
        });
        s.keys.remove(&0).expect("key")
    }

    fn row(pane: &str) -> Terminal {
        Terminal {
            handle: H.into(),
            tab_id: "tab1".into(),
            leaf_id: "leaf1".into(),
            pane_key: pane.into(),
            pty_id: Some("pty-other".into()),
            recorded_pane_key: None,
            worktree_id: "wt1".into(),
            agent_identity: None,
            connected: true,
            writable: true,
            orphaned: false,
            last_output_at: None,
            incarnation: None,
        }
    }

    fn run(id: &str) -> Run {
        Run {
            id: id.into(),
            coordinator_handle: Some(H.into()),
        }
    }

    fn worker(field: usize, v: &str) -> Worker {
        let mut w = Worker {
            dispatch_id: "ctx_000000000001".into(),
            task_id: None,
            run_id: Some("run_other".into()),
            terminal_handle: Some(H.into()),
            terminal_state: None,
            dispatch_status: None,
            worktree_id: None,
            liveness: None,
            liveness_source: None,
            observed_at: None,
            outcome: None,
            requires_action: None,
            incarnation: None,
        };
        let slot = match field {
            0 => &mut w.dispatch_status,
            1 => &mut w.outcome,
            2 => &mut w.terminal_state,
            _ => &mut w.liveness,
        };
        *slot = Some(v.into());
        w
    }

    fn snap(terms: Vec<Terminal>, runs: Vec<Run>, workers: Vec<Worker>) -> (Snapshot, TermIndex) {
        let mut s = Snapshot::empty();
        s.terminals.rows = Arc::from(terms);
        s.runs.rows = Arc::from(runs);
        s.workers.rows = Arc::from(workers);
        let t = TermIndex::build(&s.terminals.rows, &s.runs.rows, &s.workers.rows);
        (s, t)
    }

    fn mb(terms: Vec<Terminal>, runs: Vec<Run>, workers: Vec<Worker>) -> Result<String, NoMail> {
        let (s, t) = snap(terms, runs, workers);
        mailbox(&key(), &s, &t).map(|m| m.as_str().to_owned())
    }

    #[test]
    fn mailbox_coordinator_run_worker_term_plain_term() {
        let here = || vec![row("tab1:leaf1")];
        // Coordinator: its run; several runs -> the last in snapshot order.
        assert_eq!(
            mb(here(), vec![run("run_a1")], vec![]),
            Ok("run:run_a1".into())
        );
        assert_eq!(
            mb(
                here(),
                vec![run("run_a1"), run("run_b2")],
                vec![worker(0, "ready")]
            ),
            Ok("run:run_b2".into())
        );
        // Active worker, plain agent terminal: the bare handle, never `dispatch:`.
        assert_eq!(
            mb(here(), vec![], vec![worker(0, "dispatched")]),
            Ok(H.into())
        );
        assert_eq!(mb(here(), vec![], vec![]), Ok(H.into()));
        // The row matches by pty when the pane moved; no row or another pane+pty -> NoRow.
        let mut moved = row("tab9:leaf9");
        moved.pty_id = Some("pty1".into());
        assert_eq!(mb(vec![moved], vec![], vec![]), Ok(H.into()));
        assert_eq!(
            mb(vec![row("tab9:leaf9")], vec![], vec![]),
            Err(NoMail::NoRow)
        );
        assert_eq!(mb(vec![], vec![run("run_a1")], vec![]), Err(NoMail::NoRow));
    }

    /// A cut `terminal.list` without the key's newest handle neither moves nor drops the
    /// mailbox: the last choice of the cycle stays (orca-reader R4.5, doorbell R2.5).
    #[test]
    fn cut_terminals_keep_last_mailbox() {
        use pernix_orca::bell::Mailbox;
        let partial = pernix_orca::Partial {
            shown: 0,
            total: Some(5),
            truncated: true,
            omitted_hosts: 0,
        };
        let (mut s, t) = snap(vec![], vec![run("run_a1")], vec![]);
        s.terminals.partial = Some(partial);
        let mut k = key();
        // No earlier choice: nothing to keep, un-rung as before.
        assert_eq!(mailbox(&k, &s, &t), Err(NoMail::NoRow));
        k.bell.to = Mailbox::run("run_a1");
        assert_eq!(mailbox(&k, &s, &t), Ok(Mailbox::run("run_a1").unwrap()));
        // An older handle still listed does not move the mailbox off the newest, unread one.
        let old = "term_00000000-0000-4000-8000-00000000000b";
        let mut r = row("tab1:leaf1");
        r.handle = old.into();
        let (mut s, t) = snap(vec![r], vec![], vec![]);
        s.terminals.partial = Some(partial);
        k.joined.push((Handle::new(old).unwrap(), Millis(0)));
        k.handles.push(Handle::new(old).unwrap());
        assert_eq!(mailbox(&k, &s, &t), Ok(Mailbox::run("run_a1").unwrap()));
        // A complete read, or one only omitting other hosts, decides as before. BELL-5: the older
        // handle is rung, so the settled worker of the gone newest one does not quiet its flag.
        s.workers.rows = vec![worker(0, "completed")].into();
        for p in [
            None,
            Some(pernix_orca::Partial {
                shown: 1,
                total: None,
                truncated: false,
                omitted_hosts: 1,
            }),
        ] {
            s.terminals.partial = p;
            let mb = mailbox(&k, &s, &t);
            assert_eq!(mb, Ok(Mailbox::term(old).unwrap()));
            assert!(!settled(&k, &s, &mb));
        }
    }

    #[test]
    fn settled_worker_states_never_rung() {
        for v in SETTLED {
            for f in 0..4 {
                let got = mb(vec![row("tab1:leaf1")], vec![], vec![worker(f, v)]);
                assert_eq!(got, Err(NoMail::InactiveWorker), "field {f} = {v}");
            }
        }
    }

    #[test]
    fn live_worker_states_rung() {
        for v in KNOWN_LIVE {
            for f in 0..4 {
                let got = mb(vec![row("tab1:leaf1")], vec![], vec![worker(f, v)]);
                assert_eq!(got, Ok(H.into()), "field {f} = {v}");
            }
        }
        // DA1: Orca 1.4.278 shows a working worker as ready / in_progress / live.
        let mut w = worker(0, "ready");
        w.outcome = Some("in_progress".into());
        w.liveness = Some("live".into());
        assert_eq!(mb(vec![row("tab1:leaf1")], vec![], vec![w]), Ok(H.into()));
    }

    #[test]
    fn unknown_worker_state_rung_and_logged_once() {
        let (s, t) = snap(
            vec![row("tab1:leaf1")],
            vec![],
            vec![worker(0, "brand_new"), worker(3, "Not-Plain")],
        );
        let mut seen = Vec::new();
        let mut logged = Vec::new();
        for _ in 0..3 {
            let got = mailbox_with(&key(), &s, &t, &mut |f, v| {
                if log_unknown(&mut seen, f, v) {
                    logged.push(format!("{f}={v}"));
                }
            });
            assert_eq!(got.map(|m| m.as_str().to_owned()), Ok(H.into()));
        }
        // Once per distinct value per boot; a value outside `[a-z_]{1,32}` is logged as `?`.
        assert_eq!(logged, ["dispatch_status=brand_new", "liveness=Not-Plain"]);
        assert_eq!(seen, [Box::from("brand_new"), Box::from("?")]);
    }

    /// R3-2: every worker-state value Orca writes is classified, so none is logged as unknown.
    /// The recorded 1.4.259 worker list, plus the values Orca 1.4.285's orchestration reader
    /// writes: dispatch status (`pending`, `dispatched`, `completed`, `failed`,
    /// `circuit_broken`), terminal state (`active`, `retained`, `reclaimable`,
    /// `release_pending`, `released`, `release_unknown`), liveness verdict (`live`, `exited`,
    /// `unverifiable`), outcome (`in_progress`, `outcome_unknown`, `finished_unverified`,
    /// `succeeded`, `failed`).
    #[test]
    fn worker_states_classified() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/orca/1.4.259/orchestration.workerList.json"
        );
        let list: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).expect("fixture")).expect("json");
        let mut values: Vec<String> = Vec::new();
        for w in list["workers"].as_array().expect("workers") {
            for v in [
                &w["dispatchStatus"],
                &w["terminalState"],
                &w["projection"]["liveness"]["verdict"],
                &w["projection"]["outcome"],
            ] {
                values.extend(v.as_str().map(str::to_owned));
            }
        }
        assert!(values.iter().any(|v| v == "unverifiable"), "{values:?}");
        let orca = [
            "pending",
            "dispatched",
            "completed",
            "failed",
            "circuit_broken",
            "active",
            "retained",
            "reclaimable",
            "release_pending",
            "released",
            "release_unknown",
            "live",
            "exited",
            "unverifiable",
            "in_progress",
            "outcome_unknown",
            "finished_unverified",
            "succeeded",
        ];
        values.extend(orca.map(str::to_owned));
        for v in &values {
            assert!(
                SETTLED.contains(&v.as_str()) != KNOWN_LIVE.contains(&v.as_str()),
                "{v} unclassified or both"
            );
        }
        // A live coordinator worker row as pernixd saw it (R3-2): rung, nothing logged.
        let mut w = worker(0, "pending");
        w.terminal_state = Some("retained".into());
        w.liveness = Some("unverifiable".into());
        let (s, t) = snap(vec![row("tab1:leaf1")], vec![], vec![w]);
        let mut logged = Vec::new();
        let got = mailbox_with(&key(), &s, &t, &mut |f, v| logged.push(format!("{f}={v}")));
        assert_eq!(got.map(|m| m.as_str().to_owned()), Ok(H.into()));
        assert!(logged.is_empty(), "{logged:?}");
        // Settled by Orca's own terms: never rung.
        for (f, v) in [
            (0, "circuit_broken"),
            (2, "release_pending"),
            (2, "reclaimable"),
        ] {
            let got = mb(vec![row("tab1:leaf1")], vec![], vec![worker(f, v)]);
            assert_eq!(got, Err(NoMail::InactiveWorker), "field {f} = {v}");
        }
    }

    fn key_of(h: &str) -> Key {
        let mut s = State::default();
        s.apply(&Op::Key {
            w: 0,
            pane: Some("tab1:leaf1"),
            pty: Some("pty1"),
            h: Handle::new(h),
            wt: Some("wt1"),
            human: false,
            at: Millis(1),
        });
        s.keys.remove(&0).expect("key")
    }

    /// H1 was accepted on its row, then Orca gave the pane H2 (same incarnation). The rings
    /// follow the changed agent (R2.1, R4.1) and stop when its recorded process is gone.
    #[test]
    fn changed_agent_rings_on_current_row() {
        const H2: &str = "term_00000000-0000-4000-8000-00000000000b";
        let dir = Scratch::new("watch-changed");
        let data = DataDir(dir.to_path_buf());
        let alive = Arc::new(AtomicBool::new(true));
        let live = Arc::clone(&alive);
        let start_of: StartOf = Arc::new(move |_: u32| {
            if live.load(Ordering::SeqCst) {
                Ok(100u64)
            } else {
                Err(io::Error::from(io::ErrorKind::NotFound))
            }
        });
        let ids = load(&data, Millis(0), start_of);
        let mut row1 = term(H, "tab1:leaf1", None, "wt1");
        row1.incarnation = Some("inc-1".into());
        let p = published(vec![row1], &[], &[], Path::Socket);
        let c = Caller {
            proc: Proc {
                pid: 10,
                start: 100,
            },
            handle: Handle::new(H).unwrap(),
            pane: Some("tab1:leaf1".into()),
        };
        ids.verify(
            &claim(H, "tab1:leaf1", "wt1"),
            Some(&c),
            &p,
            NOW,
            Millis(NOW as i64),
            Look::Fresh,
        )
        .unwrap();
        let ids = Arc::new(ids);
        let view = |cur: &str, runs: Vec<Run>, workers: Vec<Worker>| {
            let mut row = term(cur, "tab1:leaf1", None, "wt1");
            row.incarnation = Some("inc-1".into());
            let mut s = Snapshot::empty();
            s.terminals.rows = Arc::from(vec![row]);
            s.runs.rows = Arc::from(runs);
            s.workers.rows = Arc::from(workers);
            let mut t = TermIndex::build(&s.terminals.rows, &s.runs.rows, &s.workers.rows);
            t.set_ids(Arc::clone(&ids));
            (s, t)
        };
        let ring = |cur: &str, runs: Vec<Run>, workers: Vec<Worker>| {
            let (s, t) = view(cur, runs, workers);
            mailbox(&key_of(H), &s, &t).map(|m| m.as_str().to_owned())
        };
        let on = |h: &str| Run {
            id: "run_a1".into(),
            coordinator_handle: Some(h.into()),
        };
        // No run: the current terminal, not the joined handle H1.
        assert_eq!(ring(H2, vec![], vec![]), Ok(H2.into()));
        // Run coordinated by the current handle: its run.
        assert_eq!(ring(H2, vec![on(H2)], vec![]), Ok("run:run_a1".into()));
        // Run coordinated by the old handle only: the current terminal.
        assert_eq!(ring(H2, vec![on(H)], vec![]), Ok(H2.into()));
        // Same, with a settled worker once run in the pane: still the current terminal, not
        // InactiveWorker.
        assert_eq!(
            ring(H2, vec![on(H)], vec![worker(0, "completed")]),
            Ok(H2.into())
        );
        // Handle not changed, same run and settled worker: the run.
        assert_eq!(
            ring(H, vec![on(H)], vec![worker(0, "completed")]),
            Ok("run:run_a1".into())
        );
        // Recorded process gone: no row for the agent, no ring.
        alive.store(false, Ordering::SeqCst);
        assert_eq!(ring(H2, vec![], vec![]), Err(NoMail::NoRow));
    }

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
