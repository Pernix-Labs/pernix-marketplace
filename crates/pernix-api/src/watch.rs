//! CLI watch stream on `GET /api/events` (CLI listener), `POST /api/watch/acks` and the
//! Orca-change task (design DW6, DW8, DW11, "Arm query", "Replay").

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use pernix_engine::Core;
use pernix_engine::journal::MailFilter;
use pernix_engine::liveness;
use pernix_engine::orca::{Published, Shared};
use pernix_engine::watch::{self, BoardArg, KeyRef, WatchArgs};
use pernix_model::text::{parse_project_key, parse_repo_key};
use pernix_model::wire::{BoardQuery, WatchAck};
use pernix_model::{Actor, ItemId, ThreadId};
use tokio::sync::mpsc;

use crate::errors::ApiError;
use crate::listen::Abort;
use crate::routes::{App, Who};
use crate::sse;

/// Keepalive on CLI streams (DW9; the UI keeps 15 s).
pub const KEEPALIVE: Duration = Duration::from_secs(60);
/// `item` + `thread` per arm (design "CLI usage").
const SUBS_MAX: usize = 64;

/// Test seam (`Opts::ack_hook`): called at each [`AckAt`]; `true` leaves the request
/// unanswered, as if the daemon died there (gate C3).
pub type AckHook = Arc<dyn Fn(AckAt) -> bool + Send + Sync>;

/// Where [`AckHook`] runs in `POST /api/watch/acks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AckAt {
    /// Request read, nothing journaled: the CLI must resend.
    Received,
    /// Journaled, before the 204.
    Journaled,
}

fn mail_name(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
}

/// Arm query (design "Arm query"); a bad value is `bad-request` naming the field. Values are
/// taken as sent: every grammar here excludes `%`, `&`, `=` and `+`.
pub fn parse(query: Option<&str>) -> Result<WatchArgs, ApiError> {
    let mut a = WatchArgs::default();
    let (mut board, mut project, mut repo, mut mail, mut types) = (None, None, None, false, None);
    for kv in query
        .unwrap_or_default()
        .split('&')
        .filter(|s| !s.is_empty())
    {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        match k {
            "item" => a
                .items
                .push(ItemId::parse(v).map_err(|_| ApiError::BadRequest("item"))?),
            "thread" => {
                let bad = || ApiError::BadRequest("thread");
                let (i, th) = v.split_once(':').ok_or_else(bad)?;
                let i = ItemId::parse(i).map_err(|_| bad())?;
                let th = ThreadId::parse(th).map_err(|_| bad())?;
                a.threads.push((i, th));
            }
            "board" if board.is_none() && matches!(v, "set" | "clear") => board = Some(v == "set"),
            "board" => return Err(ApiError::BadRequest("board")),
            "project" if project.is_none() => {
                project = Some(parse_project_key(v).map_err(|_| ApiError::BadRequest("project"))?);
            }
            "project" => return Err(ApiError::BadRequest("project")),
            "repo" if repo.is_none() => {
                repo = Some(parse_repo_key(v).map_err(|_| ApiError::BadRequest("repo"))?);
            }
            "repo" => return Err(ApiError::BadRequest("repo")),
            "mail" if !mail && v == "1" => mail = true,
            "mail" => return Err(ApiError::BadRequest("mail")),
            "types" if types.is_none() => {
                let names: Vec<&str> = v.split(',').collect();
                for (i, n) in names.iter().enumerate() {
                    if !mail_name(n) || *n == "heartbeat" || names[..i].contains(n) {
                        return Err(ApiError::BadRequest("types"));
                    }
                }
                types = Some(names.into_iter().map(Box::from).collect());
            }
            "types" => return Err(ApiError::BadRequest("types")),
            _ => return Err(ApiError::BadRequest("query")),
        }
    }
    if a.items.len() + a.threads.len() > SUBS_MAX {
        return Err(ApiError::BadRequest("item"));
    }
    if (project.is_some() || repo.is_some()) && board != Some(true) {
        return Err(ApiError::BadRequest(if project.is_some() {
            "project"
        } else {
            "repo"
        }));
    }
    if types.is_some() && !mail {
        return Err(ApiError::BadRequest("types"));
    }
    a.board = match board {
        None => BoardArg::Keep,
        Some(false) => BoardArg::Clear,
        Some(true) => BoardArg::Set(BoardQuery { project, repo }),
    };
    a.mail = mail.then(|| types.map_or(MailFilter::Default, MailFilter::Types));
    Ok(a)
}

/// The watcher key of `who`: its terminal row's pane, pty and worktree (DW2).
fn key_ref<'a>(who: &'a Who, p: &'a Published) -> KeyRef<'a> {
    let row = match who.actor {
        Actor::Agent(a) => p.terms.row(a.handle.as_str()),
        Actor::Human | Actor::System => None,
    };
    KeyRef {
        actor: &who.actor,
        pane: row.map(|t| &*t.pane_key),
        pty: row.and_then(|t| t.pty_id.as_deref()),
        wt: row.map(|t| &*t.worktree_id),
    }
}

fn lock(core: &Mutex<Core>) -> std::sync::MutexGuard<'_, Core> {
    core.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Runs `f` under the core lock on the blocking pool; `None` when the task failed.
async fn pool<R: Send + 'static>(
    core: &Arc<Mutex<Core>>,
    f: impl FnOnce(&mut Core) -> R + Send + 'static,
) -> Option<R> {
    let core = Arc::clone(core);
    tokio::task::spawn_blocking(move || f(&mut lock(&core)))
        .await
        .ok()
}

/// `GET /api/events` on the CLI listener: `arm_begin`, then the 200 stream; slices, `arm_finish`
/// and live frames follow on the stream task, each step its own lock hold (DW11).
pub async fn arm(
    app: &Arc<App>,
    who: Who,
    query: Option<&str>,
    abort: Option<Abort>,
) -> Result<Response, ApiError> {
    let args = parse(query)?;
    // R7.7: only a terminal has a mailbox; the CLI refuses this too, the daemon backs it.
    if args.mail.is_some() && !matches!(who.actor, Actor::Agent(_)) {
        return Err(ApiError::BadRequest("mail"));
    }
    let p = app.published();
    let (tx, rx) = mpsc::channel(watch::CHANNEL);
    let armed = pool(&app.core, move |core| {
        let k = key_ref(&who, &p);
        core.watch_arm_begin(k, &args, &p.snap, &p.terms, tx)
    })
    .await
    .ok_or(ApiError::Unavailable("core"))?
    .map_err(ApiError::Core)?;
    let (out, body) = sse::channel();
    let core = Arc::clone(&app.core);
    tokio::spawn(async move {
        // A stalled reader: close its connection; the engine drops the `Live` (R11.5).
        if stream(core, armed, out, rx, sse::STALL).await.is_err()
            && let Some(a) = abort
        {
            a.0.notify_one();
        }
    });
    let mut r = body.into_response();
    r.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    Ok(r)
}

/// The stream task of [`arm`]: first frames, replay slices while the client is there, finish
/// frames, then live frames until either side closes. `Ok` = the replay slices run; `Err` = a
/// frame waited `stall` for the reader (R11.5).
pub async fn stream(
    core: Arc<Mutex<Core>>,
    armed: watch::Armed,
    out: mpsc::Sender<Bytes>,
    rx: mpsc::Receiver<Bytes>,
    stall: Duration,
) -> Result<usize, tokio::time::error::Elapsed> {
    let sid = armed.sid;
    for f in armed.first {
        if !sse::send(&out, f, stall).await? {
            return Ok(0);
        }
    }
    let mut slices = 0;
    // A gone client takes no more core-lock slices; dropping `rx` lets the engine drop the stream.
    while !out.is_closed() {
        slices += 1;
        if pool(&core, move |c| c.watch_arm_slice(sid, watch::SLICE)).await != Some(true) {
            break;
        }
    }
    if out.is_closed() {
        return Ok(slices);
    }
    let Some(frames) = pool(&core, move |c| c.watch_arm_finish(sid)).await else {
        return Ok(slices);
    };
    for f in frames {
        if !sse::send(&out, f, stall).await? {
            return Ok(slices);
        }
    }
    sse::pump(rx, &out, KEEPALIVE, stall).await?;
    Ok(slices)
}

/// `POST /api/watch/acks`: journal write, then 204 (gate C3). `Err(None)` = leave unanswered.
pub async fn ack(app: &Arc<App>, who: Who, body: Bytes) -> Result<Response, Option<ApiError>> {
    let hook = |at| app.ack_hook.as_ref().is_some_and(|h| h(at));
    if hook(AckAt::Received) {
        return Err(None);
    }
    let p = app.published();
    let now = app.clock.now();
    let r = pool(&app.core, move |core| {
        let a: WatchAck<'_> =
            serde_json::from_slice(&body).map_err(|e| ApiError::Body(e.to_string().into()))?;
        core.watch_ack(key_ref(&who, &p), &a, now)
            .map_err(ApiError::Core)
    })
    .await
    .ok_or(Some(ApiError::Unavailable("core")))?;
    r.map_err(Some)?;
    if hook(AckAt::Journaled) {
        return Err(None);
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Feeds every Orca change (terminals, inbox, runs, workers) to the watch registry (DW7) and,
/// when terminals, workers or agents changed, to the liveness join (C5); matrix sync (C14).
pub async fn orca_changes(core: Arc<Mutex<Core>>, shared: Arc<Shared>) {
    let mut last: Option<Arc<Published>> = None;
    loop {
        let p = Arc::clone(
            &shared
                .cur
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let join = last.as_ref().is_none_or(|l| liveness::joins(l, &p));
        last = Some(Arc::clone(&p));
        if pool(&core, move |c| {
            c.sync_matrix(&p);
            c.watch_orca(&p.snap, &p.terms);
            if join {
                c.observe_orca(&p);
            }
        })
        .await
        .is_none()
        {
            return;
        }
        shared.orca_changed.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bad(q: &str) -> &'static str {
        match parse(Some(q)) {
            Err(ApiError::BadRequest(f)) => f,
            other => panic!("{q}: {other:?}"),
        }
    }

    #[test]
    fn arm_query_parses_every_param() {
        let a = parse(Some(
            "item=it_0123456789&thread=it_0123456789:th_0123456789&board=set&project=proj&mail=1&types=worker_done,question",
        ))
        .unwrap();
        assert_eq!(a.items.len(), 1);
        assert_eq!(a.threads.len(), 1);
        assert!(matches!(
            a.board,
            BoardArg::Set(BoardQuery {
                project: Some(_),
                repo: None
            })
        ));
        assert!(matches!(a.mail, Some(MailFilter::Types(ref t)) if t.len() == 2));
        let a = parse(None).unwrap();
        assert!(matches!(a.board, BoardArg::Keep));
        assert!(a.mail.is_none());
        assert!(matches!(
            parse(Some("board=clear")).unwrap().board,
            BoardArg::Clear
        ));
        assert!(matches!(
            parse(Some("mail=1")).unwrap().mail,
            Some(MailFilter::Default)
        ));
    }

    #[test]
    fn bad_values_name_the_field() {
        assert_eq!(bad("item=it_x"), "item");
        assert_eq!(bad("thread=it_0123456789"), "thread");
        assert_eq!(bad("board=maybe"), "board");
        assert_eq!(bad("board=set&board=set"), "board");
        assert_eq!(bad("project=proj"), "project");
        assert_eq!(bad("board=clear&repo=r1"), "repo");
        assert_eq!(bad("mail=2"), "mail");
        assert_eq!(bad("types=question"), "types");
        assert_eq!(bad("mail=1&types=heartbeat"), "types");
        assert_eq!(bad("mail=1&types=a,a"), "types");
        assert_eq!(bad("mail=1&types=a,,b"), "types");
        assert_eq!(bad("mail=1&types=Big"), "types");
        assert_eq!(bad("since=00-1"), "query");
        let over: Vec<String> = (0..65).map(|i| format!("item=it_{i:010x}")).collect();
        assert_eq!(bad(&over.join("&")), "item");
    }
}
