//! `pernix watch` stdout lines (design "Line format", R6). Stable: a change is a `protocol`
//! change (R6.7). Human lines are written into a reused `Vec` (no allocation when no string
//! field carries a JSON escape); `--json` splices the frame's `data` bytes into a `WatchLine`.

use std::borrow::Cow;
use std::io::Write as _;

use pernix_model::text::parse_idem_key;
use pernix_model::wire::{ActorView, EventIdent, WatchLine, WatchState};
use pernix_model::{ItemId, ThreadId};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, SeqAccess, Visitor};

/// Longest summary and subject, in chars.
pub const CUT: usize = 200;

/// The fields of an `EventView` frame a line needs, borrowed from the frame.
#[derive(Debug, PartialEq, Eq)]
pub struct Event<'a> {
    pub ident: EventIdent,
    pub actor: ActorView<'a>,
    pub kind: &'a str,
    pub summary: Cow<'a, str>,
    pub thread: Option<ThreadId>,
    /// `changes-requested` read command.
    pub read: Option<Cow<'a, str>>,
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
struct EvWire<'a> {
    id: IdWire<'a>,
    actor: ActorView<'a>,
    kind: &'a str,
    #[serde(deserialize_with = "summary")]
    summary: Cow<'a, str>,
    #[serde(borrow)]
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
#[serde(rename_all = "kebab-case")]
enum Detail<'a> {
    Op(Skip),
    ChangesRequested {
        #[serde(borrow)]
        read: Cow<'a, str>,
        /// Nested: an unknown field would be skipped by `IgnoredAny`.
        #[serde(rename = "op")]
        _op: Skip,
    },
    Report(Skip),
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
        read: match w.detail {
            Detail::ChangesRequested { read, .. } => Some(read),
            Detail::Op(_) | Detail::Report(_) => None,
        },
    })
}

/// A `mail` frame's `MailView`, borrowed where no escape forces a copy.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Mail<'a> {
    #[serde(borrow)]
    pub id: Cow<'a, str>,
    #[serde(borrow)]
    pub kind: Cow<'a, str>,
    #[serde(borrow, default)]
    pub from: Option<Cow<'a, str>>,
    #[serde(borrow)]
    pub subject: Cow<'a, str>,
}

pub fn decode_mail(data: &[u8]) -> Option<Mail<'_>> {
    serde_json::from_slice(data).ok()
}

/// CR, LF, TAB -> one space each; at most `max` chars.
fn clean(out: &mut Vec<u8>, s: &str, max: usize) {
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

/// `<item> <kind> <key>/<group> by=<actor> [th=<thread> ]<summary>[ | read: <command>]\n`
pub fn event(out: &mut Vec<u8>, e: &Event<'_>) {
    let id = &e.ident;
    // Writes into a `Vec` cannot fail.
    let _ = write!(out, "{} ", id.item);
    clean(out, e.kind, usize::MAX);
    let _ = write!(out, " {}/{} by=", id.key, id.group);
    match &e.actor {
        ActorView::Human => out.extend_from_slice(b"human"),
        ActorView::System => out.extend_from_slice(b"system"),
        ActorView::Agent {
            handle, foreman, ..
        } => {
            clean(out, handle, usize::MAX);
            if *foreman {
                out.push(b'*');
            }
        }
    }
    out.push(b' ');
    if let Some(th) = e.thread.filter(|_| THREAD_KINDS.contains(&e.kind)) {
        let _ = write!(out, "th={th} ");
    }
    clean(out, &e.summary, CUT);
    if let Some(read) = &e.read {
        out.extend_from_slice(b" | read: ");
        clean(out, read, usize::MAX);
    }
    out.push(b'\n');
}

/// `mail <type> <message_id> from=<handle> <subject>\n`
pub fn mail(out: &mut Vec<u8>, m: &Mail<'_>) {
    out.extend_from_slice(b"mail ");
    clean(out, &m.kind, usize::MAX);
    out.push(b' ');
    clean(out, &m.id, usize::MAX);
    out.extend_from_slice(b" from=");
    if let Some(f) = &m.from {
        clean(out, f, usize::MAX);
    }
    out.push(b' ');
    clean(out, &m.subject, CUT);
    out.push(b'\n');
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
        WatchState::MailGap => {
            out.extend_from_slice(b"mail may be missed; run orca orchestration check");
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
    use pernix_model::wire::{EventDetail, EventId, EventKind, EventView};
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
            summary,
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
            model: "opus",
            foreman,
        }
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
            attachment: AttachmentId::from_raw([1; 5]),
            file: "design.md",
            submission: SubmissionId::from_raw([2; 5]),
            notes: 2,
            read: "pernix item notes it_3f9a01c2d4 design.md",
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

    fn mail_line(data: &str) -> String {
        let mut out = Vec::new();
        mail(&mut out, &decode_mail(data.as_bytes()).unwrap());
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn mail_lines() {
        assert_eq!(
            mail_line(
                r#"{"id":"msg_0a1b2c3d4e5f","kind":"worker_done","from":"term_8ca9","to":"run:r1","subject":"requirements drafted","sequence":4}"#
            ),
            "mail worker_done msg_0a1b2c3d4e5f from=term_8ca9 requirements drafted\n"
        );
        let long = "y".repeat(250);
        assert_eq!(
            mail_line(&format!(
                r#"{{"id":"msg_1","kind":"status","from":null,"to":"dispatch:d","subject":"a\r\nb\tc{long}","sequence":5}}"#
            )),
            format!("mail status msg_1 from= a  b c{}\n", "y".repeat(CUT - 6))
        );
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
                    reason: "connection\nrefused",
                },
                "daemon unavailable: connection refused",
            ),
            (WatchState::DaemonOk, "daemon ok"),
            (WatchState::Replaced, "replaced by another watch"),
            (
                WatchState::StateReset,
                "watch state was reset; earlier events may repeat or be missing",
            ),
            (
                WatchState::MailGap,
                "mail may be missed; run orca orchestration check",
            ),
            (
                WatchState::ProtocolMismatch { daemon: 2, cli: 1 },
                "protocol mismatch: daemon 2, cli 1",
            ),
            (
                WatchState::NotVerified {
                    reason: "terminal-gone",
                },
                "not verified: terminal-gone",
            ),
            (WatchState::Exit { signal: "SIGTERM" }, "stopped by SIGTERM"),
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

    /// Decodes through `Value`: `WatchLine` borrows `&str`, so a direct decode fails on escapes.
    fn json_line(out: &[u8]) -> Value {
        let s = std::str::from_utf8(out).unwrap();
        assert!(s.ends_with('\n') && s.matches('\n').count() == 1, "{s}");
        let v: Value = serde_json::from_str(s).unwrap();
        WatchLine::deserialize(&v).unwrap();
        v
    }

    #[test]
    fn json_lines_decode_to_watch_line() {
        let op = op();
        let f = frame(
            EventKind::ThreadPost,
            agent("term_1b2c", true),
            "say \"hi\"\n",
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

        let m = br#"{"id":"msg_1","kind":"status","from":"term_8","to":"run:r","subject":"tab\there","sequence":3}"#;
        out.clear();
        splice(&mut out, "mail", m);
        assert_eq!(json_line(&out)["mail"]["subject"], "tab\there");

        let sample = ids(2);
        for s in [
            WatchState::DaemonUnavailable {
                reason: "stream \"closed\"",
            },
            WatchState::DaemonOk,
            WatchState::Replaced,
            WatchState::ProtocolMismatch { daemon: 3, cli: 1 },
            WatchState::Exit { signal: "SIGTERM" },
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
            assert_eq!(WatchState::deserialize(&v["state"]).unwrap(), s);
        }
        out.clear();
        splice(&mut out, "state", br#""mail-gap""#);
        assert_eq!(json_line(&out)["state"], "mail-gap");
    }
}
