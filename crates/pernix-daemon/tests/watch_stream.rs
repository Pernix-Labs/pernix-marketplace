//! CLI watch stream task (R11.5, review round 2): a gone client stops the replay slices (R2-F7);
//! a client that stops reading is disconnected after `pernix_api::sse::STALL` (R2-F8).

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use pernix_api::sse;
use pernix_engine::model::text::{parse_agent_name, parse_handle, parse_model_name};
use pernix_engine::model::wire::BoardQuery;
use pernix_engine::model::{Actor, AgentActor};
use pernix_engine::pernix_orca::Snapshot;
use pernix_engine::verify::TermIndex;
use pernix_engine::watch::{self, BoardArg, KeyRef, WatchArgs};
#[cfg(unix)]
use support::Daemon;
use support::Scratch;
#[cfg(unix)]
use support::world::*;
#[cfg(unix)]
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::mpsc;

#[cfg(unix)]
const A: &str = "a1";

fn agent_actor() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle("term_00000000-0000-4000-8000-0000000000a1").expect("handle"),
        agent: parse_agent_name("claude").expect("agent"),
        model: Some(parse_model_name("opus-5").expect("model")),
        foreman: false,
    })
}

/// Arms the agent's whole-board watch over `core` and runs the stream task; `drop_body` = the
/// client is gone after the first frames. Returns the replay slices the task ran.
fn board_stream(core: &Arc<Mutex<pernix_engine::Core>>, drop_body: bool) -> usize {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    rt.block_on(async {
        let (tx, rx) = mpsc::channel(watch::CHANNEL);
        let armed = {
            let actor = agent_actor();
            let k = KeyRef {
                actor: &actor,
                pane: None,
                pty: None,
                wt: None,
            };
            let args = WatchArgs {
                board: BoardArg::Set(BoardQuery::default()),
                ..WatchArgs::default()
            };
            let mut c = core.lock().expect("core");
            c.watch_arm_begin(k, &args, &Snapshot::empty(), &TermIndex::default(), tx)
                .expect("arm")
        };
        let (out, body) = sse::channel();
        let task = tokio::spawn(pernix_api::watch::stream(
            Arc::clone(core),
            armed,
            out,
            rx,
            sse::STALL,
        ));
        if drop_body {
            use http_body_util::BodyExt as _;
            let mut body = body;
            let hello = body.frame().await.expect("hello").expect("frame");
            assert!(
                hello
                    .data_ref()
                    .is_some_and(|d| d.starts_with(b"event: hello"))
            );
            drop(body); // mid replay: before the slices finish
            task.await.expect("task").expect("no stall")
        } else {
            // A reader that keeps up: the task runs every slice, then waits for live frames.
            let mut body = body;
            let reader = tokio::spawn(async move {
                use http_body_util::BodyExt as _;
                while body.frame().await.is_some() {}
            });
            tokio::time::sleep(Duration::from_secs(3)).await;
            reader.abort(); // drops the body: the task's pump ends
            task.await.expect("task").expect("no stall")
        }
    })
}

/// R2-F7: a client gone after `hello` stops the replay slices; a connected client runs them all,
/// so the board is big enough to need several.
#[test]
fn gone_client_stops_replay_slices() {
    let s = Scratch::new("watch-gone");
    let (core, _clock, _ids) = support::world::store_core(&s, 300, 200, |_| {});
    let core = Arc::new(Mutex::new(core));
    let full = board_stream(&core, false);
    let gone = board_stream(&core, true);
    eprintln!("replay slices: connected {full}, gone {gone}");
    assert!(full > 3, "board too small: {full} slices");
    assert!(gone <= 1, "{gone} slices after the client left");
}

/// R2-F8: a watch client that never reads is disconnected once a frame waited `STALL` (R11.5).
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn stalled_watch_reader_is_disconnected_after_the_bound() {
    let mut d = Daemon::new("watch-stall");
    d.procs = Some(support::outside_peer());
    d.stall = Some(Duration::from_secs(1));
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let path = d.running.as_ref().expect("up").cli.clone();
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("cli.token");
    let mut s = tokio::net::UnixStream::connect(&path)
        .await
        .expect("connect cli");
    let req = format!(
        "GET /api/events?board=set HTTP/1.1\r\nhost: localhost\r\nx-pernix-token: {}\r\nx-pernix-terminal: {} tab-{A}:leaf-{A} wt-{A}\r\nx-pernix-agent: claude opus-5\r\n\r\n",
        token.trim(),
        handle(A),
    );
    s.write_all(req.as_bytes()).await.expect("request");
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut b).await.expect("head");
        head.push(b[0]);
    }
    assert!(
        head.starts_with(b"HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&head)
    );
    // Only the hello frame, before any load: its stream id is the engine's handle on this arm.
    let key = b"\"watch\":\"";
    let mut hello = Vec::new();
    while !hello
        .windows(key.len() + 17)
        .any(|w| w.starts_with(key) && w.ends_with(b"\""))
    {
        s.read_exact(&mut b).await.expect("hello");
        hello.push(b[0]);
    }
    let at = hello
        .windows(key.len())
        .position(|w| w == key)
        .expect("watch")
        + key.len();
    let sid = u64::from_str_radix(std::str::from_utf8(&hello[at..at + 16]).expect("hex"), 16)
        .expect("sid");
    // Far more frames than the socket, hyper and the stream channel buffer; nobody reads them.
    let h = human(&d, &session);
    for i in 0..300 {
        create(
            &h,
            &format!("s{i}"),
            "task",
            &format!("Stall {i:03} {}", "x".repeat(100)),
        )
        .await;
    }
    // Not reading: the blocked send passes the 1 s bound and the server closes the socket. The
    // engine drops the arm earlier, once its channel is full, so `is_live` cannot time this. A
    // one-byte write fails (EPIPE) only once the server side is closed; hyper buffers it unread.
    let end = Instant::now() + Duration::from_secs(10);
    while !matches!(s.try_write(b"\n"), Err(e) if e.kind() != std::io::ErrorKind::WouldBlock) {
        assert!(
            Instant::now() < end,
            "stream {sid:016x}: server kept the socket open 10 s after the creates"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let t = Instant::now();
    let mut rest = Vec::new();
    let eof = tokio::time::timeout(Duration::from_secs(10), s.read_to_end(&mut rest)).await;
    // Linux answers a read with ECONNRESET, not end of file, when the server closed with a probe
    // byte unread (af_unix.c unix_release_sock); both mean the server closed the socket.
    assert!(
        matches!(&eof, Ok(Ok(_)))
            || matches!(&eof, Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset),
        "socket not closed {:?} after the bound ({} bytes read): {eof:?}",
        t.elapsed(),
        rest.len()
    );
    // Commands were never delayed by the stalled stream.
    create(&h, "after", "task", "After").await;
}

/// Doorbell R5.3: a drain arm's body ends right after its one `caught-up` state frame; the
/// connection closes without the client hanging up.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn drain_stream_ends_after_marker() {
    let mut d = Daemon::new("watch-drain-end");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    d.start();
    let path = d.running.as_ref().expect("up").cli.clone();
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("cli.token");
    let mut s = tokio::net::UnixStream::connect(&path)
        .await
        .expect("connect cli");
    let req = format!(
        "GET /api/events?board=set&drain=1 HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\nx-pernix-token: {}\r\nx-pernix-terminal: {} tab-{A}:leaf-{A} wt-{A}\r\nx-pernix-agent: claude opus-5\r\n\r\n",
        token.trim(),
        handle(A),
    );
    s.write_all(req.as_bytes()).await.expect("request");
    let mut got = Vec::new();
    let end = tokio::time::timeout(Duration::from_secs(10), s.read_to_end(&mut got)).await;
    let t = String::from_utf8_lossy(&got);
    assert!(matches!(end, Ok(Ok(_))), "drain body still open: {t}");
    assert!(t.starts_with("HTTP/1.1 200"), "{t}");
    let marker = "event: state\ndata: \"caught-up\"\n\n";
    let at = t.find(marker).unwrap_or_else(|| panic!("no marker: {t}"));
    assert_eq!(t.matches(marker).count(), 1, "{t}");
    assert!(t.find("event: hello").is_some_and(|h| h < at), "{t}");
    assert!(
        !t[at + marker.len()..].contains("event:"),
        "frame after the marker: {t}"
    );
    assert!(t.ends_with("0\r\n\r\n"), "chunked body ended: {t:?}");
    d.stop();
}
