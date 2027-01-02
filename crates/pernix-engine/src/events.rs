//! Event log: ring of encoded frames plus broadcast (R3, arch §9.5).

use std::borrow::Cow;
use std::collections::VecDeque;
use std::collections::vec_deque;
use std::io::Write as _;

use bytes::Bytes;
use pernix_model::wire::{
    ActorView, EventDetail, EventId, EventIdent, EventKind, EventView, StoreErrorView,
};
use pernix_model::{
    ActorRef, Channel, ChatEvent, Handle, Item, ItemId, Millis, MissingExpert, NudgeTo, Op,
    ProjectKey, ThreadId, note,
};
use pernix_store::StoreError;
use tokio::sync::broadcast;

use crate::kind::{kind, submitted_missing, summary};

/// Ring and broadcast capacity.
pub const RING_CAP: usize = 2048;

/// Tells a UI stream to reread the board and open items (D10).
pub const RESYNC_FRAME: &[u8] = b"event: resync\ndata: {}\n\n";

/// Who an event is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActorKey {
    Human,
    System,
    Agent(Handle),
}

/// Draft-note events go to their author only (R3.9); wait lines to foreman keys only
/// (wait-permission D17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    All,
    Author(ActorKey),
    Foreman,
    /// One agent and the human's pages (quiet-items C3).
    Only(To),
}

/// The agent of [`Audience::Only`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// The coordinator, by the handle of his assignment.
    Coordinator(Handle),
    Foreman,
}

/// What a watch filter needs of one appended event, built without allocation (P7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meta {
    pub id: EventIdent,
    pub actor: ActorKey,
    pub thread: Option<ThreadId>,
    pub audience: Audience,
    pub at: Millis,
}

pub fn thread(op: &Op) -> Option<ThreadId> {
    match op {
        Op::ThreadOpened { thread, .. }
        | Op::Post { thread, .. }
        | Op::ThreadResolved { thread, .. }
        | Op::ThreadReopened(thread) => Some(*thread),
        _ => None,
    }
}

/// One encoded SSE frame.
#[derive(Clone, Debug)]
pub struct Ev {
    pub pos: u64,
    pub frame: Bytes,
    pub audience: Audience,
}

pub struct EventLog {
    boot: u64,
    next: u64,
    ring: VecDeque<Ev>,
    /// `next` at the last `resync`: a cursor below it missed that frame (G3).
    resynced: u64,
    /// Ring and broadcast capacity: `RING_CAP` outside tests.
    cap: usize,
    tx: broadcast::Sender<Ev>,
    parts: Parts,
}

/// Result of a resume request (R3.5, R3.6).
pub enum Since<'a> {
    Replay(vec_deque::Iter<'a, Ev>),
    Resync,
}

/// Owned texts an `EventView` borrows.
#[derive(Debug, Default)]
pub struct Parts {
    pub summary: String,
    pub read: String,
}

/// `ActorRef` resolved through the item's intern table.
pub fn actor_view(item: &Item, r: ActorRef) -> ActorView<'_> {
    match r {
        ActorRef::Human => ActorView::Human,
        ActorRef::System => ActorView::System,
        ActorRef::Agent(i) => item.actors.get(usize::from(i)).map_or(
            ActorView::Agent {
                handle: "",
                agent: "unknown",
                model: None,
                foreman: false,
            },
            |a| ActorView::Agent {
                handle: a.handle.as_str(),
                agent: a.agent.as_str(),
                model: a.model.as_ref().map(|m| m.as_str()),
                foreman: a.foreman,
            },
        ),
    }
}

pub fn actor_key(item: &Item, r: ActorRef) -> ActorKey {
    match r {
        ActorRef::Human => ActorKey::Human,
        ActorRef::System => ActorKey::System,
        ActorRef::Agent(i) => item
            .actors
            .get(usize::from(i))
            .map_or(ActorKey::System, |a| ActorKey::Agent(a.handle)),
    }
}

/// Index of history event `ix` within its idempotency key's group, file order (identity, P3 D17).
pub fn group(item: &Item, ix: usize) -> u16 {
    let h = item.history.as_slice();
    let Some(ev) = h.get(ix) else { return 0 };
    let n = h.iter().take(ix).filter(|e| e.key == ev.key).count();
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// `group` of every history event in one pass (replay of a whole item stays linear).
pub fn groups(item: &Item) -> Vec<u16> {
    let mut n: std::collections::HashMap<&str, u16> = std::collections::HashMap::new();
    item.history
        .as_slice()
        .iter()
        .map(|e| {
            let c = n.entry(e.key.as_str()).or_insert(0);
            let g = *c;
            *c = c.saturating_add(1);
            g
        })
        .collect()
}

/// Draft note changes reach their author only (R3.9).
pub fn audience(item: &Item, ix: usize) -> Audience {
    let h = item.history.as_slice();
    let ev = &h[ix];
    // A note was a draft at `ix` unless its ChangesRequested came earlier.
    let sent_before = |s| {
        h[..ix]
            .iter()
            .any(|e| matches!(e.op, Op::ChangesRequested { submission, .. } if submission == s))
    };
    // A note missing from `item.notes` was a draft deleted later (only drafts can be deleted).
    let draft = |id| match item.notes.iter().find(|n| n.id == id) {
        Some(n) => {
            (!n.sent.is_some_and(sent_before)).then(|| Audience::Author(actor_key(item, n.author)))
        }
        None => Some(Audience::Author(actor_key(item, ev.actor))),
    };
    match &ev.op {
        Op::NoteAdded(id) | Op::NoteEdited { note: id, .. } => draft(*id),
        // Only drafts can be deleted.
        Op::NoteDeleted(n) => Some(Audience::Author(actor_key(item, n.author))),
        // quiet-items C3, C4: a message to one agent wakes no other. A first wait and an early
        // end wake nobody: only the human's pages read them.
        Op::Nudge(n) if n.to == NudgeTo::Coordinator => Some(coordinator_at(item, ev.at)),
        Op::Nudge(_) | Op::Waits { again: true, .. } => Some(Audience::Only(To::Foreman)),
        Op::Waits { .. } | Op::WaitEnded { .. } => Some(Audience::Author(ActorKey::Human)),
        _ => None,
    }
    .unwrap_or(Audience::All)
}

/// The coordinator of `item` at `at`, by its newest assignment then.
fn coordinator_at(item: &Item, at: Millis) -> Audience {
    let then = item.assignments.iter().filter(|r| r.started <= at);
    let rec = then.max_by_key(|r| r.started);
    match rec.map(|r| actor_key(item, ActorRef::Agent(r.actor))) {
        Some(ActorKey::Agent(h)) => Audience::Only(To::Coordinator(h)),
        _ => Audience::Author(ActorKey::Human),
    }
}

/// View of history event `ix` of `item`; `parts` holds the texts it borrows.
pub fn view<'a>(
    item: &'a Item,
    ix: usize,
    pos: u64,
    boot: u64,
    parts: &'a mut Parts,
) -> EventView<'a> {
    view_in(item, ix, group(item, ix), pos, boot, &[], parts)
}

/// `view` with the event's `group` already known. `missing`: the required experts without an
/// answer that a `doc-submitted` line names (required-consult D8); empty for every other event.
pub fn view_in<'a>(
    item: &'a Item,
    ix: usize,
    group: u16,
    pos: u64,
    boot: u64,
    missing: &[MissingExpert],
    parts: &'a mut Parts,
) -> EventView<'a> {
    let ev = &item.history.as_slice()[ix];
    match &ev.op {
        Op::DocSubmitted(doc) if !missing.is_empty() => {
            submitted_missing(item, *doc, missing, &mut parts.summary);
        }
        op => summary(item, &item.history.as_slice()[..ix], op, &mut parts.summary),
    }
    parts.read.clear();
    let cr = match &ev.op {
        Op::ChangesRequested { submission, .. } => item
            .submissions
            .iter()
            .find(|s| s.id == *submission)
            .and_then(|s| match s.target {
                Some(at) => {
                    let a = item.attachments.iter().find(|a| a.id == at)?;
                    Some((s, Some(at), &*a.name))
                }
                None => Some((s, None, note::DESCRIPTION)),
            }),
        _ => None,
    };
    if let Some((_, at, file)) = cr {
        parts.read = match at {
            Some(_) => format!("pernix item notes {} {file}", item.id),
            None => format!("pernix item notes {} --description", item.id),
        };
    }
    let parts = &*parts;
    let detail = match cr {
        Some((s, at, file)) => EventDetail::ChangesRequested {
            op: Cow::Borrowed(&ev.op),
            attachment: at,
            file: file.into(),
            submission: s.id,
            notes: u16::try_from(s.notes.len()).unwrap_or(u16::MAX),
            read: (&*parts.read).into(),
        },
        None => EventDetail::Op(Cow::Borrowed(&ev.op)),
    };
    EventView {
        id: EventId {
            item: item.id,
            key: ev.key.as_str(),
            group,
        },
        pos,
        boot,
        at: ev.at,
        actor: actor_view(item, ev.actor),
        channel: ev.channel,
        kind: kind(&ev.op),
        summary: (&*parts.summary).into(),
        detail,
        thread: thread(&ev.op),
    }
}

/// `StoreError` variant name in kebab case (`wire::StoreErrorView.code`).
pub fn store_code(e: &StoreError) -> String {
    let dbg = format!("{e:?}");
    let name = dbg
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or("");
    let mut out = String::with_capacity(name.len() + 4);
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

impl EventLog {
    pub fn new(boot: u64) -> EventLog {
        EventLog {
            boot,
            next: 1,
            ring: VecDeque::with_capacity(RING_CAP),
            resynced: 0,
            cap: RING_CAP,
            tx: broadcast::channel(RING_CAP).0,
            parts: Parts::default(),
        }
    }

    pub fn boot(&self) -> u64 {
        self.boot
    }

    /// Encodes history event `ix` of `item` once, pushes it to the ring and broadcasts it; returns `(pos, meta, frame)`.
    pub fn append(&mut self, item: &Item, ix: usize) -> (u64, Meta, Bytes) {
        self.append_with(item, ix, &[])
    }

    /// `append` of a `doc-submitted` whose line names `missing` (required-consult D8).
    pub fn append_with(
        &mut self,
        item: &Item,
        ix: usize,
        missing: &[MissingExpert],
    ) -> (u64, Meta, Bytes) {
        let pos = self.next;
        let audience = audience(item, ix);
        let ev = &item.history.as_slice()[ix];
        let meta = Meta {
            id: EventIdent {
                item: item.id,
                key: ev.key,
                group: group(item, ix),
            },
            actor: actor_key(item, ev.actor),
            thread: thread(&ev.op),
            audience,
            at: ev.at,
        };
        let v = view_in(
            item,
            ix,
            meta.id.group,
            pos,
            self.boot,
            missing,
            &mut self.parts,
        );
        let frame = encode(self.boot, pos, &v);
        let out = frame.clone();
        self.push(Ev {
            pos,
            frame,
            audience,
        });
        (pos, meta, out)
    }

    /// Item-scoped store report (`report` kind, R12.5); not history.
    pub fn report(&mut self, item: ItemId, err: &StoreError, at: Millis) -> u64 {
        let pos = self.next;
        let code = store_code(err);
        let v = EventView {
            id: EventId {
                item,
                key: "",
                group: 0,
            },
            pos,
            boot: self.boot,
            at,
            actor: ActorView::System,
            channel: Channel::System,
            kind: EventKind::Report,
            summary: (&*code).into(),
            detail: EventDetail::Report(StoreErrorView {
                code: &code,
                item: Some(item),
                path: None,
            }),
            thread: None,
        };
        let frame = encode(self.boot, pos, &v);
        self.push(Ev {
            pos,
            frame,
            audience: Audience::All,
        })
    }

    /// `event: project` with `{"project":"<key>"}` for UI streams (project-store D13). A ring
    /// position, so `Last-Event-ID` replay covers it; no `Meta`, so `pernix watch` never sees it.
    pub fn project(&mut self, key: &ProjectKey) -> u64 {
        let pos = self.next;
        let mut buf = Vec::with_capacity(96);
        // Writes into a `Vec` cannot fail.
        let _ = write!(
            buf,
            "id: {:016x}-{pos}\nevent: project\ndata: {{\"project\":",
            self.boot
        );
        let _ = serde_json::to_writer(&mut buf, key.as_str());
        buf.extend_from_slice(b"}\n\n");
        self.push(Ev {
            pos,
            frame: Bytes::from(buf),
            audience: Audience::All,
        })
    }

    /// A consultation line of `item` (experts D11): an `ev` frame for UI streams, kind
    /// `consultation`. No history line, no `Meta`, so `pernix watch` and the doorbell never see it.
    pub fn consultation(&mut self, item: ItemId, id: pernix_model::ConsultId, at: Millis) -> u64 {
        let pos = self.next;
        let v = EventView {
            id: EventId {
                item,
                key: "",
                group: 0,
            },
            pos,
            boot: self.boot,
            at,
            actor: ActorView::System,
            channel: Channel::System,
            kind: EventKind::Consultation,
            summary: "".into(),
            detail: EventDetail::Consultation { consultation: id },
            thread: None,
        };
        let frame = encode(self.boot, pos, &v);
        self.push(Ev {
            pos,
            frame,
            audience: Audience::All,
        })
    }

    /// The expert assignments of `item` changed (it_6ecb454421 D2): an `ev` frame for UI streams,
    /// kind `item-experts`. No history line, no `Meta`, so `pernix watch` and the doorbell never
    /// see it.
    pub fn item_experts(&mut self, item: ItemId, at: Millis) -> u64 {
        self.ui_item(
            item,
            EventKind::ItemExperts,
            EventDetail::ItemExperts { item },
            at,
        )
    }

    /// The agent waits of `item` changed (wait-permission R1.1, R3.1): an `ev` frame for UI
    /// streams, kind `item-waits`, like `item_experts`.
    pub fn item_waits(&mut self, item: ItemId, at: Millis) -> u64 {
        self.ui_item(
            item,
            EventKind::ItemWaits,
            EventDetail::ItemWaits { item },
            at,
        )
    }

    fn ui_item(
        &mut self,
        item: ItemId,
        kind: EventKind,
        detail: EventDetail<'_>,
        at: Millis,
    ) -> u64 {
        let pos = self.next;
        let v = EventView {
            id: EventId {
                item,
                key: "",
                group: 0,
            },
            pos,
            boot: self.boot,
            at,
            actor: ActorView::System,
            channel: Channel::System,
            kind,
            summary: "".into(),
            detail,
            thread: None,
        };
        let frame = encode(self.boot, pos, &v);
        self.push(Ev {
            pos,
            frame,
            audience: Audience::All,
        })
    }

    /// `event: chat` with one change of a help chat (Help chats 1, R13.3): the data is the
    /// `ChatEvent`. UI streams reread what it names. A ring position like `message`. UI only
    /// (R13.6): `Author(Human)` reaches no CLI watch.
    pub fn chat(&mut self, ev: &ChatEvent) -> u64 {
        let pos = self.next;
        let mut buf = Vec::new();
        let _ = serde_json::to_writer(&mut buf, ev);
        let text = format!(
            "id: {:016x}-{pos}\nevent: chat\ndata: {}\n\n",
            self.boot,
            String::from_utf8_lossy(&buf)
        );
        self.push(Ev {
            pos,
            frame: Bytes::from(text),
            audience: Audience::Author(ActorKey::Human),
        })
    }

    /// `event: help` with `{}`: the state of Help changed; UI streams reread `GET /api/help`
    /// (R13.3). UI only, like `chat`.
    pub fn help(&mut self) -> u64 {
        let pos = self.next;
        let text = format!("id: {:016x}-{pos}\nevent: help\ndata: {{}}\n\n", self.boot);
        self.push(Ev {
            pos,
            frame: Bytes::from(text),
            audience: Audience::Author(ActorKey::Human),
        })
    }

    /// `event: message` with `{}`: UI streams reread the foreman messages (foreman-messages C4,
    /// C8). A ring position like `project`.
    pub fn message(&mut self) -> u64 {
        let pos = self.next;
        let text = format!(
            "id: {:016x}-{pos}\nevent: message\ndata: {{}}\n\n",
            self.boot
        );
        self.push(Ev {
            pos,
            frame: Bytes::from(text),
            audience: Audience::All,
        })
    }

    /// Test seam (faster-tests C8): a smaller ring and broadcast; only before any subscriber.
    #[cfg(feature = "seams")]
    pub(crate) fn set_cap(&mut self, cap: usize) {
        assert_eq!(self.tx.receiver_count(), 0, "set_cap after a subscriber");
        self.cap = cap;
        self.tx = broadcast::channel(cap).0;
        while self.ring.len() > cap {
            self.ring.pop_front();
        }
    }

    fn push(&mut self, ev: Ev) -> u64 {
        let pos = ev.pos;
        self.next += 1;
        if self.ring.len() >= self.cap {
            self.ring.pop_front();
        }
        // No subscriber is not an error.
        let _ = self.tx.send(ev.clone());
        self.ring.push_back(ev);
        pos
    }

    /// Events after `pos` of `boot`, or `Resync` when `pos` is from another boot, ahead of the
    /// log, older than the ring, or from before the last `resync` (R3.5, R3.6, G3).
    pub fn since(&self, boot: u64, pos: u64) -> Since<'_> {
        let oldest = self.ring.front().map_or(self.next, |e| e.pos);
        if boot != self.boot
            || pos >= self.next
            || pos.saturating_add(1) < oldest
            || pos < self.resynced
        {
            return Since::Resync;
        }
        let skip = usize::try_from(pos + 1 - oldest).unwrap_or(usize::MAX);
        Since::Replay(self.ring.range(skip.min(self.ring.len())..))
    }

    /// `resync` to live UI streams, and to UI cursors from before it via `since`; no ring entry,
    /// no position, no CLI watch line (D10, G3).
    pub fn resync(&mut self) {
        // Before the first event no cursor exists that could have missed the frame.
        if self.next > 1 {
            self.resynced = self.next;
        }
        let _ = self.tx.send(Ev {
            pos: self.next,
            frame: Bytes::from_static(RESYNC_FRAME),
            audience: Audience::All,
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Ev> {
        self.tx.subscribe()
    }
}

/// `id: <boot hex>-<pos>\nevent: ev\ndata: <EventView JSON>\n\n` (design "SSE frame").
fn encode(boot: u64, pos: u64, v: &EventView<'_>) -> Bytes {
    let mut buf = Vec::with_capacity(512);
    // Writes into a `Vec` cannot fail; serializing borrowed wire views cannot fail.
    let _ = write!(buf, "id: {boot:016x}-{pos}\nevent: ev\ndata: ");
    let _ = serde_json::to_writer(&mut buf, v);
    buf.extend_from_slice(b"\n\n");
    Bytes::from(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_pos(ev: &Ev) -> u64 {
        ev.pos
    }

    /// R13.6: `chat` and `help` reach UI streams only: `Author(Human)`, never `All`, so no CLI
    /// watch (which keeps `Author` events from every key) and no bell sees them.
    #[test]
    fn chat_and_help_events_are_ui_only() {
        use pernix_model::chat::{ChatChange, ChatEvent, ChatId};
        let mut log = EventLog::new(7);
        let ev = ChatEvent {
            chat: ChatId::parse("ch_0a1b2c3d4e").expect("chat id"),
            change: ChatChange::Turn,
            entry: Some(3),
        };
        log.chat(&ev);
        log.help();
        let Since::Replay(it) = log.since(7, 0) else {
            panic!("replay");
        };
        let all: Vec<&Ev> = it.collect();
        assert_eq!(all.len(), 2);
        for e in &all {
            assert_eq!(e.audience, Audience::Author(ActorKey::Human));
        }
        assert!(String::from_utf8_lossy(&all[0].frame).contains("event: chat\ndata: {"));
        assert!(String::from_utf8_lossy(&all[1].frame).contains("event: help\ndata: {}"));
    }

    fn count(s: Since<'_>) -> Option<usize> {
        match s {
            Since::Replay(it) => Some(it.count()),
            Since::Resync => None,
        }
    }

    #[test]
    fn store_code_is_kebab() {
        assert_eq!(store_code(&StoreError::UserUnset), "user-unset");
        assert_eq!(
            store_code(&StoreError::NotOwnItem { login: "x".into() }),
            "not-own-item"
        );
    }

    #[test]
    fn ring_since_and_broadcast() {
        let mut log = EventLog::new(7);
        let mut rx = log.subscribe();
        let id = ItemId::from_raw([1; 5]);
        assert_eq!(count(log.since(7, 0)), Some(0));
        for _ in 0..3 {
            log.report(id, &StoreError::UserUnset, Millis(5));
        }
        let got = rx.try_recv().unwrap();
        assert_eq!(got.pos, 1);
        let text = std::str::from_utf8(&got.frame).unwrap();
        assert!(
            text.starts_with("id: 0000000000000007-1\nevent: ev\ndata: {"),
            "{text}"
        );
        assert!(text.ends_with("}\n\n"));
        assert!(text.contains(r#""kind":"report""#));
        let Since::Replay(it) = log.since(7, 1) else {
            panic!()
        };
        assert_eq!(it.map(frame_pos).collect::<Vec<_>>(), [2, 3]);
        assert!(matches!(log.since(8, 1), Since::Resync));
        assert_eq!(count(log.since(7, 3)), Some(0));
        assert!(matches!(log.since(7, 4), Since::Resync));
        for _ in 0..RING_CAP {
            log.report(id, &StoreError::UserUnset, Millis(5));
        }
        // Ring holds 4..=2051; pos 3 is still contiguous, pos 2 is not.
        assert_eq!(count(log.since(7, 3)), Some(RING_CAP));
        assert!(matches!(log.since(7, 2), Since::Resync));
    }

    /// G3: a cursor from before a `resync` replays as `Resync`, so a UI stream that missed the
    /// live frame still rereads the board; a cursor after it replays normally.
    #[test]
    fn cursor_before_resync_resyncs() {
        let mut log = EventLog::new(7);
        let id = ItemId::from_raw([1; 5]);
        log.report(id, &StoreError::UserUnset, Millis(5));
        log.report(id, &StoreError::UserUnset, Millis(5));
        assert_eq!(count(log.since(7, 1)), Some(1));
        log.resync();
        assert!(matches!(log.since(7, 0), Since::Resync));
        assert!(matches!(log.since(7, 1), Since::Resync));
        assert!(matches!(log.since(7, 2), Since::Resync));
        log.report(id, &StoreError::UserUnset, Millis(5));
        assert!(matches!(log.since(7, 2), Since::Resync));
        assert_eq!(count(log.since(7, 3)), Some(0));
    }
}
