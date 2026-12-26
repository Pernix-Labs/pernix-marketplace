//! `POST /api/experts/draft` (expert-settings D3): the request is the run. The run waits on its
//! own thread (the blocking pool has 2); the response streams a blank line per keepalive, then
//! one JSON line. A closed connection drops the body, whose guard cancels the run: the process
//! tree ends, is reaped, its temp dir deleted.

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderValue;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use bytes::Bytes;
use hyper::body::{Body as HttpBody, Frame};
use pernix_engine::CoreError;
use pernix_model::RuleError;
use pernix_store::assist::Run;
use pernix_store::child::Out;
use serde::Deserialize;
use tokio::sync::{mpsc, oneshot};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::project::reveal_instructions;
use crate::routes::{Conn, Gate, JSON_MAX, Who, only, parse};

/// Blank line spacing: a write is how a closed connection is noticed, so this bounds how long
/// a run outlives its closed request.
pub const KEEPALIVE: Duration = Duration::from_secs(1);
const SYSTEM: &str = "You write one Pernix expert from the person's request. \
    Reply only with the structured output.";
const SCHEMA: &str = r#"{"type":"object","properties":{"name":{"type":"string"},"description":{"type":"string"},"instructions":{"type":"string"},"agent":{"type":"string"},"model":{"type":"string"},"effort":{"type":"string"}},"required":["name","description","instructions","agent"]}"#;

/// Test seam (`Running::assist_hook`): the executable to run, and where the run's temp dir goes
/// once it is reaped and deleted. `None` in production until claude is found (task 3).
#[doc(hidden)]
#[derive(Debug)]
pub struct Hook {
    pub exe: PathBuf,
    pub done: std::sync::mpsc::Sender<PathBuf>,
}

pub type HookSlot = Arc<std::sync::Mutex<Option<Hook>>>;

#[derive(Deserialize)]
struct DraftRequest {
    prompt: String,
}

pub(crate) async fn draft(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    if !reveal_instructions(&who) {
        return Err(ApiError::Core(CoreError::Rule(RuleError::ExpertsWho)));
    }
    let req: DraftRequest = parse(body, JSON_MAX)?;
    let (exe, done) = match &*c.app.assist.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(h) => (h.exe.clone(), h.done.clone()),
        None => return Err(ApiError::Unavailable("claude")),
    };
    let run = Run::start(&exe, SYSTEM, &req.prompt, SCHEMA)
        .map_err(|_| ApiError::Unavailable("claude"))?;
    let cancel = Arc::new(AtomicBool::new(false));
    let (line_tx, line) = oneshot::channel();
    let flag = Arc::clone(&cancel);
    // A failed spawn drops the closure and with it `run`, which ends the tree.
    std::thread::Builder::new()
        .name("pernix-assist".into())
        .spawn(move || {
            let dir = run.dir().to_path_buf();
            let out = run.wait(&flag);
            let _ = line_tx.send(reply(out));
            let _ = done.send(dir);
        })
        .map_err(|_| ApiError::Unavailable("thread"))?;
    let (tx, rx) = mpsc::channel(2);
    tokio::spawn(feed(line, tx));
    let mut r = Response::new(Body::new(Lines {
        rx,
        _cancel: Cancel(cancel),
    }));
    r.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-ndjson"),
    );
    Ok(r)
}

/// `{"draft": structured_output}` on exit 0 with one, else `{"error":"bad-reply"}`.
fn reply(out: std::io::Result<Option<Out>>) -> Bytes {
    let draft = match out {
        Ok(Some(o)) if o.code == Some(0) => serde_json::from_slice::<serde_json::Value>(&o.stdout)
            .ok()
            .and_then(|mut v| v.get_mut("structured_output").map(serde_json::Value::take)),
        _ => None,
    };
    let v = match draft {
        Some(d) => serde_json::json!({ "draft": d }),
        None => serde_json::json!({ "error": "bad-reply" }),
    };
    Bytes::from(format!("{v}\n"))
}

/// A blank line every `KEEPALIVE` until the run's line, which ends the body.
async fn feed(mut line: oneshot::Receiver<Bytes>, tx: mpsc::Sender<Bytes>) {
    let start = tokio::time::Instant::now() + KEEPALIVE;
    let mut tick = tokio::time::interval_at(start, KEEPALIVE);
    loop {
        tokio::select! {
            l = &mut line => {
                if let Ok(l) = l {
                    let _ = tx.send(l).await;
                }
                return;
            }
            _ = tick.tick() => {
                if tx.send(Bytes::from_static(b"\n")).await.is_err() {
                    return;
                }
            }
            () = tx.closed() => return,
        }
    }
}

/// Sets the run's cancel flag when hyper drops the body: finished or connection closed.
struct Cancel(Arc<AtomicBool>);

impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Lines {
    rx: mpsc::Receiver<Bytes>,
    _cancel: Cancel,
}

impl HttpBody for Lines {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        self.rx.poll_recv(cx).map(|f| f.map(|b| Ok(Frame::data(b))))
    }
}
