//! `pernix watch` stdout lines (design "Line format", R6). Stable: a change is a `protocol`
//! change (R6.7). Human lines are written into a reused `Vec` (no allocation when no string
//! field carries a JSON escape); `--json` splices the frame's `data` bytes into a `WatchLine`.

use std::borrow::Cow;
use std::io::Write as _;

use pernix_model::text::parse_idem_key;
use pernix_model::wire::{
    EventIdent, MessageEvent, MessageEventKind, NewsEvent, PauseBy, PauseEvent, WatchLine,
    WatchState,
};
use pernix_model::{Handle, ItemId, ThreadId};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, SeqAccess, Visitor};

/// Longest summary and subject, in chars.
pub const CUT: usize = 200;

/// The fields of an `EventView` frame a line needs, borrowed from the frame.
#[derive(Debug, PartialEq, Eq)]
pub struct Event<'a> {
    pub ident: EventIdent,
    pub actor: Actor<'a>,
    pub kind: &'a str,
    pub summary: Cow<'a, str>,
    pub thread: Option<ThreadId>,
    /// `changes-requested` file name; the line builds the read command from it (R6.2).
    pub file: Option<Cow<'a, str>>,
    /// The `changes-requested` notes are on the item description: `--description`, not `file`.
    pub description: bool,
    /// A `start-requested` op: the line appends the start command (assignee-start R3.7).
    pub start: bool,
    /// That op is a restart request (Q7 b1): the command gets `--restart --cause`.
    pub restart: bool,
    /// A `doc-outdated` op that asks: the doc whose decision the line names (C5).
    pub decide: Option<String>,
    /// A `wait` event's agent: its watch line (wait-permission D17).
    pub wait: Option<WaitFields>,
    /// A `start-blocked` op: its watch line (wait-permission D15).
    pub blocked: Option<BlockedFields>,
}

/// The printed fields of a `wait` agent. Role and kind stay text, so a value a newer pernixd
/// adds prints by name instead of dropping the frame (CTR-1).
#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct WaitFields {
    pub role: String,
    pub kind: String,
    pub terminal: Handle,
}

/// The printed fields of a `start-blocked` op; role stays text (CTR-1, as [`WaitFields`]).
#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct BlockedFields {
    pub role: String,
    pub reason: String,
    pub terminal: Handle,
}

/// [`ActorView`] plus `Other(variant)`: an actor kind from a newer daemon prints by name (R2-F14).
#[derive(Debug, PartialEq, Eq)]
pub enum Actor<'a> {
    Human,
    System,
    Agent { handle: &'a str, foreman: bool },
    Other(&'a str),
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
struct EvWire<'a> {
    id: IdWire<'a>,
    #[serde(deserialize_with = "actor")]
    actor: Actor<'a>,
    kind: &'a str,
    #[serde(deserialize_with = "summary")]
    summary: Cow<'a, str>,
    /// The `changes-requested` file and the `start-requested` op; other variants skipped.
    #[serde(deserialize_with = "detail")]
    detail: Detail<'a>,
    #[serde(default)]
    thread: Option<ThreadId>,
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
struct IdWire<'a> {
    item: ItemId,
    key: &'a str,
    group: u16,
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
struct CrWire<'a> {
    #[serde(borrow)]
    file: Cow<'a, str>,
    /// Absent: the notes are on the item description.
    #[serde(default)]
    attachment: Option<&'a str>,
    /// Nested: an unknown field would be skipped by `IgnoredAny`.
    #[serde(rename = "op")]
    _op: Skip,
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
struct AgentWire<'a> {
    handle: &'a str,
    foreman: bool,
}

/// Externally tagged `ActorView`, any unknown variant kept by name.
fn actor<'de, D: Deserializer<'de>>(d: D) -> Result<Actor<'de>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Actor<'de>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an actor")
        }
        fn visit_borrowed_str<E>(self, s: &'de str) -> Result<Actor<'de>, E> {
            Ok(match s {
                "human" => Actor::Human,
                "system" => Actor::System,
                _ => Actor::Other(s),
            })
        }
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Actor<'de>, A::Error> {
            let Some(tag) = a.next_key::<&'de str>()? else {
                return Err(serde::de::Error::custom("empty actor"));
            };
            let v = if tag == "agent" {
                let w: AgentWire<'de> = a.next_value()?;
                Actor::Agent {
                    handle: w.handle,
                    foreman: w.foreman,
                }
            } else {
                a.next_value::<Skip>()?;
                Actor::Other(tag)
            };
            while a.next_entry::<Skip, Skip>()?.is_some() {}
            Ok(v)
        }
    }
    d.deserialize_any(V)
}

/// What a line needs of an `EventDetail`.
#[derive(Default)]
struct Detail<'a> {
    file: Option<Cow<'a, str>>,
    description: bool,
    start: bool,
    restart: bool,
    decide: Option<String>,
    wait: Option<WaitFields>,
    blocked: Option<BlockedFields>,
}

/// `EventDetail::Wait`: `{"wait": {"wait": AgentWait}}`, the inner `wait` is the field.
#[derive(Deserialize)]
struct WaitDetail {
    wait: WaitFields,
}

/// Externally tagged `EventDetail`: the `changes-requested` file and whether an `op` is
/// `start-requested`; any other variant skipped.
fn detail<'de, D: Deserializer<'de>>(d: D) -> Result<Detail<'de>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Detail<'de>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an event detail")
        }
        fn visit_borrowed_str<E>(self, _: &'de str) -> Result<Self::Value, E> {
            Ok(Detail::default())
        }
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut d = Detail::default();
            while let Some(tag) = a.next_key::<&'de str>()? {
                if tag == "changes-requested" {
                    let cr = a.next_value::<CrWire<'de>>()?;
                    d.description = cr.attachment.is_none();
                    d.file = Some(cr.file);
                } else if tag == "op" {
                    let op = a.next_value::<StartOp>()?;
                    (d.start, d.restart, d.blocked, d.decide) =
                        (op.start, op.restart, op.blocked, op.decide);
                } else if tag == "wait" {
                    d.wait = Some(a.next_value::<WaitDetail>()?.wait);
                } else {
                    a.next_value::<Skip>()?;
                }
            }
            Ok(d)
        }
    }
    d.deserialize_any(V)
}

/// Externally tagged `Op`: whether it is `start-requested`, and its `restart` field; or the
/// `start-blocked` payload; or the doc of an asking `doc-outdated`.
#[derive(Default)]
struct StartOp {
    start: bool,
    restart: bool,
    blocked: Option<BlockedFields>,
    decide: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutdatedFields {
    doc: String,
    asked: bool,
}

#[derive(Deserialize)]
struct StartFields {
    #[serde(default)]
    restart: bool,
}

impl<'de> Deserialize<'de> for StartOp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<StartOp, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StartOp;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an op")
            }
            fn visit_str<E>(self, _: &str) -> Result<StartOp, E> {
                Ok(StartOp::default())
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<StartOp, A::Error> {
                let mut op = StartOp::default();
                while let Some(tag) = a.next_key::<&'de str>()? {
                    if tag == "start-requested" {
                        op.start = true;
                        op.restart = a.next_value::<StartFields>()?.restart;
                    } else if tag == "start-blocked" {
                        op.blocked = Some(a.next_value::<BlockedFields>()?);
                    } else if tag == "doc-outdated" {
                        let o = a.next_value::<OutdatedFields>()?;
                        op.decide = o.asked.then_some(o.doc);
                    } else {
                        a.next_value::<Skip>()?;
                    }
                }
                Ok(op)
            }
        }
        d.deserialize_any(V)
    }
}

thread_local! {
    /// Reused buffer of an escaped summary: taken by [`summary`], given back when the `Event`
    /// drops, so an escaped summary costs only serde_json's scratch (K18: +1 per escaped field).
    static SUMMARY: std::cell::Cell<String> = const { std::cell::Cell::new(String::new()) };
}

fn summary<'de, D: Deserializer<'de>>(d: D) -> Result<Cow<'de, str>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Cow<'de, str>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a string")
        }
        fn visit_borrowed_str<E>(self, s: &'de str) -> Result<Cow<'de, str>, E> {
            Ok(Cow::Borrowed(s))
        }
        fn visit_str<E>(self, s: &str) -> Result<Cow<'de, str>, E> {
            let mut b = SUMMARY.take();
            b.clear();
            b.push_str(s);
            Ok(Cow::Owned(b))
        }
    }
    d.deserialize_str(V)
}

impl Drop for Event<'_> {
    fn drop(&mut self) {
        if let Cow::Owned(s) = std::mem::take(&mut self.summary) {
            SUMMARY.set(s);
        }
    }
}

/// Skips any JSON value level by level. `IgnoredAny` makes serde_json push onto a fresh scratch
/// `Vec` for values nested 2+ deep (1 allocation per event, K18 budget 0); this visits each level
/// instead, so only an escaped string (decoded into scratch) allocates.
struct Skip;

impl<'de> Deserialize<'de> for Skip {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Skip, D::Error> {
        d.deserialize_any(Skip)
    }
}

impl<'de> Visitor<'de> for Skip {
    type Value = Skip;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("any value")
    }
    fn visit_bool<E>(self, _: bool) -> Result<Skip, E> {
        Ok(Skip)
    }
    fn visit_i64<E>(self, _: i64) -> Result<Skip, E> {
        Ok(Skip)
    }
    fn visit_u64<E>(self, _: u64) -> Result<Skip, E> {
        Ok(Skip)
    }
    fn visit_f64<E>(self, _: f64) -> Result<Skip, E> {
        Ok(Skip)
    }
    fn visit_str<E>(self, _: &str) -> Result<Skip, E> {
        Ok(Skip)
    }
    fn visit_unit<E>(self) -> Result<Skip, E> {
        Ok(Skip)
    }
    fn visit_none<E>(self) -> Result<Skip, E> {
        Ok(Skip)
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Skip, D::Error> {
        Skip::deserialize(d)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Skip, A::Error> {
        while a.next_element::<Skip>()?.is_some() {}
        Ok(Skip)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Skip, A::Error> {
        while a.next_entry::<Skip, Skip>()?.is_some() {}
        Ok(Skip)
    }
}

/// Decodes an `ev` frame's `data`; `None` = not an `EventView`.
pub fn decode_event(data: &[u8]) -> Option<Event<'_>> {
    let w: EvWire<'_> = serde_json::from_slice(data).ok()?;
    Some(Event {
        ident: EventIdent {
            item: w.id.item,
            key: parse_idem_key(w.id.key).ok()?,
            group: w.id.group,
        },
        actor: w.actor,
        kind: w.kind,
        summary: w.summary,
        thread: w.thread,
        file: w.detail.file,
        description: w.detail.description,
        start: w.detail.start,
        restart: w.detail.restart,
        decide: w.detail.decide,
        wait: w.detail.wait,
        blocked: w.detail.blocked,
    })
}

/// CR, LF, TAB -> one space each; at most `max` chars.
pub(crate) fn clean(out: &mut Vec<u8>, s: &str, max: usize) {
    let mut b = [0u8; 4];
    for c in s.chars().take(max) {
        let c = if matches!(c, '\r' | '\n' | '\t') {
            ' '
        } else {
            c
        };
        out.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
    }
}

const THREAD_KINDS: [&str; 3] = ["thread-open", "thread-post", "thread-state"];

/// `<item> <kind> <key>/<group> by=<actor> [th=<thread> ]<summary>[ | read: <command>]\n`;
/// `start-requested` ends with ` | run: pernix item start <item>` (restart request:
/// ` --restart --cause "<text>"` appended).
pub fn event(out: &mut Vec<u8>, e: &Event<'_>) {
    let id = &e.ident;
    // Writes into a `Vec` cannot fail.
    let _ = write!(out, "{} ", id.item);
    clean(out, e.kind, usize::MAX);
    let _ = write!(out, " {}/{} by=", id.key, id.group);
    match e.actor {
        Actor::Human => out.extend_from_slice(b"human"),
        Actor::System => out.extend_from_slice(b"system"),
        Actor::Agent { handle, foreman } => {
            clean(out, handle, usize::MAX);
            if foreman {
                out.push(b'*');
            }
        }
        Actor::Other(name) => clean(out, name, usize::MAX),
    }
    out.push(b' ');
    if let Some(th) = e.thread.filter(|_| THREAD_KINDS.contains(&e.kind)) {
        let _ = write!(out, "th={th} ");
    }
    clean(out, &e.summary, CUT);
    if e.description {
        let _ = write!(out, " | read: pernix item notes {} --description", id.item);
    } else if let Some(file) = &e.file {
        let _ = write!(out, " | read: pernix item notes {} ", id.item);
        if file.starts_with('-') {
            out.extend_from_slice(b"-- "); // else the name parses as a flag
        }
        quote(out, file);
    }
    if let Some(doc) = &e.decide {
        let _ = write!(
            out,
            " | decide: pernix doc decide {} {doc} --fits|--matters --reason \"<why>\"",
            id.item
        );
    }
    if e.start {
        let _ = write!(out, " | run: pernix item start {}", id.item);
        if e.restart {
            out.extend_from_slice(br#" --restart --cause "<text>""#);
        }
    }
    out.push(b'\n');
}

/// `<id> message|message-answer <id>/<n> by=human <summary> | read: pernix message show <id>\n`
/// (foreman-messages C7). The summary already starts with the message kind.
pub fn message(out: &mut Vec<u8>, e: &MessageEvent) {
    let kind = match e.kind {
        MessageEventKind::Message => "message",
        MessageEventKind::MessageAnswer => "message-answer",
    };
    // Writes into a `Vec` cannot fail.
    let _ = write!(out, "{} {kind} {}/{} by=human ", e.id, e.id, e.n);
    clean(out, &e.summary, CUT);
    let _ = writeln!(out, " | read: pernix message show {}", e.id);
}

/// A pause or resume line (pause-agents C5), fixed text; the reason is cleaned to one line.
pub fn pause(out: &mut Vec<u8>, e: &PauseEvent) {
    let by = match e.by {
        PauseBy::Human => "you",
        PauseBy::Foreman => "the foreman",
    };
    let at = crate::out::utc(e.at);
    clean(out, &e.name, usize::MAX);
    if !e.paused {
        let _ = writeln!(
            out,
            " resume by {by} at {at}. Drain your watch lines and go on from where you stopped."
        );
        return;
    }
    // Writes into a `Vec` cannot fail.
    let _ = write!(out, " pause by {by} at {at}");
    if let Some(r) = &e.reason {
        out.extend_from_slice(b": ");
        clean(out, r, usize::MAX);
    }
    let _ = writeln!(
        out,
        ". Finish the current step, commit finished work, leave no half-written file, start nothing new, end the turn and wait for resume."
    );
}

/// An upgrade line: the daemon's text, cleaned to one line.
pub fn news(out: &mut Vec<u8>, e: &NewsEvent) {
    clean(out, &e.text, usize::MAX);
    out.push(b'\n');
}

/// `<item> start-blocked <role> <reason> <terminal>\n`: a start failed while its agent waited
/// (wait-permission R4.4). The reason is Orca's text, cleaned to one line.
pub fn start_blocked(out: &mut Vec<u8>, item: ItemId, role: &str, reason: &str, terminal: &str) {
    // Writes into a `Vec` cannot fail.
    let _ = write!(out, "{item} start-blocked {role} ");
    clean(out, reason, usize::MAX);
    let _ = writeln!(out, " {terminal}");
}

/// `<item> wait <role> <kind> <terminal>: the person answers in the terminal\n`: an agent waits
/// for the person (wait-permission R9.2).
pub fn wait(out: &mut Vec<u8>, item: ItemId, role: &str, kind: &str, terminal: &str) {
    // Writes into a `Vec` cannot fail.
    let _ = writeln!(
        out,
        "{item} wait {role} {kind} {terminal}: the person answers in the terminal"
    );
}

/// Display-only POSIX shell quoting of a file name (P2 names may hold any char but `/` and
/// `\`): bare when only `[A-Za-z0-9._/-]`, else `'...'` with `'` as `'\''`, or `$'...'` with
/// escapes when it holds a control char, so the line stays one line.
pub(crate) fn quote(out: &mut Vec<u8>, s: &str) {
    let bare = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-');
    if !s.is_empty() && s.chars().all(bare) {
        out.extend_from_slice(s.as_bytes());
    } else if !s.chars().any(char::is_control) {
        out.push(b'\'');
        for &x in s.as_bytes() {
            if x == b'\'' {
                out.extend_from_slice(b"'\\''");
            } else {
                out.push(x);
            }
        }
        out.push(b'\'');
    } else {
        out.extend_from_slice(b"$'");
        let mut b = [0u8; 4];
        for c in s.chars() {
            match c {
                '\\' => out.extend_from_slice(b"\\\\"),
                '\'' => out.extend_from_slice(b"\\'"),
                '\n' => out.extend_from_slice(b"\\n"),
                '\r' => out.extend_from_slice(b"\\r"),
                '\t' => out.extend_from_slice(b"\\t"),
                c if c.is_control() => {
                    for x in c.encode_utf8(&mut b).bytes() {
                        let _ = write!(out, "\\x{x:02x}");
                    }
                }
                c => out.extend_from_slice(c.encode_utf8(&mut b).as_bytes()),
            }
        }
        out.push(b'\'');
    }
}

/// `pernix: <state text>\n`
pub fn state(out: &mut Vec<u8>, s: &WatchState<'_>) {
    out.extend_from_slice(b"pernix: ");
    match s {
        WatchState::DaemonUnavailable { reason } => {
            out.extend_from_slice(b"daemon unavailable: ");
            clean(out, reason, CUT);
        }
        WatchState::DaemonOk => out.extend_from_slice(b"daemon ok"),
        WatchState::Replaced => out.extend_from_slice(b"replaced by another watch"),
        WatchState::StateReset => {
            out.extend_from_slice(b"watch state was reset; earlier events may repeat or be missing")
        }
        WatchState::ProtocolMismatch { daemon, cli } => {
            let _ = write!(out, "protocol mismatch: daemon {daemon}, cli {cli}");
        }
        WatchState::NotVerified { reason } => {
            out.extend_from_slice(b"not verified: ");
            clean(out, reason, CUT);
        }
        WatchState::Exit { signal } => {
            out.extend_from_slice(b"stopped by ");
            clean(out, signal, CUT);
        }
        WatchState::Resumed {
            since,
            items,
            threads,
            board,
            sample,
        } => {
            let since = crate::out::utc(*since);
            let _ = write!(
                out,
                "resumed under a new watcher key; the previous key for this worktree \
                 (last used {since}) watched {items} items, {threads} threads"
            );
            if *board {
                out.extend_from_slice(b", a board query");
            }
            let _ = write!(
                out,
                "; changes after {since} were not replayed: check them with pernix item show <id>"
            );
            if !sample.is_empty() {
                out.extend_from_slice(b" (");
                for (i, id) in sample.iter().enumerate() {
                    if i > 0 {
                        out.push(b' ');
                    }
                    let _ = write!(out, "{id}");
                }
                let more = (*items as usize).saturating_sub(sample.len());
                if more > 0 {
                    let _ = write!(out, " +{more} more");
                }
                out.push(b')');
            }
        }
        WatchState::CaughtUp => out.extend_from_slice(b"caught up"),
        WatchState::Unreadable { item } => {
            let _ = write!(
                out,
                "item {item} is unreadable; its events were not delivered and are acknowledged"
            );
        }
    }
    out.push(b'\n');
}

/// `--json`: `{"type":<ty>,<ty>:<data>}\n`, `data` = the frame's JSON byte for byte.
pub fn splice(out: &mut Vec<u8>, ty: &str, data: &[u8]) {
    let _ = write!(out, "{{\"type\":\"{ty}\",\"{ty}\":");
    out.extend_from_slice(data);
    out.extend_from_slice(b"}\n");
}

/// `--json` for a state the CLI decides itself.
pub fn state_json(out: &mut Vec<u8>, s: &WatchState<'_>) {
    let line = WatchLine::State { state: s.clone() };
    // shortcut: `WatchState` has no fallible serialize path.
    let _ = serde_json::to_writer(&mut *out, &line);
    out.push(b'\n');
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::wire::{ActorView, EventDetail, EventId, EventKind, EventView};
    use pernix_model::{AttachmentId, Channel, Millis, Op, Status, SubmissionId};
    use serde_json::Value;

    fn it() -> ItemId {
        ItemId::parse("it_3f9a01c2d4").unwrap()
    }
    fn th() -> ThreadId {
        ThreadId::parse("th_0200000000").unwrap()
    }

    fn frame(
        kind: EventKind,
        actor: ActorView<'_>,
        summary: &str,
        detail: EventDetail<'_>,
        thread: Option<ThreadId>,
    ) -> Vec<u8> {
        let v = EventView {
            id: EventId {
                item: it(),
                key: "k_7a2f",
                group: 0,
            },
            pos: 0,
            boot: 7,
            at: Millis(1),
            actor,
            channel: Channel::CliTerminal,
            kind,
            summary: summary.into(),
            detail,
            thread,
        };
        serde_json::to_vec(&v).unwrap()
    }

    fn op() -> Op {
        Op::Created {
            status: Status::Planned,
            quote: None,
        }
    }

    fn human(data: &[u8]) -> String {
        let mut out = Vec::new();
        event(&mut out, &decode_event(data).unwrap());
        String::from_utf8(out).unwrap()
    }

    fn agent(handle: &str, foreman: bool) -> ActorView<'_> {
        ActorView::Agent {
            handle,
            agent: "claude",
            model: Some("opus"),
            foreman,
        }
    }

    /// Dead-worker watch line (assignee-start Q7 a2): the generic line, its detail skipped.
    #[test]
    fn attention_line() {
        let detail = EventDetail::Attention {
            reason: pernix_model::FlagReason::TerminalGone,
            dispatch: pernix_model::text::parse_dispatch_id("ctx_702cb0f3d905").unwrap(),
        };
        let data = frame(
            EventKind::Attention,
            ActorView::System,
            "worker terminal gone",
            detail,
            None,
        );
        assert!(std::str::from_utf8(&data).unwrap().contains(
            r#""detail":{"attention":{"reason":"terminal-gone","dispatch":"ctx_702cb0f3d905"}}"#
        ));
        assert_eq!(
            human(&data),
            "it_3f9a01c2d4 attention k_7a2f/0 by=system worker terminal gone\n"
        );
    }

    #[test]
    fn event_lines() {
        let op = op();
        let d = || EventDetail::Op(Cow::Borrowed(&op));
        assert_eq!(
            human(&frame(
                EventKind::ThreadPost,
                agent("term_1b2c", false),
                "Can we split the cursor work?",
                d(),
                Some(th())
            )),
            "it_3f9a01c2d4 thread-post k_7a2f/0 by=term_1b2c th=th_0200000000 Can we split the cursor work?\n"
        );
        for k in [EventKind::ThreadOpen, EventKind::ThreadState] {
            assert!(
                human(&frame(k, ActorView::Human, "s", d(), Some(th())))
                    .contains(" th=th_0200000000 s\n")
            );
        }
        // `th=` only on thread kinds.
        assert_eq!(
            human(&frame(
                EventKind::Status,
                ActorView::System,
                "planned -> doing",
                d(),
                Some(th())
            )),
            "it_3f9a01c2d4 status k_7a2f/0 by=system planned -> doing\n"
        );
        assert_eq!(
            human(&frame(
                EventKind::Created,
                agent("term_9f", true),
                "created",
                d(),
                None
            )),
            "it_3f9a01c2d4 created k_7a2f/0 by=term_9f* created\n"
        );
        let cr = EventDetail::ChangesRequested {
            op: Cow::Borrowed(&op),
            attachment: Some(AttachmentId::from_raw([1; 5])),
            file: "design.md".into(),
            submission: SubmissionId::from_raw([2; 5]),
            notes: 2,
            read: "pernix item notes it_3f9a01c2d4 design.md".into(),
        };
        assert_eq!(
            human(&frame(
                EventKind::ChangesRequested,
                ActorView::Human,
                "2 notes on design.md",
                cr,
                None
            )),
            "it_3f9a01c2d4 changes-requested k_7a2f/0 by=human 2 notes on design.md | read: pernix item notes it_3f9a01c2d4 design.md\n"
        );
        // CR/LF/TAB -> space, quotes and non-ASCII kept (escaped in JSON: `Cow::Owned`), 200-char cut.
        let tricky = format!("a\r\nb\tc \"q\" caf\u{e9}{}", "x".repeat(300));
        let line = human(&frame(
            EventKind::Field,
            ActorView::Human,
            &tricky,
            d(),
            None,
        ));
        let want = format!("a  b c \"q\" caf\u{e9}{}", "x".repeat(CUT - 15));
        assert_eq!(
            line,
            format!("it_3f9a01c2d4 field k_7a2f/0 by=human {want}\n")
        );
        assert_eq!(want.chars().count(), CUT);
    }

    /// C5: an asking `doc-outdated` line names the decision command; a line that does not ask
    /// names none.
    #[test]
    fn doc_outdated_decide_suffix() {
        let op = Op::DocOutdated {
            doc: pernix_model::DocKind::Design,
            by: pernix_model::DocKind::Requirements,
            asked: true,
        };
        let f = frame(
            EventKind::Doc,
            ActorView::System,
            "requirements changed after design was approved",
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        );
        assert_eq!(
            human(&f),
            "it_3f9a01c2d4 doc k_7a2f/0 by=system requirements changed after design was approved | decide: pernix doc decide it_3f9a01c2d4 design --fits|--matters --reason \"<why>\"\n"
        );
        let op = Op::DocOutdated {
            doc: pernix_model::DocKind::Design,
            by: pernix_model::DocKind::Requirements,
            asked: false,
        };
        let f = frame(
            EventKind::Doc,
            ActorView::System,
            "design back to draft: requirements changed",
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        );
        assert!(!human(&f).contains(" | decide:"));
    }

    /// 2027-01-01-waiting-coordinators R1: the wake-up text carries the instruction, so the line
    /// gets no suffix.
    #[test]
    fn nudge_has_no_suffix() {
        let summary = "Waiting for anything? pernix item wait it_3f9a01c2d4 --for \"<foreman|what>\" --until <YYYY-MM-DDTHH:MM:SSZ>. Else: write design (Specifying, inactive 15m). t";
        let line = |to| {
            let op = Op::Nudge(pernix_model::Nudge {
                to,
                why: pernix_model::NudgeWhy::Quiet,
                step: pernix_model::OpenStep::WriteDoc(pernix_model::DocKind::Design),
            });
            human(&frame(
                EventKind::Nudge,
                ActorView::System,
                summary,
                EventDetail::Op(Cow::Borrowed(&op)),
                None,
            ))
        };
        let start = format!("it_3f9a01c2d4 nudge k_7a2f/0 by=system {summary}");
        assert_eq!(
            line(pernix_model::NudgeTo::Coordinator),
            format!("{start}\n")
        );
        assert_eq!(line(pernix_model::NudgeTo::Foreman), format!("{start}\n"));
    }

    /// R3.7: a start request names the command to run.
    #[test]
    fn start_requested_run_suffix() {
        let op = Op::StartRequested {
            agent: pernix_model::text::parse_agent_name("claude").unwrap(),
            model: pernix_model::text::parse_model_name("opus-5.5").unwrap(),
            restart: false,
        };
        let f = frame(
            EventKind::Assign,
            ActorView::Human,
            "start requested for claude \u{b7} opus-5.5",
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        );
        assert!(decode_event(&f).unwrap().start);
        assert_eq!(
            human(&f),
            "it_3f9a01c2d4 assign k_7a2f/0 by=human start requested for claude \u{b7} opus-5.5 | run: pernix item start it_3f9a01c2d4\n"
        );
        // Any other op: no suffix.
        let other = op_line();
        assert!(!other.contains(" | run:"), "{other}");

        // Restart request (Q7 b1): the restart flags follow.
        let op = Op::StartRequested {
            agent: pernix_model::text::parse_agent_name("claude").unwrap(),
            model: pernix_model::text::parse_model_name("opus-5.5").unwrap(),
            restart: true,
        };
        let f = frame(
            EventKind::Assign,
            ActorView::Human,
            "restart requested for claude \u{b7} opus-5.5",
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        );
        assert_eq!(
            human(&f),
            "it_3f9a01c2d4 assign k_7a2f/0 by=human restart requested for claude \u{b7} opus-5.5 | run: pernix item start it_3f9a01c2d4 --restart --cause \"<text>\"\n"
        );
    }

    fn op_line() -> String {
        let op = op();
        human(&frame(
            EventKind::Assign,
            ActorView::Human,
            "s",
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        ))
    }

    /// R10.2 (DD1): `<id> dag <key>/<group> by=<actor> <coord> <change>`; the escalation's
    /// `| decide:` command comes whole from the engine summary, never cut, never doubled.
    #[test]
    fn dag_escalation_line() {
        // A 31-byte coord: the longest line still fits the 200-char cut.
        let coord = pernix_model::parse_coord("10.20.30.40.50.60.70.80.90.11.1").unwrap();
        let op = Op::Dag(Box::new(pernix_model::DagChange::Escalated {
            coord,
            rejects: 3,
        }));
        let decide = format!(
            "pernix spec event {} override --coord {coord} --reason \"<text>\"",
            it()
        );
        let summary = format!("{coord} escalated after 3 rejects | decide: {decide}");
        let line = human(&frame(
            EventKind::Dag,
            agent("term_a1", false),
            &summary,
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        ));
        assert_eq!(
            line,
            format!("{} dag k_7a2f/0 by=term_a1 {summary}\n", it())
        );
        assert_eq!(line.matches(" | decide: ").count(), 1, "{line}");
        assert!(!line.contains(" | run:"), "{line}");
        // A round line: coord first, no suffix.
        let line = human(&frame(
            EventKind::Dag,
            ActorView::Human,
            "2.1 round 1 approve",
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        ));
        assert_eq!(
            line,
            format!("{} dag k_7a2f/0 by=human 2.1 round 1 approve\n", it())
        );
    }

    /// F15: the read command quotes the file name for display; it never runs a shell.
    #[test]
    fn read_suffix_quotes_file_names() {
        let op = op();
        let line = |file: &str| {
            let cr = EventDetail::ChangesRequested {
                op: Cow::Borrowed(&op),
                attachment: Some(AttachmentId::from_raw([1; 5])),
                file: file.into(),
                submission: SubmissionId::from_raw([2; 5]),
                notes: 1,
                // The engine's unquoted form is ignored.
                read: format!("pernix item notes it_3f9a01c2d4 {file}").into(),
            };
            let l = human(&frame(
                EventKind::ChangesRequested,
                ActorView::Human,
                "s",
                cr,
                None,
            ));
            assert_eq!(l.matches('\n').count(), 1, "{l:?}");
            let (_, cmd) = l
                .split_once(" | read: pernix item notes it_3f9a01c2d4 ")
                .unwrap();
            cmd.strip_suffix('\n').unwrap().to_owned()
        };
        for (file, want) in [
            ("plan_v2.md", "plan_v2.md"),
            ("a b.md", "'a b.md'"),
            ("a$(cmd).md", "'a$(cmd).md'"),
            ("it's.md", r"'it'\''s.md'"),
            ("say \"hi\".md", r#"'say "hi".md'"#),
            ("a;rm x.md", "'a;rm x.md'"),
            ("`id`.md", "'`id`.md'"),
            ("$HOME.md", "'$HOME.md'"),
            ("a\nb.md", r"$'a\nb.md'"),
            ("x'\t\u{1}.md", r"$'x\'\t\x01.md'"),
            ("caf\u{e9}.md", "'caf\u{e9}.md'"),
            // R2-F12: a leading `-` would parse as a flag.
            ("-v.md", "-- -v.md"),
            ("-a b.md", "-- '-a b.md'"),
        ] {
            assert_eq!(line(file), want, "{file:?}");
        }
        // The printed command parses back to the same file name.
        let argv = ["pernix", "item", "notes", "it_3f9a01c2d4", "--", "-v.md"];
        let cli = crate::cli::parse(argv.map(std::ffi::OsString::from)).unwrap();
        let crate::cli::Cmd::Item(crate::cli::Item::Notes(n)) = cli.cmd else {
            panic!("not item notes");
        };
        assert_eq!(n.file.file.as_deref(), Some("-v.md"));
    }

    #[test]
    fn event_decode_ident_and_misc() {
        let op = op();
        let f = frame(
            EventKind::Doc,
            ActorView::Human,
            "s",
            EventDetail::Op(Cow::Borrowed(&op)),
            None,
        );
        let e = decode_event(&f).unwrap();
        assert_eq!(e.ident.item, it());
        assert_eq!(e.ident.key.as_str(), "k_7a2f");
        assert_eq!(e.ident.group, 0);
        assert!(matches!(e.summary, Cow::Borrowed(_)));
        assert!(decode_event(b"{}").is_none());
        assert!(decode_event(b"not json").is_none());
    }

    /// R2-F14: unknown actor and detail variants (string or map form) still decode.
    #[test]
    fn unknown_actor_and_detail_variants_decode() {
        let f = |actor: &str, detail: &str| {
            format!(
                r#"{{"id":{{"item":"it_3f9a01c2d4","key":"k_7a2f","group":0}},"actor":{actor},"kind":"new-kind","summary":"s","detail":{detail}}}"#
            )
        };
        for (actor, detail, by) in [
            (r#""alien""#, r#""flat""#, "alien"),
            (
                r#"{"robot":{"x":[1,{"y":2}]}}"#,
                r#"{"future":{"a":[1]}}"#,
                "robot",
            ),
        ] {
            let data = f(actor, detail);
            let e = decode_event(data.as_bytes()).unwrap();
            assert_eq!(e.actor, Actor::Other(by));
            assert_eq!(e.file, None);
            assert_eq!(
                human(data.as_bytes()),
                format!("it_3f9a01c2d4 new-kind k_7a2f/0 by={by} s\n")
            );
        }
    }

    fn state_line(s: &WatchState<'_>) -> String {
        let mut out = Vec::new();
        state(&mut out, s);
        String::from_utf8(out).unwrap()
    }

    fn ids(n: usize) -> Vec<ItemId> {
        (0..n)
            .map(|i| ItemId::from_raw([0, 0, 0, 0, i as u8]))
            .collect()
    }

    #[test]
    fn state_lines() {
        for (s, want) in [
            (
                WatchState::DaemonUnavailable {
                    reason: "connection\nrefused".into(),
                },
                "daemon unavailable: connection refused",
            ),
            (WatchState::DaemonOk, "daemon ok"),
            (WatchState::Replaced, "replaced by another watch"),
            (
                WatchState::StateReset,
                "watch state was reset; earlier events may repeat or be missing",
            ),
            (WatchState::CaughtUp, "caught up"),
            (
                WatchState::Unreadable {
                    item: ItemId::from_raw([0; 5]),
                },
                "item it_0000000000 is unreadable; its events were not delivered and are acknowledged",
            ),
            (
                WatchState::ProtocolMismatch { daemon: 2, cli: 1 },
                "protocol mismatch: daemon 2, cli 1",
            ),
            (
                WatchState::NotVerified {
                    reason: "terminal-gone".into(),
                },
                "not verified: terminal-gone",
            ),
            (
                WatchState::Exit {
                    signal: "SIGTERM".into(),
                },
                "stopped by SIGTERM",
            ),
        ] {
            assert_eq!(state_line(&s), format!("pernix: {want}\n"));
        }
        let head = "pernix: resumed under a new watcher key; the previous key for this worktree \
                    (last used 2026-11-22T15:00:00Z) watched";
        let tail = "changes after 2026-11-22T15:00:00Z were not replayed: check them with pernix item show <id>";
        let since = Millis(1_795_359_600_000);
        let none: Vec<ItemId> = ids(0);
        let five = ids(5);
        for (items, threads, board, sample, want) in [
            (
                0,
                2,
                true,
                &none,
                format!("{head} 0 items, 2 threads, a board query; {tail}\n"),
            ),
            (
                5,
                0,
                false,
                &five,
                format!(
                    "{head} 5 items, 0 threads; {tail} (it_0000000000 it_0000000001 it_0000000002 it_0000000003 it_0000000004)\n"
                ),
            ),
            (
                7,
                1,
                true,
                &five,
                format!(
                    "{head} 7 items, 1 threads, a board query; {tail} (it_0000000000 it_0000000001 it_0000000002 it_0000000003 it_0000000004 +2 more)\n"
                ),
            ),
        ] {
            let s = WatchState::Resumed {
                since,
                items,
                threads,
                board,
                sample: Cow::Borrowed(sample),
            };
            assert_eq!(state_line(&s), want);
        }
    }

    /// R6.6: every line decodes straight to `WatchLine` with `from_str`.
    fn json_line(out: &[u8]) -> Value {
        let s = std::str::from_utf8(out).unwrap();
        assert!(s.ends_with('\n') && s.matches('\n').count() == 1, "{s}");
        serde_json::from_str::<WatchLine<'_>>(s).unwrap();
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn json_lines_decode_to_watch_line() {
        let op = op();
        let f = frame(
            EventKind::ThreadPost,
            agent("term_1b2c", true),
            "say \"hi\" back\\slash \u{1}\n",
            EventDetail::Op(Cow::Borrowed(&op)),
            Some(th()),
        );
        let mut out = Vec::new();
        splice(&mut out, "event", &f);
        assert_eq!(
            out,
            [&br#"{"type":"event","event":"#[..], &f, b"}\n"].concat(),
            "event bytes spliced verbatim"
        );
        let v = json_line(&out);
        assert_eq!(v["type"], "event");
        assert_eq!(v["event"]["id"]["key"], "k_7a2f");

        let sample = ids(2);
        for s in [
            WatchState::DaemonUnavailable {
                reason: "stream \"closed\"".into(),
            },
            WatchState::DaemonOk,
            WatchState::Replaced,
            WatchState::ProtocolMismatch { daemon: 3, cli: 1 },
            WatchState::CaughtUp,
            WatchState::Exit {
                signal: "SIGTERM".into(),
            },
            WatchState::Resumed {
                since: Millis(1),
                items: 2,
                threads: 0,
                board: false,
                sample: Cow::Borrowed(&sample),
            },
        ] {
            out.clear();
            state_json(&mut out, &s);
            let v = json_line(&out);
            assert_eq!(v["type"], "state");
            let back: WatchLine<'_> = serde_json::from_slice(&out).unwrap();
            assert_eq!(back, WatchLine::State { state: s.clone() });
        }
        out.clear();
        state_json(&mut out, &WatchState::CaughtUp);
        assert_eq!(out, b"{\"type\":\"state\",\"state\":\"caught-up\"}\n");
    }

    /// foreman-messages UT4: both message lines, a message and an answer.
    #[test]
    fn message_lines() {
        use pernix_model::MessageId;
        let id = MessageId::parse("ms_3f9a01c2d4").unwrap();
        let mut e = MessageEvent {
            id,
            n: 0,
            at: pernix_model::Millis(1),
            kind: MessageEventKind::Message,
            summary: "new-item: The board jumps when I\ndrag".into(),
        };
        let mut out = Vec::new();
        message(&mut out, &e);
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            "ms_3f9a01c2d4 message ms_3f9a01c2d4/0 by=human new-item: The board jumps when I drag | read: pernix message show ms_3f9a01c2d4\n"
        );
        out.clear();
        e.n = 1;
        e.kind = MessageEventKind::MessageAnswer;
        e.summary = "new-item: Only on the phone.".into();
        message(&mut out, &e);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "ms_3f9a01c2d4 message-answer ms_3f9a01c2d4/1 by=human new-item: Only on the phone. | read: pernix message show ms_3f9a01c2d4\n"
        );
    }

    #[test]
    fn blocked_and_wait_lines() {
        let mut out = Vec::new();
        start_blocked(&mut out, it(), "qa", "agent-trust-workspace", "term_ab");
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            "it_3f9a01c2d4 start-blocked qa agent-trust-workspace term_ab\n"
        );
        out.clear();
        wait(&mut out, it(), "expert", "sign-in", "term_ab");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "it_3f9a01c2d4 wait expert sign-in term_ab: the person answers in the terminal\n"
        );
    }

    /// pause-agents C5: pause with and without reason, resume.
    #[test]
    fn pause_lines() {
        let mut e = PauseEvent {
            n: 0,
            project: "pernix".into(),
            name: "pernix".into(),
            paused: true,
            reason: Some("Orca\nRestart".into()),
            by: PauseBy::Human,
            at: pernix_model::Millis(1_798_190_000_000),
        };
        let mut out = Vec::new();
        pause(&mut out, &e);
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            "pernix pause by you at 2026-12-25T09:13:20Z: Orca Restart. Finish the current step, commit finished work, leave no half-written file, start nothing new, end the turn and wait for resume.\n"
        );
        out.clear();
        e.reason = None;
        e.by = PauseBy::Foreman;
        pause(&mut out, &e);
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            "pernix pause by the foreman at 2026-12-25T09:13:20Z. Finish the current step, commit finished work, leave no half-written file, start nothing new, end the turn and wait for resume.\n"
        );
        out.clear();
        e.paused = false;
        pause(&mut out, &e);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "pernix resume by the foreman at 2026-12-25T09:13:20Z. Drain your watch lines and go on from where you stopped.\n"
        );
        // Upgrade lines print whole; the command ends before the cut at 200, item prefix of 55
        // included.
        let ends = ["<YYYY-MM-DDTHH:MM:SSZ>", "--until <implement|merge>"];
        for ((n, _, text), end) in pernix_model::wire::UPGRADE_NEWS.into_iter().zip(ends) {
            let mut out = Vec::new();
            let at = pernix_model::Millis(0);
            news(
                &mut out,
                &NewsEvent {
                    n,
                    text: text.into(),
                    at,
                },
            );
            let out = String::from_utf8(out).unwrap();
            assert_eq!(out, format!("{text}\n"));
            assert!(55 + out.find(end).unwrap() + end.len() < CUT, "{out}");
        }
    }

    /// Doorbell R5.9: `--help` documents `--drain`, the caught-up line and the doorbell text;
    /// the mail flags and line are gone (R7.1).
    #[test]
    fn help_lists_drain() {
        let h = crate::watch::HELP;
        assert!(h.contains("[--drain] [--json] [--agy]"));
        assert!(h.contains(
            "  --drain                   print what you missed, acknowledge it, print\n                            `pernix: caught up`, exit. Run it when an Orca message\n                            from `pernix` says `run pernix watch --drain`."
        ));
        assert!(h.contains("  pernix: caught up"));
        assert!(h.contains("pernix: <n> new watch events; run pernix watch --drain"));
        assert!(h.contains("Pernix has <n> new watch events for you. Run: pernix watch --drain"));
        assert!(!h.contains("mail"), "{h}");
    }
}
