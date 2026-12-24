//! SSE over the UI listener (R3.5-R3.9): replay by `Last-Event-ID`, `resync` for another boot,
//! ring overflow and a stalled subscriber, draft-note audience.

mod support;

use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use pernix_engine::events::RESYNC_FRAME as RESYNC;
use serde_json::json;
use support::Daemon;
use support::world::*;

const A: &str = "a1";

fn title(t: &str) -> serde_json::Value {
    json!({"kind": "edit-title", "title": t})
}

#[tokio::test(flavor = "current_thread")]
async fn replay_by_last_event_id_and_other_boot_resyncs() {
    let mut d = Daemon::new("ev-replay");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let boot = format!("{:016x}", d.running.as_ref().expect("up").boot);

    let mut live = Sse::open(&d, &session, None).await;
    assert_eq!(live.event(SHORT).await.expect("resync").0, "resync");
    let id = create(&h, "c1", "spec", "T0").await;
    for i in 1..=3 {
        ok(&cmd(&h, &id, &format!("t{i}"), &title(&format!("T{i}"))).await);
    }
    // `event: message` of the first Orca read has no kind and comes at any moment.
    let has_kind = |e: &(String, serde_json::Value)| e.1["kind"].is_string();
    let mut seen = live.drain(SHORT).await;
    seen.retain(has_kind);
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(seen.iter().all(|(fid, _)| fid.starts_with(&boot)));
    assert_eq!(seen[0].1["kind"], "created");
    assert_eq!(seen[0].1["channel"], "ui");
    assert_eq!(
        seen[3].1["summary"].as_str().map(|s| s.starts_with("T3")),
        Some(true)
    );

    // Resume after the second frame: exactly the later two, in order, then live.
    let mut again = Sse::open(&d, &session, Some(&seen[1].0)).await;
    let mut replay = again.drain(SHORT).await;
    replay.retain(has_kind);
    let ids: Vec<&str> = replay.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!(ids, [seen[2].0.as_str(), seen[3].0.as_str()]);
    ok(&cmd(&h, &id, "t4", &title("T4")).await);
    let next = loop {
        let e = again.event(SHORT).await.expect("live frame");
        if has_kind(&e) {
            break e;
        }
    };
    assert_eq!(next.1["id"]["key"], "t4");
    assert!(next.1["pos"].as_u64() > seen[3].1["pos"].as_u64());

    // Another boot id, or garbage: resync first.
    for cursor in ["00000000000000aa-2", "zz"] {
        let mut s = Sse::open(&d, &session, Some(cursor)).await;
        assert_eq!(s.event(SHORT).await.expect("frame").0, "resync", "{cursor}");
    }
    // After a restart the old boot's cursor resyncs (D4).
    d.stop();
    d.start();
    let mut s = Sse::open(&d, &session, Some(&seen[3].0)).await;
    assert_eq!(s.event(SHORT).await.expect("frame").0, "resync");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn draft_note_audience_on_ui_streams() {
    let mut d = Daemon::new("ev-drafts");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, A));
    let id = create(&h, "c1", "task", "Doc").await;
    let mut add = md(&h, &id, "x.md", "1\n2\n").await;
    add["kind"] = json!("add-attachment");
    let at = attachment_id(&ok(&cmd(&h, &id, "f1", &add).await), "x.md");
    let note = |b: &str| json!({"kind": "add-note", "target": at, "lines": {"start": 1, "end": 1}, "body": b});
    let mut s = Sse::open(&d, &session, None).await;
    s.drain(SHORT).await;
    ok(&cmd(&a, &id, "n1", &note("agent draft")).await);
    assert!(
        s.drain(SHORT).await.is_empty(),
        "agent draft reached a UI stream"
    );
    ok(&cmd(&h, &id, "n2", &note("human draft")).await);
    let evs = s.drain(SHORT).await;
    assert_eq!(evs.len(), 1, "{evs:?}");
    assert_eq!(evs[0].1["kind"], "note");
    assert_eq!(evs[0].1["actor"], "human");
    d.stop();
}

/// A stalled reader never blocks commands (each completes while it reads nothing); it gets the
/// frames it had room for in order and without gaps, then `resync` once it falls behind, and a
/// cursor older than the ring resyncs (R3.6, R3.7).
#[tokio::test(flavor = "current_thread")]
async fn ring_overflow_and_stalled_subscriber() {
    let mut d = Daemon::new("ev-ring");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    // 128, not 64: the 40 creates below fill positions 1-81 and the head replays from 1.
    const CAP: usize = 128;
    d.running
        .as_ref()
        .expect("up")
        .core()
        .expect("core")
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .seam_ring_cap(CAP);
    let h = human(&d, &session);
    let mut ids = Vec::new();
    for i in 0..40 {
        ids.push(create(&h, &format!("c{i}"), "task", &format!("Ring {i}")).await);
    }
    let first = format!("{:016x}-1", d.running.as_ref().expect("up").boot);
    // The last position before the stalled stream subscribes: its first live frame is the next.
    let head = Sse::open(&d, &session, Some(&first))
        .await
        .drain(SHORT)
        .await;
    let head: usize = head.last().expect("replayed").0[17..].parse().expect("pos");
    let (mut stalled, mut raw) = stalled_stream(&d, &session).await;

    let mut events = ids.len();
    // Structural, not timed: per-command latency here is the host's disk, not the reader. The
    // bound is per command (the loop runs ~200): a command that waits for the stalled reader
    // fails here instead of hanging the test.
    let apply = async |id: &str, k: String, body: serde_json::Value| {
        let r = tokio::time::timeout(Duration::from_secs(60), cmd(&h, id, &k, &body))
            .await
            .expect("command blocked on the stalled reader");
        ok(&r)["events"].as_array().expect("events").len()
    };
    // ~120 KiB frames fill the socket and connection buffers whatever their size.
    let big = "x".repeat(60_000);
    for (i, id) in ids.iter().enumerate() {
        let body = json!({"kind": "edit-description", "description": format!("{big}{i}")});
        events += apply(id, format!("b{i}"), body).await;
    }
    // Then enough small events to overrun the per-stream buffer (64) and the ring.
    let mut n = 0usize;
    while events < ids.len() * 2 + CAP + 64 + 64 {
        n += 1;
        // Short histories: each item toggles its type back and forth.
        let id = &ids[((n - 1) / 2) % ids.len()];
        let ty = if n % 2 == 1 { "spec" } else { "task" };
        // A Task to Spec needs the size (R4.2).
        let body = if ty == "spec" {
            json!({"kind": "edit-type", "type": ty, "size": "small"})
        } else {
            json!({"kind": "edit-type", "type": ty})
        };
        events += apply(id, format!("k{n}"), body).await;
    }

    // The stalled reader: whatever was buffered, then one `resync`, then the end of the body.
    let mut buf = vec![0u8; 1 << 16];
    while let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(2), stalled.read(&mut buf)).await
    {
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.ends_with(b"\r\n0\r\n\r\n") {
            break;
        }
    }
    let raw = String::from_utf8_lossy(&raw);
    // No cursor: one `resync` first; falling behind: one more, last.
    assert_eq!(
        raw.matches("event: resync").count(),
        2,
        "{}",
        &raw[raw.len().saturating_sub(300)..]
    );
    let resync = raw
        .rfind("event: resync\ndata: {}\n\n")
        .expect("resync frame");
    assert_eq!(
        raw[resync..].matches("event: ").count(),
        1,
        "frames after resync"
    );
    assert!(raw.ends_with("\r\n0\r\n\r\n"), "stream not closed");
    // Bounded queue: only a prefix of the live events arrived, in order and without gaps.
    let pos: Vec<usize> = raw[..resync]
        .split("\nid: ")
        .skip(1)
        .map(|f| f[17..f.find('\n').expect("id line")].parse().expect("pos"))
        .collect();
    assert!(!pos.is_empty(), "no frame before resync");
    // Anchored at the first live position: frames lost at the head fail too.
    let want: Vec<usize> = (head + 1..head + 1 + pos.len()).collect();
    assert_eq!(pos, want, "frames out of order or lost");
    assert!(pos.len() < events, "{} of {events} delivered", pos.len());

    // Position 1 fell out of the ring.
    let mut s = Sse::open(&d, &session, Some(&first)).await;
    assert_eq!(s.event(SHORT).await.expect("frame").0, "resync");
    d.stop();
}

/// Raw `GET /api/events` on a socket with a tiny receive buffer that is never read after its
/// first `resync`, which proves the subscription; returns the bytes read so far.
async fn stalled_stream(d: &Daemon, session: &str) -> (tokio::net::TcpStream, Vec<u8>) {
    let addr = d.running.as_ref().expect("up").ui_addr;
    let port = addr.port();
    let sock = tokio::net::TcpSocket::new_v4().expect("socket");
    sock.set_recv_buffer_size(1024).expect("rcvbuf");
    let mut s = sock.connect(addr).await.expect("connect");
    let req = format!(
        "GET /api/events HTTP/1.1\r\nhost: {addr}\r\ncookie: pernix_session_{port}={session}\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.expect("request");
    let mut raw = Vec::new();
    let mut buf = [0u8; 256];
    while !raw.windows(RESYNC.len()).any(|w| w == RESYNC) {
        let n = tokio::time::timeout(SHORT, s.read(&mut buf))
            .await
            .expect("first resync")
            .expect("read");
        assert_ne!(n, 0, "closed before resync");
        raw.extend_from_slice(&buf[..n]);
    }
    (s, raw)
}
