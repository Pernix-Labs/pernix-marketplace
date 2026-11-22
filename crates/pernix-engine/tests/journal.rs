//! Watch journal fold, reset, retention and crash recovery (design Testing `journal.rs`, gate C3).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use pernix_engine::journal::{CrashAt, Delivered, Journal, KEY_TTL, Mail, MailFilter, Op, State};
use pernix_model::wire::{BoardQuery, MailView};
use pernix_model::{Handle, IdemKey, ItemId, Millis, ProjectKey, ThreadId};

const DAY: i64 = 24 * 60 * 60 * 1000;
const NOW: Millis = Millis(100 * DAY);

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Scratch data dir, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("pernix-journal-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch dir");
        Self(p)
    }
    fn file(&self) -> PathBuf {
        self.0.join("watch.jsonl")
    }
    fn tmp(&self) -> PathBuf {
        self.0.join("watch.jsonl.tmp")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn item(n: u8) -> ItemId {
    ItemId::from_raw([n, 0, 0, 0, 1])
}
fn th(n: u8) -> ThreadId {
    ThreadId::from_raw([n, 0, 0, 0, 2])
}
fn h(s: &str) -> Handle {
    Handle::new(s).expect("handle")
}
fn k(s: &str) -> IdemKey {
    IdemKey::new(s).expect("idem key")
}
fn key(w: u32, hd: &str, at: Millis) -> Op<'static> {
    Op::Key {
        w,
        pane: Some("tab1:leaf1"),
        pty: Some("pty-1"),
        h: Some(h(hd)),
        wt: Some("wt-1"),
        human: false,
        at,
    }
}
fn mail(id: &str) -> MailView<'_> {
    MailView {
        id: id.into(),
        kind: "worker_done".into(),
        from: Some("term_b".into()),
        to: "term_a".into(),
        subject: "done \"x\"\n".into(),
        sequence: 7,
    }
}

fn write(d: &Dir, ops: &[Op<'_>]) {
    let mut j = Journal::open(&d.file()).expect("open");
    j.append(ops).expect("append");
}

fn load(d: &Dir) -> State {
    let (s, reset) = Journal::load(&d.file(), NOW).expect("load");
    assert!(!reset);
    s
}

fn ids(s: &State, w: u32, it: ItemId) -> Vec<(IdemKey, u16)> {
    match s.keys.get(&w).and_then(|k| k.delivered.get(&it)) {
        Some(Delivered::Ids(v)) => v.clone(),
        other => panic!("not ids: {other:?}"),
    }
}

/// A history with every op kind on two keys.
fn history(d: &Dir) {
    let q = BoardQuery {
        project: ProjectKey::new("proj"),
        repo: None,
    };
    let types = ["worker_done", "escalation"];
    write(
        d,
        &[
            key(0, "term_a", Millis(10)),
            Op::Handle {
                w: 0,
                h: h("term_a2"),
            },
            Op::Used { w: 0, at: NOW },
            Op::Item {
                w: 0,
                item: item(1),
                at: Millis(11),
            },
            Op::Item {
                w: 0,
                item: item(1),
                at: Millis(99),
            },
            Op::Thread {
                w: 0,
                item: item(1),
                th: th(1),
                at: Millis(12),
            },
            Op::Board {
                w: 0,
                q: Some(&q),
                at: Millis(13),
            },
            Op::Mail {
                w: 0,
                types: Some(&types),
            },
            Op::Pend {
                w: 0,
                m: mail("msg_1"),
            },
            Op::Pend {
                w: 0,
                m: mail("msg_2"),
            },
            Op::Mack {
                w: 0,
                id: "msg_1",
                at: NOW,
            },
            Op::Pend {
                w: 0,
                m: mail("msg_1"),
            },
            Op::Ack {
                w: 0,
                item: item(1),
                k: k("b"),
                g: 0,
            },
            Op::Ack {
                w: 0,
                item: item(1),
                k: k("a"),
                g: 1,
            },
            Op::Ack {
                w: 0,
                item: item(1),
                k: k("b"),
                g: 0,
            },
            Op::Ack {
                w: 0,
                item: item(2),
                k: k("a"),
                g: 0,
            },
            Op::Done {
                w: 0,
                item: item(2),
            },
            Op::Ack {
                w: 0,
                item: item(2),
                k: k("z"),
                g: 0,
            },
            Op::Key {
                w: 1,
                pane: None,
                pty: None,
                h: None,
                wt: None,
                human: true,
                at: Millis(20),
            },
            Op::Mail { w: 1, types: None },
            Op::Board {
                w: 1,
                q: Some(&q),
                at: Millis(21),
            },
            Op::Board {
                w: 1,
                q: None,
                at: Millis(0),
            },
            Op::Used { w: 1, at: NOW },
            key(2, "term_c", NOW),
            Op::Succ { w: 2, prev: 0 },
            Op::Ack {
                w: 9,
                item: item(1),
                k: k("a"),
                g: 0,
            },
        ],
    );
}

#[test]
fn fold_every_op() {
    let d = Dir::new();
    history(&d);
    let s = load(&d);
    let a = &s.keys[&0];
    assert_eq!(a.pane.as_deref(), Some("tab1:leaf1"));
    assert_eq!(a.pty.as_deref(), Some("pty-1"));
    assert_eq!(a.wt.as_deref(), Some("wt-1"));
    assert_eq!(a.handles, vec![h("term_a"), h("term_a2")]);
    assert_eq!((a.created, a.used), (Millis(10), Some(NOW)));
    assert_eq!(a.items.get(&item(1)), Some(&Millis(11)), "first start kept");
    assert_eq!(a.threads, vec![(item(1), th(1), Millis(12))]);
    assert_eq!(
        a.board,
        Some((
            BoardQuery {
                project: ProjectKey::new("proj"),
                repo: None
            },
            Millis(13)
        ))
    );
    assert_eq!(
        a.mail,
        Some(MailFilter::Types(vec![
            "worker_done".into(),
            "escalation".into()
        ]))
    );
    assert_eq!(
        a.pending,
        vec![Mail::of(&mail("msg_2"))],
        "acked mail not re-pended"
    );
    assert_eq!(a.mail_done.get("msg_1"), Some(&NOW));
    assert_eq!(
        ids(&s, 0, item(1)),
        vec![(k("a"), 1), (k("b"), 0)],
        "sorted, once"
    );
    assert_eq!(a.delivered.get(&item(2)), Some(&Delivered::Complete));
    assert!(a.orphaned && a.orphan_of.is_none());
    assert!(a.is_delivered(item(1), &k("b"), 0) && !a.is_delivered(item(1), &k("b"), 1));
    let b = &s.keys[&1];
    assert!(b.human && b.handles.is_empty() && b.board.is_none());
    assert_eq!(b.mail, Some(MailFilter::Default));
    assert_eq!(s.keys[&2].orphan_of, Some(0));
    assert!(!s.keys.contains_key(&9), "op on unknown key ignored");
    assert_eq!(s.next_key(), 3);
    assert!(!a.reset && !s.reset);
}

#[test]
fn corrupt_middle_resets() {
    let d = Dir::new();
    write(
        &d,
        &[
            key(0, "term_a", NOW),
            Op::Item {
                w: 0,
                item: item(1),
                at: NOW,
            },
        ],
    );
    let mut text = fs::read_to_string(d.file()).expect("read");
    text.insert_str(text.find('\n').expect("lf") + 1, "{\"op\":\"nope\"\n");
    fs::write(d.file(), text).expect("write");
    let (mut s, reset) = Journal::load(&d.file(), NOW).expect("load");
    assert!(reset && s.reset && s.keys.is_empty());
    assert!(!d.file().exists());
    assert!(d.0.join(format!("watch.jsonl.bad-{}", NOW.0)).exists());
    s.apply(&key(0, "term_a", NOW));
    assert!(s.keys[&0].reset, "keys created after a reset carry it");
}

#[test]
fn retention() {
    let d = Dir::new();
    let old = Millis(NOW.0 - KEY_TTL.0 - 1);
    write(
        &d,
        &[
            key(0, "term_old_used", Millis(0)),
            Op::Used { w: 0, at: old },
            key(1, "term_never_armed", old),
            key(2, "term_recent", Millis(0)),
            Op::Used {
                w: 2,
                at: Millis(NOW.0 - DAY),
            },
            Op::Succ { w: 2, prev: 0 },
            key(3, "term_new", NOW),
            Op::Succ { w: 3, prev: 2 },
            Op::Ack {
                w: 2,
                item: item(1),
                k: k("a"),
                g: 0,
            },
            Op::Done {
                w: 2,
                item: item(2),
            },
            Op::Ack {
                w: 2,
                item: item(3),
                k: k("a"),
                g: 0,
            },
            Op::Mack {
                w: 2,
                id: "msg_old",
                at: Millis(NOW.0 - 8 * DAY),
            },
            Op::Mack {
                w: 2,
                id: "msg_new",
                at: Millis(NOW.0 - 6 * DAY),
            },
        ],
    );
    let mut s = load(&d);
    s.compact(NOW, |i| i != item(2) && i != item(3));
    assert_eq!(s.keys.keys().copied().collect::<Vec<_>>(), vec![2, 3]);
    let r = &s.keys[&2];
    assert_eq!(r.orphan_of, None, "link to a dropped key cleared");
    assert!(r.orphaned);
    assert_eq!(s.keys[&3].orphan_of, Some(2));
    assert_eq!(
        r.delivered.keys().copied().collect::<Vec<_>>(),
        vec![item(1)]
    );
    assert_eq!(
        r.mail_done.keys().map(|m| &**m).collect::<Vec<_>>(),
        vec!["msg_new"]
    );
}

#[test]
fn compaction_round_trip_equal() {
    let d = Dir::new();
    history(&d);
    let mut s = load(&d);
    s.compact(NOW, |_| true);
    let before = fs::metadata(d.file()).expect("meta").len();
    let mut j = Journal::open(&d.file()).expect("open");
    j.rewrite(&s).expect("rewrite");
    assert!(fs::metadata(d.file()).expect("meta").len() < before);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(d.file()).expect("meta").permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(load(&d), s);
    j.append(&[Op::Used {
        w: 1,
        at: Millis(NOW.0 + 1),
    }])
    .expect("append after rewrite");
    assert_eq!(load(&d).keys[&1].used, Some(Millis(NOW.0 + 1)));
}

/// Gate C3: an ack batch cut mid-line, then the CLI resends the whole batch.
#[test]
fn torn_ack_resent_applied_once() {
    let d = Dir::new();
    write(
        &d,
        &[
            key(0, "term_a", NOW),
            Op::Ack {
                w: 0,
                item: item(1),
                k: k("a"),
                g: 0,
            },
        ],
    );
    let batch = [
        Op::Ack {
            w: 0,
            item: item(1),
            k: k("b"),
            g: 0,
        },
        Op::Ack {
            w: 0,
            item: item(1),
            k: k("c"),
            g: 0,
        },
    ];
    write(&d, &batch);
    let full = fs::read(d.file()).expect("read");
    fs::write(d.file(), full.get(..full.len() - 30).expect("cut")).expect("tear");

    let s = load(&d);
    assert_eq!(
        ids(&s, 0, item(1)),
        vec![(k("a"), 0), (k("b"), 0)],
        "complete line kept, torn one ignored"
    );
    write(&d, &batch);
    let s = load(&d);
    assert_eq!(
        ids(&s, 0, item(1)),
        vec![(k("a"), 0), (k("b"), 0), (k("c"), 0)],
        "each identity once"
    );

    // A whole last op whose LF was lost still counts, and the next append starts a new line.
    let full = fs::read(d.file()).expect("read");
    fs::write(d.file(), full.get(..full.len() - 1).expect("cut")).expect("drop lf");
    assert_eq!(ids(&load(&d), 0, item(1)).len(), 3);
    write(
        &d,
        &[Op::Ack {
            w: 0,
            item: item(1),
            k: k("d"),
            g: 0,
        }],
    );
    assert_eq!(ids(&load(&d), 0, item(1)).len(), 4);
}

/// Gate C3: compaction stopped after each step loads to the same delivered sets and pending mail.
#[test]
fn crash_during_compaction() {
    for at in [CrashAt::TmpWritten, CrashAt::Synced, CrashAt::Renamed] {
        let d = Dir::new();
        history(&d);
        let before = load(&d);
        let mut compacted = before.clone();
        compacted.compact(NOW, |_| true);
        let mut j = Journal::open(&d.file()).expect("open");
        j.rewrite_crash(&compacted, at).expect("rewrite");
        assert_eq!(d.tmp().exists(), at != CrashAt::Renamed, "{at:?}");

        let after = load(&d);
        assert!(!d.tmp().exists(), "{at:?}: leftover tmp deleted at load");
        assert_eq!(after, before, "{at:?}");
        for (w, k) in &after.keys {
            assert_eq!(k.delivered, before.keys[w].delivered, "{at:?}");
            assert_eq!(k.pending, before.keys[w].pending, "{at:?}");
            for d in k.delivered.values() {
                if let Delivered::Ids(v) = d {
                    assert!(
                        v.windows(2)
                            .all(|p| (p[0].0.as_str(), p[0].1) < (p[1].0.as_str(), p[1].1)),
                        "{at:?}: no duplicate"
                    );
                }
            }
        }
    }
}

#[test]
fn leftover_tmp_removed() {
    let d = Dir::new();
    fs::write(d.tmp(), "garbage").expect("tmp");
    let (s, reset) = Journal::load(&d.file(), NOW).expect("load");
    assert!(s.keys.is_empty() && !reset);
    assert!(!d.tmp().exists());
}

/// Gate C6: a kept predecessor whose successor retention dropped stays orphaned after reload.
#[test]
fn orphaned_survives_successor_drop() {
    let d = Dir::new();
    let old = Millis(NOW.0 - KEY_TTL.0 - 1);
    write(
        &d,
        &[
            key(0, "term_pred", Millis(0)),
            Op::Used {
                w: 0,
                at: Millis(NOW.0 - DAY),
            },
            key(1, "term_succ", Millis(0)),
            Op::Used { w: 1, at: old },
            Op::Succ { w: 1, prev: 0 },
        ],
    );
    let mut s = load(&d);
    s.compact(NOW, |_| true);
    assert_eq!(s.keys.keys().copied().collect::<Vec<_>>(), vec![0]);
    let mut j = Journal::open(&d.file()).expect("open");
    j.rewrite(&s).expect("rewrite");
    let r = load(&d);
    assert!(r.keys[&0].orphaned, "predecessor never resumed twice");
    assert_eq!(r.keys[&0].orphan_of, None);
    assert_eq!(r, s);
}
