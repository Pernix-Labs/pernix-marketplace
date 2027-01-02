//! Help chats, web API (Help chats 1, design section 3): the routes of Help and of chats, the state
//! of Help as each read gets it, and the answer HTML of chat views. Who may call: the human
//! changes chats and reads them, the foreman reads and searches (R7.4, R7.5).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use pernix_engine::chats::{Hits, Unreadable};
use pernix_engine::orca::up;
use pernix_engine::{Core, CoreError};
use pernix_model::chat::ChatId;
use pernix_model::wire::SetAiHelp;
use pernix_model::{
    Action, Actor, ChatEntry, ChatHead, ChatRefusal, ChatReply, ChatView, HELP_CHAT_AGENTS,
    HelpAgent, HelpState, HelpView, Hit, IdemKey, ItemId, ReplySource, Role, RoleAgent, RuleError,
    Turn,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::markdown::{Cache, Mode};
use crate::routes::{
    App, Conn, Gate, Idem, JSON_MAX, Who, idem_key, late_foreman, only, parse, to_json, with_core,
};

/// Options of Help the service was started with (`Opts`, task 4 of Help chats 1).
#[derive(Clone, Debug, Default)]
pub struct HelpOpts {
    /// The instructions of Help; `None` refuses setup and questions.
    pub text: Option<&'static str>,
    /// The folder of Help; `None` refuses them too.
    pub folder: Option<PathBuf>,
    /// Help doesn't work here (R4.6). Only this decides, never `cfg!(windows)`.
    pub windows: bool,
    /// The newest setup requests that were taken, each with its body and answer: a repeat gets the same.
    pub last: Arc<Mutex<VecDeque<(IdemKey, String, HelpView)>>>,
    pub(crate) progress: Arc<crate::help::Progress>,
}

/// Setup requests whose answer is kept for a repeat.
const SETUP_KEYS: usize = 32;
/// Longest chat page (design section 3: `limit`, most 200).
const PAGE_MAX: usize = 200;
/// Entries of a chat page when `limit` is not given.
const PAGE_DEFAULT: usize = 50;

/// The sentence of R4.6 and of `unsupported`.
const WINDOWS_TEXT: &str = "Help doesn't work on Windows yet.";
const NO_AGENT_TEXT: &str = "No agent can run Help.";
const NO_TEXT: &str = "Help has no instructions yet.";
const NO_FOLDER: &str = "The folder of Help can't be made.";

/// `ItemId` with no item: the markdown of an answer has no attachments to name.
const NO_ITEM: ItemId = ItemId::from_raw([0; 5]);

/// The state of Help for a read (design section 3). `no-agent` is worked out here, never stored:
/// `ready` with no usable agent, every reason known.
pub(crate) fn help_view(view: HelpView, agents: Vec<HelpAgent>) -> HelpView {
    let none = !agents.is_empty() && agents.iter().all(|a| !a.usable && a.reason.is_some());
    if view.state != HelpState::Ready || !none {
        return view;
    }
    HelpView {
        state: HelpState::NoAgent,
        agent: None,
        terminal: None,
        reason: None,
        text: NO_AGENT_TEXT.into(),
        agents,
    }
}

/// `unsupported`: the only view on Windows, never stored (R4.6, G5).
fn unsupported_view() -> HelpView {
    HelpView {
        state: HelpState::Unsupported,
        agent: None,
        terminal: None,
        reason: None,
        text: WINDOWS_TEXT.into(),
        agents: Vec::new(),
    }
}

/// The view a read gets now.
pub(crate) async fn current(app: &Arc<App>) -> Result<HelpView, ApiError> {
    if app.help.windows {
        return Ok(unsupported_view());
    }
    let (mut view, entry) = with_core(app, |core, _| {
        Ok((core.help_view(), core.help_chats_entry()))
    })
    .await?;
    // Without them nothing can run, whatever an earlier version stored.
    let missing = match &app.help {
        HelpOpts { text: None, .. } => Some(NO_TEXT),
        HelpOpts { folder: None, .. } => Some(NO_FOLDER),
        _ => None,
    };
    if let Some(reason) = missing {
        return Ok(HelpView {
            state: HelpState::NotSetUp,
            agent: Some(entry.agent),
            terminal: None,
            reason: Some(reason.into()),
            text: "Set up Help.".into(),
            agents: Vec::new(),
        });
    }
    if view.state == HelpState::Ready {
        view.agent = Some(entry.agent);
        let m = with_core(app, |core, _| Ok(Arc::clone(core.matrix()))).await?;
        return Ok(help_view(view, app.assist.help_agents(&m).await));
    }
    view.agent = view.agent.or(Some(entry.agent));
    Ok(view)
}

/// Wakes the scheduler and the help lane after a change of a chat or of setup.
fn changed(app: &App) {
    app.wake.notify_one();
    app.help_wake.notify_one();
}

/// A refusal of a chat rule, as `RuleError::Chat` (design "Errors and refusals").
fn refused(code: ChatRefusal) -> ApiError {
    ApiError::Core(CoreError::Rule(RuleError::Chat(Box::new(code))))
}

/// The refusal of an agent that may not call this route: `actor-not-allowed` (R7.5).
fn not_allowed(who: Who) -> ApiError {
    let role = match who.actor {
        Actor::Agent(a) if a.foreman => Role::FM,
        _ => Role::AG,
    };
    ApiError::Core(CoreError::Rule(RuleError::ActorNotAllowed {
        role,
        action: Action::Chat,
    }))
}

/// The refusal of everything Help and its workers may not do (R6.4).
pub(crate) fn read_only() -> ApiError {
    refused(ChatRefusal::ReadOnly)
}

/// Reads of chats and Help: the human, the foreman (R7.4) and Help (R6.2). Another agent is refused.
async fn reader(app: &Arc<App>, who: Who) -> Result<(), ApiError> {
    if who.help.is_some_and(|h| !h.worker) {
        return Ok(());
    }
    match who.actor {
        Actor::Agent(a) if !a.foreman => match late_foreman(app, who, true).await {
            Some(_) => Ok(()),
            None => Err(not_allowed(who)),
        },
        _ => Ok(()),
    }
}

/// Writes of chats and Help: the human only (R7.5). The foreman is refused here too.
fn writer(who: Who) -> Result<(), ApiError> {
    if who.actor == Actor::Human {
        Ok(())
    } else {
        Err(not_allowed(who))
    }
}

/// Refuses an agent that can't run Help now, with its known reason from section 6
/// (`agent-unusable`, R4.4). An unknown sign-in passes.
pub(crate) async fn agent_usable(app: &Arc<App>, agent: &RoleAgent) -> Result<(), ApiError> {
    let name = agent.agent.as_str();
    // Not a Help agent: the engine's entry check names it.
    let Some(name) = HELP_CHAT_AGENTS.into_iter().find(|a| *a == name) else {
        return Ok(());
    };
    let m = with_core(app, |core, _| Ok(Arc::clone(core.matrix()))).await?;
    match app.assist.help_agent(&m, name).await {
        Some(HelpAgent {
            usable: false,
            reason: Some(reason),
            ..
        }) => Err(refused(ChatRefusal::AgentUnusable { reason })),
        _ => Ok(()),
    }
}

/// Whether a request with `key` was stored already. A repeat goes to the core, which answers it with
/// the stored result, before Help's state or the agent is looked at (design section 3).
async fn known(app: &Arc<App>, key: IdemKey) -> Result<bool, ApiError> {
    with_core(app, move |core, _| Ok(core.chat_key_known(&key))).await
}

/// Setup and questions are refused while Help isn't ready (design section 3): the state is
/// sent back in the refusal, nothing is stored.
async fn not_ready(app: &Arc<App>) -> Result<(), ApiError> {
    let help = current(app).await?;
    if help.state == HelpState::Ready {
        return Ok(());
    }
    Err(refused(ChatRefusal::HelpNotReady {
        help: Box::new(help),
    }))
}

fn chat_id(s: &str) -> Result<ChatId, ApiError> {
    ChatId::parse(s).map_err(|_| ApiError::NotFound("chat".into()))
}

/// Fills `html` of an answer from the markdown cache (design section 3; never stored).
fn fill_turn(cache: &Cache, t: &mut Turn) {
    if let Some(a) = t.answer.as_mut() {
        a.html = Box::from(&*cache.get(
            &a.text,
            Mode {
                lines: false,
                item: NO_ITEM,
            },
        ));
    }
}

fn fill_view(cache: &Cache, mut v: ChatView) -> ChatView {
    for e in &mut v.entries {
        if let ChatEntry::Turn(t) = e {
            fill_turn(cache, t);
        }
    }
    v
}

fn page(
    core: &Core,
    cache: &Cache,
    id: ChatId,
    before: Option<u32>,
    limit: usize,
) -> Result<ChatView, ApiError> {
    let v = core.chat_view(id, before, limit)?;
    Ok(fill_view(cache, v))
}

#[derive(Serialize)]
struct Gone {
    id: ChatId,
    archived: bool,
}

impl From<Unreadable> for Gone {
    fn from(u: Unreadable) -> Gone {
        Gone {
            id: u.id,
            archived: u.archived,
        }
    }
}

#[derive(Serialize)]
struct ListOut {
    chats: Vec<ChatHead>,
    unreadable: Vec<Gone>,
}

#[derive(Serialize)]
struct SearchOut {
    hits: Vec<Hit>,
    unreadable: Vec<Gone>,
}

fn search_out(h: Hits) -> SearchOut {
    SearchOut {
        hits: h.hits,
        unreadable: h.unreadable.into_iter().map(Gone::from).collect(),
    }
}

#[derive(Deserialize)]
struct SetupIn {
    /// Read only when no setup runs: then it may be anything.
    agent: Option<serde_json::Value>,
    quote: Option<Box<str>>,
}

#[derive(Deserialize)]
struct NewIn {
    agent: Option<RoleAgent>,
    text: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ArchivedQuery {
    #[serde(default)]
    archived: bool,
}

#[derive(Deserialize)]
pub(crate) struct SearchQuery {
    text: String,
    #[serde(default)]
    archived: bool,
}

#[derive(Deserialize)]
pub(crate) struct PageQuery {
    before: Option<u32>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct TextIn {
    text: String,
}

#[derive(Deserialize)]
struct QuestionIn {
    question: u32,
}

#[derive(Deserialize)]
struct EntryIn {
    entry: u32,
}

/// `GET /api/help`: the state of Help (R3.3).
pub(crate) async fn help_get(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
) -> Result<Response, ApiError> {
    reader(&c.app, who).await?;
    Ok(to_json(&current(&c.app).await?))
}

/// `POST /api/help/setup`, in the order of design section 3. A refusal stores and starts nothing.
pub(crate) async fn help_setup(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(key): Idem,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let app = &c.app;
    let req: SetupIn = parse(body, JSON_MAX)?;
    // 1. The human, or the foreman with the human's quote (R3.12).
    if matches!(who.actor, Actor::Agent(a) if !a.foreman) {
        return Err(not_allowed(who));
    }
    Core::help_setup_who(&who.actor, req.quote.as_deref())?;
    // 2. Where nothing can run.
    if app.help.windows {
        return Err(refused(ChatRefusal::Windows));
    }
    let fp = json!([req.agent, req.quote]).to_string();
    let kept = Arc::clone(&app.help.last);
    let repeat = kept
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|k| k.0 == key)
        .cloned();
    if let Some((_, body, view)) = repeat {
        if body != fp {
            return Err(CoreError::Rule(RuleError::IdempotencyConflict).into());
        }
        return Ok(accepted(&view));
    }
    let keep = move |view: &HelpView| {
        let mut last = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if last.iter().all(|k| k.0 != key) {
            last.push_back((key, fp, view.clone()));
        }
        if last.len() > SETUP_KEYS {
            last.pop_front();
        }
    };
    if !up(&app.published().state) {
        return Err(refused(ChatRefusal::OrcaUnreachable));
    }
    if app.help.text.is_none() || app.help.folder.is_none() {
        return Err(refused(ChatRefusal::HelpNotReady {
            help: Box::new(current(app).await?),
        }));
    }
    // 3. One that runs answers as it is; the agent sent is not looked at.
    if let Some(view) = with_core(app, |core, _| Ok(running(core))).await? {
        keep(&view);
        return Ok(accepted(&view));
    }
    // 4. Off the core lock: the sign-in check starts a process.
    let sent: Option<RoleAgent> = req
        .agent
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| ApiError::Body(e.to_string().into()))?;
    let agent = with_core(app, move |core, _| {
        let agent = sent.unwrap_or_else(|| core.help_chats_entry());
        core.check_help_chats(&agent)?;
        Ok(agent)
    })
    .await?;
    agent_usable(app, &agent).await?;
    // 5 and 6 under one lock, after another look whether one runs.
    let view = with_core(app, move |core, _| {
        if let Some(view) = running(core) {
            return Ok(view);
        }
        if sent.is_some() {
            let set = SetAiHelp {
                entry: Some(agent),
                quote: req.quote,
            };
            core.set_help_chats(set, &who.actor)?;
        }
        Ok(core.help_setup(agent)?)
    })
    .await?;
    keep(&view);
    changed(app);
    Ok(accepted(&view))
}

/// The view of a setup that runs.
fn running(core: &Core) -> Option<HelpView> {
    let view = core.help_view();
    matches!(view.state, HelpState::Starting | HelpState::Waiting).then_some(view)
}

fn accepted(view: &HelpView) -> Response {
    (axum::http::StatusCode::ACCEPTED, to_json(view)).into_response()
}

/// `GET /api/help/agents`: every agent of Help with its reason (R3.3, R5.2).
pub(crate) async fn help_agents(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
) -> Result<Response, ApiError> {
    reader(&c.app, who).await?;
    let m = with_core(&c.app, |core, _| Ok(Arc::clone(core.matrix()))).await?;
    Ok(to_json(&c.app.assist.help_agents(&m).await))
}

/// `GET /api/chats`: active chats, or archived ones with `archived=true`, newest change first.
pub(crate) async fn list(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    q: Result<Query<ArchivedQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    reader(&c.app, who).await?;
    let Query(q) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let out = with_core(&c.app, move |core, _| {
        let l = core.chat_list(q.archived);
        Ok(ListOut {
            chats: l.chats,
            unreadable: l.unreadable.into_iter().map(Gone::from).collect(),
        })
    })
    .await?;
    Ok(to_json(&out))
}

/// `POST /api/chats`: a new chat, with a first question if `text` is given (R8.5).
pub(crate) async fn new(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(key): Idem,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    writer(who)?;
    if c.app.help.windows {
        return Err(refused(ChatRefusal::Windows));
    }
    let req: NewIn = parse(body, JSON_MAX)?;
    if !known(&c.app, key).await? {
        if req.text.is_some() {
            not_ready(&c.app).await?;
        }
        if let Some(agent) = &req.agent {
            agent_usable(&c.app, agent).await?;
        }
    }
    let out = with_core(&c.app, move |core, cache| {
        let head = core.chat_new(&who.actor, req.agent, req.text.as_deref(), key)?;
        page(core, cache, head.id, None, PAGE_DEFAULT)
    })
    .await?;
    changed(&c.app);
    Ok((axum::http::StatusCode::CREATED, to_json(&out)).into_response())
}

/// `GET /api/chats/search`: hits of `text` in titles, questions, notes and answers (R8).
pub(crate) async fn search(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    q: Result<Query<SearchQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    reader(&c.app, who).await?;
    let Query(q) = q.map_err(|_| ApiError::BadRequest("query"))?;
    // The search reads the chat files, so it runs off the core lock (R8.2).
    let plan = with_core(&c.app, move |core, _| {
        Ok((core.chat_search_plan(q.archived), q.text))
    })
    .await?;
    let (plan, text) = plan;
    let hits = tokio::task::spawn_blocking(move || pernix_engine::chats::search(&plan, &text))
        .await
        .map_err(|_| ApiError::Unavailable("chats"))?;
    Ok(to_json(&search_out(hits)))
}

/// `GET /api/chats/{id}`: up to `limit` entries numbered below `before`, oldest first.
pub(crate) async fn get(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Path(id): Path<String>,
    q: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    reader(&c.app, who).await?;
    let id = chat_id(&id)?;
    let Query(q) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let limit = q.limit.unwrap_or(PAGE_DEFAULT);
    if limit == 0 {
        return Err(ApiError::BadRequest("limit"));
    }
    let limit = limit.min(PAGE_MAX);
    let before = q.before;
    let v = with_core(&c.app, move |core, cache| {
        page(core, cache, id, before, limit)
    })
    .await?;
    Ok(to_json(&v))
}

/// `DELETE /api/chats/{id}`: archived chats only, by the human (R7.7).
pub(crate) async fn delete(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(_): Idem,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    writer(who)?;
    let id = chat_id(&id)?;
    with_core(&c.app, move |core, _| Ok(core.chat_delete(&who.actor, id)?)).await?;
    changed(&c.app);
    Ok(axum::http::StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/chats/{id}/messages`: a question in the chat. Help must be ready (R3.3).
pub(crate) async fn send(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(key): Idem,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    writer(who)?;
    if c.app.help.windows {
        return Err(refused(ChatRefusal::Windows));
    }
    let id = chat_id(&id)?;
    let req: TextIn = parse(body, JSON_MAX)?;
    if !known(&c.app, key).await? {
        not_ready(&c.app).await?;
    }
    let t = with_core(&c.app, move |core, cache| {
        let mut t = core.chat_send(&who.actor, id, &req.text, key)?;
        fill_turn(cache, &mut t);
        Ok(t)
    })
    .await?;
    changed(&c.app);
    Ok((axum::http::StatusCode::CREATED, to_json(&t)).into_response())
}

/// `POST /api/chats/{id}/stop`: stops the running turn of entry `question`.
pub(crate) async fn stop(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(_): Idem,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    writer(who)?;
    let id = chat_id(&id)?;
    let req: QuestionIn = parse(body, JSON_MAX)?;
    let t = with_core(&c.app, move |core, cache| {
        let mut t = core.chat_stop(&who.actor, id, req.question)?;
        fill_turn(cache, &mut t);
        Ok(t)
    })
    .await?;
    changed(&c.app);
    Ok(to_json(&t))
}

/// `POST /api/chats/{id}/again`: asks the newest question again. Help must be ready.
pub(crate) async fn again(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(key): Idem,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    writer(who)?;
    if c.app.help.windows {
        return Err(refused(ChatRefusal::Windows));
    }
    let id = chat_id(&id)?;
    let req: QuestionIn = parse(body, JSON_MAX)?;
    if !known(&c.app, key).await? {
        not_ready(&c.app).await?;
    }
    let t = with_core(&c.app, move |core, cache| {
        let mut t = core.chat_again(&who.actor, id, req.question, key)?;
        fill_turn(cache, &mut t);
        Ok(t)
    })
    .await?;
    changed(&c.app);
    Ok((axum::http::StatusCode::CREATED, to_json(&t)).into_response())
}

/// `POST /api/chats/{id}/archive`.
pub(crate) async fn archive(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(_): Idem,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    writer(who)?;
    let id = chat_id(&id)?;
    let head = with_core(
        &c.app,
        move |core, _| Ok(core.chat_archive(&who.actor, id)?),
    )
    .await?;
    changed(&c.app);
    Ok(to_json(&head))
}

/// `POST /api/chats/{id}/activate`.
pub(crate) async fn activate(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(_): Idem,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    writer(who)?;
    let id = chat_id(&id)?;
    let head = with_core(&c.app, move |core, _| {
        Ok(core.chat_activate(&who.actor, id)?)
    })
    .await?;
    changed(&c.app);
    Ok(to_json(&head))
}

/// `PUT /api/chats/{id}/agent`: the agent of the chat, from the next question on.
pub(crate) async fn set_agent(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(key): Idem,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    writer(who)?;
    let id = chat_id(&id)?;
    let agent: RoleAgent = parse(body, JSON_MAX)?;
    if !known(&c.app, key).await? {
        agent_usable(&c.app, &agent).await?;
    }
    let head = with_core(&c.app, move |core, _| {
        Ok(core.chat_set_agent(&who.actor, id, agent, key)?)
    })
    .await?;
    changed(&c.app);
    Ok(to_json(&head))
}

/// `POST /api/chats/{id}/seen`: the human has seen entry `entry` (R13.5, R13.8).
pub(crate) async fn seen(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(_): Idem,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    writer(who)?;
    let id = chat_id(&id)?;
    let req: EntryIn = parse(body, JSON_MAX)?;
    with_core(&c.app, move |core, _| {
        Ok(core.chat_seen(&who.actor, id, req.entry)?)
    })
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT.into_response())
}

/// A reply body. A source or item that can't be read is `bad-source` with its reason (R9.2), any
/// other fault is a bad body.
fn reply_body(body: Result<Bytes, BytesRejection>) -> Result<ChatReply, ApiError> {
    let bad = |reason: String| {
        refused(ChatRefusal::BadSource {
            reason: reason.into(),
        })
    };
    let v: serde_json::Value = parse(body, JSON_MAX)?;
    let rows = |key: &str| v.get(key).and_then(|x| x.as_array()).into_iter().flatten();
    for s in rows("sources") {
        match ReplySource::deserialize(s) {
            Err(e) => return Err(bad(format!("Source {s} is malformed: {e}."))),
            Ok(ReplySource::Page { path }) if !path.starts_with('/') => {
                return Err(bad(format!("Page {path:?} must start with /.")));
            }
            // A browser reads `//x` and `/\x` as another website, and drops tabs and line ends.
            Ok(ReplySource::Page { path })
                if path[1..].starts_with(['/', '\\']) || path.contains(char::is_control) =>
            {
                return Err(bad(format!("Page {path:?} is not a path in Pernix.")));
            }
            Ok(ReplySource::File { path, .. }) if !std::path::Path::new(&*path).is_absolute() => {
                return Err(bad(format!("File {path:?} must be a full path.")));
            }
            Ok(ReplySource::File { line: Some(0), .. }) => {
                return Err(bad("Lines of a file start at 1.".into()));
            }
            Ok(_) => {}
        }
    }
    for i in rows("items") {
        if let Err(e) = ItemId::deserialize(i) {
            return Err(bad(format!("Item {i} is malformed: {e}.")));
        }
    }
    ChatReply::deserialize(&v).map_err(|e| ApiError::Body(e.to_string().into()))
}

/// `POST /api/chats/{id}/reply` (CLI only): a note or the answer, from the help agent of this chat
/// only (R6.3, R6.11).
pub(crate) async fn reply(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let id = chat_id(&id)?;
    match who.help {
        Some(h) if h.chat == Some(id) => {}
        Some(_) => return Err(read_only()),
        None if who.actor == Actor::Human => {
            return Err(ApiError::Core(CoreError::Rule(
                RuleError::ActorNotAllowed {
                    role: Role::H,
                    action: Action::Chat,
                },
            )));
        }
        None => return Err(not_allowed(who)),
    }
    let key = idem_key(&headers)?;
    let req = reply_body(body)?;
    let t = with_core(&c.app, move |core, cache| {
        let mut t = core.chat_reply(id, &req, key)?;
        fill_turn(cache, &mut t);
        Ok(t)
    })
    .await?;
    changed(&c.app);
    Ok((axum::http::StatusCode::CREATED, to_json(&t)).into_response())
}

#[cfg(test)]
mod tests {
    use pernix_model::text::parse_agent_name;
    use pernix_model::{Author, ChatAnswer, ChatQuestion, Millis, RoleAgent, TurnState};

    use super::*;

    fn row(agent: &str, usable: bool, reason: Option<&str>) -> HelpAgent {
        HelpAgent {
            agent: parse_agent_name(agent).expect("agent name"),
            usable,
            reason: reason.map(Into::into),
            note: None,
        }
    }

    fn stored(ready: bool) -> HelpView {
        let state = if ready {
            HelpState::Ready
        } else {
            HelpState::NotSetUp
        };
        HelpView {
            state,
            agent: parse_agent_name("claude").ok(),
            ..unsupported_view()
        }
    }

    /// Design section 3 step 8 and section 6: `no-agent` only when every agent has a known reason.
    #[test]
    fn availability_table() {
        let all_known = vec![
            row("claude", false, Some("Not signed in")),
            row("codex", false, Some("Can't use Pernix yet")),
        ];
        let one_unknown = vec![
            row("claude", false, Some("Not installed")),
            HelpAgent {
                agent: parse_agent_name("opencode").expect("name"),
                usable: true,
                reason: None,
                note: Some("Pernix can't check the sign-in".into()),
            },
        ];
        // (stored ready, agent rows, expected state, expected agents)
        let cases: Vec<(bool, Vec<HelpAgent>, HelpState, usize)> = vec![
            (false, all_known.clone(), HelpState::NotSetUp, 0),
            (true, all_known, HelpState::NoAgent, 2),
            (true, one_unknown, HelpState::Ready, 0),
            (true, Vec::new(), HelpState::Ready, 0),
        ];
        for (ready, agents, want, n) in cases {
            let v = help_view(stored(ready), agents);
            assert_eq!(v.state, want, "ready={ready}");
            assert_eq!(v.agents.len(), n, "ready={ready}");
            assert!(v.terminal.is_none() && v.reason.is_none());
        }
    }

    /// CR1 F3: a page source is a path in Pernix, never another website.
    #[test]
    fn a_page_source_stays_in_pernix() {
        let reply = |path: &str| {
            let sources = serde_json::json!([{"kind": "page", "path": path}]);
            let v = serde_json::json!({"question": 1, "note": false, "text": "t",
                "sources": sources, "items": []});
            reply_body(Ok(Bytes::from(v.to_string())))
        };
        for good in ["/", "/settings", "/projects/a//b"] {
            assert!(reply(good).is_ok(), "{good:?}");
        }
        for bad in [
            "//evil.example/x",
            "/\\evil.example/x",
            "\\/evil.example/x",
            "\\\\evil.example/x",
            "/\t/evil.example/x",
            "/a\nb",
            "",
        ] {
            let Err(ApiError::Core(CoreError::Rule(RuleError::Chat(c)))) = reply(bad) else {
                panic!("{bad:?} is no bad source");
            };
            assert!(matches!(*c, ChatRefusal::BadSource { .. }), "{bad:?}");
        }
    }

    #[test]
    fn no_agent_has_no_agent_name() {
        let v = help_view(
            stored(true),
            vec![row("claude", false, Some("Not installed"))],
        );
        assert_eq!(v.state, HelpState::NoAgent);
        assert_eq!(v.agent, None);
        assert_eq!(&*v.text, NO_AGENT_TEXT);
    }

    /// A turn answered with `text`, for the answer HTML.
    fn answered(text: &str) -> Turn {
        Turn {
            n: 1,
            question: ChatQuestion {
                by: Author::Human,
                at: Millis(0),
                text: "Where?".into(),
                again: None,
            },
            state: TurnState::Answered,
            queued: false,
            notes: Vec::new(),
            answer: Some(ChatAnswer {
                by: Author::Help,
                agent: RoleAgent {
                    agent: parse_agent_name("claude").expect("agent"),
                    model: None,
                    effort: None,
                },
                at: Millis(0),
                text: text.into(),
                html: "".into(),
                taken: None,
                sources: Vec::new(),
                items: Vec::new(),
            }),
            reason: None,
            detail: None,
            wait: None,
            terminal: None,
        }
    }

    /// Design section 3: the answer HTML comes from its markdown, and a script tag does not reach it.
    #[test]
    fn answer_html_comes_from_the_markdown_and_drops_scripts() {
        let mut t = answered("In **Settings**.");
        fill_turn(&Cache::default(), &mut t);
        let html = &t.answer.as_ref().expect("answer").html;
        assert_eq!(html.trim_end(), "<p>In <strong>Settings</strong>.</p>");
        let mut t = answered("Hi<script>alert(1)</script>");
        fill_turn(&Cache::default(), &mut t);
        let html = &t.answer.as_ref().expect("answer").html;
        assert!(!html.contains("<script"), "{html}");
    }

    #[test]
    fn unsupported_is_the_windows_view() {
        let v = unsupported_view();
        assert_eq!(v.state, HelpState::Unsupported);
        assert_eq!(&*v.text, WINDOWS_TEXT);
    }
}
