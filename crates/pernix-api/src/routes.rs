//! The axum `Router` (design "Routes") and the `Gate` / `Who` / `Idem` extractors.

use std::borrow::Cow;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, RawQuery, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use bytes::Bytes;
use pernix_engine::events::Since;
use pernix_engine::help::{Found, Origin};
use pernix_engine::identity::{Caller, Identities, Look, Proc};
use pernix_engine::orca::{Published, Shared};
use pernix_engine::pernix_orca::Sections;
use pernix_engine::verify::{Claim, NotVerified, Pane, pane_state, rows_fresh};
use pernix_engine::{Clock, Core, CoreError, Entropy};
use pernix_model::chat::ChatId;
use pernix_model::text::{parse_agent_name, parse_handle, parse_idem_key, parse_model_name};
use pernix_model::wire::{
    self, AuthReason, BoardQuery, EventsQuery, ListenRefusal, LoginRequest, LoginsRequest,
    MarkRead, PushPolicyRequest, RenderRequest, RepoRequest, SessionExchange, StartsAtLogin,
    UiState, VerifyReason,
};
use pernix_model::{
    Action, Actor, AttachmentId, Channel, Command, CommandKind, CreateItem, Handle, IdemKey,
    ItemId, MediaType, Millis, RestartArgs, RuleError, StartArgs, StartAssignee, ThreadId,
};
use serde::de::DeserializeOwned;
use tokio::sync::{Notify, mpsc};

use crate::added::Listen;
use crate::auth::{
    CliToken, OPEN_TTL_MS, OpenTokens, SessionKind, Sessions, cookie_name, session_cookie_header,
};
use crate::auth::{host_is, host_ok, origin_is, origin_ok};
use crate::errors::ApiError;
use crate::listen::{ConnInfo, Listener};
use crate::markdown::{Cache, Mode};
use crate::peer::{self, OrcaHint, PaneRef, PeerClass};
use crate::{chats, dag, headers, limit, messages, sse, start, upload, watch, web};

/// JSON body cap (design "Routes").
pub const JSON_MAX: u64 = 1 << 20;
/// `/api/render` body cap.
pub const RENDER_MAX: u64 = 64 << 10;
/// `/api/repos/migrate` body cap (migrate D3): one item with every attached file.
pub const MIGRATE_MAX: u64 = 32 << 20;
/// Wait for a fresh terminals section after a claim miss, or fresh agent rows (`seat`).
const CLAIM_WAIT: Duration = Duration::from_millis(2500);

/// Daemon-wide state shared by every connection.
pub struct App {
    pub core: Arc<Mutex<Core>>,
    pub orca: Arc<Shared>,
    pub cli_token: CliToken,
    pub open: Minter,
    pub sessions: Mutex<Sessions>,
    pub markdown: Cache,
    /// Pre-encoded `/healthz` body, rebuilt when the `ui` state changes.
    pub health: Mutex<Bytes>,
    pub ui: Mutex<UiState>,
    pub ui_port: u16,
    pub ui_addr: Box<str>,
    pub cli_path: Box<str>,
    pub install_dir: Option<PathBuf>,
    pub clock: Arc<dyn Clock>,
    pub entropy: Arc<dyn Entropy>,
    pub boot: u64,
    /// `clock.mono_ms()` at start.
    pub started: u64,
    /// The daemon's own uid (peer step 1).
    pub me: u32,
    /// Test seam (`Opts::procs`); `None` reads the OS.
    pub procs: Option<Arc<dyn peer::ProcInfo + Send + Sync>>,
    /// Requests between extraction and response (shutdown drain).
    pub inflight: AtomicUsize,
    /// Set before the shutdown drain: new requests get 503 so no write lands after the final commit (R12.7).
    pub stopping: AtomicBool,
    /// True once the repos are open; until then `Gate` holds back every request that needs them.
    pub loaded: tokio::sync::watch::Receiver<bool>,
    /// Open SSE streams (R14.2).
    pub watchers: AtomicUsize,
    /// Wakes the scheduler after a write moved a due time.
    pub wake: Arc<Notify>,
    /// `POST /api/repos/sync` to the scheduler.
    pub sync: mpsc::UnboundedSender<Box<str>>,
    /// Test seam (`Opts::ack_hook`); `None` in production.
    pub ack_hook: Option<watch::AckHook>,
    /// Watch stall bound (`Opts::stall` test seam, else `sse::STALL`).
    pub stall: Duration,
    pub starts_at_login: Option<StartsAtLogin>,
    /// `Opts::web`: the embedded app or a test fixture.
    pub web: &'static web::Site,
    pub host: Option<Box<str>>,
    pub stop: Notify,
    /// `terminal.focus` writer (p110 C3); one focus at a time, a click meanwhile is 503.
    pub focus: Arc<Mutex<pernix_engine::pernix_orca::Focus>>,
    /// Added listeners (listen-addresses C5).
    pub listen: Arc<Listen>,
    /// `Core::paused_lines`: the `Pernix-Paused` header of a CLI caller (pause-agents C6).
    pub paused_lines: pernix_engine::core::PausedLines,
    /// Run slot of the draft route (expert-settings D4).
    pub assist: Arc<crate::assist::Assist>,
    /// `Core::help_wake`, notified when a chat or setup changed.
    pub help_wake: Arc<Notify>,
    /// Options of Help (`Opts`, Help chats 1).
    pub help: crate::chats::HelpOpts,
}

/// Open-token issuer shared by the mint route and `Running::issue_open_token`.
#[derive(Clone)]
pub struct Minter {
    pub tokens: Arc<Mutex<OpenTokens>>,
    pub clock: Arc<dyn Clock>,
    pub entropy: Arc<dyn Entropy>,
}

impl std::fmt::Debug for Minter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Minter(..)")
    }
}

impl Minter {
    /// A loopback open token (`pernix open`).
    pub fn issue(&self) -> Box<str> {
        self.issue_at(None)
    }

    /// An open token that redeems only on listener `at` (DD6).
    pub fn issue_at(&self, at: Option<IpAddr>) -> Box<str> {
        lock(&self.tokens).issue(self.clock.mono_ms(), &*self.entropy, at)
    }
}

impl App {
    pub fn published(&self) -> Arc<Published> {
        Arc::clone(&self.orca.cur.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Sets the UI listener state and re-encodes `/healthz` (R5.2).
    pub fn set_ui(&self, ui: UiState) {
        *lock(&self.ui) = ui;
        *lock(&self.health) = health(self.boot, ui);
    }
}

/// `{app, version, protocol, pid, boot, ui}`, encoded once per `ui` change (R7).
pub fn health(boot: u64, ui: UiState) -> Bytes {
    let h = wire::Health {
        app: "pernix",
        version: env!("CARGO_PKG_VERSION"),
        protocol: crate::PROTOCOL,
        pid: std::process::id(),
        boot,
        ui,
    };
    Bytes::from(serde_json::to_vec(&h).unwrap_or_default())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Router state: the app plus this connection's facts.
#[derive(Clone)]
pub struct Conn {
    pub app: Arc<App>,
    pub info: ConnInfo,
}

/// Listeners a route answers on; elsewhere it is `not-found` with id `route` (R5.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Both,
    Ui,
    Cli,
}

/// One row of the design "Routes" table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteSpec {
    pub method: &'static str,
    pub path: &'static str,
    pub on: On,
}

const fn r(method: &'static str, path: &'static str, on: On) -> RouteSpec {
    RouteSpec { method, path, on }
}

/// Every route `router()` serves, as data for the CLI parity test (R4.5); tests keep them equal.
pub const ROUTES: &[RouteSpec] = &[
    r("GET", "/healthz", On::Both),
    r("POST", "/api/session/token", On::Cli),
    r("POST", "/api/session", On::Ui),
    r("DELETE", "/api/session", On::Cli),
    r("GET", "/api/board", On::Both),
    r("GET", "/api/board/search", On::Both),
    r("POST", "/api/items", On::Both),
    r("POST", "/api/items/{id}/commands", On::Both),
    r("GET", "/api/items/{id}", On::Both),
    r("POST", "/api/items/{id}/start", On::Cli),
    r("POST", "/api/items/{id}/role-start", On::Cli),
    r("POST", "/api/items/{id}/dag", On::Cli),
    r("GET", "/api/items/{id}/dag/spec", On::Cli),
    r("GET", "/api/items/{id}/consultations", On::Both),
    r("POST", "/api/items/{id}/consultations", On::Cli),
    r("POST", "/api/items/{id}/consultations/{cs}/stop", On::Both),
    r("POST", "/api/items/{id}/expert-start", On::Cli),
    r("GET", "/api/items/{id}/experts", On::Both),
    r("POST", "/api/items/{id}/experts", On::Both),
    r("POST", "/api/items/{id}/threads/{th}/read", On::Both),
    r("GET", "/api/items/{id}/seal", On::Both),
    r("POST", "/api/items/{id}/seal/restore", On::Both),
    r("GET", "/api/items/{id}/path", On::Both),
    r("POST", "/api/items/{id}/uploads", On::Both),
    r("GET", "/api/items/{id}/attachments/{at}", On::Both),
    r("GET", "/api/items/{id}/attachments/{at}/rendered", On::Both),
    r("GET", "/api/items/{id}/attachments/{at}/notes", On::Both),
    r("GET", "/api/items/{id}/description/rendered", On::Ui),
    r("GET", "/api/items/{id}/description/notes", On::Both),
    r("POST", "/api/render", On::Both),
    r("GET", "/api/events", On::Both),
    r("POST", "/api/watch/acks", On::Cli),
    r("GET", "/api/system", On::Both),
    r("POST", "/api/repos/push-policy", On::Both),
    r("POST", "/api/repos/sync", On::Both),
    r("POST", "/api/repos/migrate", On::Cli),
    r("POST", "/api/orca/read-now", On::Both),
    r("POST", "/api/repos/login", On::Both),
    r("PUT", "/api/logins", On::Both),
    r("GET", "/api/agents", On::Both),
    r("GET", "/api/limit", On::Both),
    r("PUT", "/api/limit", On::Both),
    r("GET", "/api/settings/auto-merge", On::Both),
    r("PUT", "/api/settings/auto-merge", On::Both),
    r("GET", "/api/settings/auto-approve", On::Both),
    r("PUT", "/api/settings/auto-approve", On::Both),
    r("GET", "/api/settings/role-agents", On::Both),
    r("PUT", "/api/settings/role-agents", On::Both),
    r("GET", "/api/settings/models", On::Both),
    r("POST", "/api/settings/models", On::Both),
    r("DELETE", "/api/settings/models", On::Both),
    r("GET", "/api/settings/form-help", On::Both),
    r("PUT", "/api/settings/form-help", On::Both),
    r("GET", "/api/settings/form-help/state", On::Both),
    r("GET", "/api/settings/help-chats", On::Both),
    r("PUT", "/api/settings/help-chats", On::Both),
    r("GET", "/api/help", On::Both),
    r("POST", "/api/help/setup", On::Both),
    r("GET", "/api/help/agents", On::Both),
    r("GET", "/api/help/me", On::Cli),
    r("GET", "/api/chats", On::Both),
    r("POST", "/api/chats", On::Both),
    r("GET", "/api/chats/search", On::Both),
    r("GET", "/api/chats/{id}", On::Both),
    r("DELETE", "/api/chats/{id}", On::Both),
    r("POST", "/api/chats/{id}/messages", On::Both),
    r("POST", "/api/chats/{id}/stop", On::Both),
    r("POST", "/api/chats/{id}/again", On::Both),
    r("POST", "/api/chats/{id}/archive", On::Both),
    r("POST", "/api/chats/{id}/activate", On::Both),
    r("PUT", "/api/chats/{id}/agent", On::Both),
    r("POST", "/api/chats/{id}/seen", On::Both),
    r("POST", "/api/chats/{id}/reply", On::Cli),
    r("GET", "/api/settings/cards-per-column", On::Both),
    r("PUT", "/api/settings/cards-per-column", On::Both),
    r("POST", "/api/terminal/focus", On::Ui),
    r("GET", "/api/project", On::Both),
    r("GET", "/api/project/history", On::Both),
    r("POST", "/api/project/commands", On::Both),
    r("POST", "/api/project/migrate", On::Cli),
    r("GET", "/api/experts", On::Both),
    r("GET", "/api/experts/all", On::Both),
    r("POST", "/api/experts/save", On::Both),
    r("POST", "/api/experts/commands", On::Both),
    r("POST", "/api/experts/draft", On::Both),
    r("GET", "/api/experts/availability", On::Both),
    r("POST", "/api/pauses", On::Both),
    r("POST", "/api/pauses/resume", On::Both),
    r("GET", "/api/settings/listen", On::Both),
    r("POST", "/api/settings/listen", On::Both),
    r("DELETE", "/api/settings/listen", On::Both),
    r("POST", "/api/settings/listen/pair", On::Both),
    r("GET", "/api/messages", On::Both),
    r("POST", "/api/messages", On::Ui),
    r("GET", "/api/messages/{id}", On::Both),
    r("GET", "/api/messages/{id}/images/{n}", On::Ui),
    r("POST", "/api/messages/uploads", On::Ui),
    r("POST", "/api/messages/{id}/answer", On::Ui),
    r("POST", "/api/messages/{id}/ask", On::Cli),
    r("POST", "/api/messages/{id}/finish", On::Cli),
    // Last: the listener test walks the table in order and this stops the daemon.
    r("POST", "/api/daemon/stop", On::Cli),
];

/// Every route of both listeners; `/api/*` need auth. Security headers on every response (R5.10).
pub fn router() -> Router<Conn> {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/session/token", post(session_token))
        .route(
            "/api/session",
            post(session_exchange).delete(session_revoke),
        )
        .route("/api/board", get(board))
        .route("/api/board/search", get(search))
        .route("/api/items", post(create))
        .route("/api/items/{id}", get(item))
        .route("/api/items/{id}/seal", get(seal))
        .route("/api/items/{id}/seal/restore", post(restore))
        .route("/api/items/{id}/path", get(item_path))
        .route("/api/items/{id}/commands", post(command))
        .route("/api/items/{id}/start", post(start::start))
        .route("/api/items/{id}/role-start", post(start::role_start))
        .route("/api/items/{id}/dag", post(dag::dag))
        .route("/api/items/{id}/dag/spec", get(dag::spec))
        .route(
            "/api/items/{id}/consultations",
            get(crate::consult::list)
                .post(crate::consult::post)
                .layer(DefaultBodyLimit::max(cap(crate::consult::CONSULT_MAX))),
        )
        .route(
            "/api/items/{id}/consultations/{cs}/stop",
            post(crate::consult::stop),
        )
        .route(
            "/api/items/{id}/expert-start",
            post(crate::consult::expert_start),
        )
        .route(
            "/api/items/{id}/experts",
            get(crate::item_experts::get).post(crate::item_experts::post),
        )
        .route("/api/items/{id}/threads/{th}/read", post(mark_read))
        .route("/api/items/{id}/uploads", post(uploads))
        .route("/api/items/{id}/attachments/{at}", get(attachment))
        .route("/api/items/{id}/attachments/{at}/rendered", get(rendered))
        .route("/api/items/{id}/attachments/{at}/notes", get(notes))
        .route(
            "/api/items/{id}/description/rendered",
            get(description_rendered),
        )
        .route("/api/items/{id}/description/notes", get(description_notes))
        .route(
            "/api/render",
            post(render).layer(DefaultBodyLimit::max(cap(RENDER_MAX))),
        )
        .route("/api/events", get(events))
        .route("/api/watch/acks", post(watch_acks))
        .route("/api/system", get(system))
        .route("/api/repos/push-policy", post(push_policy))
        .route("/api/repos/sync", post(repo_sync))
        .route(
            "/api/repos/migrate",
            post(crate::migrate::migrate).layer(DefaultBodyLimit::max(cap(MIGRATE_MAX))),
        )
        .route("/api/orca/read-now", post(read_now))
        .route("/api/repos/login", post(login))
        .route("/api/logins", put(logins))
        .route("/api/daemon/stop", post(daemon_stop))
        .route("/api/agents", get(start::agents))
        .route("/api/limit", get(limit::get).put(limit::put))
        .route(
            "/api/settings/auto-merge",
            get(auto_merge_default).put(set_auto_merge_default),
        )
        .route(
            "/api/settings/auto-approve",
            get(auto_approve_default).put(set_auto_approve_default),
        )
        .route(
            "/api/settings/cards-per-column",
            get(cards_per_column).put(set_cards_per_column),
        )
        .route(
            "/api/settings/role-agents",
            get(crate::role_agents::get).put(crate::role_agents::put),
        )
        .route(
            "/api/settings/models",
            get(crate::own_models::get)
                .post(crate::own_models::post)
                .delete(crate::own_models::delete),
        )
        .route(
            "/api/settings/form-help",
            get(crate::assist::ai_help_get).put(crate::assist::ai_help_put),
        )
        .route(
            "/api/settings/form-help/state",
            get(crate::assist::ai_help_state),
        )
        .route(
            "/api/settings/help-chats",
            get(crate::assist::help_chats_get).put(crate::assist::help_chats_put),
        )
        .route("/api/help", get(chats::help_get))
        .route("/api/help/setup", post(chats::help_setup))
        .route("/api/help/agents", get(chats::help_agents))
        .route("/api/help/me", get(help_me))
        .route("/api/chats", get(chats::list).post(chats::new))
        .route("/api/chats/search", get(chats::search))
        .route("/api/chats/{id}", get(chats::get).delete(chats::delete))
        .route("/api/chats/{id}/messages", post(chats::send))
        .route("/api/chats/{id}/stop", post(chats::stop))
        .route("/api/chats/{id}/again", post(chats::again))
        .route("/api/chats/{id}/archive", post(chats::archive))
        .route("/api/chats/{id}/activate", post(chats::activate))
        .route("/api/chats/{id}/agent", put(chats::set_agent))
        .route("/api/chats/{id}/seen", post(chats::seen))
        .route("/api/chats/{id}/reply", post(chats::reply))
        .route("/api/terminal/focus", post(focus_terminal))
        .route("/api/project", get(crate::project::view))
        .route("/api/project/history", get(crate::project::history))
        .route("/api/project/commands", post(crate::project::commands))
        .route("/api/project/migrate", post(crate::project::migrate))
        .route("/api/experts", get(crate::project::lookup))
        .route("/api/experts/all", get(crate::project::experts_all))
        .route("/api/experts/save", post(crate::project::expert_save))
        .route(
            "/api/experts/commands",
            post(crate::project::expert_commands),
        )
        .route("/api/experts/draft", post(crate::assist::draft))
        .route(
            "/api/experts/availability",
            get(crate::assist::availability),
        )
        .route("/api/pauses", post(pause))
        .route("/api/pauses/resume", post(resume))
        .route(
            "/api/settings/listen",
            get(listen_view).post(listen_add).delete(listen_remove),
        )
        .route("/api/settings/listen/pair", post(listen_pair))
        .route("/api/messages", get(messages::list).post(messages::submit))
        .route("/api/messages/uploads", post(messages::upload))
        .route("/api/messages/{id}", get(messages::show))
        .route("/api/messages/{id}/images/{n}", get(messages::image))
        .route("/api/messages/{id}/answer", post(messages::answer))
        .route("/api/messages/{id}/ask", post(messages::ask))
        .route("/api/messages/{id}/finish", post(messages::finish))
        .fallback(fallback)
        // Refuse past the cap from `Content-Length` instead of buffering axum's 2 MiB default
        // (R5.11); `uploads` reads a raw `Body`, which this does not limit.
        .layer(DefaultBodyLimit::max(cap(JSON_MAX)))
        .layer(axum::middleware::from_fn(resend_cookie))
        .layer(axum::middleware::from_fn(paused_header))
        .layer(axum::middleware::map_response(secure))
}

/// Filled by `Who` for a verified CLI agent of a paused project (pause-agents C6).
#[derive(Clone, Default)]
struct Paused(Arc<Mutex<Option<HeaderValue>>>);

async fn paused_header(mut req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let slot = Paused::default();
    req.extensions_mut().insert(slot.clone());
    let mut r = next.run(req).await;
    if let Some(v) = lock(&slot.0).take() {
        r.headers_mut().insert("pernix-paused", v);
    }
    r
}

/// Puts the caller's pause line into the `Paused` slot; empty map: no lookup.
fn note_paused(parts: &Parts, app: &App, handle: Handle) {
    let lines = Arc::clone(&lock(&app.paused_lines));
    if lines.is_empty() {
        return;
    }
    // Every handle of the agent: the map holds the assignment's handle, which `first` no
    // longer gives once the identity record has expired.
    let p = app.published();
    let terms = &p.terms;
    let line = terms
        .ids()
        .handles(handle.as_str(), terms)
        .iter()
        .find_map(|h| lines.get(h));
    if let (Some(slot), Some(Ok(v))) = (
        parts.extensions.get::<Paused>(),
        line.map(|l| HeaderValue::from_bytes(l.as_bytes())),
    ) {
        *lock(&slot.0) = Some(v);
    }
}

/// Filled by `Who` on a signed-in UI request, so every use restarts the browser's
/// `Max-Age` like it restarts the daemon's idle span (it_9b3f0e3d5a).
#[derive(Clone, Default)]
struct Resend(Arc<Mutex<Option<HeaderValue>>>);

async fn resend_cookie(mut req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let slot = Resend::default();
    req.extensions_mut().insert(slot.clone());
    let mut r = next.run(req).await;
    if let Some(v) = lock(&slot.0).take() {
        r.headers_mut().insert(SET_COOKIE, v);
    }
    r
}

fn cap(n: u64) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

async fn secure(mut r: Response) -> Response {
    headers::apply(r.headers_mut());
    r
}

/// Never waits for the core: it must answer while a repo open holds it.
const STOP: &str = "/api/daemon/stop";

/// UI `Host` (421) and mutation `Origin` checks (R5.5); counts the request in flight.
pub struct Gate {
    app: Arc<App>,
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.app.inflight.fetch_sub(1, Ordering::AcqRel);
    }
}

fn gate_check(parts: &Parts, c: &Conn) -> Result<(), ApiError> {
    if c.info.listener != Listener::Ui {
        return Ok(());
    }
    let h = |n| parts.headers.get(n).map(HeaderValue::as_bytes);
    let port = c.app.ui_port;
    // An added listener accepts only its own address (RL8); loopback keeps `host_ok` (R3.1).
    let host = match c.info.added {
        None => host_ok(h(HOST), port),
        Some(ip) => host_is(h(HOST), ip, port),
    };
    if !host {
        return Err(ApiError::Misdirected);
    }
    let safe = matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
    let origin = || match c.info.added {
        None => origin_ok(h(ORIGIN), port),
        Some(ip) => origin_is(h(ORIGIN), ip, port),
    };
    if !safe && !origin() {
        return Err(ApiError::Auth(AuthReason::BadOrigin));
    }
    Ok(())
}

impl FromRequestParts<Conn> for Gate {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Conn) -> Result<Gate, ApiError> {
        gate_check(parts, state)?;
        // Count first, then read the flag: the drain either sees this request or it sees the flag.
        state.app.inflight.fetch_add(1, Ordering::SeqCst);
        let g = Gate {
            app: Arc::clone(&state.app),
        };
        // `/healthz` and stop answer while a repo open still runs (it_da5f77d088). So does the
        // question whether the caller is Help: it needs no repo, its list is read before the
        // listeners start, and `pernix` asks it before commands such as `daemon uninstall`.
        let path = parts.uri.path();
        if web::is_api(path) && !matches!(path, "/healthz" | STOP | "/api/help/me") {
            let mut loaded = state.app.loaded.clone();
            if loaded.wait_for(|l| *l).await.is_err() {
                return Err(ApiError::Unavailable("stopping"));
            }
        }
        if g.app.stopping.load(Ordering::SeqCst) {
            return Err(ApiError::Unavailable("stopping"));
        }
        Ok(g)
    }
}

/// Actor and channel of a request (design "Actor resolution").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Who {
    pub actor: Actor,
    pub channel: Channel,
    /// Set for Help and its workers, whatever they claim (Help chats 1, design section 2).
    pub help: Option<HelpSeat>,
}

/// A caller from a help terminal (`chat` is `None` for the one of setup), or a worker of Help.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelpSeat {
    pub chat: Option<ChatId>,
    pub worker: bool,
}

impl Who {
    /// Same refusal shape as a human-only command: `rule` 403 (design.md error mapping).
    pub(crate) fn human_only(self, action: Action) -> Result<(), ApiError> {
        if self.actor == Actor::Human {
            Ok(())
        } else {
            Err(ApiError::Core(CoreError::Rule(RuleError::HumanOnly {
                action,
            })))
        }
    }
}

impl FromRequestParts<Conn> for Who {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Conn) -> Result<Who, ApiError> {
        let t_req = state.app.clock.mono_ms();
        gate_check(parts, state)?;
        let app = &state.app;
        match state.info.listener {
            Listener::Ui => {
                let id = session_cookie(&parts.headers, app.ui_port)
                    .ok_or(ApiError::Auth(AuthReason::NoSession))?;
                let kind = lock(&app.sessions)
                    .check(id, app.clock.now())
                    .ok_or(ApiError::Auth(AuthReason::NoSession))?;
                if let (Some(slot), Ok(v)) = (
                    parts.extensions.get::<Resend>(),
                    HeaderValue::from_str(&session_cookie_header(app.ui_port, id)),
                ) {
                    *lock(&slot.0) = Some(v);
                }
                // For `Desk` and `desk()` (RL13).
                parts.extensions.insert(kind);
                Ok(Who {
                    actor: Actor::Human,
                    channel: Channel::Ui,
                    help: None,
                })
            }
            Listener::Cli => {
                cli_token(&parts.headers, app)?;
                let c = claim(&parts.headers);
                if let Some(found) = help_found(app, state.info.peer, c.as_ref()).await {
                    return help_who(found, &parts.method, parts.uri.path());
                }
                let handle = match seat(app, state.info.peer, c.is_some(), t_req).await {
                    Seat::Human => return Ok(HUMAN_CLI),
                    Seat::Refuse(n) => return Err(ApiError::NotVerified(n)),
                    Seat::Agent { handle } => handle,
                };
                match c {
                    Some(c) => {
                        let me = caller(app, state.info.peer);
                        // The stop request does not wait for a save: the two blocking threads
                        // can both wait on a held core. The record stays in memory until next save.
                        let persist = parts.uri.path() != STOP;
                        let mut a = verified(app, &c, me.as_ref(), persist).await?;
                        note_paused(parts, app, a.handle);
                        // Stop logs the handle only, and the lookup would wait for a repo open.
                        if parts.uri.path() == STOP {
                            return Ok(Who {
                                actor: Actor::Agent(a),
                                channel: Channel::CliTerminal,
                                help: None,
                            });
                        }
                        if a.foreman {
                            match foreman_gap(app, state.info.peer, &c, a.handle).await {
                                Gap::Foreman => {}
                                Gap::Agent => a.foreman = false,
                                Gap::Help(found) => {
                                    return help_who(found, &parts.method, parts.uri.path());
                                }
                            }
                        }
                        // The open assignment record is authoritative for its assignee (C7, Q10).
                        let h = a.handle;
                        let id =
                            with_core(app, move |core, _| Ok(core.assignee_identity(h.as_str())))
                                .await?;
                        if let Some((agent, model)) = id {
                            (a.agent, a.model) = (agent, model.or(a.model));
                        }
                        Ok(Who {
                            actor: Actor::Agent(a),
                            channel: Channel::CliTerminal,
                            help: None,
                        })
                    }
                    None => Err(ApiError::NotVerified(NotVerified {
                        reason: VerifyReason::InOrcaTerminalWithoutClaim { handle },
                        data_age_ms: None,
                        moved: false,
                    })),
                }
            }
        }
    }
}

/// Exposure-changing routes (RL13): refused `loopback-only` on an added listener or for a
/// `Remote` session. Order: gate, session, loopback-only; the handler then checks human-only.
pub struct Desk(pub Who);

impl FromRequestParts<Conn> for Desk {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Conn) -> Result<Desk, ApiError> {
        let who = Who::from_request_parts(parts, state).await?;
        if !desk(&parts.extensions, state) {
            return Err(listen_refused(ListenRefusal::LoopbackOnly));
        }
        Ok(Desk(who))
    }
}

/// The request may change exposure: not an added listener, not a `Remote` session. Run after `Who`.
fn desk(ext: &Extensions, c: &Conn) -> bool {
    c.info.added.is_none() && ext.get::<SessionKind>() != Some(&SessionKind::Remote)
}

fn listen_refused(code: ListenRefusal) -> ApiError {
    ApiError::Core(CoreError::Rule(RuleError::Listen { code }))
}

fn cli_token(headers: &HeaderMap, app: &App) -> Result<(), ApiError> {
    let token = headers
        .get("x-pernix-token")
        .ok_or(ApiError::Auth(AuthReason::MissingToken))?;
    if !app.cli_token.check(token.as_bytes()) {
        return Err(ApiError::Auth(AuthReason::BadToken));
    }
    Ok(())
}

/// Caller of `POST /api/watch/acks`. A claim is decided once on the current view with
/// `Look::Ack`: no read, no wait, no record, no pane fallback (design C4). The stream's key
/// stays with the engine. `seat` decides first: a plain pane is `Human`, claim ignored.
/// Claim-less: the `Who` path.
pub struct AckWho(pub Who);

impl FromRequestParts<Conn> for AckWho {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Conn) -> Result<AckWho, ApiError> {
        let app = &state.app;
        let t_req = app.clock.mono_ms();
        let Some(c) = claim(&parts.headers) else {
            return Who::from_request_parts(parts, state).await.map(AckWho);
        };
        gate_check(parts, state)?;
        cli_token(&parts.headers, app)?;
        if let Some(found) = help_found(app, state.info.peer, Some(&c)).await {
            return help_who(found, &parts.method, parts.uri.path()).map(AckWho);
        }
        match seat(app, state.info.peer, true, t_req).await {
            Seat::Human => return Ok(AckWho(HUMAN_CLI)),
            Seat::Refuse(n) => return Err(ApiError::NotVerified(n)),
            Seat::Agent { .. } => {}
        }
        let p = app.published();
        let me = caller(app, state.info.peer);
        p.terms
            .ids()
            .verify(
                &c,
                me.as_ref(),
                &p,
                app.clock.mono_ms(),
                app.clock.now(),
                Look::Ack,
            )
            .map(|a| {
                let mut actor = a.actor;
                // No read here (C4): a coordinator not seen as foreman before is an agent.
                let help = p.terms.ids().help();
                actor.foreman &= help.is_empty() || help.foreman_known(actor.handle);
                AckWho(Who {
                    actor: Actor::Agent(actor),
                    channel: Channel::CliTerminal,
                    help: None,
                })
            })
            .map_err(ApiError::NotVerified)
    }
}

fn session_cookie(h: &HeaderMap, port: u16) -> Option<&str> {
    let name = cookie_name(port);
    h.get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|kv| {
            let (k, v) = kv.trim().split_once('=')?;
            (k == name).then_some(v)
        })
}

/// A complete `X-Pernix-Terminal` claim; partial or malformed -> `None` (peer path).
fn claim(h: &HeaderMap) -> Option<Claim> {
    let t = h.get("x-pernix-terminal")?.to_str().ok()?;
    let mut w = t.split_whitespace();
    let (handle, pane, worktree) = (w.next()?, w.next()?, w.next()?);
    if w.next().is_some() {
        return None;
    }
    let agent = h.get("x-pernix-agent").and_then(|v| v.to_str().ok());
    let mut a = agent.into_iter().flat_map(str::split_whitespace);
    let (agent, model) = (a.next(), a.next());
    Some(Claim {
        handle: parse_handle(handle).ok()?,
        pane: pane.into(),
        worktree: worktree.into(),
        agent: agent.and_then(|s| parse_agent_name(s).ok()),
        model: model.and_then(|s| parse_model_name(s).ok()),
    })
}

/// The caller's agent process, with its start time, when the peer has one (design C4). Its
/// setup is `seat`'s (`with_peer`).
fn caller(app: &App, peer: Option<u32>) -> Option<Caller> {
    let pid = peer?;
    let p = app.published();
    let a = with_peer(app, &p, |procs, hint| {
        peer::agent_process(pid, app.me, procs, hint)
    })?;
    Some(Caller {
        proc: Proc {
            pid: a.pid,
            start: a.start,
        },
        handle: a.handle,
        pane: a.pane,
    })
}

/// The peer's process table and Orca hint, read the same way by `seat` and `caller`.
fn with_peer<R>(
    app: &App,
    view: &Published,
    f: impl FnOnce(&dyn peer::ProcInfo, &OrcaHint<'_>) -> R,
) -> R {
    let hint = OrcaHint {
        install_dir: app.install_dir.as_deref(),
        running: pernix_engine::orca_running(&view.state),
        agent_ids: &view.snap.catalog.rows.agents,
    };
    // `Os` carries a snapshot cache on Windows.
    #[allow(clippy::default_constructed_unit_structs)]
    let procs: &dyn peer::ProcInfo = match &app.procs {
        Some(p) => &**p,
        None => &peer::Os::default(),
    };
    f(procs, &hint)
}

/// Rules a/b for a claim through the identity records (design C2 "When recorded", C4). Without
/// a read the first look decides, unless Orca is down (no wait) or the look refused: then one
/// forced read, and the records decide on that view.
async fn verified(
    app: &App,
    c: &Claim,
    me: Option<&Caller>,
    persist: bool,
) -> Result<pernix_model::AgentActor, ApiError> {
    let p = app.published();
    let ids = Arc::clone(p.terms.ids());
    if !pernix_engine::orca_running(&p.state) {
        return check(app, &ids, c, me, &p, Look::Old, persist).await;
    }
    if !ids.needs_read(c, me, &p)
        && let Ok(a) = check(app, &ids, c, me, &p, Look::Old, persist).await
    {
        return Ok(a);
    }
    let (view, fresh) = read_newer(app).await;
    let look = if fresh { Look::Fresh } else { Look::Old };
    check(app, &ids, c, me, &view, look, persist).await
}

/// `Identities::verify` on `view`; a record change is saved before the request goes on, unless
/// `persist` is false (stop request).
async fn check(
    app: &App,
    ids: &Arc<Identities>,
    c: &Claim,
    me: Option<&Caller>,
    view: &Published,
    look: Look,
    persist: bool,
) -> Result<pernix_model::AgentActor, ApiError> {
    let acc = ids
        .verify(c, me, view, app.clock.mono_ms(), app.clock.now(), look)
        .map_err(ApiError::NotVerified)?;
    if acc.save && persist {
        let ids = Arc::clone(ids);
        let _ = tokio::task::spawn_blocking(move || ids.save()).await;
    }
    Ok(acc.actor)
}

/// One forced read; waits at most `CLAIM_WAIT` for a terminals read stamped at or after the
/// force point. Unchanged reads do not republish, so a new `Arc` is no sign of a read. Returns
/// the view and whether that read is in it. The stamp is shared by all views, so a fresh stamp
/// is checked, then the view is loaded again: that one holds the read's rows.
pub(crate) async fn read_newer(app: &App) -> (Arc<Published>, bool) {
    let t_force = force_read(app);
    let t0 = tokio::time::Instant::now();
    loop {
        let p = app.published();
        if read_since(&p, t_force) {
            return (app.published(), true);
        }
        if t0.elapsed() >= CLAIM_WAIT {
            return (p, false);
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Asks the Orca thread for one read; returns the force point (`Clock::mono_ms`, the Orca
/// thread's clock).
pub(crate) fn force_read(app: &App) -> u64 {
    let t = app.clock.mono_ms();
    app.orca.read_now.store(true, Ordering::Release);
    app.orca.thread.unpark();
    t
}

/// A good terminals read stamped at or after `t`.
fn read_since(p: &Published, t: u64) -> bool {
    section_since(p, Sections::TERMINALS, t)
}

/// A good read of `s` stamped at or after `t`.
fn section_since(p: &Published, s: Sections, t: u64) -> bool {
    p.ages(t).iter().any(|a| a.0 == s && a.2 == Some(0))
}

fn maybe_foreman(who: Who) -> bool {
    matches!(who.actor, Actor::Agent(a) if !a.foreman)
}

pub(crate) fn not_allowed<T>(r: &Result<T, ApiError>) -> bool {
    matches!(
        r,
        Err(ApiError::Core(CoreError::Rule(
            RuleError::ActorNotAllowed { .. }
        )))
    )
}

/// An agent refused `actor-not-allowed` may be a foreman whose new Orca run the reader has not
/// read yet (R4.6): one forced read, at most `CLAIM_WAIT` for a runs read, then the runs roots
/// again. `Some` = now a foreman, retry once as one.
pub(crate) async fn late_foreman(app: &App, who: Who, refused: bool) -> Option<Who> {
    let Actor::Agent(a) = who.actor else {
        return None;
    };
    if !refused || !maybe_foreman(who) {
        return None;
    }
    if who.help.is_some() {
        return None;
    }
    let fm = Who {
        actor: Actor::Agent(pernix_model::AgentActor { foreman: true, ..a }),
        ..who
    };
    let ids = Arc::clone(app.published().terms.ids());
    if !ids.help().is_empty() {
        let p = runs_and_workers(app).await?;
        let o = Origin {
            handles: &[a.handle],
            ..Origin::default()
        };
        let ours = ids.help().find(&o, &p, &ids).is_some();
        if ours || !p.terms.is_foreman(a.handle.as_str()) {
            return None;
        }
        ids.help().note_foreman(a.handle);
        return Some(fm);
    }
    let t_force = force_read(app);
    let t0 = tokio::time::Instant::now();
    loop {
        let p = app.published();
        if section_since(&p, Sections::RUNS, t_force) || t0.elapsed() >= CLAIM_WAIT {
            let is = p.terms.is_foreman(a.handle.as_str());
            if is {
                ids.help().note_foreman(a.handle);
            }
            return is.then_some(fm);
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// One forced read, at most `CLAIM_WAIT`, until runs and workers were both read after it and
/// neither was cut. `None`: no such view, so nobody new counts as foreman from it.
async fn runs_and_workers(app: &App) -> Option<Arc<Published>> {
    let t_force = force_read(app);
    let t0 = tokio::time::Instant::now();
    loop {
        let p = app.published();
        let read = [Sections::RUNS, Sections::WORKERS]
            .into_iter()
            .all(|s| section_since(&p, s, t_force));
        if read {
            // The stamps are shared by all views: the current one holds the read's rows.
            let p = app.published();
            let cut = [p.snap.runs.partial, p.snap.workers.partial]
                .into_iter()
                .flatten()
                .any(|c| c.cut());
            if cut {
                return None;
            }
            fold_help(p.terms.ids(), &crate::help::steady(&app.orca)).await;
            return Some(p);
        }
        if t0.elapsed() >= CLAIM_WAIT {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Takes `p` into the list of help terminals, and saves a change.
async fn fold_help(ids: &Arc<Identities>, p: &Published) {
    if ids.help().fold(p) {
        save_help(ids).await;
    }
}

async fn save_help(ids: &Arc<Identities>) {
    let ids = Arc::clone(ids);
    let _ = tokio::task::spawn_blocking(move || ids.help().save()).await;
}

/// The Help check of a CLI caller, before any other identity (design section 2, steps 1 to 4).
/// It reads the local list and the process chain, and waits for nothing.
async fn help_found(app: &App, peer: Option<u32>, c: Option<&Claim>) -> Option<Found> {
    let p = app.published();
    let ids = Arc::clone(p.terms.ids());
    if ids.help().is_empty() {
        return None;
    }
    fold_help(&ids, &crate::help::steady(&app.orca)).await;
    let (seen, procs) = chain_of(app, &p, peer);
    let o = Origin {
        handles: &seen,
        procs: &procs,
        claim: c,
    };
    let found = ids.help().find(&o, &p, &ids);
    if matches!(found, Some(Found::Help { .. } | Found::Worker { .. }))
        && let Some(me) = caller(app, peer)
        && ids.help().saw(me.handle, me.proc, &p.terms)
    {
        save_help(&ids).await;
    }
    found
}

/// The handles and the processes of the caller's chain.
fn chain_of(app: &App, p: &Published, peer: Option<u32>) -> (Vec<Handle>, Vec<Proc>) {
    let Some(pid) = peer else {
        return (Vec::new(), Vec::new());
    };
    with_peer(app, p, |procs, hint| {
        let seen = peer::handles(pid, app.me, procs, hint);
        let procs = seen
            .pids
            .iter()
            .filter_map(|&pid| {
                let start = procs.start(pid).ok()?;
                Some(Proc { pid, start })
            })
            .collect();
        (seen.handles, procs)
    })
}

/// What a coordinator is while a help terminal is open (design "The gap").
enum Gap {
    Foreman,
    Agent,
    Help(Found),
}

/// A coordinator not seen as foreman before may be a worker of Help whose row the last read
/// missed: it counts only from one view with runs and workers read after this request.
async fn foreman_gap(app: &App, peer: Option<u32>, c: &Claim, h: Handle) -> Gap {
    let ids = Arc::clone(app.published().terms.ids());
    let help = ids.help();
    if help.is_empty() || help.foreman_known(h) {
        help.note_foreman(h);
        return Gap::Foreman;
    }
    let Some(p) = runs_and_workers(app).await else {
        return Gap::Agent;
    };
    let (seen, procs) = chain_of(app, &p, peer);
    let o = Origin {
        handles: &seen,
        procs: &procs,
        claim: Some(c),
    };
    if let Some(found) = help.find(&o, &p, &ids) {
        return Gap::Help(found);
    }
    if !p.terms.is_foreman(h.as_str()) {
        return Gap::Agent;
    }
    help.note_foreman(h);
    Gap::Foreman
}

/// The gate for Help and its workers, closed for everything not named here (R6.2 to R6.4, R6.15).
fn help_who(found: Found, method: &Method, path: &str) -> Result<Who, ApiError> {
    let (handle, seat) = match found {
        Found::Help { handle, chat } => (
            handle,
            HelpSeat {
                chat,
                worker: false,
            },
        ),
        Found::Worker { handle } | Found::Unclear { handle } => (
            handle,
            HelpSeat {
                chat: None,
                worker: true,
            },
        ),
    };
    let reply = path
        .strip_prefix("/api/chats/")
        .and_then(|p| p.strip_suffix("/reply"))
        .is_some_and(|id| !id.contains('/'));
    let chats = ["/api/chats", "/api/help"].into_iter().any(|p| {
        path.strip_prefix(p)
            .is_some_and(|r| r.is_empty() || r.starts_with('/'))
    });
    let pass = if method == Method::GET {
        path != "/api/events" && !(seat.worker && chats)
    } else {
        method == Method::POST && !seat.worker && (reply || path == "/api/render")
    };
    if !pass {
        return Err(match found {
            Found::Unclear { .. } => ApiError::NotVerified(NotVerified {
                reason: VerifyReason::PeerUnknown,
                data_age_ms: None,
                moved: false,
            }),
            _ => chats::read_only(),
        });
    }
    Ok(Who {
        actor: Actor::Agent(pernix_model::AgentActor {
            handle,
            agent: parse_agent_name("help").expect("`help` fits AgentName"),
            model: None,
            foreman: false,
        }),
        channel: Channel::CliTerminal,
        help: Some(seat),
    })
}

/// `GET /api/help/me` (CLI only): whether the caller is Help or a worker of Help. Token only: no
/// claim, no `seat`, no Orca read.
async fn help_me(
    _g: Gate,
    State(c): State<Conn>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    cli_token(&headers, &c.app)?;
    let found = help_found(&c.app, c.info.peer, claim(&headers).as_ref()).await;
    let (help, worker) = match found {
        None => (false, false),
        Some(Found::Help { .. }) => (true, false),
        Some(Found::Worker { .. }) => (false, true),
        Some(Found::Unclear { .. }) => {
            return Err(ApiError::NotVerified(NotVerified {
                reason: VerifyReason::PeerUnknown,
                data_age_ms: None,
                moved: false,
            }));
        }
    };
    Ok(to_json(
        &serde_json::json!({"help": help, "worker": worker}),
    ))
}

const HUMAN_CLI: Who = Who {
    actor: Actor::Human,
    channel: Channel::CliHuman,
    help: None,
};

/// A CLI peer's verdict (agent-terminal-identity design `routes::seat`).
enum Seat {
    Human,
    /// Verify the claim; no claim -> `InOrcaTerminalWithoutClaim { handle }` (`handle` only
    /// when `TermIndex` knows it).
    Agent {
        handle: Option<Handle>,
    },
    Refuse(NotVerified),
}

/// The only place a CLI peer inside Orca becomes `Human`: peer ancestry, then for an agreed
/// pane handle without agent signs, fresh Orca agent rows (R1-R4, DA1, DA6). `t_req` is the
/// request's arrival (`Clock::mono_ms`, DA7).
async fn seat(app: &App, peer: Option<u32>, has_claim: bool, t_req: u64) -> Seat {
    let refuse = |reason, data_age_ms| {
        Seat::Refuse(NotVerified {
            reason,
            data_age_ms,
            moved: false,
        })
    };
    let Some(pid) = peer else {
        return if has_claim {
            Seat::Agent { handle: None }
        } else {
            refuse(VerifyReason::PeerUnknown, None)
        };
    };
    let (class, named) = {
        let p = app.published();
        with_peer(app, &p, |procs, hint| {
            let class = peer::classify(pid, app.me, procs, hint);
            let named = match class {
                PeerClass::Inside {
                    pane: PaneRef::Env(h),
                    ..
                } => p.terms.row(h.as_str()).map(|_| h),
                _ => None,
            };
            (class, named)
        })
    };
    match class {
        PeerClass::Outside if !has_claim => Seat::Human,
        PeerClass::Unknown if !has_claim => refuse(VerifyReason::PeerUnknown, None),
        PeerClass::Outside | PeerClass::Unknown => Seat::Agent { handle: None },
        PeerClass::Inside {
            pane: PaneRef::Env(h),
            agent: false,
        } => {
            let (p, forced) = fresh_rows(app, t_req).await;
            let mut pane = pane_now(app, p, h.as_str(), t_req);
            // R3.4: a handle missing from fresh rows gets one forced read before refusal, also
            // when a cut list makes it `Unknown` (P104 D1).
            let missing = match pane {
                Pane::Unresolved => true,
                Pane::Unknown { .. } => {
                    let p = app.published();
                    pernix_engine::orca::up(&p.state) && p.terms.row(h.as_str()).is_none()
                }
                Pane::Plain | Pane::Agent => false,
            };
            if missing && !forced {
                pane = pane_now(app, read_newer(app).await.0, h.as_str(), t_req);
            }
            match pane {
                // Q3 O1: RR1 accepted; an O2 gate changes this arm only.
                Pane::Plain => Seat::Human,
                Pane::Agent => Seat::Agent { handle: Some(h) },
                // A claim decides in `verify`, with the new-handle text (R5.7, R5.8).
                Pane::Unresolved if has_claim => Seat::Agent { handle: None },
                Pane::Unresolved => refuse(
                    VerifyReason::InOrcaTerminalWithoutClaim { handle: None },
                    None,
                ),
                Pane::Unknown { data_age_ms } => {
                    refuse(VerifyReason::AgentStateUnknown, data_age_ms)
                }
            }
        }
        // S2/S3, holder conflict, Windows, or no readable holder (Q5 O2: no claim fallback).
        PeerClass::Inside { .. } => Seat::Agent { handle: named },
    }
}

/// Published view with agent rows fresh for `t_req`, else one forced read and a wait of at most
/// `CLAIM_WAIT`; Orca not up: no wait (R3.1). `true` only when a read newer than the force ran.
async fn fresh_rows(app: &App, t_req: u64) -> (Arc<Published>, bool) {
    let p = app.published();
    if rows_fresh(&p, t_req) || !pernix_engine::orca::up(&p.state) {
        return (p, false);
    }
    let t_force = force_read(app);
    let t0 = tokio::time::Instant::now();
    loop {
        let p = app.published();
        if rows_fresh(&p, t_req) || t0.elapsed() >= CLAIM_WAIT {
            let forced = read_since(&p, t_force);
            return (p, forced);
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// `pane_state` on `p`, redone on the current view when `p` was replaced meanwhile: the read
/// stamps are shared by every publish, so they are only trusted with the rows still served (M1).
fn pane_now(app: &App, mut p: Arc<Published>, handle: &str, t_req: u64) -> Pane {
    loop {
        let pane = pane_state(&p, handle, t_req, app.clock.mono_ms());
        let cur = app.published();
        if Arc::ptr_eq(&p, &cur) {
            return pane;
        }
        p = cur;
    }
}

/// `Idempotency-Key`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Idem(pub IdemKey);

impl FromRequestParts<Conn> for Idem {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &Conn) -> Result<Idem, ApiError> {
        idem_key(&parts.headers).map(Idem)
    }
}

// ---- helpers ----

/// The request's `Idempotency-Key`; missing or malformed is `bad-request`. Handlers that must
/// answer a route absent on this listener read it after `only`, so that case stays `route`.
pub(crate) fn idem_key(h: &HeaderMap) -> Result<IdemKey, ApiError> {
    h.get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| parse_idem_key(v).ok())
        .ok_or(ApiError::BadRequest("idempotency-key"))
}

/// Route absent on this listener (R5.7: no exchange on CLI, no mint or revoke on UI).
pub(crate) fn only(c: &Conn, l: Listener) -> Result<(), ApiError> {
    if c.info.listener == l {
        Ok(())
    } else {
        Err(ApiError::NotFound("route".into()))
    }
}

pub(crate) fn json_body(body: Result<Bytes, BytesRejection>, cap: u64) -> Result<Bytes, ApiError> {
    let b = body.map_err(|r| {
        if r.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::TooLarge(cap)
        } else {
            ApiError::BadRequest("body")
        }
    })?;
    if b.len() as u64 > cap {
        return Err(ApiError::TooLarge(cap));
    }
    Ok(b)
}

pub(crate) fn parse<T: DeserializeOwned>(
    body: Result<Bytes, BytesRejection>,
    cap: u64,
) -> Result<T, ApiError> {
    serde_json::from_slice(&json_body(body, cap)?).map_err(|e| ApiError::Body(e.to_string().into()))
}

pub(crate) fn json(body: Vec<u8>) -> Response {
    let mut r = body.into_response();
    r.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    r
}

pub(crate) fn to_json<T: serde::Serialize>(v: &T) -> Response {
    json(serde_json::to_vec(v).unwrap_or_default())
}

pub(crate) fn item_id(s: &str) -> Result<ItemId, ApiError> {
    ItemId::parse(s).map_err(|_| ApiError::BadRequest("id"))
}

fn attachment_id(s: &str) -> Result<AttachmentId, ApiError> {
    AttachmentId::parse(s).map_err(|_| ApiError::BadRequest("attachment"))
}

/// Runs `f` under the core lock on the blocking pool (DE1).
pub(crate) async fn with_core<R, F>(app: &Arc<App>, f: F) -> Result<R, ApiError>
where
    R: Send + 'static,
    F: FnOnce(&mut Core, &Cache) -> Result<R, ApiError> + Send + 'static,
{
    let app = Arc::clone(app);
    tokio::task::spawn_blocking(move || {
        let mut core = lock(&app.core);
        f(&mut core, &app.markdown)
    })
    .await
    .map_err(|_| ApiError::Unavailable("core"))?
}

/// Markdown for views; the engine stays renderer-free.
pub(crate) fn renderer(cache: &Cache) -> impl FnMut(&str, ItemId) -> Arc<str> + '_ {
    |src, item| cache.get(src, Mode { lines: false, item })
}

// ---- handlers ----

/// UI `GET`/`HEAD` of a non-API path gets the web app; everything else the 404 `route` (C4).
async fn fallback(
    _g: Gate,
    State(c): State<Conn>,
    method: Method,
    uri: Uri,
    h: HeaderMap,
) -> Response {
    let get = method == Method::GET || method == Method::HEAD;
    if c.info.listener == Listener::Ui && get && !web::is_api(uri.path()) {
        return web::serve(c.app.web, uri.path(), &h, method == Method::HEAD);
    }
    ApiError::NotFound("route".into()).into_response()
}

async fn healthz(_g: Gate, State(c): State<Conn>) -> Response {
    json_bytes(lock(&c.app.health).clone())
}

pub(crate) fn json_bytes(b: Bytes) -> Response {
    let mut r = Body::from(b).into_response();
    r.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    r
}

/// CLI only; `Human` only, so an agent cannot mint itself a UI session.
async fn session_token(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    who?.human_only(Action::MintSession)?;
    let app = &c.app;
    let token = app.open.issue();
    let url = format!("http://127.0.0.1:{}/open#t={token}", app.ui_port);
    let ttl = i64::try_from(OPEN_TTL_MS).unwrap_or(i64::MAX);
    Ok(to_json(&wire::SessionToken {
        url: &url,
        expires_at: Millis(app.clock.now().0.saturating_add(ttl)),
    }))
}

/// UI only; every failure is the same `link-invalid` (R5.7).
async fn session_exchange(
    _g: Gate,
    State(c): State<Conn>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    let invalid = ApiError::Auth(AuthReason::LinkInvalid);
    let req: SessionExchange =
        parse(body, JSON_MAX).map_err(|_| ApiError::Auth(AuthReason::LinkInvalid))?;
    let app = &c.app;
    // A token redeems only on the listener it was minted for (DD6).
    let at = c.info.added;
    if !lock(&app.open.tokens).redeem(&req.token, app.clock.mono_ms(), at) {
        return Err(invalid);
    }
    let kind = if at.is_some() {
        SessionKind::Remote
    } else {
        SessionKind::Loopback
    };
    let id = lock(&app.sessions)
        .create(app.clock.now(), &*app.entropy, kind)
        .map_err(|_| ApiError::Unavailable("sessions"))?;
    let cookie = session_cookie_header(app.ui_port, &id);
    let mut r = StatusCode::NO_CONTENT.into_response();
    r.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie).map_err(|_| ApiError::Unavailable("sessions"))?,
    );
    Ok(r)
}

/// CLI only, revokes all (R5.8); on an added listener `loopback-only` first (DD9, R4.7).
async fn session_revoke(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
) -> Result<Response, ApiError> {
    if c.info.added.is_some() {
        return Err(listen_refused(ListenRefusal::LoopbackOnly));
    }
    only(&c, Listener::Cli)?;
    who?.human_only(Action::RevokeSession)?;
    let n = lock(&c.app.sessions)
        .revoke_all()
        .map_err(|_| ApiError::Unavailable("sessions"))?;
    Ok(to_json(&wire::Revoked {
        revoked: u32::try_from(n).unwrap_or(u32::MAX),
    }))
}

/// CLI only, any authenticated actor (DS4): wakes `serve` into the normal shutdown path.
async fn daemon_stop(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
) -> Result<StatusCode, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    eprintln!("pernixd: stop requested by {}", stop_line(who));
    c.app.stop.notify_one();
    Ok(StatusCode::NO_CONTENT)
}

fn stop_line(who: Who) -> String {
    let actor = match who.actor {
        Actor::Human => "human".to_owned(),
        Actor::System => "system".to_owned(),
        Actor::Agent(a) => format!("agent {}", a.handle),
    };
    let channel = serde_json::to_value(who.channel).unwrap_or_default();
    format!("{actor} ({})", channel.as_str().unwrap_or("unknown"))
}

async fn board(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    q: Result<Query<BoardQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let Query(mut q) = q.map_err(|_| ApiError::BadRequest("query"))?;
    if matches!(who.actor, Actor::Human) {
        return with_core(&c.app, move |core, _| {
            core.repo_query(&mut q)?;
            let mut out = Vec::new();
            core.board(&q, &Actor::Human, &mut out)?;
            Ok(json(out))
        })
        .await;
    }
    // Other viewers: sliced, each step its own core-lock hold; moves computed after the lock
    // is released, on the blocking pool (DS13, RK2).
    let unavailable = |_| ApiError::Unavailable("core");
    let app = Arc::clone(&c.app);
    let viewer = who.actor;
    let mut r = tokio::task::spawn_blocking(move || {
        let core = lock(&app.core);
        core.repo_query(&mut q)?;
        Ok::<_, ApiError>(core.board_begin(&q, &viewer))
    })
    .await
    .map_err(unavailable)??;
    loop {
        let app = Arc::clone(&c.app);
        let (more, next) = tokio::task::spawn_blocking(move || {
            let more = lock(&app.core).board_load(&mut r, pernix_engine::watch::SLICE);
            r.compute();
            (more, r)
        })
        .await
        .map_err(unavailable)?;
        r = next;
        if !more {
            return Ok(json(r.finish()));
        }
    }
}

/// `GET /api/board/search?text=&project=&repo=` (R2); a missing `text` is empty (422).
#[derive(serde::Deserialize)]
struct SearchQuery {
    #[serde(default)]
    text: String,
    project: Option<pernix_model::ProjectKey>,
    repo: Option<pernix_model::RepoKey>,
}

async fn search(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    q: Result<Query<SearchQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let Query(SearchQuery {
        text,
        project,
        repo,
    }) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let mut q = BoardQuery { project, repo };
    with_core(&c.app, move |core, _| {
        core.repo_query(&mut q)?;
        let mut out = Vec::new();
        core.search(&q, &text, &mut out)?;
        Ok(json(out))
    })
    .await
}

async fn create(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(key): Idem,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let cmd: CreateItem = parse(body, JSON_MAX)?;
    let go = |who: Who, cmd: CreateItem| {
        with_core(&c.app, move |core, cache| {
            let mut out = Vec::new();
            core.create(
                cmd,
                key,
                &who.actor,
                who.channel,
                &mut renderer(cache),
                &mut out,
            )?;
            Ok(json(out))
        })
    };
    // Only a non-foreman agent can be a late foreman: keep a copy for its one retry.
    let spare = maybe_foreman(who).then(|| cmd.clone());
    let mut r = go(who, cmd).await;
    if let Some((cmd, fm)) = spare.zip(late_foreman(&c.app, who, not_allowed(&r)).await) {
        r = go(fm, cmd).await;
    }
    c.app.wake.notify_one();
    r
}

async fn command(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(key): Idem,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    let mut kind: CommandKind = parse(body, JSON_MAX)?;
    // A dispatched worker is never the foreman (R4.6): a claimed bit is ignored, and the runs
    // roots are not asked, as they count a run coordinator until the worker list shows it.
    if let CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(a),
        ..
    })
    | CommandKind::Restart(RestartArgs { start: a, .. })
    | CommandKind::RecordDispatch(a) = &mut kind
    {
        a.actor.foreman = false;
    }
    let go = |who: Who, kind: CommandKind| {
        with_core(&c.app, move |core, cache| {
            let mut out = Vec::new();
            let cmd = Command { key, kind };
            core.command(
                id,
                cmd,
                &who.actor,
                who.channel,
                &mut renderer(cache),
                &mut out,
            )?;
            Ok(json(out))
        })
    };
    // Only a non-foreman agent can be a late foreman: keep a copy for its one retry.
    let spare = maybe_foreman(who).then(|| kind.clone());
    let mut r = go(who, kind).await;
    if let Some((kind, fm)) = spare.zip(late_foreman(&c.app, who, not_allowed(&r)).await) {
        r = go(fm, kind).await;
    }
    c.app.wake.notify_one();
    r
}

async fn item(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        core.item(id, &who.actor, who.channel, &mut renderer(cache), &mut out)?;
        Ok(json(out))
    })
    .await
}

/// Moves the viewer's read mark (DS6): no command, no event, no repo write (R2.7, R2.8).
async fn mark_read(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Path((id, th)): Path<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    let th = ThreadId::parse(&th).map_err(|_| ApiError::BadRequest("thread"))?;
    let req: MarkRead = parse(body, JSON_MAX)?;
    with_core(&c.app, move |core, _| {
        Ok(to_json(&core.mark_read(id, th, req.up_to, &who.actor)?))
    })
    .await
}

/// DS8 show changes; any authenticated reader.
async fn seal(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    with_core(&c.app, move |core, _| Ok(to_json(&core.seal_changes(id)?))).await
}

/// DS9 restore: human only (Q-D1), then the store restore.
async fn restore(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    who.human_only(Action::Override)?;
    let r = with_core(&c.app, move |core, _| Ok(to_json(&core.restore(id)?))).await;
    c.app.wake.notify_one();
    r
}

/// DS10 absolute item dir.
async fn item_path(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    with_core(&c.app, move |core, _| {
        let p = core.item_path(id)?;
        Ok(to_json(&wire::ItemPath {
            path: &p.to_string_lossy(),
        }))
    })
    .await
}

/// No axum body limit here: `read_capped` refuses past the media cap with 413 (R5.11, R9.1).
async fn uploads(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    let media = upload::media(headers.get(CONTENT_TYPE).map(HeaderValue::as_bytes))?;
    let bytes = upload::read_capped(body, upload::cap(&media)).await?;
    with_core(&c.app, move |core, _| {
        let s = upload::stage(core, id, &media, &bytes)?;
        Ok(to_json(&s))
    })
    .await
}

/// Attachment bytes and media type (R9.6, R9.7).
async fn read_attachment(
    app: &Arc<App>,
    id: &str,
    at: &str,
) -> Result<(ItemId, Vec<u8>, MediaType), ApiError> {
    let (id, at) = (item_id(id)?, attachment_id(at)?);
    with_core(app, move |core, _| {
        let (mut f, media) = core.attachment(id, at)?;
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut buf)
            .map_err(|_| ApiError::Unavailable("attachment"))?;
        Ok((id, buf, media))
    })
    .await
}

async fn attachment(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    Path((id, at)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let (_, bytes, media) = read_attachment(&c.app, &id, &at).await?;
    Ok(file_response(bytes, &media))
}

/// Stored bytes with their media type: images and markdown inline, others as a download.
pub(crate) fn file_response(bytes: Vec<u8>, media: &MediaType) -> Response {
    let (ct, disposition) = match media {
        MediaType::Png => ("image/png".into(), "inline"),
        MediaType::Jpeg => ("image/jpeg".into(), "inline"),
        MediaType::Gif => ("image/gif".into(), "inline"),
        MediaType::Webp => ("image/webp".into(), "inline"),
        MediaType::Markdown => ("text/plain; charset=utf-8".into(), "inline"),
        MediaType::Other(t) => (t.to_string(), "attachment"),
    };
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    h.insert(
        CONTENT_TYPE,
        HeaderValue::from_str(&ct)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(CONTENT_DISPOSITION, HeaderValue::from_static(disposition));
    r
}

async fn rendered(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    Path((id, at)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let (item, bytes, media) = read_attachment(&c.app, &id, &at).await?;
    if media != MediaType::Markdown {
        return Err(ApiError::BadRequest("media"));
    }
    let src = String::from_utf8_lossy(&bytes);
    let html = c.app.markdown.get(&src, Mode { lines: true, item });
    Ok(to_json(&wire::Rendered {
        html: &html,
        lines: Some(u32::try_from(src.lines().count()).unwrap_or(u32::MAX)),
    }))
}

/// Drafts only to their author, excerpts per version (R10.2).
async fn notes(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Path((id, at)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let (id, at) = (item_id(&id)?, attachment_id(&at)?);
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        core.notes(id, Some(at), &who.actor, &mut renderer(cache), &mut out)?;
        Ok(json(out))
    })
    .await
}

/// The description with line marks, for notes on it (UI only).
async fn description_rendered(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    let item = item_id(&id)?;
    let src = with_core(&c.app, move |core, _| Ok(core.description(item)?)).await?;
    let html = c.app.markdown.get(&src, Mode { lines: true, item });
    Ok(to_json(&wire::Rendered {
        html: &html,
        lines: Some(pernix_model::note::line_count(src.as_bytes())),
    }))
}

/// Notes on the item description: drafts only to their author.
async fn description_notes(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = item_id(&id)?;
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        core.notes(id, None, &who.actor, &mut renderer(cache), &mut out)?;
        Ok(json(out))
    })
    .await
}

async fn render(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: RenderRequest = parse(body, RENDER_MAX)?;
    // shortcut: no item -> a never-issued id, so attachment images resolve to nothing; give `Mode` an optional item if previews need more.
    let item = req.item.unwrap_or(ItemId::from_raw([0; 5]));
    let html = c
        .app
        .markdown
        .get(&req.markdown, Mode { lines: false, item });
    Ok(to_json(&wire::Rendered {
        html: &html,
        lines: None,
    }))
}

/// Holds `watched` true while any UI stream is open (R14.2).
struct Watch(Arc<App>);

impl Watch {
    fn new(app: &Arc<App>) -> Watch {
        if app.watchers.fetch_add(1, Ordering::AcqRel) == 0 {
            set_watched(&app.orca.watched, &app.orca, true);
        }
        Watch(Arc::clone(app))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if self.0.watchers.fetch_sub(1, Ordering::AcqRel) == 1 {
            set_watched(&self.0.orca.watched, &self.0.orca, false);
        }
    }
}

fn set_watched(flag: &AtomicBool, orca: &Shared, on: bool) {
    flag.store(on, Ordering::Release);
    orca.thread.unpark();
}

/// UI: P5 SSE, replay by `Last-Event-ID` or `?since=` (R3.5, R3.6). CLI: watch stream (DW6).
async fn events(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    abort: Option<axum::Extension<crate::listen::Abort>>,
    q: Result<Query<EventsQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    if c.info.listener == Listener::Cli {
        return watch::arm(&c.app, who, raw.as_deref(), abort.map(|e| e.0)).await;
    }
    let Query(q) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let cursor = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .or(q.since.as_deref())
        .and_then(sse::parse_since);
    let (replay, rx) = with_core(&c.app, move |core, _| {
        let log = core.log();
        // Subscribe and snapshot under one lock: no gap, no duplicate.
        let rx = log.subscribe();
        let replay = cursor.and_then(|(boot, pos)| match log.since(boot, pos) {
            Since::Replay(it) => Some(
                it.filter(|e| sse::for_ui(e.audience))
                    .map(|e| e.frame.clone())
                    .collect(),
            ),
            Since::Resync => None,
        });
        Ok((replay, rx))
    })
    .await?;
    let cookie = session_cookie(&headers, c.app.ui_port)
        .unwrap_or_default()
        .to_owned();
    let app = Arc::clone(&c.app);
    let alive = move || {
        lock(&app.sessions)
            .check(&cookie, app.clock.now())
            .is_some()
    };
    let mut r = sse::body(replay, rx, Watch::new(&c.app), alive).into_response();
    r.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    Ok(r)
}

/// CLI only: watch acks (design "Arm query"), journal write before the 204.
async fn watch_acks(
    g: Gate,
    State(c): State<Conn>,
    who: Result<AckWho, ApiError>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let AckWho(who) = who?;
    match watch::ack(&c.app, who, json_body(body, JSON_MAX)?).await {
        Ok(r) => Ok(r),
        Err(Some(e)) => Err(e),
        Err(None) => {
            drop(g); // out of the shutdown drain: the "dead" daemon must still stop
            std::future::pending().await
        }
    }
}

async fn system(_g: Gate, State(c): State<Conn>, _who: Who) -> Result<Response, ApiError> {
    let app = Arc::clone(&c.app);
    with_core(&c.app, move |core, _| {
        let p = app.published();
        let install = app.install_dir.as_deref().and_then(std::path::Path::to_str);
        let daemon = wire::DaemonInfo {
            version: env!("CARGO_PKG_VERSION"),
            build: option_env!("PERNIX_BUILD").unwrap_or("dev"),
            uptime_ms: app.clock.mono_ms().saturating_sub(app.started),
            ui_addr: &app.ui_addr,
            ui: *lock(&app.ui),
            cli_socket: &app.cli_path,
            starts_at_login: app.starts_at_login,
            orca_install_dir: install,
            watch_journal: core
                .watch_journal_damage()
                .map(|(at, bytes)| wire::JournalDamage { at, bytes }),
            read_marks: core
                .read_marks_damage()
                .map(|(at, bytes)| wire::JournalDamage { at, bytes }),
            web: Some(app.web.state()),
            host: app.host.as_deref(),
            listen: app.listen.view(),
        };
        let view = *lock(&app.orca.meter);
        let footprint = footprint(&view, core, app.clock.mono_ms());
        let mut buf = String::new();
        Ok(to_json(&pernix_engine::status::build(
            core,
            &p,
            daemon,
            Some(footprint),
            &mut buf,
        )))
    })
    .await
}

/// `SystemStatus.footprint` from the Orca thread's view and the core (C6): memory only, no syscall.
#[doc(hidden)]
pub fn footprint(v: &pernix_engine::meter::View, core: &Core, mono_ms: u64) -> wire::Footprint {
    wire::Footprint {
        cpu_ppm15: v.cpu_ppm15,
        cpu_span_ms: v.cpu_span_ms,
        cpu_ppm1: v.cpu_ppm1,
        rss_bytes: v.rss_bytes,
        rss_peak_bytes: v.rss_peak_bytes,
        sample_age_ms: v.sampled_mono.map(|t| mono_ms.saturating_sub(t)),
        limits: v.limits,
        cpu: v.cpu,
        rss: v.rss,
        idle_tick_allocs: v.idle_tick_allocs,
        items: core.index().len(),
        cold_scan_ms: core.scan_ms(),
        slowed: v.slowed,
        restored_at: v.restored_at,
    }
}

async fn push_policy(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::SetPushPolicy)?;
    let req: PushPolicyRequest = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        let push = core.set_push(req.repo.as_str(), req.on)?;
        Ok(to_json(&wire::PushPolicy {
            repo: req.repo.as_str(),
            push,
        }))
    })
    .await;
    c.app.wake.notify_one();
    r
}

/// The Auto Merge default (auto-merge-default C5): any actor reads it.
async fn auto_merge_default(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
) -> Result<Response, ApiError> {
    with_core(&c.app, |core, _| {
        Ok(to_json(&core.auto_merge_default_view()))
    })
    .await
}

/// Sets the Auto Merge default: H only (D11), body `{"on":bool}` else `BadRequest("on")` (R2.4).
async fn set_auto_merge_default(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::SetAutoMerge)?;
    let req: wire::SetAutoMergeDefault = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|_| ApiError::BadRequest("on"))?;
    let r = with_core(&c.app, move |core, _| {
        let d = core.set_auto_merge_default(req.on, &who.actor, who.channel)?;
        Ok(to_json(&d))
    })
    .await;
    // MergePermission flags follow the new default: wake the loop as `limit::put` does.
    c.app.wake.notify_one();
    r
}

/// Cards per board column (cards-per-column C3): any actor reads it.
async fn cards_per_column(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
) -> Result<Response, ApiError> {
    with_core(&c.app, |core, _| Ok(to_json(&core.cards_per_column_view()))).await
}

/// Sets the cards per column: the human, or the foreman with the human's quote
/// (cards-per-column C3, foreman-messages C10). Body `{"cardsPerColumn": n, "quote"?: text}`, n in
/// `1..=99`, else `BadRequest("cardsPerColumn")`. Open boards read again (`resync`); no item changes.
async fn set_cards_per_column(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: wire::SetCardsPerColumn = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|_| ApiError::BadRequest("cardsPerColumn"))?;
    with_core(&c.app, move |core, _| {
        core.set_cards_per_column(req.cards_per_column, &who.actor, req.quote)?;
        Ok(to_json(&core.cards_per_column_view()))
    })
    .await
}

/// `POST /api/pauses` (pause-agents C7): pauses every named project, all or nothing. The human,
/// or the foreman with the human's quote. Answers the paused projects.
async fn pause(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: wire::PauseRequest = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        Ok(to_json(&core.pause(req, &who.actor)?))
    })
    .await;
    c.app.wake.notify_one();
    r
}

/// `POST /api/pauses/resume` (pause-agents C7): resumes every named project, all or nothing.
async fn resume(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: wire::ResumeRequest = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        Ok(to_json(&core.resume(req, &who.actor)?))
    })
    .await;
    c.app.wake.notify_one();
    r
}

/// `ListenView` (listen-addresses C9): the loopback row, entries, candidates, `desk`.
fn listen_reply(
    c: &Conn,
    addrs: Vec<wire::ListenEntry>,
    have: &[wire::ListenAddr],
    desk: bool,
) -> Response {
    to_json(&wire::ListenView {
        port: c.app.ui_port,
        loopback: c.app.ui_addr.clone(),
        addrs,
        candidates: c.app.listen.candidates(have),
        desk,
    })
}

async fn stored_listen(app: &Arc<App>) -> Result<Vec<wire::ListenAddr>, ApiError> {
    with_core(app, |core, _| Ok(core.listen_addrs().to_vec())).await
}

/// Any session reads the list; `desk` says whether this request may change it (R6.7).
async fn listen_view(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    ext: Extensions,
) -> Result<Response, ApiError> {
    let have = stored_listen(&c.app).await?;
    Ok(listen_reply(&c, c.app.listen.view(), &have, desk(&ext, &c)))
}

/// Adds an address: saved first (R1.10), then bound within one pass (R1.1, R1.7).
async fn listen_add(
    _g: Gate,
    State(c): State<Conn>,
    Desk(who): Desk,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::SetListenAddrs)?;
    let req: wire::AddListenAddr = parse(body, JSON_MAX)?;
    let on_tailscale = c.app.listen.on_tailscale(&req.addr);
    with_core(&c.app, move |core, _| {
        core.add_listen_addr(&req, on_tailscale, &who.actor, who.channel)?;
        Ok(())
    })
    .await?;
    let addrs = c.app.listen.sync(&c.app).await;
    let have = stored_listen(&c.app).await?;
    Ok(listen_reply(&c, addrs, &have, true))
}

#[derive(serde::Deserialize)]
struct AddrQuery {
    addr: String,
}

/// Removes an address: saved first, then its listener and connections close (R1.2).
async fn listen_remove(
    _g: Gate,
    State(c): State<Conn>,
    Desk(who): Desk,
    q: Result<Query<AddrQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::SetListenAddrs)?;
    let Query(q) = q.map_err(|_| ApiError::BadRequest("addr"))?;
    with_core(&c.app, move |core, _| {
        core.remove_listen_addr(&q.addr, &who.actor, who.channel)?;
        Ok(())
    })
    .await?;
    let addrs = c.app.listen.sync(&c.app).await;
    let have = stored_listen(&c.app).await?;
    Ok(listen_reply(&c, addrs, &have, true))
}

/// Pairing link for a serving address (RL12): an open token bound to it, the URL and its QR.
async fn listen_pair(
    _g: Gate,
    State(c): State<Conn>,
    Desk(who): Desk,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::MintSession)?;
    let req: wire::PairRequest = parse(body, JSON_MAX)?;
    let ip: IpAddr = req
        .addr
        .parse()
        .map_err(|_| listen_refused(ListenRefusal::InvalidAddress))?;
    let app = &c.app;
    if !app.listen.serving(ip) {
        return Err(listen_refused(ListenRefusal::NotServing));
    }
    let token = app.open.issue_at(Some(ip));
    // `SocketAddr` display brackets IPv6.
    let url = format!("http://{}/open#t={token}", SocketAddr::new(ip, app.ui_port));
    let qr = crate::qr::encode(&url).unwrap_or_default();
    let ttl = i64::try_from(OPEN_TTL_MS).unwrap_or(i64::MAX);
    Ok(to_json(&wire::PairLink {
        url: url.into(),
        expires_at: Millis(app.clock.now().0.saturating_add(ttl)),
        qr,
    }))
}

/// The Auto Approve default (auto-approve-default C5): any actor reads it.
async fn auto_approve_default(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
) -> Result<Response, ApiError> {
    with_core(&c.app, |core, _| {
        Ok(to_json(&core.auto_approve_default_view()))
    })
    .await
}

/// Sets the Auto Approve default: H only (D11), body `{"on":bool}` else `BadRequest("on")` (R2.4).
async fn set_auto_approve_default(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::SetAutoApprove)?;
    let req: wire::SetAutoApproveDefault = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|_| ApiError::BadRequest("on"))?;
    let r = with_core(&c.app, move |core, _| {
        let d = core.set_auto_approve_default(req.on, &who.actor, who.channel)?;
        Ok(to_json(&d))
    })
    .await;
    // Doc flags follow the new default: wake the loop as `limit::put` does.
    c.app.wake.notify_one();
    r
}

/// Focuses an Orca terminal (p110 C3): UI session only, 204, or 503 `orca` so the web copies.
async fn focus_terminal(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Ui)?;
    let req: wire::FocusTerminal = parse(body, JSON_MAX)?;
    // The terminal's current handle, when the request names a changed agent's old one.
    let handle: Box<str> = c
        .app
        .published()
        .terms
        .at(req.handle.as_str())
        .map_or_else(|| req.handle.as_str().into(), |t| t.handle.clone());
    let f = Arc::clone(&c.app.focus);
    // A focus in flight answers the next click 503 at once: a hung Orca never queues clicks.
    let r = tokio::task::spawn_blocking(move || match f.try_lock() {
        Ok(mut g) => Some(g.focus(&handle)),
        Err(TryLockError::Poisoned(p)) => Some(p.into_inner().focus(&handle)),
        Err(TryLockError::WouldBlock) => None,
    })
    .await
    .map_err(|e| {
        eprintln!("pernixd: terminal focus failed: {e}");
        ApiError::Unavailable("orca")
    })?;
    match r {
        Some(Ok(())) => Ok(StatusCode::NO_CONTENT.into_response()),
        Some(Err(kind)) => {
            eprintln!("pernixd: terminal focus failed: {kind:?}");
            Err(ApiError::Unavailable("orca"))
        }
        None => Err(ApiError::Unavailable("orca")),
    }
}

/// Screen 12 Retry push: commit, fetch, merge and push now, single-flight (R6.4).
async fn repo_sync(
    _g: Gate,
    State(c): State<Conn>,
    _who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: RepoRequest = parse(body, JSON_MAX)?;
    let (repo, (ci_reads, ci_wait)) = with_core(&c.app, move |core, _| {
        let ix = core.repo_slot(req.repo.as_str())?;
        core.pending(ix)?;
        // PF26: the repo's PR/CI reads run with the fetch, not one poll later.
        let reads = u16::try_from(ix).map_or((0, None), |s| core.ci_read_now(s));
        Ok((core.slots()[ix].orca_id.clone(), reads))
    })
    .await?;
    let body = to_json(&pernix_model::wire::RepoSynced {
        synced: &repo,
        ci_reads,
        ci_wait,
    });
    // The repo id, not its position: the scheduler resolves it when it handles the message.
    c.app
        .sync
        .send(repo)
        .map_err(|_| ApiError::Unavailable("scheduler"))?;
    Ok((StatusCode::ACCEPTED, body).into_response())
}

async fn read_now(_g: Gate, State(c): State<Conn>, _who: Who) -> Response {
    c.app.orca.read_now.store(true, Ordering::Release);
    c.app.orca.thread.unpark();
    StatusCode::ACCEPTED.into_response()
}

/// Binds an unbound clone; a bound clone keeps its login (R6.7).
async fn login(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::BindLogin)?;
    let req: LoginRequest = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        core.bind_login(req.repo.as_str(), &req.login, req.machine.as_deref())?;
        // A pending slot answers with its `Opening` login and machine (R5.1).
        let bound = core.slots().get(core.repo_slot(req.repo.as_str())?);
        let repo = bound.map_or("", |s| &s.orca_id);
        let machine = bound.and_then(pernix_engine::core::Slot::machine);
        Ok(to_json(&wire::LoginBound {
            repo,
            login: bound
                .and_then(pernix_engine::core::Slot::login)
                .unwrap_or_default(),
            own_logins: Cow::Borrowed(core.own_logins()),
            machine: machine.as_ref().map(|m| m.as_str()),
        }))
    })
    .await;
    c.app.wake.notify_one();
    r
}

async fn logins(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    who.human_only(Action::SetLogins)?;
    let req: LoginsRequest = parse(body, JSON_MAX)?;
    let lower: Vec<Box<str>> = req
        .logins
        .iter()
        .map(|l| l.to_ascii_lowercase().into())
        .collect();
    let r = with_core(&c.app, move |core, _| {
        core.set_logins(&lower)?;
        Ok(to_json(&wire::OwnLogins {
            own_logins: Cow::Borrowed(core.own_logins()),
        }))
    })
    .await;
    c.app.wake.notify_one();
    r
}

#[cfg(test)]
mod tests {
    use super::ROUTES;

    /// `(path, METHOD)` for every `.route("<p>", ...)` in `router()`, read from this source.
    fn routed() -> Vec<(String, String)> {
        let src = include_str!("routes.rs");
        let start = src.find("pub fn router()").expect("router fn");
        let body = &src[start..];
        let body = &body[..body.find(".fallback(").expect("fallback")];
        let mut out = Vec::new();
        for chunk in body.split(".route(").skip(1) {
            let q = chunk.find('"').expect("path literal") + 1;
            let path = &chunk[q..q + chunk[q..].find('"').expect("closing quote")];
            let mut n = 0;
            for m in ["get", "post", "put", "delete", "patch"] {
                let call = format!("{m}(");
                let calls = chunk.match_indices(&call).filter(|(i, _)| {
                    !chunk[..*i]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':')
                });
                for _ in calls {
                    out.push((path.to_owned(), m.to_ascii_uppercase()));
                    n += 1;
                }
            }
            assert!(n > 0, "no method chained for {path}");
        }
        out
    }

    #[test]
    fn routes_table_matches_router_source() {
        let mut src = routed();
        let mut table: Vec<_> = ROUTES
            .iter()
            .map(|r| (r.path.to_owned(), r.method.to_owned()))
            .collect();
        src.sort();
        table.sort();
        assert_eq!(src, table);
        assert_eq!(ROUTES.len(), 101);
    }

    #[test]
    fn stop_line_names_actor_and_channel() {
        use pernix_model::text::{parse_agent_name, parse_handle, parse_model_name};
        use pernix_model::{Actor, AgentActor, Channel};
        let human = super::Who {
            actor: Actor::Human,
            channel: Channel::CliHuman,
            help: None,
        };
        assert_eq!(super::stop_line(human), "human (cli-human)");
        let agent = super::Who {
            actor: Actor::Agent(AgentActor {
                handle: parse_handle("term_a1").unwrap(),
                agent: parse_agent_name("claude").unwrap(),
                model: Some(parse_model_name("m").unwrap()),
                foreman: false,
            }),
            channel: Channel::CliTerminal,
            help: None,
        };
        assert_eq!(super::stop_line(agent), "agent term_a1 (cli-terminal)");
    }
}
