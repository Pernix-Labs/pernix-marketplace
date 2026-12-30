//! `/api/events`: replay from the ring, then the broadcast; keepalive 15 s; lag -> `resync` and close.
//! CLI watch streams (P7): [`channel`] body and [`pump`] with their own keepalive interval.

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use bytes::Bytes;
use hyper::body::{Body as HttpBody, Frame};
use pernix_engine::events::{ActorKey, Audience, Ev, RESYNC_FRAME};
use tokio::sync::{broadcast, mpsc};

pub const KEEPALIVE: Duration = Duration::from_secs(15);
pub const KEEPALIVE_FRAME: &[u8] = b":\n\n";

/// A CLI watch stream whose frame waited this long for a reader is closed (R11.5).
pub const STALL: Duration = Duration::from_secs(30);

/// Frames buffered between the forwarder and a slow connection; beyond it the broadcast lags.
const BUFFER: usize = 64;

/// `Last-Event-ID` or `?since=`: `<boot hex>-<pos>`.
pub fn parse_since(v: &str) -> Option<(u64, u64)> {
    let (boot, pos) = v.trim().split_once('-')?;
    Some((u64::from_str_radix(boot, 16).ok()?, pos.parse().ok()?))
}

/// UI streams are always `Human`: draft frames of agents go to none (design "SSE frame"). A
/// message to one agent stands in the item's History, so an open page gets it too.
pub fn for_ui(a: Audience) -> bool {
    matches!(
        a,
        Audience::All | Audience::Only(_) | Audience::Author(ActorKey::Human)
    )
}

/// `replay` frames first (or `resync` when `None`), then live frames for a `Human` UI stream.
/// `guard` lives as long as the stream (subscriber count, R14.2). `alive` is asked before each
/// live frame and keepalive; `false` (session revoked or expired, R5.8) closes the stream.
pub fn body<G: Send + Unpin + 'static>(
    replay: Option<Vec<Bytes>>,
    rx: broadcast::Receiver<Ev>,
    guard: G,
    alive: impl Fn() -> bool + Send + 'static,
) -> Body {
    let (tx, out) = mpsc::channel(BUFFER);
    tokio::spawn(forward(replay, rx, tx, alive));
    Body::new(Stream {
        rx: out,
        _guard: guard,
    })
}

/// A body fed by `tx` of the returned channel (CLI watch stream).
pub fn channel() -> (mpsc::Sender<Bytes>, Body) {
    let (tx, rx) = mpsc::channel(BUFFER);
    (tx, Body::new(Stream { rx, _guard: () }))
}

/// `tx.send(f)` within `stall`; `Ok(false)` = the body is gone, `Err` = no reader for `stall`.
pub async fn send(
    tx: &mpsc::Sender<Bytes>,
    f: Bytes,
    stall: Duration,
) -> Result<bool, tokio::time::error::Elapsed> {
    Ok(tokio::time::timeout(stall, tx.send(f)).await?.is_ok())
}

/// Forwards `rx` to `tx` with a keepalive after `keepalive` without a frame; ends when either
/// side closes, `Err` when a frame waited `stall` for the reader (R11.5). Idle: one timer reset
/// per frame, no allocation.
pub async fn pump(
    mut rx: mpsc::Receiver<Bytes>,
    tx: &mpsc::Sender<Bytes>,
    keepalive: Duration,
    stall: Duration,
) -> Result<(), tokio::time::error::Elapsed> {
    let timer = tokio::time::sleep(keepalive);
    tokio::pin!(timer);
    loop {
        let frame = tokio::select! {
            f = rx.recv() => match f {
                Some(f) => f,
                None => return Ok(()),
            },
            () = &mut timer => Bytes::from_static(KEEPALIVE_FRAME),
            () = tx.closed() => return Ok(()),
        };
        if !send(tx, frame, stall).await? {
            return Ok(());
        }
        timer
            .as_mut()
            .reset(tokio::time::Instant::now() + keepalive);
    }
}

async fn forward(
    replay: Option<Vec<Bytes>>,
    mut rx: broadcast::Receiver<Ev>,
    tx: mpsc::Sender<Bytes>,
    alive: impl Fn() -> bool,
) {
    let first = match replay {
        Some(frames) => frames,
        None => vec![Bytes::from_static(RESYNC_FRAME)],
    };
    for f in first {
        if tx.send(f).await.is_err() {
            return;
        }
    }
    // One timer, reset only on a send: filtered frames must not postpone the keepalive (R3.8).
    let keepalive = tokio::time::sleep(KEEPALIVE);
    tokio::pin!(keepalive);
    loop {
        let frame = tokio::select! {
            r = rx.recv() => match r {
                Ok(ev) if for_ui(ev.audience) => ev.frame,
                Ok(_) => continue,
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    // Fell behind the ring (R3.7): resync, then close.
                    let _ = tx.send(Bytes::from_static(RESYNC_FRAME)).await;
                    return;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
            () = &mut keepalive => Bytes::from_static(KEEPALIVE_FRAME),
            () = tx.closed() => return,
        };
        if !alive() || tx.send(frame).await.is_err() {
            return;
        }
        keepalive
            .as_mut()
            .reset(tokio::time::Instant::now() + KEEPALIVE);
    }
}

struct Stream<G> {
    rx: mpsc::Receiver<Bytes>,
    _guard: G,
}

impl<G: Unpin> HttpBody for Stream<G> {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        self.rx.poll_recv(cx).map(|f| f.map(|b| Ok(Frame::data(b))))
    }
}

#[cfg(test)]
mod tests {
    use http_body_util::BodyExt as _;

    use pernix_engine::events::To;

    use super::*;

    fn ev(pos: u64, audience: Audience) -> Ev {
        Ev {
            pos,
            frame: Bytes::from(format!("id: 0-{pos}\n\n")),
            audience,
        }
    }

    #[test]
    fn since_round_trips_the_frame_id() {
        assert_eq!(parse_since("00000000000000ff-7"), Some((255, 7)));
        assert_eq!(parse_since("ff-0"), Some((255, 0)));
        assert_eq!(parse_since("zz-1"), None);
        assert_eq!(parse_since("ff"), None);
        assert_eq!(parse_since("ff-x"), None);
    }

    async fn next(b: &mut Body) -> Bytes {
        b.frame().await.unwrap().unwrap().into_data().unwrap()
    }

    #[tokio::test]
    async fn replay_then_live_filtered_by_audience() {
        let (tx, rx) = broadcast::channel(8);
        let mut b = body(Some(vec![Bytes::from_static(b"r\n\n")]), rx, (), || true);
        assert_eq!(next(&mut b).await, "r\n\n");
        let agent = pernix_model::text::parse_handle("term_a1").unwrap();
        tx.send(ev(1, Audience::Author(ActorKey::Agent(agent))))
            .unwrap();
        tx.send(ev(2, Audience::Author(ActorKey::Human))).unwrap();
        tx.send(ev(3, Audience::All)).unwrap();
        // A message of Pernix to one agent (quiet-items C3).
        tx.send(ev(4, Audience::Only(To::Coordinator(agent))))
            .unwrap();
        tx.send(ev(5, Audience::Only(To::Foreman))).unwrap();
        for n in 2..=5 {
            assert_eq!(next(&mut b).await, format!("id: 0-{n}\n\n"));
        }
    }

    #[tokio::test]
    async fn no_cursor_sends_resync_first() {
        let (_tx, rx) = broadcast::channel::<Ev>(8);
        let mut b = body(None, rx, (), || true);
        assert_eq!(next(&mut b).await, RESYNC_FRAME);
    }

    #[tokio::test]
    async fn dead_session_closes_the_stream() {
        let (tx, rx) = broadcast::channel(8);
        let live = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let l = std::sync::Arc::clone(&live);
        let mut b = body(Some(Vec::new()), rx, (), move || {
            l.load(std::sync::atomic::Ordering::Relaxed)
        });
        tx.send(ev(1, Audience::All)).unwrap();
        assert_eq!(next(&mut b).await, "id: 0-1\n\n");
        live.store(false, std::sync::atomic::Ordering::Relaxed);
        tx.send(ev(2, Audience::All)).unwrap();
        assert!(b.frame().await.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn filtered_frames_do_not_postpone_keepalive() {
        let (tx, rx) = broadcast::channel(8);
        let mut b = body(Some(Vec::new()), rx, (), || true);
        let agent = pernix_model::text::parse_handle("term_a1").unwrap();
        tokio::spawn(async move {
            for p in 0.. {
                tokio::time::sleep(Duration::from_secs(5)).await;
                if tx
                    .send(ev(p, Audience::Author(ActorKey::Agent(agent))))
                    .is_err()
                {
                    return;
                }
            }
        });
        let f = tokio::time::timeout(KEEPALIVE + Duration::from_secs(1), next(&mut b)).await;
        assert_eq!(f.expect("no keepalive"), KEEPALIVE_FRAME);
    }

    #[tokio::test(start_paused = true)]
    async fn pump_forwards_then_keeps_alive_at_its_interval() {
        let (tx, rx) = mpsc::channel(4);
        let (out, mut b) = channel();
        let every = Duration::from_secs(60);
        tokio::spawn(async move { pump(rx, &out, every, STALL).await });
        tx.send(Bytes::from_static(b"f\n\n")).await.unwrap();
        assert_eq!(next(&mut b).await, "f\n\n");
        let early = tokio::time::timeout(every - Duration::from_secs(1), next(&mut b)).await;
        assert!(early.is_err(), "keepalive before its interval");
        assert_eq!(next(&mut b).await, KEEPALIVE_FRAME);
        drop(tx);
        assert!(b.frame().await.is_none());
    }

    /// R2-F8: a reader that stops reading ends the pump with `Err` once a frame waited `STALL`.
    #[tokio::test(start_paused = true)]
    async fn pump_gives_up_on_a_stalled_reader() {
        let (tx, rx) = mpsc::channel(4);
        let (out, _body) = channel();
        let t = tokio::time::Instant::now();
        let pump = tokio::spawn(async move { pump(rx, &out, KEEPALIVE, STALL).await });
        for _ in 0..=BUFFER {
            tx.send(Bytes::from_static(b"f\n\n")).await.unwrap();
        }
        assert!(pump.await.unwrap().is_err());
        assert!(t.elapsed() >= STALL && t.elapsed() < STALL + Duration::from_secs(1));
    }

    #[tokio::test]
    async fn lag_sends_resync_and_closes() {
        let (tx, rx) = broadcast::channel(2);
        for p in 0..5 {
            tx.send(ev(p, Audience::All)).unwrap();
        }
        let mut b = body(Some(Vec::new()), rx, (), || true);
        assert_eq!(next(&mut b).await, RESYNC_FRAME);
        assert!(b.frame().await.is_none());
    }
}
