//! Parsed args -> `Plan` (DC9). Pure: no I/O, no clock, no RNG.
//!
//! Values only known while running (created id, staged hashes, resolved attachment, current doc
//! hash, file text, logins) are [`Hole`]s: the body holds a typed placeholder and `run.rs`
//! overwrites the value at the hole's JSON pointer. Route paths keep their `ROUTES` template;
//! `run.rs` writes `{id}` from [`Route::id`] and `{at}` from [`Plan::file`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pernix_model::role_agent::{OnceAgent, RoleAgent};
use pernix_model::text::{
    TextError, check_body, check_branch, check_file_name, check_quote, check_reason, check_title,
    check_worktree_path, parse_idem_key,
};
use pernix_model::wire::{
    AddListenAddr, AskMessage, FinishMessage, LoginRequest, LoginsRequest, MarkRead,
    OwnModelChange, PairRequest, PushPolicyRequest, RenderRequest, RepoRequest, SetAiHelp,
    SetAutoApproveDefault, SetAutoMergeDefault, SetCardsPerColumn, SetLimit, SetRoleAgent,
    StartFlowRequest, StartPhase, StartReceipt,
};
use pernix_model::{
    AgentActor, AssignmentStart, AttachmentId, CaseOutcome, CaseResult, CommandKind, ContentHash,
    CreateItem, DagCommand, DocKind, EffortEdit, IdemKey, ItemId, MediaType, MessageId, MoveArgs,
    NewAttachment, NewPost, RestartArgs, Skips, StartArgs, StartAssignee, Status, TextField,
    ThreadId, Via, Waiver,
};
use serde::Serialize;

use crate::Env;
use crate::cli::{self, Cmd, Global};
use crate::forms;
use crate::out::Shape;

/// One request target: a `ROUTES` row plus what fills its template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub method: &'static str,
    /// `ROUTES` path template (`/api/items/{id}/commands`).
    pub path: &'static str,
    /// Fills `{id}`.
    pub id: Option<Ref>,
    /// Query string without `?` (board filters).
    pub query: Option<Box<str>>,
    /// Fills `{th}`.
    pub thread: Option<ThreadId>,
}

impl Route {
    pub(crate) const fn new(
        (method, path): (&'static str, &'static str),
        id: Option<Ref>,
    ) -> Route {
        Route {
            method,
            path,
            id,
            query: None,
            thread: None,
        }
    }

    /// Sends `Idempotency-Key` (create, commands and message steps, DC10).
    pub fn keyed(&self) -> bool {
        [
            forms::CREATE.1,
            forms::COMMANDS.1,
            forms::MESSAGE_ASK.1,
            forms::MESSAGE_FINISH.1,
        ]
        .contains(&self.path)
    }
}

/// Item a step targets: a literal id, or the id created by the plan's `Create` step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ref {
    Id(ItemId),
    Created,
    /// A foreman message id, for the message routes (`{id}` is not an item there).
    Message(MessageId),
}

/// A body value `run.rs` fills before sending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hole {
    /// Object gets `hash`, `size`, `lines`, `media` of the `n`-th `Upload` step's `Staged`.
    Staged(u8),
    /// String = file text (`-` = stdin), UTF-8, P2 body limit checked locally.
    Text(PathBuf),
    /// String = the attachment id resolved from [`Plan::file`].
    At,
    /// String = hash of `DocState.current` of this doc, from the item read.
    DocHash(DocKind),
    /// The item's current agent / model, from the item read (`item edit` fill).
    Agent,
    Model,
    /// String = `login::resolve` for the system row of the body's `repo`.
    Login,
    /// Array = every gh account login.
    Logins,
    /// Number = index of the QA run whose report is this attachment, from the item read (PF24).
    Run(AttachmentId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fill {
    /// JSON pointer into the body (`""` = the root object).
    pub at: Box<str>,
    pub hole: Hole,
}

/// Request body template; empty `json` = no body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyT {
    pub json: Vec<u8>,
    pub holes: Vec<Fill>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// GET; an earlier read feeds holes and the file ref, the last one is printed.
    Read(Route),
    /// `POST /api/items/{id}/uploads`; `image`: must sniff as one of the four image types.
    Upload {
        item: Ref,
        path: PathBuf,
        image: bool,
    },
    Mutate {
        route: Route,
        body: BodyT,
    },
}

/// Attachment named by a `<file>` argument (DC11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Id(AttachmentId),
    /// Newest attachment of that name, from the first `Read` of the item.
    Name(Box<str>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub pick: Pick,
    /// Resolved attachment must be markdown (notes, note, request-changes, render).
    pub markdown: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// `X-Pernix-Terminal` value, only with all three `ORCA_*` set (R2.1).
    pub terminal: Option<Box<str>>,
    /// `X-Pernix-Agent` value, only with `PERNIX_AGENT` and `PERNIX_MODEL` set (D7).
    pub agent: Option<Box<str>>,
    /// Fills `{at}` and [`Hole::At`].
    pub file: Option<FileRef>,
    /// Human output prints the daemon's HTML (`item show`, `item notes`).
    pub html: bool,
    /// `item download -o`: bytes go to this path, else stdout.
    pub output: Option<PathBuf>,
    /// `pernix open`: run the URL opener.
    pub browser: bool,
    /// Human formatter of the final response.
    pub shape: Shape,
}

impl Plan {
    /// Steps that send an `Idempotency-Key`.
    pub fn keyed(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, Step::Mutate { route, .. } if route.keyed()))
            .count()
    }
}

/// Usage error: message line, exit 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage(pub Box<str>);

fn usage(m: impl Into<Box<str>>) -> Usage {
    Usage(m.into())
}

/// Key of keyed step `n` (1-based) of `keyed`: the base alone, or `<base>-<n>` (DC10).
pub fn step_key(base: &str, n: usize, keyed: usize) -> Result<IdemKey, Usage> {
    let r = if keyed <= 1 {
        parse_idem_key(base)
    } else if (1..=999).contains(&n) {
        parse_idem_key(&format!("{base}-{n}"))
    } else {
        return Err(usage(format!("--key: step {n} past 999")));
    };
    r.map_err(|e| text_err("--key", e))
}

pub fn plan(cmd: &Cmd, global: &Global, env: &Env) -> Result<Plan, Usage> {
    let mut p = Plan {
        steps: Vec::new(),
        terminal: claim(env),
        agent: agent(env),
        file: None,
        html: false,
        output: None,
        browser: false,
        shape: Shape::Applied,
    };
    match cmd {
        Cmd::Item(i) => item(&mut p, i, global)?,
        Cmd::Thread(t) => thread(&mut p, t)?,
        Cmd::Message(m) => message(&mut p, m),
        Cmd::Doc(d) => doc(&mut p, d)?,
        Cmd::Review(cli::Review::Record(r)) => {
            let (report, fill) = staged(&mut p, Ref::Id(r.id), &r.path, false, "/report")?;
            let kind = CommandKind::RecordReview {
                report,
                verdict: r.verdict,
                head: Some(r.head),
                findings: r.findings,
            };
            p.steps.push(command(r.id, &kind, vec![fill]));
        }
        Cmd::Qa(q) => qa(&mut p, q)?,
        Cmd::Spike(cli::Spike::Report(r)) => {
            let (report, fill) = staged(&mut p, Ref::Id(r.id), &r.path, false, "/report")?;
            let kind = CommandKind::RecordSpikeReport { report };
            p.steps.push(command(r.id, &kind, vec![fill]));
        }
        Cmd::Spike(cli::Spike::Accept(a)) => {
            let kind = CommandKind::AcceptSpike {
                no_follow_up: opt("--no-follow-up", check_reason, a.no_follow_up.as_ref())?,
            };
            p.steps.push(command(a.id, &kind, vec![]));
        }
        Cmd::Pr(pr) => pr_cmd(&mut p, pr),
        Cmd::Repo(r) => repo(&mut p, r)?,
        Cmd::Logins(cli::Logins::Set(s)) => {
            let none = s.logins.is_empty();
            let logins = s
                .logins
                .iter()
                .map(|l| check_login("<logins>", l).map(Into::into))
                .collect::<Result<_, _>>()?;
            let holes = if none {
                vec![fill("/logins", Hole::Logins)]
            } else {
                vec![]
            };
            p.steps.push(mutate(
                forms::LOGINS,
                None,
                &LoginsRequest { logins },
                holes,
            ));
            p.shape = Shape::Other;
        }
        Cmd::Session(cli::Session::Revoke) => {
            p.steps.push(empty(forms::SESSION));
            p.shape = Shape::Other;
        }
        Cmd::Orca(cli::Orca::ReadNow) => {
            p.steps.push(empty(forms::READ_NOW));
            p.shape = Shape::Other;
        }
        Cmd::System => {
            p.steps.push(Step::Read(Route::new(forms::SYSTEM, None)));
            p.shape = Shape::System;
        }
        Cmd::Agents => {
            p.steps.push(Step::Read(Route::new(forms::AGENTS, None)));
            p.shape = Shape::Agents;
        }
        Cmd::Limit(l) => {
            match l.set {
                None => p.steps.push(Step::Read(Route::new(forms::LIMIT, None))),
                Some(cli::LimitSet::Set { n }) => p.steps.push(mutate(
                    forms::LIMIT_SET,
                    None,
                    &SetLimit {
                        in_progress_limit: n,
                    },
                    vec![],
                )),
            }
            p.shape = Shape::Limit;
        }
        Cmd::Settings(cli::Settings::AutoMerge { on }) => {
            p.steps.push(match on {
                None => Step::Read(Route::new(forms::AUTO_MERGE_DEFAULT, None)),
                Some(on) => mutate(
                    forms::AUTO_MERGE_DEFAULT_SET,
                    None,
                    &SetAutoMergeDefault { on: *on },
                    vec![],
                ),
            });
            p.shape = Shape::AutoMergeDefault;
        }
        Cmd::Settings(cli::Settings::RoleAgents) => {
            p.steps
                .push(Step::Read(Route::new(forms::ROLE_AGENTS, None)));
            p.shape = Shape::RoleAgents;
        }
        Cmd::Settings(cli::Settings::RoleAgent(a)) => {
            let body = SetRoleAgent {
                role: a.role,
                entry: a.entry(),
                quote: opt("--quote", check_quote, a.quote.as_ref())?,
            };
            p.steps
                .push(mutate(forms::ROLE_AGENTS_SET, None, &body, vec![]));
            p.shape = Shape::RoleAgents;
        }
        Cmd::Settings(cli::Settings::FormHelp(a)) => help_setting(
            &mut p,
            a,
            forms::AI_HELP,
            forms::AI_HELP_SET,
            Some(forms::AI_HELP_STATE),
            Shape::FormHelp,
        )?,
        Cmd::Settings(cli::Settings::HelpChats(a)) => help_setting(
            &mut p,
            a,
            forms::HELP_CHATS,
            forms::HELP_CHATS_SET,
            None,
            Shape::HelpChats,
        )?,
        Cmd::Settings(cli::Settings::CardsPerColumn { n, quote }) => {
            p.steps.push(match n {
                None => Step::Read(Route::new(forms::CARDS_PER_COLUMN, None)),
                Some(n) => mutate(
                    forms::CARDS_PER_COLUMN_SET,
                    None,
                    &SetCardsPerColumn {
                        cards_per_column: *n,
                        quote: opt("--quote", check_quote, quote.as_ref())?,
                    },
                    vec![],
                ),
            });
            p.shape = Shape::CardsPerColumn;
        }
        Cmd::Settings(cli::Settings::AutoApprove { on }) => {
            p.steps.push(match on {
                None => Step::Read(Route::new(forms::AUTO_APPROVE_DEFAULT, None)),
                Some(on) => mutate(
                    forms::AUTO_APPROVE_DEFAULT_SET,
                    None,
                    &SetAutoApproveDefault { on: *on },
                    vec![],
                ),
            });
            p.shape = Shape::AutoApproveDefault;
        }
        Cmd::Settings(cli::Settings::Models(m)) => {
            p.shape = Shape::OwnModels(match &m.op {
                None => None,
                Some(cli::ModelsOp::Add(a) | cli::ModelsOp::Rm(a)) => Some(a.agent),
            });
            p.steps.push(match &m.op {
                None => Step::Read(Route::new(forms::OWN_MODELS, None)),
                Some(op) => {
                    let (route, a) = match op {
                        cli::ModelsOp::Add(a) => (forms::OWN_MODELS_SET, a),
                        cli::ModelsOp::Rm(a) => (forms::OWN_MODELS_REMOVE, a),
                    };
                    let body = OwnModelChange {
                        agent: a.agent.as_str().into(),
                        name: a.name.as_str().into(),
                        quote: opt("--quote", check_quote, a.quote.as_ref())?,
                    };
                    mutate(route, None, &body, vec![])
                }
            });
        }
        Cmd::Settings(cli::Settings::Listen(l)) => {
            // No client-side address check: the daemon validates (listen-addresses R1.11).
            p.steps.push(match &l.op {
                None => Step::Read(Route::new(forms::LISTEN, None)),
                Some(cli::ListenOp::Add {
                    addr,
                    allow_unencrypted,
                }) => mutate(
                    forms::LISTEN_ADD,
                    None,
                    &AddListenAddr {
                        addr: addr.as_str().into(),
                        allow_unencrypted: *allow_unencrypted,
                    },
                    vec![],
                ),
                Some(cli::ListenOp::Remove { addr }) => Step::Mutate {
                    route: Route {
                        query: Some(format!("addr={}", pct(addr)).into()),
                        ..Route::new(forms::LISTEN_REMOVE, None)
                    },
                    body: BodyT {
                        json: Vec::new(),
                        holes: Vec::new(),
                    },
                },
            });
            p.shape = Shape::Listen;
        }
        Cmd::Open(o) => {
            match &o.addr {
                Some(addr) => p.steps.push(mutate(
                    forms::LISTEN_PAIR,
                    None,
                    &PairRequest {
                        addr: addr.as_str().into(),
                    },
                    vec![],
                )),
                None => {
                    p.steps.push(empty(forms::TOKEN));
                    p.browser = !o.no_browser;
                }
            }
            p.shape = Shape::Other;
        }
        Cmd::Render(r) => {
            let req = RenderRequest {
                markdown: "".into(),
                item: r.item,
            };
            let holes = vec![fill("/markdown", Hole::Text(r.path.clone()))];
            p.steps.push(mutate(forms::RENDER, None, &req, holes));
            p.shape = Shape::Html;
        }
        // `lib::run` hands `watch` to `run::watch` before planning.
        Cmd::Watch(_) => return Err(Usage("watch: not a request form".into())),
        Cmd::Daemon(_) => return Err(Usage("daemon: not a request form".into())),
        Cmd::Role(_) => return Err(Usage("role: not a request form".into())),
        Cmd::Worker(_) => return Err(Usage("worker: not a request form".into())),
        Cmd::Spec(cli::Spec::Event(cli::SpecEvent {
            id,
            event: cli::Event::Override { coord, reason },
        })) => {
            let kind = CommandKind::Dag(Box::new(DagCommand::Override {
                coord: *coord,
                reason: check("--reason", check_reason, reason)?.into(),
            }));
            p.steps.push(command(*id, &kind, vec![]));
        }
        // `lib::run` hands every other spec form to `spec::run` before planning.
        Cmd::Spec(_) => return Err(Usage("spec: not a request form".into())),
        // `lib::run` hands `migrate` to `migrate::run` before planning.
        Cmd::Migrate(_) => return Err(Usage("migrate: not a request form".into())),
        // `lib::run` hands `project` to `project::run` before planning.
        Cmd::Project(_) => return Err(Usage("project: not a request form".into())),
        // `lib::run` hands `expert` to `expert::run` before planning.
        Cmd::Expert(_) => return Err(Usage("expert: not a request form".into())),
        // `lib::run` hands `chat` to `chat::run` before planning.
        Cmd::Chat(_) => return Err(Usage("chat: not a request form".into())),
    }
    Ok(p)
}

// ---- env ----

/// Set, non-empty, and free of whitespace and control bytes (a CR/LF would break the request
/// head; a space would make the daemon drop the claim). Malformed = not sent, never refused (R2.2).
fn set(v: Option<&OsString>) -> Option<&str> {
    v.and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && !s.chars().any(|c| c.is_whitespace() || c.is_control()))
}

/// `<handle> <paneKey> <worktreeId>` when all three are set and well formed; else none (R2.2).
pub(crate) fn claim(env: &Env) -> Option<Box<str>> {
    let h = set(env.orca_terminal_handle.as_ref())?;
    let p = set(env.orca_pane_key.as_ref())?;
    let w = set(env.orca_worktree_id.as_ref())?;
    Some(format!("{h} {p} {w}").into())
}

pub(crate) fn agent(env: &Env) -> Option<Box<str>> {
    let a = set(env.pernix_agent.as_ref())?;
    let m = set(env.pernix_model.as_ref())?;
    Some(format!("{a} {m}").into())
}

// ---- helpers ----

fn json<T: Serialize>(v: &T) -> Vec<u8> {
    // shortcut: these wire types have no fallible serialize path; an error would send an empty body the daemon rejects.
    serde_json::to_vec(v).unwrap_or_default()
}

fn fill(at: &str, hole: Hole) -> Fill {
    Fill {
        at: at.into(),
        hole,
    }
}

/// `settings form-help` and `settings help-chats`: a read (plus the state read, when `state` is
/// set) or a set of the entry.
fn help_setting(
    p: &mut Plan,
    a: &cli::AiHelpArgs,
    read: (&'static str, &'static str),
    set: (&'static str, &'static str),
    state: Option<(&'static str, &'static str)>,
    shape: Shape,
) -> Result<(), Usage> {
    if a.quote.is_some() && a.agent.is_none() && !a.unset {
        return Err(usage("--quote needs --agent or --unset"));
    }
    if a.agent.is_none() && !a.unset {
        // Both reads: the run.rs reader joins them into one line.
        p.steps.push(Step::Read(Route::new(read, None)));
        if let Some(state) = state {
            p.steps.push(Step::Read(Route::new(state, None)));
        }
    } else {
        let body = SetAiHelp {
            entry: a.agent.map(|agent| RoleAgent {
                agent,
                model: a.model,
                effort: a.effort,
            }),
            quote: opt("--quote", check_quote, a.quote.as_ref())?,
        };
        p.steps.push(mutate(set, None, &body, vec![]));
    }
    p.shape = shape;
    Ok(())
}

fn mutate<T: Serialize>(
    route: (&'static str, &'static str),
    id: Option<Ref>,
    body: &T,
    holes: Vec<Fill>,
) -> Step {
    Step::Mutate {
        route: Route::new(route, id),
        body: BodyT {
            json: json(body),
            holes,
        },
    }
}

fn empty(route: (&'static str, &'static str)) -> Step {
    Step::Mutate {
        route: Route::new(route, None),
        body: BodyT {
            json: Vec::new(),
            holes: Vec::new(),
        },
    }
}

fn command_on(id: Ref, kind: &CommandKind, holes: Vec<Fill>) -> Step {
    mutate(forms::COMMANDS, Some(id), kind, holes)
}

fn command(id: ItemId, kind: &CommandKind, holes: Vec<Fill>) -> Step {
    command_on(Ref::Id(id), kind, holes)
}

fn read_item(id: ItemId) -> Step {
    Step::Read(Route::new(forms::ITEM, Some(Ref::Id(id))))
}

/// GitHub login shape, as the daemon checks it: `[A-Za-z0-9-]{1,39}`, no leading or trailing `-`.
fn check_login<'a>(flag: &str, s: &'a str) -> Result<&'a str, Usage> {
    let ok = (1..=39).contains(&s.len())
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-');
    if ok {
        Ok(s)
    } else {
        Err(usage(format!(
            "invalid value for '{flag}': {s:?} is not a GitHub login"
        )))
    }
}

fn text_err(flag: &str, e: TextError) -> Usage {
    usage(format!("invalid value for '{flag}': {e:?}"))
}

fn check<'a>(
    flag: &str,
    f: fn(&str) -> Result<&str, TextError>,
    s: &'a str,
) -> Result<&'a str, Usage> {
    f(s).map_err(|e| text_err(flag, e))
}

fn opt(
    flag: &str,
    f: fn(&str) -> Result<&str, TextError>,
    s: Option<&String>,
) -> Result<Option<Box<str>>, Usage> {
    s.map(|s| check(flag, f, s).map(Into::into)).transpose()
}

/// Upload step for `path` plus a placeholder `NewAttachment` and its [`Hole::Staged`] at `at`.
fn staged(
    p: &mut Plan,
    item: Ref,
    path: &Path,
    image: bool,
    at: &str,
) -> Result<(NewAttachment, Fill), Usage> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| usage(format!("no UTF-8 file name in {}", path.display())))?;
    check("file name", check_file_name, name)?;
    let n = p
        .steps
        .iter()
        .filter(|s| matches!(s, Step::Upload { .. }))
        .count();
    let n = u8::try_from(n).map_err(|_| usage("too many files"))?;
    p.steps.push(Step::Upload {
        item,
        path: path.to_owned(),
        image,
    });
    let placeholder = NewAttachment {
        name: name.into(),
        media: MediaType::Other("".into()),
        size: 0,
        hash: ContentHash([0; 32]),
        lines: None,
    };
    Ok((placeholder, fill(at, Hole::Staged(n))))
}

/// `<file>` + `--version`: `--version` wins, `at_…` as is, else by name after one item read.
fn file_ref(p: &mut Plan, id: ItemId, file: &str, version: Option<AttachmentId>, md: bool) {
    let pick = match version.or_else(|| AttachmentId::parse(file).ok()) {
        Some(at) => Pick::Id(at),
        None => {
            p.steps.push(read_item(id));
            Pick::Name(file.into())
        }
    };
    p.file = Some(FileRef { pick, markdown: md });
}

/// Percent-encodes every byte outside the URL unreserved set (query values).
pub(crate) fn pct(s: &str) -> String {
    use std::fmt::Write as _;
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            o.push(char::from(b));
        } else {
            let _ = write!(o, "%{b:02X}");
        }
    }
    o
}

const AT0: AttachmentId = AttachmentId::from_raw([0; 5]);

// ---- groups ----

fn item(p: &mut Plan, i: &cli::Item, global: &Global) -> Result<(), Usage> {
    use cli::Item as I;
    match i {
        I::Create(c) => create(p, c)?,
        I::List(l) => {
            let mut q = Vec::new();
            if let Some(v) = &l.project {
                q.push(format!("project={}", v.as_str()));
            }
            if let Some(v) = &l.repo {
                q.push(format!("repo={}", v.as_str()));
            }
            if let Some(t) = &l.text {
                let mut s = Route::new(forms::SEARCH, None);
                let mut sq = q.clone();
                sq.push(format!("text={}", pct(t)));
                s.query = Some(sq.join("&").into());
                p.steps.push(Step::Read(s));
            }
            let mut r = Route::new(forms::BOARD, None);
            r.query = (!q.is_empty()).then(|| q.join("&").into());
            p.steps.push(Step::Read(r));
            p.shape = Shape::Board;
        }
        I::Show(s) => {
            p.steps.push(read_item(s.id));
            p.html = s.html;
            p.shape = Shape::Item;
        }
        I::Seal(s) => {
            p.steps
                .push(Step::Read(Route::new(forms::SEAL, Some(Ref::Id(s.id)))));
            p.shape = Shape::Seal;
        }
        I::Restore(s) => {
            p.steps.push(Step::Mutate {
                route: Route::new(forms::RESTORE, Some(Ref::Id(s.id))),
                body: BodyT {
                    json: Vec::new(),
                    holes: Vec::new(),
                },
            });
            p.shape = Shape::Restore;
        }
        I::Path(s) => {
            p.steps.push(Step::Read(Route::new(
                forms::ITEM_PATH,
                Some(Ref::Id(s.id)),
            )));
            p.shape = Shape::Other;
        }
        I::Move(m) => {
            let kind = CommandKind::Move(MoveArgs {
                to: m.to,
                reason: opt("--reason", check_reason, m.reason.as_ref())?,
                quote: opt("--quote", check_quote, m.quote.as_ref())?,
                superseded_by: m.superseded_by,
                pr: m.pr,
            });
            p.steps.push(command(m.id, &kind, vec![]));
            p.shape = Shape::Move(m.id);
        }
        I::Start(s) => {
            let cap = crate::start::capacity_reason(s)
                .map(|(flag, r)| check(flag, check_reason, r).map(Into::into))
                .transpose()?;
            if !s.human {
                p.shape = Shape::Start(s.id);
            }
            let cause = opt("--cause", check_reason, s.cause.as_ref())?;
            // The human's words name the start: the foreman's `--human` assignment, or the
            // one-start choice of `--use-agent`, whose history line is written here too.
            let quote = opt("--quote", check_quote, s.quote.as_ref())?;
            if quote.is_some() && !s.human && s.use_agent.is_none() {
                return Err(usage("--quote needs --human or --use-agent"));
            }
            let (human_quote, once_quote) = if s.human {
                (quote, None)
            } else {
                (None, quote)
            };
            let once = s.use_agent.map(|agent| OnceAgent {
                entry: RoleAgent {
                    agent,
                    model: s.use_model,
                    effort: s.use_effort,
                },
                quote: once_quote,
            });
            // The record and its history line name one agent and model; no model is `default`.
            if let Some(e) = once.as_ref().map(|o| &o.entry) {
                let agent = e.agent.as_str();
                let model = e.model.as_ref().map_or("default", |m| m.as_str());
                let differs = |flag: &str, given: Option<&str>, used: &str| match given {
                    Some(g) if g != used => Err(usage(format!(
                        "{flag} {g} contradicts the --use-agent choice: expected {flag} {used}"
                    ))),
                    _ => Ok(()),
                };
                differs("--agent", s.agent.as_ref().map(|a| a.as_str()), agent)?;
                differs("--model", s.model.as_ref().map(|m| m.as_str()), model)?;
            }
            let retry = (s.worktree.is_none() && s.agent.is_none() && s.model.is_none())
                .then_some((s.dispatch, s.task, s.handle));
            if let Some((Some(dispatch), Some(task), Some(terminal))) = retry {
                // Record phase of the start route (D8 retry form): the daemon resolves the
                // worktree, agent and model; same key as the first record, so it replays.
                let key = crate::start::record_key(&dispatch)
                    .ok_or_else(|| usage("invalid value for '--dispatch'"))?;
                let req = StartFlowRequest {
                    key,
                    capacity_override: cap,
                    restart_cause: cause,
                    once,
                    phase: StartPhase::Record {
                        lease: None,
                        receipt: StartReceipt {
                            dispatch,
                            task,
                            terminal,
                            state: "unknown".into(),
                            role: None,
                            created_worktree: None,
                        },
                    },
                };
                p.steps
                    .push(mutate(forms::START, Some(Ref::Id(s.id)), &req, vec![]));
                return Ok(());
            }
            if crate::start::spawns(s) {
                // `lib::run` hands the start flow to `start::run` before planning.
                return Err(usage("item start: the start flow is not a request form"));
            }
            let assignee = if s.human {
                StartAssignee::Human
            } else {
                let miss = |f: &str| usage(format!("item start needs --human or {f}"));
                let worktree = s.worktree.as_deref().ok_or_else(|| miss("--worktree"))?;
                let start = AssignmentStart {
                    dispatch: s.dispatch.ok_or_else(|| miss("--dispatch"))?,
                    task: s.task.ok_or_else(|| miss("--task"))?,
                    worktree: check("--worktree", check_worktree_path, worktree)?.into(),
                    actor: AgentActor {
                        handle: s.handle.ok_or_else(|| miss("--handle"))?,
                        agent: s.agent.ok_or_else(|| miss("--agent"))?,
                        model: Some(s.model.ok_or_else(|| miss("--model"))?),
                        // A dispatched worker is never the foreman (R4.6).
                        foreman: false,
                    },
                    once: once.map(Box::new),
                };
                if let Some(cause) = cause {
                    let kind = CommandKind::Restart(RestartArgs { cause, start });
                    p.steps.push(command(s.id, &kind, vec![]));
                    return Ok(());
                }
                StartAssignee::Agent(start)
            };
            let kind = CommandKind::Start(StartArgs {
                assignee,
                capacity_override: cap,
                quote: human_quote,
            });
            p.steps.push(command(s.id, &kind, vec![]));
        }
        I::RequestStart(r) => p
            .steps
            .push(command(r.id, &CommandKind::RequestStart, vec![])),
        I::CancelStart(c) => {
            let reason = opt("--reason", check_reason, c.reason.as_ref())?;
            p.steps.push(command(
                c.id,
                &CommandKind::CancelStartRequest { reason },
                vec![],
            ));
        }
        I::Wait(w) => {
            let kind = CommandKind::Wait {
                what: w.for_.as_str().into(),
                until: w.until,
            };
            p.steps.push(command(w.id, &kind, vec![]));
        }
        I::Override(o) => {
            let reason = check("--reason", check_reason, &o.reason)?.into();
            p.steps
                .push(command(o.id, &CommandKind::Override { reason }, vec![]));
        }
        I::Edit(e) => edit(p, e)?,
        I::Dep(cli::Dep::Add(d)) => {
            let kind = CommandKind::AddDependency {
                target: d.target,
                until: d.until,
            };
            p.steps.push(command(d.id, &kind, vec![]));
        }
        I::Dep(cli::Dep::Rm(d)) => {
            let kind = CommandKind::RemoveDependency { target: d.target };
            p.steps.push(command(d.id, &kind, vec![]));
        }
        I::Skips(s) => {
            let kind = CommandKind::SetSkips {
                skips: s.skip,
                reason: check("--reason", check_reason, &s.reason)?.into(),
            };
            p.steps.push(command(s.id, &kind, vec![]));
        }
        I::Qa(q) => {
            let kind = CommandKind::DeclareQa { needs: q.needs };
            p.steps.push(command(q.id, &kind, vec![]));
        }
        I::AutoApprove(a) => {
            let kind = CommandKind::SetAutoApprove { set: a.docs };
            p.steps.push(command(a.id, &kind, vec![]));
        }
        I::AutoMerge(t) => {
            let kind = CommandKind::SetAutoMerge { on: t.on };
            p.steps.push(command(t.id, &kind, vec![]));
        }
        I::Attach(a) => {
            let (file, f) = staged(p, Ref::Id(a.id), &a.path, false, "")?;
            p.steps
                .push(command(a.id, &CommandKind::AddAttachment(file), vec![f]));
        }
        I::Upload(u) => {
            p.steps.push(Step::Upload {
                item: Ref::Id(u.id),
                path: u.path.clone(),
                image: false,
            });
            p.shape = Shape::Staged;
        }
        I::Download(d) => {
            if global.json {
                return Err(usage("item download writes bytes: --json is not allowed"));
            }
            let f = &d.file;
            file_ref(p, f.id, &f.file, f.version, false);
            p.steps.push(Step::Read(Route::new(
                forms::ATTACHMENT,
                Some(Ref::Id(f.id)),
            )));
            p.output.clone_from(&d.output);
            p.shape = Shape::Other;
        }
        I::Render(f) => {
            file_ref(p, f.id, &f.file, f.version, true);
            p.steps
                .push(Step::Read(Route::new(forms::RENDERED, Some(Ref::Id(f.id)))));
            p.shape = Shape::Html;
        }
        I::Notes(n) => {
            let f = &n.file;
            let route = match &f.file {
                Some(file) => {
                    file_ref(p, f.id, file, f.version, true);
                    forms::NOTES
                }
                None => forms::DESCRIPTION_NOTES,
            };
            p.steps
                .push(Step::Read(Route::new(route, Some(Ref::Id(f.id)))));
            p.html = n.html;
            p.shape = Shape::Notes;
        }
        I::Note(n) => note(p, n)?,
        I::RequestChanges(r) => {
            let f = &r.file;
            let (target, holes) = match &f.file {
                Some(file) => {
                    file_ref(p, f.id, file, f.version, true);
                    (Some(AT0), vec![fill("/target", Hole::At)])
                }
                None => (None, vec![]),
            };
            let kind = CommandKind::RequestChanges {
                target,
                note: r.note,
            };
            p.steps.push(command(f.id, &kind, holes));
        }
        I::Branch(b) => {
            let branch = check("<name>", check_branch, &b.name)?.into();
            p.steps
                .push(command(b.id, &CommandKind::RecordBranch { branch }, vec![]));
        }
        I::Pushed(s) => {
            p.steps.push(command(
                s.id,
                &CommandKind::RecordPush { sha: s.sha },
                vec![],
            ));
            if let Some(number) = s.pr {
                p.steps
                    .push(command(s.id, &CommandKind::RecordPr { number }, vec![]));
            }
        }
        I::Dispatched(d) => {
            let kind = CommandKind::RecordDispatch(AssignmentStart {
                dispatch: d.dispatch,
                task: d.task,
                worktree: check("--worktree", check_worktree_path, &d.worktree)?.into(),
                actor: AgentActor {
                    handle: d.handle,
                    agent: d.agent,
                    model: d.model,
                    // A dispatched worker is never the foreman (R4.6).
                    foreman: false,
                },
                once: None,
            });
            p.steps.push(command(d.id, &kind, vec![]));
        }
        I::Cleanup(c) => {
            let kind = CommandKind::RecordCleanup {
                fates: c.fate.clone().into(),
            };
            p.steps.push(command(c.id, &kind, vec![]));
        }
        I::End(e) => {
            let kind = CommandKind::EndAssignment {
                reason: e.reason,
                cause: opt("--cause", check_reason, e.cause.as_ref())?,
            };
            p.steps.push(command(e.id, &kind, vec![]));
        }
        I::Pause(s) => {
            let kind = CommandKind::Pause {
                sha: s.sha,
                note: opt("--note", check_body, s.note.as_ref())?,
            };
            p.steps.push(command(s.id, &kind, vec![]));
        }
        I::Resume(r) => p.steps.push(command(r.id, &CommandKind::Resume, vec![])),
        I::Ruling(r) => {
            let quote = check("--quote", check_quote, &r.quote)?.into();
            p.steps
                .push(command(r.id, &CommandKind::RecordRuling { quote }, vec![]));
        }
        I::RoleAgent(r) => {
            let kind = CommandKind::SetRoleAgent {
                role: r.set.role,
                entry: r.set.entry(),
                quote: opt("--quote", check_quote, r.set.quote.as_ref())?,
                once: false,
            };
            p.steps.push(command(r.id, &kind, vec![]));
        }
    }
    Ok(())
}

fn create(p: &mut Plan, c: &cli::Create) -> Result<(), Usage> {
    if !matches!(c.status, Status::Draft | Status::Planned) {
        return Err(usage(
            "invalid value for '--status': expected draft or planned",
        ));
    }
    if c.skip.is_empty() && c.skip_reason.is_some() {
        return Err(usage("'--skip-reason' requires '--skip'"));
    }
    let body = CreateItem {
        ty: c.ty,
        status: c.status,
        title: check("--title", check_title, &c.title)?.into(),
        description: "".into(),
        project: c.project,
        repo: c.repo,
        agent: c.agent,
        model: c.model,
        effort: c.effort,
        auto_approve: c.auto_approve,
        auto_merge: c.auto_merge,
        relates_to: c.relates_to.clone().into(),
        quote: opt("--quote", check_quote, c.quote.as_ref())?,
        deps: (!c.dep.is_empty()).then(|| c.dep.clone().into()),
        skips: (!c.skip.is_empty()).then(|| c.skip.iter().fold(Skips::NONE, |s, &x| s.with(x))),
        skips_reason: opt("--skip-reason", check_reason, c.skip_reason.as_ref())?,
        needs_qa: c.qa,
        priority: c.priority,
        size: c.size,
        category: c.category,
    };
    let holes = c
        .description_file
        .iter()
        .map(|f| fill("/description", Hole::Text(f.clone())))
        .collect();
    p.steps.push(mutate(forms::CREATE, None, &body, holes));
    for path in &c.attach {
        let (file, f) = staged(p, Ref::Created, path, false, "")?;
        p.steps.push(command_on(
            Ref::Created,
            &CommandKind::AddAttachment(file),
            vec![f],
        ));
    }
    Ok(())
}

/// One command per given group, order Title, Description, AgentModel, Effort, Type or Size,
/// Category, Priority (R5.6).
fn edit(p: &mut Plan, e: &cli::Edit) -> Result<(), Usage> {
    if let (None, None, None, None, None, None, None, None, None) = (
        &e.title,
        &e.description_file,
        &e.agent,
        &e.model,
        &e.effort,
        &e.ty,
        &e.size,
        &e.category,
        &e.priority,
    ) {
        return Err(usage(
            "item edit needs --title, --description-file, --agent, --model, --effort, --type, --size, --category or --priority",
        ));
    }
    if e.agent.is_some() != e.model.is_some() {
        // The other half is kept from the current item.
        p.steps.push(read_item(e.id));
    }
    if let Some(t) = &e.title {
        let title = check("--title", check_title, t)?.into();
        p.steps
            .push(command(e.id, &CommandKind::EditTitle { title }, vec![]));
    }
    if let Some(f) = &e.description_file {
        let kind = CommandKind::EditDescription {
            description: "".into(),
        };
        let holes = vec![fill("/description", Hole::Text(f.clone()))];
        p.steps.push(command(e.id, &kind, holes));
    }
    // With an agent or model, the effort is part of that one change, checked against the new model.
    let with_model = e.agent.is_some() || e.model.is_some();
    match (e.agent, e.model) {
        (None, None) => {}
        (agent, model) => {
            let effort = e
                .effort
                .map(|eff| eff.0.map_or(EffortEdit::Clear, EffortEdit::Set));
            let kind = CommandKind::EditAgentModel {
                agent: agent.and_then(|a| a.0),
                model: model.and_then(|m| m.0),
                effort,
            };
            let holes = match (agent, model) {
                (Some(_), None) => vec![fill("/model", Hole::Model)],
                (None, Some(_)) => vec![fill("/agent", Hole::Agent)],
                _ => vec![],
            };
            p.steps.push(command(e.id, &kind, holes));
        }
    }
    if let Some(eff) = e.effort.filter(|_| !with_model) {
        let kind = CommandKind::EditEffort { effort: eff.0 };
        p.steps.push(command(e.id, &kind, vec![]));
    }
    match (e.ty, e.size) {
        (Some(ty), size) => {
            p.steps
                .push(command(e.id, &CommandKind::EditType { ty, size }, vec![]));
        }
        (None, Some(size)) => {
            p.steps
                .push(command(e.id, &CommandKind::EditSize { size }, vec![]));
        }
        (None, None) => {}
    }
    if let Some(category) = e.category {
        p.steps.push(command(
            e.id,
            &CommandKind::EditCategory { category },
            vec![],
        ));
    }
    if let Some(priority) = e.priority {
        let quote = opt("--quote", check_quote, e.quote.as_ref())?;
        let kind = CommandKind::EditPriority { priority, quote };
        p.steps.push(command(e.id, &kind, vec![]));
    }
    Ok(())
}

fn note(p: &mut Plan, n: &cli::NoteArgs) -> Result<(), Usage> {
    let body = |b: Option<&PathBuf>, form: &str| {
        b.map(|f| fill("/body", Hole::Text(f.clone())))
            .ok_or_else(|| usage(format!("item note {form} needs --body-file")))
    };
    if n.lines.is_none()
        && (n.file.is_some() || n.version.is_some() || n.description || n.quote.is_some())
    {
        return Err(usage(
            "item note: <file>, --version, --description and --quote go with --lines only",
        ));
    }
    if let Some(lines) = n.lines {
        let b = body(n.body_file.as_ref(), "--lines")?;
        let quote = opt("--quote", check_body, n.quote.as_ref())?;
        let mut holes = vec![b];
        let target = if n.description {
            None
        } else {
            let file = n
                .file
                .as_deref()
                .ok_or_else(|| usage("item note --lines needs <file> or --description"))?;
            file_ref(p, n.id, file, n.version, true);
            holes.push(fill("/target", Hole::At));
            Some(AT0)
        };
        let kind = CommandKind::AddNote {
            target,
            lines,
            body: "".into(),
            quote,
        };
        p.steps.push(command(n.id, &kind, holes));
    } else if let Some(note) = n.edit {
        let b = body(n.body_file.as_ref(), "--edit")?;
        let kind = CommandKind::EditNote {
            note,
            body: "".into(),
        };
        p.steps.push(command(n.id, &kind, vec![b]));
    } else if let Some(note) = n.delete {
        p.steps
            .push(command(n.id, &CommandKind::DeleteNote { note }, vec![]));
    } else {
        return Err(usage("item note needs --lines, --edit or --delete"));
    }
    Ok(())
}

/// Post inputs; images upload first, their holes under `prefix` (`""` or `/post`).
fn post(
    p: &mut Plan,
    id: ItemId,
    a: &cli::PostArgs,
    prefix: &str,
) -> Result<(NewPost, Vec<Fill>), Usage> {
    let mut holes = Vec::new();
    let mut images = Vec::with_capacity(a.image.len());
    for (i, path) in a.image.iter().enumerate() {
        let (img, f) = staged(p, Ref::Id(id), path, true, &format!("{prefix}/images/{i}"))?;
        images.push(img);
        holes.push(f);
    }
    if let Some(f) = &a.body_file {
        holes.push(fill(&format!("{prefix}/body"), Hole::Text(f.clone())));
    }
    let post = NewPost {
        body: a.body.as_deref().unwrap_or("").into(),
        needs_reply: a.reply.needs_reply,
        images: images.into(),
        cites: a.cite.clone().into(),
        title: None,
    };
    Ok((post, holes))
}

/// `check_title` plus no control chars (api-gaps-2 DD2).
fn thread_title(s: &str) -> Result<&str, TextError> {
    let t = check_title(s)?;
    if t.chars().any(char::is_control) {
        return Err(TextError::Shape {
            field: TextField::Title,
        });
    }
    Ok(t)
}

fn thread(p: &mut Plan, t: &cli::Thread) -> Result<(), Usage> {
    use cli::Thread as T;
    match t {
        T::Open(o) => {
            let (mut post, holes) = post(p, o.id, &o.post, "")?;
            post.title = opt("--title", thread_title, o.title.as_ref())?;
            p.steps
                .push(command(o.id, &CommandKind::OpenThread(post), holes));
        }
        T::Reply(r) => {
            let (post, holes) = post(p, r.id, &r.post, "/post")?;
            let kind = CommandKind::Reply {
                thread: r.thread,
                post,
            };
            p.steps.push(command(r.id, &kind, holes));
        }
        T::Resolve(r) => {
            let kind = CommandKind::ResolveThread {
                thread: r.thread,
                note: opt("--note", check_body, r.note.as_ref())?,
            };
            p.steps.push(command(r.id, &kind, vec![]));
        }
        T::Reopen(r) => {
            let kind = CommandKind::ReopenThread { thread: r.thread };
            p.steps.push(command(r.id, &kind, vec![]));
        }
        T::Read(r) => {
            let mut route = Route::new(forms::READ, Some(Ref::Id(r.id)));
            route.thread = Some(r.thread);
            let body = MarkRead { up_to: r.up_to };
            p.steps.push(Step::Mutate {
                route,
                body: BodyT {
                    json: json(&body),
                    holes: Vec::new(),
                },
            });
            p.shape = Shape::ReadMark;
        }
    }
    Ok(())
}

/// `--body` text, or `--body-file` as a hole read at run time (`/text`).
fn message_text(b: &cli::MessageBody) -> (String, Vec<Fill>) {
    let holes = b
        .body_file
        .iter()
        .map(|f| fill("/text", Hole::Text(f.clone())))
        .collect();
    (b.body.clone().unwrap_or_default(), holes)
}

/// A message step: the route's `{id}` is the message id.
fn message_step(route: (&'static str, &'static str), id: MessageId, body: BodyT) -> Step {
    Step::Mutate {
        route: Route::new(route, Some(Ref::Message(id))),
        body,
    }
}

fn message(p: &mut Plan, m: &cli::Message) {
    use cli::Message as M;
    match m {
        M::List => {
            p.steps.push(Step::Read(Route::new(forms::MESSAGES, None)));
            p.shape = Shape::MessageList;
        }
        M::Show(r) => {
            p.steps.push(Step::Read(Route::new(
                forms::MESSAGE,
                Some(Ref::Message(r.id)),
            )));
            p.shape = Shape::MessageShow;
        }
        M::Ask(a) => {
            let (text, holes) = message_text(&a.text);
            let body = BodyT {
                json: json(&AskMessage { text }),
                holes,
            };
            p.steps.push(message_step(forms::MESSAGE_ASK, a.id, body));
            p.shape = Shape::MessageAsk;
        }
        M::Finish(f) => {
            let (text, holes) = message_text(&f.text);
            let body = BodyT {
                json: json(&FinishMessage {
                    text,
                    items: f.items.clone(),
                }),
                holes,
            };
            p.steps
                .push(message_step(forms::MESSAGE_FINISH, f.id, body));
            p.shape = Shape::MessageFinish;
        }
    }
}

fn doc(p: &mut Plan, d: &cli::Doc) -> Result<(), Usage> {
    use cli::Doc as D;
    match d {
        D::Upload(u) => {
            let (file, f) = staged(p, Ref::Id(u.id), &u.path, false, "/file")?;
            let kind = CommandKind::UploadDoc {
                doc: u.doc,
                file,
                cases: None,
            };
            p.steps.push(command(u.id, &kind, vec![f]));
        }
        D::Submit(s) => {
            p.steps.push(command(
                s.id,
                &CommandKind::SubmitDoc { doc: s.doc },
                vec![],
            ));
            p.shape = Shape::Submit;
        }
        D::Decide(d) => {
            let kind = CommandKind::DecideDoc {
                doc: d.doc,
                fits: d.fits,
                reason: d.reason.clone().unwrap_or_default().into(),
            };
            p.steps.push(command(d.id, &kind, vec![]));
        }
        D::Approve(a) => {
            // P5 `Via` consistency: claim-less callers approve as `cli` (R6.3).
            let via = match (&p.terminal, a.via) {
                (None, _) => Via::Cli, // `--via` is ignored without a claim
                (Some(_), Some(v @ (Via::Verbal | Via::AutoApprove))) => v,
                (Some(_), Some(_)) => {
                    return Err(usage(
                        "invalid value for '--via': expected verbal or auto-approve",
                    ));
                }
                (Some(_), None) => {
                    return Err(usage(
                        "doc approve inside an Orca terminal needs --via verbal|auto-approve",
                    ));
                }
            };
            let mut holes = vec![];
            let hash = match a.hash {
                Some(h) => h,
                None => {
                    p.steps.push(read_item(a.id));
                    holes.push(fill("/hash", Hole::DocHash(a.doc)));
                    ContentHash([0; 32])
                }
            };
            let kind = CommandKind::ApproveDoc {
                doc: a.doc,
                hash,
                via,
                quote: opt("--quote", check_quote, a.quote.as_ref())?,
            };
            p.steps.push(command(a.id, &kind, holes));
        }
    }
    Ok(())
}

fn qa(p: &mut Plan, q: &cli::Qa) -> Result<(), Usage> {
    use cli::Qa as Q;
    match q {
        Q::Run(r) => {
            let mut cases = r
                .cases
                .iter()
                .map(|c| case(c))
                .collect::<Result<Vec<_>, _>>()?;
            for w in &r.waives {
                let (name, waiver) = waive(w)?;
                let c = cases
                    .iter_mut()
                    .find(|c| *c.case == *name)
                    .ok_or_else(|| usage(format!("--waive {name}: no --case {name}")))?;
                c.waiver = Some(waiver);
            }
            let (report, f) = staged(p, Ref::Id(r.id), &r.path, false, "/report")?;
            let kind = CommandKind::RecordRun {
                report,
                head: r.head,
                cases: cases.into(),
            };
            p.steps.push(command(r.id, &kind, vec![f]));
        }
        Q::Waive(w) => {
            let (run, holes) = match w.run {
                cli::RunRef::Index(n) => (n, vec![]),
                cli::RunRef::Attachment(a) => {
                    p.steps.push(read_item(w.id));
                    (0, vec![fill("/run", Hole::Run(a))])
                }
            };
            let kind = CommandKind::WaiveCase {
                run,
                case: w.case.as_str().into(),
                waiver: Waiver {
                    reason: check("--reason", check_reason, &w.reason)?.into(),
                    follow_up: w.follow_up,
                },
            };
            p.steps.push(command(w.id, &kind, holes));
        }
    }
    Ok(())
}

/// `NAME=pass|blocked|fail:code|fail:case|fail:env`.
fn case(s: &str) -> Result<CaseResult, Usage> {
    let bad = |m: String| usage(format!("invalid value '{s}' for '--case': {m}"));
    let (name, outcome) = s
        .split_once('=')
        .ok_or_else(|| bad("expected NAME=OUTCOME".into()))?;
    if name.is_empty() {
        return Err(bad("empty NAME".into()));
    }
    Ok(CaseResult {
        case: name.into(),
        outcome: cli::de::<CaseOutcome>(outcome).map_err(bad)?,
        waiver: None,
    })
}

/// `NAME=FOLLOWUP:REASON`.
fn waive(s: &str) -> Result<(&str, Waiver), Usage> {
    let bad = |m: &str| usage(format!("invalid value '{s}' for '--waive': {m}"));
    let (name, rest) = s
        .split_once('=')
        .ok_or_else(|| bad("expected NAME=FOLLOWUP:REASON"))?;
    let (follow, reason) = rest
        .split_once(':')
        .ok_or_else(|| bad("expected NAME=FOLLOWUP:REASON"))?;
    let follow_up = ItemId::parse(follow).map_err(|_| bad("FOLLOWUP is not an item id"))?;
    let reason = check("--waive", check_reason, reason)?.into();
    Ok((name, Waiver { reason, follow_up }))
}

fn pr_cmd(p: &mut Plan, pr: &cli::Pr) {
    use cli::Pr as P;
    let (id, kind) = match pr {
        P::GrantMerge(i) => (i.id, CommandKind::GrantMerge),
        P::RevokeMerge(i) => (i.id, CommandKind::RevokeMerge),
        P::Ci(c) => (
            c.id,
            CommandKind::RecordCi {
                head: c.head,
                ci: c.ci,
                checks: None,
                run_url: None,
            },
        ),
        P::Conflict(t) => (t.id, CommandKind::RecordConflict { conflict: t.on }),
        P::Merged(s) => (s.id, CommandKind::RecordMerged { sha: s.sha }),
        P::Verdict(v) => (v.id, CommandKind::RecordVerdict { verdict: v.verdict }),
        P::Merge(i) => {
            p.shape = Shape::MergeRequested;
            (i.id, CommandKind::RequestMerge)
        }
        P::MergeRefused(m) => (
            m.id,
            CommandKind::RecordMergeRefused {
                head: m.head,
                message: m.message.as_str().into(),
            },
        ),
    };
    p.steps.push(command(id, &kind, vec![]));
}

fn repo(p: &mut Plan, r: &cli::Repo) -> Result<(), Usage> {
    use cli::Repo as R;
    p.shape = Shape::Other;
    match r {
        R::Push(x) => {
            let body = PushPolicyRequest {
                repo: x.repo,
                on: x.on,
            };
            p.steps
                .push(mutate(forms::PUSH_POLICY, None, &body, vec![]));
        }
        R::Sync(x) => {
            let body = RepoRequest { repo: x.repo };
            p.steps.push(mutate(forms::SYNC, None, &body, vec![]));
        }
        R::Login(x) => {
            let holes = match &x.login {
                Some(_) => vec![],
                None => {
                    // The row's clone path feeds `login::resolve` (R12.2).
                    p.steps.push(Step::Read(Route::new(forms::SYSTEM, None)));
                    vec![fill("/login", Hole::Login)]
                }
            };
            let body = LoginRequest {
                repo: x.repo,
                login: match &x.login {
                    Some(l) => check_login("--login", l)?.into(),
                    None => "".into(),
                },
                machine: x.machine.as_deref().map(Into::into),
            };
            p.steps.push(mutate(forms::LOGIN, None, &body, holes));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Stop, parse};
    use crate::forms::FORMS;
    use pernix_model::wire::CmdTag;

    const ID: &str = "it_0123456789";
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    const MSG: &str = "ms_0123456789";

    /// Sample args per tagged `FORMS` row, keyed by words + group (R4.6).
    fn sample(words: &[&str], group: Option<&str>) -> Option<Vec<String>> {
        let hash = format!("sha256:{}", "ab".repeat(32));
        let s: Vec<&str> = match (words, group) {
            (["item", "create"], _) => vec![
                "--type",
                "spec",
                "--title",
                "T",
                "--project",
                "p",
                "--repo",
                "r",
            ],
            (["item", "move"], _) => vec![ID, "--to", "in-progress", "--reason", "go"],
            (["item", "start"], Some("restart")) => vec![
                ID,
                "--dispatch",
                "ctx_000000000002",
                "--task",
                "task_000000000002",
                "--worktree",
                "/tmp/wt2",
                "--handle",
                "term_a1",
                "--agent",
                "claude",
                "--model",
                "opus-5.5",
                "--restart",
                "--cause",
                "terminal gone",
            ],
            (["item", "start"], _) => vec![ID, "--human"],
            (["item", "override"], _) => vec![ID, "--reason", "r"],
            (["spec", "event", "override"], _) => vec!["--coord", "2.1", "--reason", "r"],
            (["item", "request-start"], _) => vec![ID],
            (["item", "cancel-start"], _) => vec![ID, "--reason", "r"],
            (["item", "edit"], Some("title")) => vec![ID, "--title", "New"],
            (["item", "edit"], Some("description")) => vec![ID, "--description-file", "d.md"],
            (["item", "edit"], Some("agent-model")) => {
                vec![ID, "--agent", "claude", "--model", "none"]
            }
            (["item", "edit"], Some("effort")) => vec![ID, "--effort", "high"],
            (["item", "edit"], Some("type")) => vec![ID, "--type", "task"],
            (["item", "edit"], Some("priority")) => vec![ID, "--priority", "high"],
            (["item", "edit"], Some("size")) => vec![ID, "--size", "tiny"],
            (["item", "edit"], Some("category")) => vec![ID, "--category", "bug"],
            (["item", "dep", _], _) => vec![ID, "it_abcdefabcd"],
            (["item", "skips"], _) => vec![ID, "--skip", "qa,pr", "--reason", "r"],
            (["item", "qa"], _) => vec![ID, "yes"],
            (["spike", "report"], _) => vec![ID, "r.md"],
            (["spike", "accept"], _) => vec![ID, "--no-follow-up", "r"],
            (["item", "auto-approve"], _) => vec![ID, "design"],
            (["item", "auto-merge"], _) => vec![ID, "on"],
            (["pr", "grant-merge" | "revoke-merge" | "merge"], _) => vec![ID],
            (["pr", "merge-refused"], _) => vec![ID, "--head", SHA, "--message", "m"],
            (["item", "attach"], _) => vec![ID, "a.png"],
            (["doc", "upload"], _) => vec![ID, "design", "design.md"],
            (["doc", "submit"], _) => vec![ID, "tasks"],
            (["doc", "approve"], _) => vec![ID, "requirements", "--hash", &hash],
            (["doc", "decide"], _) => vec![ID, "design", "--fits", "--reason", "r"],
            (["item", "wait"], _) => {
                vec![ID, "--for", "foreman", "--until", "2026-12-30T15:00:00Z"]
            }
            (["item", "note"], Some("lines")) => {
                vec![ID, "design.md", "--lines", "3-4", "--body-file", "b.md"]
            }
            (["item", "note"], Some("edit")) => {
                vec![ID, "--edit", "nt_0123456789", "--body-file", "b.md"]
            }
            (["item", "note"], Some("delete")) => vec![ID, "--delete", "nt_0123456789"],
            (["item", "request-changes"], _) => vec![ID, "at_0123456789"],
            (["thread", "open"], _) => vec![ID, "--body", "hi", "--no-reply"],
            (["thread", "reply"], _) => vec![ID, "th_0123456789", "--body", "hi", "--no-reply"],
            (["thread", "resolve" | "reopen"], _) => vec![ID, "th_0123456789"],
            (["item", "branch"], _) => vec![ID, "feat/x"],
            (["item", "pushed"], Some("pr")) => vec![ID, SHA, "--pr", "7"],
            (["item", "pushed"] | ["pr", "merged"], _) => vec![ID, SHA],
            (["item", "dispatched"], _) => vec![
                ID,
                "--dispatch",
                "ctx_000000000003",
                "--task",
                "task_000000000003",
                "--worktree",
                "/tmp/wt3",
                "--handle",
                "term_a1",
                "--agent",
                "claude",
            ],
            (["review", "record"], _) => {
                vec![ID, "r.md", "--verdict", "pass", "--head", SHA]
            }
            (["qa", "run"], _) => vec![ID, "run.md", "--head", SHA, "--case", "a=pass"],
            (["qa", "waive"], _) => vec![
                ID,
                "--run",
                "0",
                "--case",
                "a",
                "--follow-up",
                "it_abcdefabcd",
                "--reason",
                "r",
            ],
            (["pr", "ci"], _) => vec![ID, "--head", SHA, "--ci", "red:own"],
            (["pr", "conflict"], _) => vec![ID, "off"],
            (["pr", "verdict"], _) => vec![ID, "approved"],
            (["item", "cleanup"], _) => vec![ID, "--fate", "removed", "--fate", "kept:dirty"],
            (["item", "end"], _) => vec![ID, "--reason", "done"],
            (["item", "pause"], _) => vec![ID, "--sha", SHA, "--note", "n"],
            (["item", "resume"], _) => vec![ID],
            (["item", "ruling"], _) => vec![ID, "--quote", "q"],
            (["item", "role-agent"], _) => vec![ID, "qa", "--agent", "claude"],
            (["message", "list"], _) => vec![],
            (["message", "show"], _) => vec![MSG],
            (["message", "ask"], _) => vec![MSG, "--body", "Which page?"],
            (["message", "finish"], _) => vec![MSG, "--body", "Done.", "--item", ID],
            _ => return None,
        };
        Some(s.into_iter().map(str::to_owned).collect())
    }

    fn argv(a: &[&str]) -> Vec<OsString> {
        std::iter::once("pernix")
            .chain(a.iter().copied())
            .map(OsString::from)
            .collect()
    }

    fn plan_of(a: &[&str], env: &Env) -> Result<Plan, Usage> {
        match parse(argv(a)) {
            Ok(c) => plan(&c.cmd, &c.global, env),
            Err(Stop::Usage(u)) => Err(u),
            Err(Stop::Help(h)) => panic!("help for {a:?}: {h}"),
        }
    }

    fn ok(a: &[&str]) -> Plan {
        plan_of(a, &Env::default()).unwrap_or_else(|u| panic!("{a:?}: {u:?}"))
    }

    fn kind(body: &BodyT) -> Option<String> {
        let v: serde_json::Value = serde_json::from_slice(&body.json).ok()?;
        v.get("kind")?.as_str().map(str::to_owned)
    }

    fn mutations(p: &Plan) -> Vec<(&Route, &BodyT)> {
        p.steps
            .iter()
            .filter_map(|s| match s {
                Step::Mutate { route, body } => Some((route, body)),
                _ => None,
            })
            .collect()
    }

    /// Words then sample args; `spec event <id> <event>` takes the id before its event word.
    fn form_argv<'a>(words: &[&'a str], args: &'a [String]) -> Vec<&'a str> {
        let mut a: Vec<&str> = words.to_vec();
        if words.starts_with(&["spec", "event"]) {
            a.insert(2, ID);
        }
        a.extend(args.iter().map(String::as_str));
        a
    }

    #[test]
    fn every_tagged_form_plans_its_tag() {
        for form in FORMS {
            let Some(tag) = form.tag else { continue };
            let args = sample(form.words, form.group)
                .unwrap_or_else(|| panic!("no sample for {:?} {:?}", form.words, form.group));
            let a = form_argv(form.words, &args);
            let p = ok(&a);
            let want = serde_json::to_value(tag).unwrap();
            let hit = mutations(&p).into_iter().any(|(route, body)| {
                if tag == CmdTag::Create {
                    route.path == "/api/items" && route.method == "POST" && route.id.is_none()
                } else {
                    route.path == "/api/items/{id}/commands"
                        && route.method == "POST"
                        && route.id == Some(Ref::Id(ItemId::parse(ID).unwrap()))
                        && kind(body).as_deref() == want.as_str()
                }
            });
            assert!(hit, "{tag:?}: no Mutate with kind {want} in {:?}", p.steps);
        }
    }

    #[test]
    fn bodies_decode_as_wire_types() {
        // The placeholder bodies are real `CommandKind`s, so the daemon parser accepts them.
        for form in FORMS
            .iter()
            .filter(|f| f.tag.is_some_and(|t| t != CmdTag::Create))
        {
            let args = sample(form.words, form.group).unwrap();
            let a = form_argv(form.words, &args);
            for (route, body) in mutations(&ok(&a)) {
                if route.path == forms::COMMANDS.1 {
                    serde_json::from_slice::<CommandKind>(&body.json)
                        .unwrap_or_else(|e| panic!("{a:?}: {e}"));
                }
            }
        }
        let p = ok(&[
            "item",
            "create",
            "--type",
            "spec",
            "--title",
            "T",
            "--project",
            "p",
            "--repo",
            "r",
        ]);
        let (_, body) = mutations(&p)[0];
        let c: CreateItem = serde_json::from_slice(&body.json).unwrap();
        assert_eq!(c.status, Status::Draft);
        assert_eq!((c.deps, c.skips, c.skips_reason), (None, None, None));
    }

    #[test]
    fn create_deps_and_skips_reach_the_body() {
        use pernix_model::{NewDependency, Stage, Until};
        let base = ["item", "create", "--type", "task", "--title", "T"];
        let mut a = base.to_vec();
        a.extend(["--project", "p", "--repo", "r", "--dep", ID, "--dep"]);
        let second = "it_3f9a01c2d4:merge";
        a.extend([
            second,
            "--skip",
            "qa",
            "--skip",
            "pr",
            "--skip-reason",
            "small",
        ]);
        let p = ok(&a);
        let (_, body) = mutations(&p)[0];
        let c: CreateItem = serde_json::from_slice(&body.json).unwrap();
        let dep = |s: &str, until| NewDependency {
            target: ItemId::parse(s).unwrap(),
            until,
        };
        assert_eq!(
            c.deps.as_deref(),
            Some(&[dep(ID, Until::Start), dep("it_3f9a01c2d4", Until::Merge)][..])
        );
        let skips = Skips::NONE.with(Stage::Qa).with(Stage::Pr);
        assert_eq!(
            (c.skips, c.skips_reason.as_deref()),
            (Some(skips), Some("small"))
        );
        for bad in [
            ["--dep", "it_xyz"],
            ["--dep", "it_3f9a01c2d4:never"],
            ["--skip", "plan"],
            ["--skip-reason", "small"],
        ] {
            let mut a = base.to_vec();
            a.extend(["--project", "p", "--repo", "r"]);
            a.extend(bad);
            assert!(plan_of(&a, &Env::default()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn types_qa_and_spike_forms() {
        use pernix_model::ItemType;
        let create = |ty: &str, extra: &[&str]| {
            let mut a = vec!["item", "create", "--type", ty, "--title", "T"];
            a.extend(["--project", "p", "--repo", "r"]);
            a.extend(extra);
            plan_of(&a, &Env::default())
        };
        for (ty, want) in [
            ("spec", ItemType::Spec),
            ("task", ItemType::Task),
            ("spike", ItemType::Spike),
        ] {
            let p = create(ty, &[]).unwrap();
            let c: CreateItem = serde_json::from_slice(&mutations(&p)[0].1.json).unwrap();
            assert_eq!((c.ty, c.needs_qa), (want, None));
        }
        for (qa, want) in [("yes", true), ("no", false)] {
            let p = create("task", &["--qa", qa]).unwrap();
            let c: CreateItem = serde_json::from_slice(&mutations(&p)[0].1.json).unwrap();
            assert_eq!(c.needs_qa, Some(want));
        }
        assert!(create("task", &["--qa", "maybe"]).is_err());
        let e = create("one-off", &[]).unwrap_err();
        assert!(e.0.contains("task") && e.0.contains("spike"), "{e:?}");
        let e = plan_of(&["item", "edit", ID, "--type", "one-off"], &Env::default()).unwrap_err();
        assert!(e.0.contains("one-off is now task or spike"), "{e:?}");

        let cmd = |p: &Plan| -> CommandKind {
            let b = &mutations(p).last().unwrap().1.json;
            serde_json::from_slice::<CommandKind>(b).unwrap()
        };
        let p = ok(&["item", "qa", ID, "no"]);
        assert_eq!(cmd(&p), CommandKind::DeclareQa { needs: false });
        let p = ok(&["spike", "accept", ID]);
        assert_eq!(cmd(&p), CommandKind::AcceptSpike { no_follow_up: None });
        let p = ok(&["spike", "accept", ID, "--no-follow-up", "done"]);
        assert_eq!(
            cmd(&p),
            CommandKind::AcceptSpike {
                no_follow_up: Some("done".into())
            }
        );
        // Same shape as `review record`: upload, then the command.
        let p = ok(&["spike", "report", ID, "r.md"]);
        assert_eq!(p.steps.len(), 2);
        assert!(matches!(p.steps[0], Step::Upload { image: false, .. }));
        assert!(matches!(cmd(&p), CommandKind::RecordSpikeReport { .. }));
    }

    #[test]
    fn invalid_values_are_usage() {
        for bad in [
            &["item", "show", "it_xyz"][..],
            &["item", "move", ID, "--to", "nowhere"],
            &["item", "move", ID],
            &["item", "pushed", ID, "abc"],
            &[
                "item",
                "note",
                ID,
                "d.md",
                "--lines",
                "5-2",
                "--body-file",
                "b",
            ],
            &["item", "note", ID, "--lines", "1-2", "--body-file", "b"],
            &["item", "note", ID, "d.md"],
            &["item", "note", ID, "--edit", "nt_0123456789"],
            &[
                "item",
                "create",
                "--type",
                "spec",
                "--title",
                "T",
                "--project",
                "p",
            ],
            &[
                "item",
                "create",
                "--type",
                "spec",
                "--title",
                "T",
                "--project",
                "p",
                "--repo",
                "r",
                "--status",
                "qa",
            ],
            &[
                "item",
                "create",
                "--type",
                "x",
                "--title",
                "T",
                "--project",
                "p",
                "--repo",
                "r",
            ],
            &[
                "item",
                "create",
                "--type",
                "spec",
                "--title",
                " ",
                "--project",
                "p",
                "--repo",
                "r",
            ],
            &["item", "edit", ID],
            &["item", "edit", ID, "--effort", "X-High"],
            &["item", "start", ID],
            &["item", "start", ID, "--human", "--agent", "claude"],
            &["item", "skips", ID, "--skip", "qa,bogus", "--reason", "r"],
            &["item", "auto-merge", ID, "maybe"],
            &["item", "branch", ID, "-bad"],
            &["item", "download", ID, "a.md", "--json"],
            &["doc", "approve", ID, "design", "--hash", "sha256:zz"],
            &["pr", "ci", ID, "--head", SHA, "--ci", "red:bogus"],
            &["qa", "run", ID, "r.md", "--head", SHA, "--case", "a"],
            &[
                "qa",
                "run",
                ID,
                "r.md",
                "--head",
                SHA,
                "--case",
                "a=pass",
                "--waive",
                "b=it_0123456789:r",
            ],
            &["thread", "open", ID],
            &["thread", "reply", ID, "it_0123456789", "--body", "x"],
            &["repo", "push", "r", "yes"],
            &[
                "--key",
                "kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk",
                "item",
                "resume",
                ID,
            ],
            &["--key", "bad key", "item", "resume", ID],
        ] {
            assert!(plan_of(bad, &Env::default()).is_err(), "{bad:?} planned");
        }
    }

    #[test]
    fn key_derivation_inputs() {
        assert_eq!(step_key("abc", 1, 1).unwrap().as_str(), "abc");
        assert_eq!(step_key("abc", 2, 3).unwrap().as_str(), "abc-2");
        let base = "k".repeat(32);
        assert_eq!(step_key(&base, 999, 999).unwrap().as_str().len(), 36);
        assert!(step_key("abc", 1000, 1000).is_err());
        assert_eq!(ok(&["item", "resume", ID]).keyed(), 1);
        let p = ok(&[
            "item",
            "create",
            "--type",
            "spec",
            "--title",
            "T",
            "--project",
            "p",
            "--repo",
            "r",
            "--attach",
            "a.md",
            "--attach",
            "b.png",
        ]);
        assert_eq!(p.keyed(), 3);
        assert_eq!(ok(&["item", "show", ID]).keyed(), 0);
        assert_eq!(ok(&["open"]).keyed(), 0);
        // `--key` reaches `Global` validated; 33 chars are refused by the parser.
        let c = parse(argv(&["--key", &"k".repeat(32), "system"])).unwrap();
        assert_eq!(c.global.key.map(|k| k.len()), Some(32));
        assert!(matches!(
            parse(argv(&["--key", &"k".repeat(33), "system"])),
            Err(Stop::Usage(_))
        ));
    }

    /// p119 R5.7, R6: `qa cases` and `qa case-review` are unknown verbs; a `qa` plan is
    /// HTTP steps only (no `git cat-file`).
    #[test]
    fn qa_plans_without_case_verbs_or_git() {
        for verb in ["cases", "case-review"] {
            assert!(
                matches!(parse(argv(&["qa", verb, ID, "c.md"])), Err(Stop::Usage(_))),
                "{verb}"
            );
        }
        let p = ok(&["qa", "run", ID, "r.md", "--head", SHA, "--case", "TC1=pass"]);
        assert!(matches!(
            &p.steps[..],
            [Step::Upload { .. }, Step::Mutate { .. }]
        ));
    }

    fn env(vars: &[(&str, &str)]) -> Env {
        let get = |k: &str| {
            vars.iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| OsString::from(v))
        };
        Env {
            orca_terminal_handle: get("ORCA_TERMINAL_HANDLE"),
            orca_pane_key: get("ORCA_PANE_KEY"),
            orca_worktree_id: get("ORCA_WORKTREE_ID"),
            pernix_agent: get("PERNIX_AGENT"),
            pernix_model: get("PERNIX_MODEL"),
            ..Env::default()
        }
    }

    const CLAIM: [(&str, &str); 3] = [
        ("ORCA_TERMINAL_HANDLE", "term_ab"),
        ("ORCA_PANE_KEY", "pane-1"),
        ("ORCA_WORKTREE_ID", "wt-1"),
    ];

    #[test]
    fn claim_and_agent_headers() {
        let p = plan_of(&["system"], &env(&CLAIM)).unwrap();
        assert_eq!(p.terminal.as_deref(), Some("term_ab pane-1 wt-1"));
        assert_eq!(p.agent, None);
        for partial in [&CLAIM[..2], &CLAIM[1..]] {
            assert_eq!(plan_of(&["system"], &env(partial)).unwrap().terminal, None);
        }
        let mut blank = CLAIM;
        blank[1].1 = "";
        assert_eq!(plan_of(&["system"], &env(&blank)).unwrap().terminal, None);
        let a = [("PERNIX_AGENT", "claude"), ("PERNIX_MODEL", "opus")];
        assert_eq!(
            plan_of(&["system"], &env(&a)).unwrap().agent.as_deref(),
            Some("claude opus")
        );
        assert_eq!(plan_of(&["system"], &env(&a[..1])).unwrap().agent, None);
        // Whitespace or control bytes in any value: header omitted, never refused (F11).
        for bad in ["term ab", "term\r\nX-Evil: 1", "term\tab"] {
            let mut c = CLAIM;
            c[0].1 = bad;
            assert_eq!(
                plan_of(&["system"], &env(&c)).unwrap().terminal,
                None,
                "{bad:?}"
            );
            let a = [("PERNIX_AGENT", bad), ("PERNIX_MODEL", "opus")];
            assert_eq!(
                plan_of(&["system"], &env(&a)).unwrap().agent,
                None,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn text_flags_are_checked_locally() {
        let big = "x".repeat(65537);
        for a in [
            &["item", "pause", ID, "--note", &big][..],
            &["thread", "resolve", ID, "th_0123456789", "--note", &big],
            &["repo", "login", "r1", "--login", "bad login"],
            &["repo", "login", "r1", "--login=-alice"],
            &["repo", "login", "r1", "--login", "alice-"],
            &["logins", "set", "alice-"],
            &["logins", "set", "alice", "a_b"],
        ] {
            assert!(plan_of(a, &env(&[])).is_err(), "{a:?}");
        }
        for a in [
            &["item", "pause", ID, "--note", "n"][..],
            &["thread", "resolve", ID, "th_0123456789", "--note", "n"],
            &["repo", "login", "r1", "--login", "Alice-1"],
            &["logins", "set", "alice", "bob"],
        ] {
            assert!(plan_of(a, &env(&[])).is_ok(), "{a:?}");
        }
    }

    #[test]
    fn login_rule_matches_the_store() {
        let long = "a".repeat(39);
        let longer = "a".repeat(40);
        for s in [
            "", &long, &longer, "-a", "a-", "A-1", "a_b", "é", "a", "a--b",
        ] {
            assert_eq!(
                check_login("--login", s).is_ok(),
                pernix_store::validate_login(s).is_ok(),
                "{s:?}"
            );
        }
    }

    fn via(p: &Plan) -> String {
        let (_, body) = *mutations(p).last().unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body.json).unwrap();
        v["via"].as_str().unwrap().to_owned()
    }

    #[test]
    fn via_follows_the_claim() {
        let a = ["doc", "approve", ID, "design"];
        let p = ok(&a);
        assert_eq!(via(&p), "cli");
        // No `--hash`: one item read first, then the hole.
        assert_eq!(p.steps[0], read_item(ItemId::parse(ID).unwrap()));
        let (_, body) = mutations(&p)[0];
        assert_eq!(
            body.holes,
            vec![fill("/hash", Hole::DocHash(DocKind::Design))]
        );
        let claimed = env(&CLAIM);
        assert!(plan_of(&a, &claimed).is_err());
        let mut v = a.to_vec();
        v.extend(["--via", "verbal"]);
        // No claim: `--via` is ignored and via is cli (R6.3).
        assert_eq!(via(&plan_of(&v, &env(&[])).unwrap()), "cli");
        assert_eq!(via(&plan_of(&v, &claimed).unwrap()), "verbal");
        v[5] = "auto-approve";
        assert_eq!(via(&plan_of(&v, &claimed).unwrap()), "auto-approve");
        v[5] = "ui";
        assert!(plan_of(&v, &claimed).is_err());
        // migrate D1: `migrated` parses but is never sent from a client.
        v[5] = "migrated";
        assert!(plan_of(&v, &claimed).is_err());
    }

    #[test]
    fn composite_plans() {
        // create --attach: create, then upload + attach per file on the created id.
        let p = ok(&[
            "item",
            "create",
            "--type",
            "spec",
            "--title",
            "T",
            "--project",
            "p",
            "--repo",
            "r",
            "--description-file",
            "-",
            "--attach",
            "a.md",
            "--attach",
            "b.png",
        ]);
        assert_eq!(p.steps.len(), 5);
        let Step::Mutate { body, .. } = &p.steps[0] else {
            panic!()
        };
        assert_eq!(
            body.holes,
            vec![fill("/description", Hole::Text("-".into()))]
        );
        assert!(matches!(
            &p.steps[1],
            Step::Upload {
                item: Ref::Created,
                image: false,
                ..
            }
        ));
        let Step::Mutate { route, body } = &p.steps[4] else {
            panic!()
        };
        assert_eq!(route.id, Some(Ref::Created));
        assert_eq!(body.holes, vec![fill("", Hole::Staged(1))]);
        let v: serde_json::Value = serde_json::from_slice(&body.json).unwrap();
        assert_eq!(v["name"], "b.png");

        // thread reply with images: uploads first, holes under /post.
        let p = ok(&[
            "thread",
            "reply",
            ID,
            "th_0123456789",
            "--body-file",
            "b.md",
            "--image",
            "x.png",
            "--image",
            "y.gif",
            "--no-reply",
        ]);
        assert!(matches!(p.steps[0], Step::Upload { image: true, .. }));
        assert!(matches!(p.steps[1], Step::Upload { image: true, .. }));
        let Step::Mutate { body, .. } = &p.steps[2] else {
            panic!()
        };
        assert_eq!(
            body.holes,
            vec![
                fill("/post/images/0", Hole::Staged(0)),
                fill("/post/images/1", Hole::Staged(1)),
                fill("/post/body", Hole::Text("b.md".into())),
            ]
        );

        // item edit: read for the agent/model fill, then groups in order.
        let p = ok(&[
            "item", "edit", ID, "--type", "spec", "--agent", "codex", "--title", "X", "--effort",
            "none",
        ]);
        assert!(matches!(&p.steps[0], Step::Read(r) if r.path == forms::ITEM.1));
        let kinds: Vec<_> = mutations(&p)
            .iter()
            .map(|(_, b)| kind(b).unwrap())
            .collect();
        // The effort rides in the agent and model command: one change, not two.
        assert_eq!(kinds, ["edit-title", "edit-agent-model", "edit-type"]);
        assert_eq!(mutations(&p)[1].1.holes, vec![fill("/model", Hole::Model)]);

        // --type with --size: one command, the size inside it.
        let p = ok(&["item", "edit", ID, "--type", "spec", "--size", "small"]);
        let m = mutations(&p);
        assert_eq!(m.len(), 1);
        let v: serde_json::Value = serde_json::from_slice(&m[0].1.json).unwrap();
        assert_eq!(v["kind"], "edit-type");
        assert_eq!(v["type"], "spec");
        assert_eq!(v["size"], "small");

        // file refs: by name reads the item; an id or --version does not.
        let p = ok(&["item", "notes", ID, "design.md", "--html"]);
        assert_eq!(p.steps.len(), 2);
        assert_eq!(
            p.file,
            Some(FileRef {
                pick: Pick::Name("design.md".into()),
                markdown: true
            })
        );
        assert!(p.html);
        let p = ok(&[
            "item",
            "download",
            ID,
            "design.md",
            "--version",
            "at_0123456789",
            "-o",
            "o",
        ]);
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.output.as_deref(), Some(Path::new("o")));
        assert!(matches!(
            p.file,
            Some(FileRef {
                pick: Pick::Id(_),
                markdown: false
            })
        ));
        assert_eq!(ok(&["item", "render", ID, "at_0123456789"]).steps.len(), 1);

        // repo login without --login reads the system status for the clone path.
        let p = ok(&["repo", "login", "r"]);
        assert!(matches!(&p.steps[0], Step::Read(r) if r.path == forms::SYSTEM.1));
        assert_eq!(mutations(&p)[0].1.holes, vec![fill("/login", Hole::Login)]);
        assert_eq!(ok(&["repo", "login", "r", "--login", "x"]).steps.len(), 1);
        assert_eq!(
            mutations(&ok(&["logins", "set"]))[0].1.holes,
            vec![fill("/logins", Hole::Logins)]
        );
        assert!(
            mutations(&ok(&["logins", "set", "a", "b"]))[0]
                .1
                .holes
                .is_empty()
        );
    }

    #[test]
    fn simple_routes() {
        let p = ok(&["item", "list", "--project", "p", "--repo", "o/r"]);
        let Step::Read(r) = &p.steps[0] else { panic!() };
        assert_eq!(
            (r.path, r.query.as_deref()),
            ("/api/board", Some("project=p&repo=o/r"))
        );
        assert_eq!(p.shape, Shape::Board);
        let p = ok(&["item", "list", "--repo", "o/r", "--text", "a b&ä"]);
        let [Step::Read(s), Step::Read(r)] = &p.steps[..] else {
            panic!("{:?}", p.steps)
        };
        assert_eq!(
            (s.path, s.query.as_deref()),
            ("/api/board/search", Some("repo=o/r&text=a%20b%26%C3%A4"))
        );
        assert_eq!(
            (r.path, r.query.as_deref()),
            ("/api/board", Some("repo=o/r"))
        );
        let p = ok(&["open", "--no-browser"]);
        assert!(!p.browser);
        assert!(ok(&["open"]).browser);
        let Step::Mutate { route, body } = &ok(&["session", "revoke"]).steps[0] else {
            panic!()
        };
        assert_eq!((route.method, route.path), forms::SESSION);
        assert!(body.json.is_empty());
        let p = ok(&[
            "qa",
            "run",
            ID,
            "r.md",
            "--head",
            SHA,
            "--case",
            "a=fail:env",
            "--case",
            "b=blocked",
            "--waive",
            "a=it_abcdefabcd:flaky",
        ]);
        let (_, body) = mutations(&p)[0];
        let k: CommandKind = serde_json::from_slice(&body.json).unwrap();
        let CommandKind::RecordRun { cases, .. } = k else {
            panic!()
        };
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].waiver.as_ref().map(|w| &*w.reason), Some("flaky"));
    }

    /// assignee-start C10/C11: the retry form is one unkeyed record phase; `agents` one read.
    #[test]
    fn start_retry_and_agents_forms() {
        let term = "term_00000000-0000-4000-8000-000000000001";
        let p = ok(&[
            "item",
            "start",
            ID,
            "--dispatch",
            "ctx_000000000001",
            "--task",
            "task_000000000001",
            "--handle",
            term,
        ]);
        assert_eq!(p.keyed(), 0);
        let [(route, body)] = mutations(&p)[..] else {
            panic!("{:?}", p.steps)
        };
        assert_eq!((route.method, route.path), forms::START);
        let req: StartFlowRequest = serde_json::from_slice(&body.json).unwrap();
        assert_eq!(req.key.as_str(), "start-ctx_000000000001");
        let StartPhase::Record {
            lease: None,
            receipt,
        } = req.phase
        else {
            panic!("{:?}", req.phase)
        };
        assert_eq!(receipt.terminal.as_str(), term);
        assert!(plan_of(&["item", "start", ID], &Env::default()).is_err());
        let p = ok(&["agents"]);
        let [Step::Read(r)] = &p.steps[..] else {
            panic!("{:?}", p.steps)
        };
        assert_eq!((r.method, r.path), forms::AGENTS);
        assert_eq!(p.shape, Shape::Agents);
    }
}
