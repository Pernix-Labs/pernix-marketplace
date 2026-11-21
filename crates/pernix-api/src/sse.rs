//! `/api/events`: replay from the ring, then the broadcast; keepalive 15 s; lag -> `resync` and close.

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use bytes::Bytes;
use hyper::body::{Body as HttpBody, Frame};
use pernix_engine::events::{ActorKey, Audience, Ev};
use tokio::sync::{broadcast, mpsc};

pub const KEEPALIVE: Duration = Duration::from_secs(15);
pub const KEEPALIVE_FRAME: &[u8] = b":\n\n";
pub const RESYNC_FRAME: &[u8] = b"event: resync\ndata: {}\n\n";

/// Frames buffered between the forwarder and a slow connection; beyond it the broadcast lags.
const BUFFER: usize = 64;

/// `Last-Event-ID` or `?since=`: `<boot hex>-<pos>`.
pub fn parse_since(v: &str) -> Option<(u64, u64)> {
    let (boot, pos) = v.trim().split_once('-')?;
    Some((u64::from_str_radix(boot, 16).ok()?, pos.parse().ok()?))
}

/// UI streams are always `Human`: draft frames of agents go to none (design "SSE frame").
pub fn for_ui(a: Audience) -> bool {
    matches!(a, Audience::All | Audience::Author(ActorKey::Human))
}

/// `replay` frames first (or `resync` when `None`), then live frames for a `Human` UI stream.
/// `guard` lives as long as the stream (subscriber count, R14.2).
pub fn body<G: Send + Unpin + 'static>(
    replay: Option<Vec<Bytes>>,
    rx: broadcast::Receiver<Ev>,
    guard: G,
) -> Body {
    let (tx, out) = mpsc::channel(BUFFER);
    tokio::spawn(forward(replay, rx, tx));
    Body::new(Stream {
        rx: out,
        _guard: guard,
    })
}

async fn forward(
    replay: Option<Vec<Bytes>>,
    mut rx: broadcast::Receiver<Ev>,
    tx: mpsc::Sender<Bytes>,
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
            () = tokio::time::sleep(KEEPALIVE) => Bytes::from_static(KEEPALIVE_FRAME),
            () = tx.closed() => return,
        };
        if tx.send(frame).await.is_err() {
            return;
        }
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
        let mut b = body(Some(vec![Bytes::from_static(b"r\n\n")]), rx, ());
        assert_eq!(next(&mut b).await, "r\n\n");
        let agent = pernix_model::text::parse_handle("term_a1").unwrap();
        tx.send(ev(1, Audience::Author(ActorKey::Agent(agent))))
            .unwrap();
        tx.send(ev(2, Audience::Author(ActorKey::Human))).unwrap();
        tx.send(ev(3, Audience::All)).unwrap();
        assert_eq!(next(&mut b).await, "id: 0-2\n\n");
        assert_eq!(next(&mut b).await, "id: 0-3\n\n");
    }

    #[tokio::test]
    async fn no_cursor_sends_resync_first() {
        let (_tx, rx) = broadcast::channel::<Ev>(8);
        let mut b = body(None, rx, ());
        assert_eq!(next(&mut b).await, RESYNC_FRAME);
    }

    #[tokio::test]
    async fn lag_sends_resync_and_closes() {
        let (tx, rx) = broadcast::channel(2);
        for p in 0..5 {
            tx.send(ev(p, Audience::All)).unwrap();
        }
        let mut b = body(Some(Vec::new()), rx, ());
        assert_eq!(next(&mut b).await, RESYNC_FRAME);
        assert!(b.frame().await.is_none());
    }
}
