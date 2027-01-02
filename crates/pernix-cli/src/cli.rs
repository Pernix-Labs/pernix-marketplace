//! clap derive tree (DC2): every form of design "Command forms". Enum and id flags parse through
//! their own serde `Deserialize` from the kebab string ([`de`]), so no name list lives here.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use pernix_model::{AgentName, AgentRole, Coord, DagVerdict, LineRange, RoleAgent, parse_coord};
use pernix_model::{
    AttachmentId, Category, Ci, ContentHash, DispatchId, DocKind, DocSet, Effort, EndReason,
    GitSha, Handle, ItemId, ItemPart, ItemType, MessageId, Millis, ModelName, NewDependency,
    NoteId, PostId, PrVerdict, Priority, ProjectEventId, ProjectKey, RepoKey, Size, Skips, Stage,
    Status, TaskId, ThreadId, Until, Verdict, Via, WorktreeFate,
};
use serde::de::value::{Error as DeError, MapAccessDeserializer, MapDeserializer, SeqDeserializer};
use serde::de::{DeserializeOwned, IntoDeserializer};

use crate::build::Usage;

#[derive(Debug, Parser)]
#[command(name = "pernix", disable_version_flag = true)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Debug, Args)]
pub struct Global {
    /// Print the daemon's JSON body unchanged.
    #[arg(long, global = true)]
    pub json: bool,
    /// Data dir (default `~/.pernix`).
    #[arg(long, global = true)]
    pub data_dir: Option<PathBuf>,
    /// Request timeout in seconds.
    #[arg(long, global = true, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..))]
    pub timeout: u64,
    /// Idempotency key base for mutating forms, 1-32 `[A-Za-z0-9_-]` (DC10).
    #[arg(long, global = true, value_parser = key)]
    pub key: Option<String>,
}

/// clap stopped before a command: help text (exit 0, stdout) or a usage error (exit 2, stderr).
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Help(String),
    Usage(Usage),
}

/// Parses argv (program name first). Usage errors keep clap's first message line only (DC2).
pub fn parse<I: IntoIterator<Item = OsString>>(args: I) -> Result<Cli, Stop> {
    use clap::error::ErrorKind as K;
    Cli::try_parse_from(args).map_err(|e| match e.kind() {
        K::DisplayHelp | K::DisplayVersion => Stop::Help(e.to_string()),
        _ => {
            let text = e.to_string();
            Stop::Usage(Usage(text.lines().next().unwrap_or("error").into()))
        }
    })
}

// ---- value parsers ----

/// Any serde type from its kebab string; `variant:payload` for a newtype variant
/// (`red:own`, `fail:code`, `kept:<why>`).
pub fn de<T: DeserializeOwned>(s: &str) -> Result<T, String> {
    let plain = T::deserialize(IntoDeserializer::<DeError>::into_deserializer(s));
    match (plain, s.split_once(':')) {
        (Ok(v), _) => Ok(v),
        (Err(e), Some((variant, payload))) if e.to_string().starts_with("unknown variant") => {
            let map = MapDeserializer::<_, DeError>::new(std::iter::once((variant, payload)));
            T::deserialize(MapAccessDeserializer::new(map)).map_err(|e| e.to_string())
        }
        (Err(e), _) => Err(e.to_string()),
    }
}

/// A repo argument: an Orca repo id or unique repo name.
pub fn repo_key(s: &str) -> Result<RepoKey, String> {
    // An Orca repo name may hold characters a key cannot (2026-12-04 ruling).
    de::<RepoKey>(s).map_err(|e| {
        format!("{e}; for a repo name with other characters, use the repo id from pernix system")
    })
}

/// A set type (`DocSet`, `Skips`) from `a,b,c` or `none`.
pub fn de_set<T: DeserializeOwned>(s: &str) -> Result<T, String> {
    let names: Vec<&str> = match s {
        "none" => Vec::new(),
        _ => s.split(',').collect(),
    };
    T::deserialize(SeqDeserializer::<_, DeError>::new(names.into_iter())).map_err(|e| e.to_string())
}

/// `a,b,c`, `none` or `default` (None = Use default).
pub fn de_set_or_default(s: &str) -> Result<DocsOrDefault, String> {
    match s {
        "default" => Ok(None),
        _ => de_set(s).map(Some),
    }
}

/// Alias, so clap's derive does not read the positional as optional.
pub type DocsOrDefault = Option<DocSet>;

/// `<id>[:<until>]`; until defaults to `start`.
pub fn new_dep(s: &str) -> Result<NewDependency, String> {
    let (id, until) = s.split_once(':').map_or((s, None), |(a, b)| (a, Some(b)));
    Ok(NewDependency {
        target: de(id)?,
        until: until.map(de).transpose()?.unwrap_or_default(),
    })
}

/// `T`, or `none` = clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrNone<T>(pub Option<T>);

pub fn or_none<T: DeserializeOwned>(s: &str) -> Result<OrNone<T>, String> {
    match s {
        "none" => Ok(OrNone(None)),
        _ => de(s).map(|v| OrNone(Some(v))),
    }
}

pub fn on_off(s: &str) -> Result<bool, String> {
    match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("expected on or off".into()),
    }
}

/// `yes` or `no`.
pub fn yes_no(s: &str) -> Result<bool, String> {
    match s {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err("expected yes or no".into()),
    }
}

/// `spec`, `task` or `spike`; the removed `one-off` names its successors.
pub fn item_type(s: &str) -> Result<ItemType, String> {
    match s {
        "one-off" => Err("one-off is now task or spike".into()),
        _ => de(s),
    }
}

/// `on`, `off` or `default` (None).
pub fn on_off_default(s: &str) -> Result<Tri, String> {
    match s {
        "default" => Ok(None),
        _ => on_off(s)
            .map(Some)
            .map_err(|_| "expected on, off or default".into()),
    }
}

/// Alias, so clap's derive does not read the positional as optional.
pub type Tri = Option<bool>;

/// `A-B` (1-based, inclusive) or `A`.
pub fn lines(s: &str) -> Result<LineRange, String> {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let n = |x: &str| {
        x.parse::<u32>()
            .map_err(|_| format!("expected A-B, got {s:?}"))
    };
    let (start, end) = (n(a)?, n(b)?);
    if start == 0 || start > end {
        return Err(format!("expected 1 <= A <= B, got {s:?}"));
    }
    Ok(LineRange { start, end })
}

/// Base key: 1-32 `[A-Za-z0-9_-]`, so `<base>-<n>` stays a valid 36-byte `IdemKey`.
pub fn key(s: &str) -> Result<String, String> {
    let ok = (1..=32).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    if ok {
        Ok(s.to_owned())
    } else {
        Err("expected 1-32 chars of [A-Za-z0-9_-]".into())
    }
}

// ---- tree ----

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Items: create, read, edit, move, attachments, notes, records.
    #[command(subcommand)]
    Item(Item),
    /// Threads and replies.
    #[command(subcommand)]
    Thread(Thread),
    /// Spec docs: upload, submit, approve.
    #[command(subcommand)]
    Doc(Doc),
    /// Code Review records.
    #[command(subcommand)]
    Review(Review),
    /// QA records.
    #[command(subcommand)]
    Qa(Qa),
    /// Spike report and acceptance.
    #[command(subcommand)]
    Spike(Spike),
    /// PR records and merge permission.
    #[command(subcommand)]
    Pr(Pr),
    /// Repo push policy, sync, login bind.
    #[command(subcommand)]
    Repo(Repo),
    /// Own GitHub logins.
    #[command(subcommand)]
    Logins(Logins),
    /// UI sessions.
    #[command(subcommand)]
    Session(Session),
    /// Orca reader.
    #[command(subcommand)]
    Orca(Orca),
    /// System status. GET /api/system
    System,
    /// Agent matrix: agents, models, efforts, recommended models. GET /api/agents
    Agents,
    /// In-progress item limit and count. GET /api/limit
    Limit(LimitArgs),
    /// Daemon settings.
    #[command(subcommand)]
    Settings(Settings),
    /// Foreman messages from the web app: list, show, ask, finish.
    #[command(subcommand)]
    Message(Message),
    /// Help chats: set up Help, ask it, read, search and manage chats.
    #[command(subcommand)]
    Chat(Chat),
    /// Daemon health and its login service.
    #[command(subcommand)]
    Daemon(Daemon),
    /// Mint a one-time UI URL, print it and open it. POST /api/session/token
    Open(OpenArgs),
    /// Render markdown with the daemon's renderer. POST /api/render
    Render(RenderArgs),
    /// Stream events and state lines, or drain what was missed. GET /api/events, POST /api/watch/acks
    #[command(override_help = crate::watch::HELP)]
    Watch(WatchArgs),
    /// Built-in roles below the Coordinator.
    #[command(subcommand)]
    Role(RoleCmd),
    /// Dispose finished Orca workers: close terminals, remove created worktrees. Orca and git only.
    #[command(subcommand)]
    Worker(Worker),
    /// Spec DAG: validate a plan, materialize it to Orca tasks, record worker events, status.
    #[command(subcommand)]
    Spec(Spec),
    /// Import docs/specs and a foreman plan.md and registry.md as items, and the plan.md charter
    /// and standing rulings into the project; never modifies a source.
    /// GET /api/system, POST /api/repos/migrate, POST /api/project/migrate
    #[command(after_help = crate::exit::MIGRATE_HELP)]
    Migrate(MigrateArgs),
    /// Project charter, standing rulings, context and history.
    Project(ProjectArgs),
    /// Ask expert agents for advice
    #[command(after_help = crate::exit::EXPERT_HELP)]
    Expert(ExpertArgs),
}

/// `pernix expert`: every verb takes `--project` and the global `--json`, as `pernix project`.
#[derive(Debug, Args)]
pub struct ExpertArgs {
    /// Stored project key (default: the project of the repo at the current directory). Alone,
    /// the default.
    #[arg(long, global = true, value_name = "key", num_args = 0..=1, value_parser = de::<ProjectKey>)]
    pub project: Option<Option<ProjectKey>>,
    #[command(subcommand)]
    pub verb: Expert,
}

#[derive(Debug, Subcommand)]
pub enum Expert {
    /// Add an expert
    Add(ExpertWrite),
    /// Change an expert
    Edit(ExpertEdit),
    /// Fill in a new expert from a description, or change one with --expert
    Draft(ExpertDraftArgs),
    /// Remove an expert. Past chats stay
    #[command(long_about = crate::expert::REMOVE_HELP)]
    Rm(ExpertRm),
    /// Removed: tick the project in `edit`
    #[command(hide = true)]
    Copy(ExpertCopy),
    /// Show one expert in full
    Show(ExpertShow),
    /// List experts and how to ask them
    List(ExpertList),
    /// Show the messages of expert chats
    Log(ExpertLog),
    /// Check that Consulted quotes match the saved answers
    Verify(ExpertVerify),
    /// Ask an expert a question
    ///
    /// The expert works in the worktree of the current directory when it belongs to the item's
    /// repo, else in the worktree of the item's open assignment, else in the repo's main checkout.
    /// --allow-changes is refused whenever that folder is the main checkout. A follow-up stays in
    /// the folder its chat started in.
    Ask(ExpertAsk),
    /// Get the answer to a question still running
    Wait(ExpertWait),
    /// Stop a question still running and close the expert's terminal
    Stop(ExpertStop),
    /// Assign an expert to an item, or to one part of it
    Assign(ExpertAssign),
    /// Change an expert assigned to an item: another expert, another part, or both
    Change(ExpertChange),
    /// Unassign an expert from an item
    Unassign(ExpertUnassign),
}

/// `pernix expert assign <name> --item <id> [--part <part>]` (it_6ecb454421 D11, D12).
#[derive(Debug, Args)]
pub struct ExpertAssign {
    /// The name or id of the expert.
    pub name: String,
    /// Item to assign it to (`it_...`).
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: ItemId,
    /// Part of the item: whole, requirements, design, test-cases or tasks.
    #[arg(long, value_parser = de::<ItemPart>, default_value = "whole")]
    pub part: ItemPart,
    /// `yes`: agents must ask this expert before the part is approved; `no` or absent: not required.
    #[arg(long, value_parser = yes_no)]
    pub required: Option<bool>,
}

/// `pernix expert change <name> --item <id> [--to <name>] [--part <part>] [--required <yes|no>]`:
/// needs `--to`, `--part` or `--required`.
#[derive(Debug, Args)]
pub struct ExpertChange {
    /// The name or id of the expert assigned to the item.
    pub name: String,
    /// Item the expert is assigned to (`it_...`).
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: ItemId,
    /// The name or id of the expert that takes the row instead.
    #[arg(long, value_name = "name")]
    pub to: Option<String>,
    /// Part of the item: whole, requirements, design, test-cases or tasks. Default: the current part.
    #[arg(long, value_parser = de::<ItemPart>)]
    pub part: Option<ItemPart>,
    /// `yes` or `no`: sets or clears the required mark. Absent: keeps it.
    #[arg(long, value_parser = yes_no)]
    pub required: Option<bool>,
}

/// `pernix expert unassign <name> --item <id>`.
#[derive(Debug, Args)]
pub struct ExpertUnassign {
    /// The name or id of the expert assigned to the item.
    pub name: String,
    /// Item the expert is assigned to (`it_...`).
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: ItemId,
}

/// `pernix expert ask <name> --item <id> ... (<question> | -)` (experts D2, D6a).
#[derive(Debug, Args)]
pub struct ExpertAsk {
    /// The name or id of the expert.
    pub name: String,
    /// Item the question is about.
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: ItemId,
    /// Ask a follow-up in this chat
    #[arg(long, value_parser = de::<pernix_model::ConsultId>)]
    pub session: Option<pernix_model::ConsultId>,
    /// A file the expert should read first
    #[arg(long, value_name = "path")]
    pub file: Vec<PathBuf>,
    /// Let the expert change files (not in the main checkout)
    #[arg(long)]
    pub allow_changes: bool,
    /// Seconds to wait for the answer (default 100)
    #[arg(long, value_name = "s")]
    pub wait: Option<u64>,
    /// The question; `-` reads stdin.
    pub question: String,
}

/// `pernix expert wait cs_<id> --turn <n> [--wait <s>]`.
#[derive(Debug, Args)]
pub struct ExpertWait {
    /// The chat (`cs_...`).
    #[arg(value_parser = de::<pernix_model::ConsultId>)]
    pub session: pernix_model::ConsultId,
    /// The question's turn number.
    #[arg(long)]
    pub turn: u32,
    /// Seconds to wait for the answer (default 100)
    #[arg(long, value_name = "s")]
    pub wait: Option<u64>,
}

/// `pernix expert stop cs_<id>`.
#[derive(Debug, Args)]
pub struct ExpertStop {
    /// The chat (`cs_...`).
    #[arg(value_parser = de::<pernix_model::ConsultId>)]
    pub session: pernix_model::ConsultId,
}

/// `pernix expert edit <name> [--name <new>] [fields]`: `ExpertWrite`'s fields, and the rename.
#[derive(Debug, Args)]
pub struct ExpertEdit {
    #[command(flatten)]
    pub write: ExpertWrite,
    /// New name: 1-60 characters, letters, digits, space, `.`, `-`, `_`.
    #[arg(long = "name", value_name = "new")]
    pub rename: Option<String>,
    /// A project the expert leaves (repeatable)
    #[arg(long = "rm-project", value_name = "key", value_parser = de::<ProjectKey>, help = crate::expert::REMOVE_PROJECT_HELP)]
    pub rm_project: Vec<ProjectKey>,
}

/// `pernix expert draft "<prompt>" [--json]`: `-` reads the prompt from stdin. With `--expert`,
/// `draft --expert <name> [--project <key> | --global] "<request>"` changes that expert and saves nothing.
#[derive(Debug, Args)]
pub struct ExpertDraftArgs {
    /// What the expert is for, or with `--expert` what to change; `-` reads stdin.
    pub prompt: String,
    /// The expert to change: its name or id.
    #[arg(long, value_name = "name|id")]
    pub expert: Option<String>,
    /// The expert for all projects on this computer (with `--expert`)
    #[arg(long)]
    pub global: bool,
}

/// The fields of `add` (`--about`, one of the persona flags required) and `edit` (any of them).
#[derive(Debug, Args)]
pub struct ExpertWrite {
    /// Name: 1-60 characters, letters, digits, space, `.`, `-`, `_`. For `edit`, the expert's name or id.
    pub name: String,
    /// One line: what to ask it about
    #[arg(long)]
    pub about: Option<String>,
    /// The expert's instructions (flag names stay)
    #[arg(long, conflicts_with = "persona_file")]
    pub persona: Option<String>,
    /// The expert's instructions (flag names stay); `-` reads stdin
    #[arg(long, value_name = "path", conflicts_with = "persona")]
    pub persona_file: Option<PathBuf>,
    /// Agent of the expert: claude, codex, opencode or antigravity (agy)
    #[arg(long, value_parser = de::<AgentName>)]
    pub agent: Option<AgentName>,
    /// Model of the agent
    #[arg(long, value_parser = de::<ModelName>)]
    pub model: Option<ModelName>,
    /// Effort of the agent
    #[arg(long, value_parser = de::<Effort>)]
    pub effort: Option<Effort>,
    /// Why you add or change it
    #[arg(long)]
    pub reason: Option<String>,
    /// The expert for all projects on this computer, not the project's
    #[arg(long, conflicts_with = "project", help = crate::expert::GLOBAL_HELP)]
    pub global: bool,
    /// A project the expert joins (repeatable)
    #[arg(long = "add-project", value_name = "key", value_parser = de::<ProjectKey>, help = crate::expert::ADD_PROJECT_HELP)]
    pub add_project: Vec<ProjectKey>,
    /// Git choice of a project (repeatable). `--git on` is the expert's project, `--git <key>=on` the named one.
    #[arg(long, value_name = "[key=]on|off", help = crate::expert::GIT_HELP)]
    pub git: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ExpertRm {
    /// The name or id of the expert.
    pub name: String,
    /// Why you remove it
    #[arg(long)]
    pub reason: Option<String>,
    /// The expert for all projects on this computer, not the project's
    #[arg(long, conflicts_with = "project")]
    pub global: bool,
    /// Remove the expert from every project on this computer
    #[arg(long, conflicts_with = "global", help = crate::expert::ALL_PROJECTS_HELP)]
    pub all_projects: bool,
}

/// The removed copy command (R10.7): takes any arguments, refused with nothing sent.
#[derive(Debug, Args)]
pub struct ExpertCopy {
    /// Any arguments the old command took.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0..)]
    pub args: Vec<String>,
}

/// `pernix expert show <name>`.
#[derive(Debug, Args)]
pub struct ExpertShow {
    /// The name or id of the expert.
    pub name: String,
    /// Item whose project and record name it (`it_...`).
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: Option<ItemId>,
    /// The expert for all projects on this computer, not the project's
    #[arg(long, conflicts_with_all = ["project", "item"])]
    pub global: bool,
}

#[derive(Debug, Args)]
pub struct ExpertList {
    /// Item whose header names it (`it_...`).
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: Option<ItemId>,
    /// Only the experts for all projects on this computer
    #[arg(long, conflicts_with_all = ["project", "item"])]
    pub global: bool,
    /// Every expert once, with its id and each project it is in, across all projects here
    #[arg(long, conflicts_with_all = ["project", "item", "global"])]
    pub all: bool,
}

#[derive(Debug, Args)]
pub struct ExpertLog {
    /// Item of the chats.
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: ItemId,
    /// One chat only (`cs_...`).
    #[arg(long, value_parser = de::<pernix_model::ConsultId>)]
    pub session: Option<pernix_model::ConsultId>,
}

#[derive(Debug, Args)]
pub struct ExpertVerify {
    /// Item whose answers the quotes cite.
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: ItemId,
    /// Markdown file with the Consulted quotes.
    pub file: PathBuf,
}

/// `pernix migrate` (migrate R1.1, R1.6): no flag beyond these and the global `--json`.
#[derive(Debug, Args)]
pub struct MigrateArgs {
    /// Repo checkout to migrate (default: the current directory).
    #[arg(value_name = "repo path")]
    pub repo: Option<PathBuf>,
    /// Foreman dir holding plan.md (items, charter, standing rulings) and registry.md; without
    /// it only docs/specs is read.
    #[arg(long, value_name = "dir")]
    pub foreman: Option<PathBuf>,
    /// Print the report a real run would print; write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// `pernix project` (project-store D9): every verb takes `--project` and the global `--json`.
#[derive(Debug, Args)]
pub struct ProjectArgs {
    /// Stored project key, the Orca project name as `pernix system` prints it (default: the
    /// project of the repo at the current directory).
    #[arg(long, global = true, value_name = "key", value_parser = de::<ProjectKey>)]
    pub project: Option<ProjectKey>,
    #[command(subcommand)]
    pub verb: Project,
}

#[derive(Debug, Subcommand)]
pub enum Project {
    /// Charter head, counts and unresolved charter conflicts. GET /api/project
    Show,
    /// Charter text and unresolved conflicts; `edit` saves a new version. GET /api/project
    Charter {
        #[command(subcommand)]
        edit: Option<CharterEdit>,
    },
    /// Active standing rulings; `--all` adds retired ones. GET /api/project
    Rulings {
        /// Retired rulings too, with retirer and time.
        #[arg(long)]
        all: bool,
    },
    /// Add or retire a standing ruling.
    #[command(subcommand)]
    Ruling(ProjectRuling),
    /// Context pointers and notes, one line each; `add`, `note` and `rm` change them.
    /// GET /api/project
    Context {
        /// Note texts too.
        #[arg(long)]
        full: bool,
        #[command(subcommand)]
        change: Option<ContextChange>,
    },
    /// Every project change, newest first. GET /api/project/history
    History,
    /// Set or unset the project's agent for a role (human, or foreman with --quote).
    /// POST /api/project/commands
    RoleAgent(RoleAgentArgs),
    /// Pause agents of projects: no new start, a line to each agent (human, or foreman with
    /// --quote). POST /api/pauses
    Pause {
        /// Stored project key; repeat for each project.
        #[arg(long = "project", id = "project", value_name = "key", value_parser = de::<ProjectKey>, required = true)]
        projects: Vec<ProjectKey>,
        /// Why, shown to the agents.
        #[arg(long)]
        reason: Option<String>,
        /// The human's words, verbatim: needed from the foreman.
        #[arg(long)]
        quote: Option<String>,
    },
    /// Resume paused projects (human, or foreman with --quote). POST /api/pauses/resume
    Resume {
        /// Stored project key; repeat for each project.
        #[arg(long = "project", id = "project", value_name = "key", value_parser = de::<ProjectKey>, required = true)]
        projects: Vec<ProjectKey>,
        /// The human's words, verbatim: needed from the foreman.
        #[arg(long)]
        quote: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum CharterEdit {
    /// Save the file as the new charter version (human only). POST /api/project/commands
    Edit {
        /// Markdown file of the new text.
        #[arg(long)]
        file: PathBuf,
        /// Rev the edit started from, as `pernix project charter` prints it; `none` when no
        /// charter is saved yet.
        #[arg(long, value_name = "rev|none")]
        base: String,
        /// Conflicting rev this save settles; repeatable.
        #[arg(long, value_name = "rev", value_parser = de::<ProjectEventId>)]
        resolves: Vec<ProjectEventId>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ProjectRuling {
    /// Record a ruling, quoted word for word (human or foreman). POST /api/project/commands
    Add {
        #[arg(
            long,
            conflicts_with = "quote_file",
            required_unless_present = "quote_file"
        )]
        quote: Option<String>,
        /// File holding the quote.
        #[arg(long)]
        quote_file: Option<PathBuf>,
        /// Item the ruling was given on (source thread; else verbal).
        #[arg(long, value_parser = de::<ItemId>)]
        item: Option<ItemId>,
        /// When it was given, `YYYY-MM-DDTHH:MM:SSZ` (default: now).
        #[arg(long, value_name = "utc")]
        given: Option<String>,
    },
    /// Retire a ruling (human only). POST /api/project/commands
    Retire {
        #[arg(value_parser = de::<ProjectEventId>)]
        id: ProjectEventId,
    },
}

#[derive(Debug, Subcommand)]
pub enum ContextChange {
    /// Add a pointer: a repo path or a link, with one line on why (human or foreman).
    /// POST /api/project/commands
    Add {
        #[arg(long, conflicts_with = "link", required_unless_present = "link")]
        path: Option<String>,
        #[arg(long)]
        link: Option<String>,
        #[arg(long)]
        why: String,
    },
    /// Remove a pointer or note (human or foreman). POST /api/project/commands
    Rm {
        #[arg(value_parser = de::<ProjectEventId>)]
        id: ProjectEventId,
    },
    /// Add a practical note, or change one with `--replaces` (human or foreman). No secrets
    /// or private data: the project branch may be public. POST /api/project/commands
    Note {
        /// One line, at most 120 bytes.
        #[arg(long)]
        title: String,
        /// At most 2048 bytes.
        #[arg(long)]
        text: String,
        /// Label of the one machine the note holds for.
        #[arg(long)]
        machine: Option<String>,
        /// Note this one changes; it leaves the list.
        #[arg(long, value_name = "id", value_parser = de::<ProjectEventId>)]
        replaces: Option<ProjectEventId>,
    },
    /// One entry with its note text. GET /api/project
    // A read among the writes: clap nests `context show` only as a subcommand of `context`.
    Show {
        #[arg(value_parser = de::<ProjectEventId>)]
        id: ProjectEventId,
    },
}

pub fn coord(s: &str) -> Result<Coord, String> {
    parse_coord(s).map_err(|_| format!("expected a coord like 2.1, got {s:?}"))
}

#[derive(Debug, Subcommand)]
pub enum Spec {
    /// Check a tasks.md plan; agent hints against the daemon's matrix when reachable. No write.
    #[command(after_help = crate::exit::SPEC_HELP)]
    Validate { file: PathBuf },
    /// Create the approved Tasks plan as Orca tasks, in dependency order, and record them.
    /// POST /api/items/{id}/dag
    #[command(after_help = crate::exit::SPEC_HELP)]
    Materialize {
        #[arg(value_parser = de::<ItemId>)]
        id: ItemId,
        /// Print the plan; no Orca write, no item change.
        #[arg(long)]
        dry_run: bool,
    },
    /// Record a worker report on a coord. POST /api/items/{id}/dag, POST /api/items/{id}/commands
    Event(SpecEvent),
    /// Print a coord's worker spec (GET /api/items/{id}/dag/spec), or a doc author or closeout brief (local).
    #[command(after_help = crate::exit::SPEC_HELP)]
    Render(SpecRender),
    /// One row per coord; exit 0 once every coord is approved. GET /api/items/{id}
    #[command(after_help = crate::exit::SPEC_HELP)]
    Status {
        #[arg(value_parser = de::<ItemId>)]
        id: ItemId,
    },
}

#[derive(Debug, Args)]
pub struct SpecEvent {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[command(subcommand)]
    pub event: Event,
}

#[derive(Debug, Subcommand)]
pub enum Event {
    /// The implementer finished at <sha>: mint the verify task (or approve, Verify: none).
    #[command(after_help = crate::exit::SPEC_HELP)]
    ImplDone {
        #[arg(long, value_parser = coord)]
        coord: Coord,
        #[arg(long, value_parser = de::<GitSha>)]
        sha: GitSha,
        /// One line for the verifier.
        #[arg(long)]
        note: Option<String>,
    },
    /// The verifier's verdict; a reject mints the rework task (or escalates at the cap).
    #[command(after_help = crate::exit::SPEC_HELP)]
    VerifyDone {
        #[arg(long, value_parser = coord)]
        coord: Coord,
        #[arg(long, value_parser = de::<DagVerdict>)]
        verdict: DagVerdict,
        /// The verifier's change requests (reject), at most 16 KiB.
        #[arg(long)]
        requests_file: Option<PathBuf>,
    },
    /// Grant an escalated coord one more rework round (foreman or human).
    #[command(after_help = crate::exit::SPEC_HELP)]
    Override {
        #[arg(long, value_parser = coord)]
        coord: Coord,
        #[arg(long)]
        reason: String,
    },
}

#[derive(Debug, Args)]
pub struct SpecRender {
    #[arg(value_parser = de::<ItemId>, required_unless_present = "phase", conflicts_with = "phase")]
    pub id: Option<ItemId>,
    #[arg(value_parser = coord, required_unless_present = "phase")]
    pub coord: Option<Coord>,
    /// The verifier spec for --sha.
    #[arg(long, requires = "sha")]
    pub verify: bool,
    #[arg(long, value_parser = de::<GitSha>, requires = "verify")]
    pub sha: Option<GitSha>,
    #[arg(long, requires = "verify")]
    pub note: Option<String>,
    /// Phase brief: requirements, design, test-cases, dag or closeout (local, no daemon).
    #[arg(long, requires = "spec_dir", value_parser = ["requirements", "design", "test-cases", "dag", "closeout"])]
    pub phase: Option<String>,
    #[arg(long, requires = "phase")]
    pub spec_dir: Option<String>,
    #[arg(long, requires = "phase")]
    pub goal: Option<String>,
    /// Doc templates dir the author brief names (default docs/specs/_templates/).
    #[arg(long, requires = "phase")]
    pub templates: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Worker {
    /// Wait for the dispatch to settle, release it, close its terminal.
    #[command(after_help = crate::exit::WORKER_HELP)]
    Dispose {
        #[arg(value_parser = de::<DispatchId>)]
        dispatch: DispatchId,
        /// Seconds to wait for the dispatch to settle; 0 disables.
        #[arg(long, value_name = "s", default_value_t = 20)]
        wait_settle: u64,
        #[arg(long)]
        dry_run: bool,
    },
    /// Close every live terminal of a settled dispatch in scope, without waiting. One that Orca
    /// marks as kept open (`worker-start --keep-open`, or a worker started in a new worktree) stays
    /// open, as does one that `pernix role start` opened: its line names the dispose that closes it.
    #[command(after_help = crate::exit::WORKER_HELP)]
    Sweep {
        /// Run scope (default: the caller's bound run, else all).
        #[arg(long, value_name = "id")]
        run: Option<String>,
        /// Then rm-worktree every worktree the run's dispatches created (never --abandoned).
        #[arg(long, requires = "run")]
        worktrees: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove the worktree the dispatch created, once merged; uncommitted edits archived first.
    #[command(after_help = crate::exit::WORKER_HELP)]
    RmWorktree {
        #[arg(value_parser = de::<DispatchId>)]
        dispatch: DispatchId,
        /// Remove even when unmerged; unmerged commits are archived as a patch.
        #[arg(long)]
        abandoned: bool,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Args)]
pub struct LimitArgs {
    #[command(subcommand)]
    pub set: Option<LimitSet>,
}

#[derive(Debug, Subcommand)]
pub enum LimitSet {
    /// Set the limit (human or foreman), 1-99. PUT /api/limit
    Set { n: u16 },
}

#[derive(Debug, Subcommand)]
// Builds each settings form's args only when it runs: every parse pays for the whole tree (alloc budget).
#[command(defer = true)]
pub enum Settings {
    /// Auto Merge default of Spec and Task items set to Use default; on or off sets it (human only).
    /// GET|PUT /api/settings/auto-merge
    AutoMerge {
        #[arg(value_parser = on_off)]
        on: Option<bool>,
    },
    /// Auto Approve default of Spec items set to Use default; on or off sets it (human only).
    /// GET|PUT /api/settings/auto-approve
    AutoApprove {
        #[arg(value_parser = on_off)]
        on: Option<bool>,
    },
    /// Cards per board column before "Show n more", 1-99; a number sets it (human, or foreman with --quote).
    /// GET|PUT /api/settings/cards-per-column
    CardsPerColumn {
        n: Option<u16>,
        /// The human's words, verbatim.
        #[arg(long, requires = "n")]
        quote: Option<String>,
    },
    /// Addresses the web UI also listens on, beyond loopback. GET /api/settings/listen
    Listen(ListenArgs),
    /// Global agent of each role set; the built-in default is claude, opus, medium.
    /// GET /api/settings/role-agents
    RoleAgents,
    /// Set or unset the global agent for a role (human, or foreman with --quote).
    /// PUT /api/settings/role-agents
    RoleAgent(RoleAgentArgs),
    /// Agent for Form help, which fills in a new expert or changes one. Hidden alias `ai-help`.
    /// GET /api/settings/form-help
    #[command(alias = "ai-help")]
    FormHelp(AiHelpArgs),
    /// Agent for Help chats, which answer questions in `pernix chat`.
    /// GET /api/settings/help-chats
    HelpChats(AiHelpArgs),
    /// Your own model names for opencode, codex and antigravity. GET /api/settings/models
    Models(ModelsArgs),
}

#[derive(Debug, Args)]
pub struct ModelsArgs {
    #[command(subcommand)]
    pub op: Option<ModelsOp>,
}

#[derive(Debug, Subcommand)]
pub enum ModelsOp {
    /// Save a model name for an agent (human, or foreman with --quote). POST /api/settings/models
    Add(ModelChange),
    /// Forget a saved model name (human, or foreman with --quote). DELETE /api/settings/models
    Rm(ModelChange),
}

#[derive(Debug, Args)]
pub struct ModelChange {
    /// `opencode`, `codex` or `antigravity`.
    #[arg(value_parser = de::<AgentName>)]
    pub agent: AgentName,
    /// The name as the agent takes it. Saved names are never checked against Orca's list.
    pub name: String,
    /// The human's words, verbatim: needed by the foreman.
    #[arg(long)]
    pub quote: Option<String>,
}

/// A help setting's entry: agent, model and effort as one unit, or `--unset`.
#[derive(Debug, Args)]
pub struct AiHelpArgs {
    /// The agent: `claude` or `codex` for Form help, `claude`, `opencode`, `antigravity` or `codex`
    /// for Help chats (Codex only when Help can use it).
    #[arg(long, value_parser = de::<AgentName>, conflicts_with = "unset")]
    pub agent: Option<AgentName>,
    /// Absent: the agent's own default model.
    #[arg(long, value_parser = de::<ModelName>, requires = "agent")]
    pub model: Option<ModelName>,
    /// Absent: the agent's own default effort.
    #[arg(long, value_parser = de::<Effort>, requires = "agent")]
    pub effort: Option<Effort>,
    /// Back to the built-in default: claude, haiku, low for Form help; claude, opus, medium for
    /// Help chats.
    #[arg(long)]
    pub unset: bool,
    /// The human's words, verbatim: needed by the foreman, with --agent or --unset.
    #[arg(long)]
    pub quote: Option<String>,
}

#[derive(Debug, Args)]
pub struct ListenArgs {
    #[command(subcommand)]
    pub op: Option<ListenOp>,
}

#[derive(Debug, Subcommand)]
pub enum ListenOp {
    /// Listen on an address too (human only). POST /api/settings/listen
    Add {
        addr: String,
        /// Allow unencrypted connections on a non-Tailscale address.
        #[arg(long)]
        allow_unencrypted: bool,
    },
    /// Stop listening on an address (human only). DELETE /api/settings/listen?addr=
    Remove { addr: String },
}

#[derive(Debug, Subcommand)]
pub enum Item {
    /// POST /api/items
    Create(Box<Create>),
    /// GET /api/board; with --text, GET /api/board/search first
    List(List),
    /// GET /api/items/{id}
    Show(Show),
    /// Record what the coordinator waits for, until a time. POST /api/items/{id}/commands
    Wait(ItemWait),
    /// Show what changed in a tampered sealed item. GET /api/items/{id}/seal
    Seal(IdOnly),
    /// Restore a tampered sealed item (human only). POST /api/items/{id}/seal/restore
    Restore(IdOnly),
    /// Absolute path of the item dir. GET /api/items/{id}/path
    Path(IdOnly),
    /// Move. POST /api/items/{id}/commands
    Move(Move),
    /// Start a worker and record it (foreman); with receipt flags or --human, record only.
    /// POST /api/items/{id}/start, POST /api/items/{id}/commands
    Start(Start),
    /// Ask the foreman to start this item. POST /api/items/{id}/commands
    RequestStart(IdOnly),
    /// Cancel a pending start request. POST /api/items/{id}/commands
    CancelStart(CancelStart),
    /// Lift a held round cap. POST /api/items/{id}/commands
    Override(WithReason),
    /// Edit fields, one command per group. POST /api/items/{id}/commands
    Edit(Edit),
    /// Dependencies.
    #[command(subcommand)]
    Dep(Dep),
    /// Stage skips. POST /api/items/{id}/commands
    Skips(SkipsArgs),
    /// Declare whether a Task needs QA. POST /api/items/{id}/commands
    Qa(ItemQa),
    /// Auto Approve set (`requirements,design,tasks`, `none` or `default`). POST /api/items/{id}/commands
    AutoApprove(AutoApprove),
    /// Auto merge: on, off or default. POST /api/items/{id}/commands
    AutoMerge(Toggle3),
    /// Upload and attach a file. POST /api/items/{id}/commands
    Attach(IdFile),
    /// Stage a file. POST /api/items/{id}/uploads
    Upload(IdFile),
    /// Attachment bytes. GET /api/items/{id}/attachments/{at}
    Download(Download),
    /// Rendered markdown attachment. GET /api/items/{id}/attachments/{at}/rendered
    Render(FileArgs),
    /// Notes on a markdown attachment or the description. GET /api/items/{id}/attachments/{at}/notes, GET /api/items/{id}/description/notes
    Notes(NotesArgs),
    /// Add, edit or delete a note. POST /api/items/{id}/commands
    Note(NoteArgs),
    /// Send your draft notes, or one with --note. POST /api/items/{id}/commands
    RequestChanges(RequestArgs),
    /// Record the branch. POST /api/items/{id}/commands
    Branch(Branch),
    /// Record a push; `--pr` also links the open PR. POST /api/items/{id}/commands
    Pushed(Pushed),
    /// Record a later dispatch for the item; the open record ends superseded. POST /api/items/{id}/commands
    Dispatched(Dispatched),
    /// Worktree fates in record order. POST /api/items/{id}/commands
    Cleanup(Cleanup),
    /// End the assignment. POST /api/items/{id}/commands
    End(End),
    /// Pause. POST /api/items/{id}/commands
    Pause(Pause),
    /// Resume. POST /api/items/{id}/commands
    Resume(IdOnly),
    /// Record a human ruling. POST /api/items/{id}/commands
    Ruling(Ruling),
    /// Set or unset the item's agent for a role: the human; the foreman; the item's
    /// Coordinator for the four roles below it. An agent the human set needs --quote.
    /// POST /api/items/{id}/commands
    RoleAgent(ItemRoleAgent),
}

#[derive(Debug, Args)]
pub struct ItemRoleAgent {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[command(flatten)]
    pub set: RoleAgentArgs,
}

impl RoleAgentArgs {
    /// The entry; None with `--unset` (clap requires one of the two).
    pub fn entry(&self) -> Option<RoleAgent> {
        self.agent.map(|agent| RoleAgent {
            agent,
            model: self.model,
            effort: self.effort,
        })
    }
}

/// One role's entry: agent, model and effort as one unit, or `--unset`.
#[derive(Debug, Args)]
pub struct RoleAgentArgs {
    /// `coordinator`, `product`, `architect`, `teamlead` or `qa`.
    #[arg(value_parser = de::<AgentRole>)]
    pub role: AgentRole,
    #[arg(long, value_parser = de::<AgentName>, required_unless_present = "unset", conflicts_with = "unset")]
    pub agent: Option<AgentName>,
    /// Required for an item's Coordinator where Orca lists models for the agent. Otherwise
    /// absent: the agent's own default model.
    #[arg(long, value_parser = de::<ModelName>, requires = "agent")]
    pub model: Option<ModelName>,
    /// Absent: the agent's own default effort.
    #[arg(long, value_parser = de::<Effort>, requires = "agent")]
    pub effort: Option<Effort>,
    /// Remove this level's entry: the next level applies.
    #[arg(long)]
    pub unset: bool,
    /// The human's words, verbatim: needed by an agent where the human set the entry, and by
    /// the foreman for project and global entries.
    #[arg(long)]
    pub quote: Option<String>,
}

#[derive(Debug, Args)]
pub struct Create {
    /// `spec`, `task` or `spike`.
    #[arg(long = "type", value_parser = item_type)]
    pub ty: ItemType,
    #[arg(long)]
    pub title: String,
    #[arg(long, value_parser = de::<ProjectKey>)]
    pub project: ProjectKey,
    /// Orca repo id or unique repo name, as `pernix system` prints them.
    #[arg(long, value_parser = repo_key)]
    pub repo: RepoKey,
    /// draft or planned.
    #[arg(long, value_parser = de::<Status>, default_value = "draft")]
    pub status: Status,
    /// Markdown file, `-` = stdin.
    #[arg(long)]
    pub description_file: Option<PathBuf>,
    #[arg(long, value_parser = de::<AgentName>)]
    pub agent: Option<AgentName>,
    #[arg(long, value_parser = de::<ModelName>)]
    pub model: Option<ModelName>,
    #[arg(long, value_parser = de::<Effort>)]
    pub effort: Option<Effort>,
    /// `requirements,design,tasks` or `none`; absent = Use default (Spec).
    #[arg(long, value_parser = de_set::<DocSet>)]
    pub auto_approve: Option<DocSet>,
    /// Bare = on, `on` or `off`; absent = Use default.
    #[arg(long, num_args = 0..=1, default_missing_value = "on", value_parser = on_off)]
    pub auto_merge: Option<bool>,
    #[arg(long, value_parser = de::<ItemId>)]
    pub relates_to: Vec<ItemId>,
    #[arg(long)]
    pub quote: Option<String>,
    /// `low`, `medium`, `high` or `urgent`; absent = not set. Only H and the foreman.
    #[arg(long, value_parser = de::<Priority>)]
    pub priority: Option<Priority>,
    /// `tiny`, `small`, `medium` or `large`. A Task is always tiny; the foreman gives one on a Spec or Spike.
    #[arg(long, value_parser = de::<Size>)]
    pub size: Option<Size>,
    /// `feature`, `bug`, `nfr` or `chore`. The foreman gives one on any type.
    #[arg(long, value_parser = de::<Category>)]
    pub category: Option<Category>,
    /// File to attach after create (repeatable).
    #[arg(long)]
    pub attach: Vec<PathBuf>,
    /// `<id>[:<until>]`, until = start (default), implement or merge (repeatable).
    #[arg(long, value_parser = new_dep)]
    pub dep: Vec<NewDependency>,
    /// `code-review`, `qa` or `pr` (repeatable).
    #[arg(long, value_parser = de::<Stage>)]
    pub skip: Vec<Stage>,
    #[arg(long)]
    pub skip_reason: Option<String>,
    /// Task only: `yes` (QA runs) or `no`; absent = undeclared.
    #[arg(long, value_parser = yes_no)]
    pub qa: Option<bool>,
}

#[derive(Debug, Args)]
pub struct List {
    #[arg(long, value_parser = de::<ProjectKey>)]
    pub project: Option<ProjectKey>,
    /// Orca repo id or unique repo name, as `pernix system` prints them.
    #[arg(long, value_parser = repo_key)]
    pub repo: Option<RepoKey>,
    /// Only items whose id, title or description contains this text (any case).
    #[arg(long)]
    pub text: Option<String>,
}

#[derive(Debug, Args)]
pub struct Show {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// Print the daemon's description HTML instead of the source.
    #[arg(long)]
    pub html: bool,
}

/// `pernix item wait <id> --for <foreman|text> --until <utc>` (quiet-items R5).
#[derive(Debug, Args)]
pub struct ItemWait {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// `foreman`, or one line of words (at most 120 bytes) for what you wait for.
    #[arg(long = "for", value_name = "foreman|text")]
    pub for_: String,
    /// When the wait ends, `YYYY-MM-DDTHH:MM:SSZ`, at most 4 hours ahead.
    #[arg(long, value_name = "utc", value_parser = utc_millis)]
    pub until: Millis,
}

/// `--until`: the one UTC form the store reads (`YYYY-MM-DDTHH:MM:SSZ`).
fn utc_millis(s: &str) -> Result<Millis, String> {
    crate::migrate::specs::parse_utc_seconds(s)
        .ok_or_else(|| "expected YYYY-MM-DDTHH:MM:SSZ".to_owned())
}

#[derive(Debug, Args)]
pub struct IdOnly {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
}

#[derive(Debug, Args)]
pub struct Move {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long, value_parser = de::<Status>)]
    pub to: Status,
    #[arg(long)]
    pub reason: Option<String>,
    /// The human's words. The foreman needs them to move to Planned, to Done without a pull
    /// request, and to Abandoned unless it created the item and the human never approved it.
    #[arg(long)]
    pub quote: Option<String>,
    #[arg(long, value_parser = de::<ItemId>)]
    pub superseded_by: Option<ItemId>,
    #[arg(long)]
    pub pr: Option<u32>,
}

#[derive(Debug, Args)]
pub struct Start {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// The human takes the item. The foreman assigns it to the human with `--quote`.
    #[arg(long, conflicts_with_all = ["dispatch", "task", "worktree", "handle", "agent", "model"])]
    pub human: bool,
    #[arg(long, value_parser = de::<DispatchId>)]
    pub dispatch: Option<DispatchId>,
    #[arg(long, value_parser = de::<TaskId>)]
    pub task: Option<TaskId>,
    #[arg(long)]
    pub worktree: Option<String>,
    #[arg(long, value_parser = de::<Handle>)]
    pub handle: Option<Handle>,
    #[arg(long, value_parser = de::<AgentName>)]
    pub agent: Option<AgentName>,
    #[arg(long, value_parser = de::<ModelName>)]
    pub model: Option<ModelName>,
    /// Reason for starting past full capacity.
    #[arg(long, conflicts_with = "restart")]
    pub capacity_override: Option<String>,
    #[arg(
        long,
        conflicts_with_all = ["capacity_override", "restart"],
        help = "Start even when the in-progress item limit is reached. Use only on clear human \
                instruction, an urgent request or a blocker. Recorded in the item history with \
                you as the actor."
    )]
    pub force: bool,
    /// Why the limit is overridden (with --force).
    #[arg(long, requires = "force")]
    pub reason: Option<String>,
    /// Restart the open assignment: it ends failed with --cause; the status stays.
    #[arg(long, requires = "cause", conflicts_with = "human")]
    pub restart: bool,
    /// Why the open assignment failed (with --restart).
    #[arg(long, requires = "restart")]
    pub cause: Option<String>,
    /// Agent for this start only; the item keeps its own. Recorded in history.
    #[arg(long, value_parser = de::<AgentName>, conflicts_with = "human")]
    pub use_agent: Option<AgentName>,
    /// Model with --use-agent; required when Orca lists models for the agent, else the agent's own default.
    #[arg(long, value_parser = de::<ModelName>, requires = "use_agent")]
    pub use_model: Option<ModelName>,
    /// Effort with --use-agent; absent: the agent's own default.
    #[arg(long, value_parser = de::<Effort>, requires = "use_agent")]
    pub use_effort: Option<Effort>,
    /// The human's words, verbatim: needed with --human when the foreman assigns the human, and
    /// with --use-agent when the human set the item's agent.
    #[arg(long)]
    pub quote: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum RoleCmd {
    /// Start Product, Architect, TeamLead or QA with its role, in your own worktree and Orca Run
    /// (the item's Coordinator only). POST /api/items/{id}/role-start, POST /api/items/{id}/commands
    Start(RoleStart),
}

#[derive(Debug, Args)]
pub struct RoleStart {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// `product`, `architect`, `teamlead` or `qa`.
    #[arg(value_parser = below_coordinator)]
    pub role: AgentRole,
    /// The role's task text, `-` = stdin.
    #[arg(long)]
    pub spec_file: PathBuf,
    /// Agent for this start only; the role's own entry stays. Recorded in history.
    #[arg(long, value_parser = de::<AgentName>)]
    pub use_agent: Option<AgentName>,
    /// Model with --use-agent; absent: the agent's own default.
    #[arg(long, value_parser = de::<ModelName>, requires = "use_agent")]
    pub use_model: Option<ModelName>,
    /// Effort with --use-agent; absent: the agent's own default.
    #[arg(long, value_parser = de::<Effort>, requires = "use_agent")]
    pub use_effort: Option<Effort>,
    /// The human's words, verbatim: needed with --use-agent when the human set the role's agent.
    #[arg(long, requires = "use_agent")]
    pub quote: Option<String>,
}

/// One of the four roles a Coordinator starts.
fn below_coordinator(s: &str) -> Result<AgentRole, String> {
    match AgentRole::parse(s) {
        Some(AgentRole::Coordinator) => {
            Err("expected product, architect, teamlead or qa; the Coordinator starts with `pernix item start <id>`".into())
        }
        Some(r) => Ok(r),
        None => Err("expected product, architect, teamlead or qa".into()),
    }
}

#[derive(Debug, Args)]
pub struct CancelStart {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long)]
    pub reason: Option<String>,
}

#[derive(Debug, Args)]
pub struct WithReason {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long)]
    pub reason: String,
}

#[derive(Debug, Args)]
pub struct Edit {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long)]
    pub title: Option<String>,
    /// Markdown file, `-` = stdin.
    #[arg(long)]
    pub description_file: Option<PathBuf>,
    /// Agent name or `none`; the model is kept from the item when not given.
    #[arg(long, value_parser = or_none::<AgentName>)]
    pub agent: Option<OrNone<AgentName>>,
    /// Model name or `none`; the agent is kept from the item when not given.
    #[arg(long, value_parser = or_none::<ModelName>)]
    pub model: Option<OrNone<ModelName>>,
    #[arg(long, value_parser = or_none::<Effort>)]
    pub effort: Option<OrNone<Effort>>,
    /// `spec`, `task` or `spike`. With --size: changes both.
    #[arg(long = "type", value_parser = item_type)]
    pub ty: Option<ItemType>,
    /// `tiny`, `small`, `medium` or `large`, for the item's type.
    #[arg(long, value_parser = de::<Size>)]
    pub size: Option<Size>,
    /// `feature`, `bug`, `nfr` or `chore`.
    #[arg(long, value_parser = de::<Category>)]
    pub category: Option<Category>,
    /// `low`, `medium`, `high` or `urgent`.
    #[arg(long, value_parser = de::<Priority>)]
    pub priority: Option<Priority>,
    /// The human's words, verbatim; needed to change a priority the human set.
    #[arg(long, requires = "priority")]
    pub quote: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Dep {
    /// POST /api/items/{id}/commands
    Add(DepAdd),
    /// POST /api/items/{id}/commands
    Rm(DepRm),
}

#[derive(Debug, Args)]
pub struct DepAdd {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<ItemId>)]
    pub target: ItemId,
    #[arg(long, value_parser = de::<Until>, default_value = "start")]
    pub until: Until,
}

#[derive(Debug, Args)]
pub struct DepRm {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<ItemId>)]
    pub target: ItemId,
}

#[derive(Debug, Args)]
pub struct SkipsArgs {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// `code-review,qa,pr` or `none`.
    #[arg(long, value_parser = de_set::<Skips>)]
    pub skip: Skips,
    #[arg(long)]
    pub reason: String,
}

#[derive(Debug, Args)]
pub struct ItemQa {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// `yes` or `no`.
    #[arg(value_parser = yes_no, action = clap::ArgAction::Set)]
    pub needs: bool,
}

#[derive(Debug, Args)]
pub struct AutoApprove {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// `requirements,design,tasks`, `none` or `default`.
    #[arg(value_parser = de_set_or_default)]
    pub docs: DocsOrDefault,
}

#[derive(Debug, Args)]
pub struct Toggle3 {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// on, off or default.
    #[arg(value_parser = on_off_default)]
    pub on: Tri,
}

#[derive(Debug, Args)]
pub struct Toggle {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// on or off.
    #[arg(value_parser = on_off, action = clap::ArgAction::Set)]
    pub on: bool,
}

#[derive(Debug, Args)]
pub struct IdFile {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    pub path: PathBuf,
}

#[derive(Debug, Args)]
pub struct FileArgs {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// Attachment id or file name (newest of that name).
    pub file: String,
    /// Attachment id of the version to use.
    #[arg(long, value_parser = de::<AttachmentId>)]
    pub version: Option<AttachmentId>,
}

#[derive(Debug, Args)]
pub struct Download {
    #[command(flatten)]
    pub file: FileArgs,
    /// Write to this path instead of stdout.
    #[arg(short = 'o', long = "output")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct NotesArgs {
    #[command(flatten)]
    pub file: NoteFile,
    /// Print note bodies as the daemon's HTML.
    #[arg(long)]
    pub html: bool,
}

/// A markdown attachment, or the item description with `--description`.
#[derive(Debug, Args)]
pub struct NoteFile {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// Attachment id or file name (newest of that name).
    #[arg(required_unless_present = "description")]
    pub file: Option<String>,
    /// Attachment id of the version to use.
    #[arg(long, value_parser = de::<AttachmentId>, conflicts_with = "description")]
    pub version: Option<AttachmentId>,
    /// The item description instead of an attachment.
    #[arg(long, conflicts_with = "file")]
    pub description: bool,
}

#[derive(Debug, Args)]
pub struct RequestArgs {
    #[command(flatten)]
    pub file: NoteFile,
    /// Send only this draft note.
    #[arg(long, value_parser = de::<NoteId>)]
    pub note: Option<NoteId>,
}

#[derive(Debug, Args)]
pub struct NoteArgs {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// Attachment id or file name; with `--lines` only.
    #[arg(conflicts_with = "description")]
    pub file: Option<String>,
    #[arg(long, value_parser = de::<AttachmentId>, conflicts_with = "description")]
    pub version: Option<AttachmentId>,
    /// Add the note on the item description; with `--lines` only.
    #[arg(long)]
    pub description: bool,
    /// The marked words; with `--lines` only.
    #[arg(long)]
    pub quote: Option<String>,
    /// Add a note on lines `A-B`.
    #[arg(long, value_parser = lines, conflicts_with_all = ["edit", "delete"])]
    pub lines: Option<LineRange>,
    /// Edit this note.
    #[arg(long, value_parser = de::<NoteId>, conflicts_with = "delete")]
    pub edit: Option<NoteId>,
    /// Delete this note.
    #[arg(long, value_parser = de::<NoteId>, conflicts_with = "body_file")]
    pub delete: Option<NoteId>,
    /// Note body, `-` = stdin.
    #[arg(long)]
    pub body_file: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct Branch {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    pub name: String,
}

#[derive(Debug, Args)]
pub struct IdSha {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<GitSha>)]
    pub sha: GitSha,
}

#[derive(Debug, Args)]
pub struct Pushed {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<GitSha>)]
    pub sha: GitSha,
    /// The open PR of the item's branch, when the board has none yet.
    #[arg(long)]
    pub pr: Option<u32>,
}

#[derive(Debug, Args)]
pub struct Dispatched {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long, value_parser = de::<DispatchId>)]
    pub dispatch: DispatchId,
    #[arg(long, value_parser = de::<TaskId>)]
    pub task: TaskId,
    #[arg(long)]
    pub worktree: String,
    #[arg(long, value_parser = de::<Handle>)]
    pub handle: Handle,
    #[arg(long, value_parser = de::<AgentName>)]
    pub agent: AgentName,
    #[arg(long, value_parser = de::<ModelName>)]
    pub model: Option<ModelName>,
}

#[derive(Debug, Args)]
pub struct Cleanup {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// `removed` or `kept:<why>`, one per record in order.
    #[arg(long, required = true, value_parser = de::<WorktreeFate>)]
    pub fate: Vec<WorktreeFate>,
}

#[derive(Debug, Args)]
pub struct End {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long, value_parser = de::<EndReason>)]
    pub reason: EndReason,
    #[arg(long)]
    pub cause: Option<String>,
}

#[derive(Debug, Args)]
pub struct Pause {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long, value_parser = de::<GitSha>)]
    pub sha: Option<GitSha>,
    #[arg(long)]
    pub note: Option<String>,
}

#[derive(Debug, Args)]
pub struct Ruling {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long)]
    pub quote: String,
}

#[derive(Debug, Subcommand)]
pub enum Thread {
    /// POST /api/items/{id}/commands
    Open(ThreadOpen),
    /// POST /api/items/{id}/commands
    Reply(ThreadReply),
    /// POST /api/items/{id}/commands
    Resolve(ThreadResolve),
    /// POST /api/items/{id}/commands
    Reopen(ThreadRef),
    /// POST /api/items/{id}/threads/{th}/read
    Read(ThreadRead),
}

/// `pernix message` (foreman-messages C6). `ask` and `finish` need the foreman.
#[derive(Debug, Subcommand)]
pub enum Message {
    /// Unfinished messages, one line each. GET /api/messages
    List,
    /// One message: text, images with their local paths, history. GET /api/messages/{id}
    Show(MessageRef),
    /// Ask the human a question about a message. POST /api/messages/{id}/ask
    Ask(MessageText),
    /// Finish a message with its result and the items it created. POST /api/messages/{id}/finish
    Finish(MessageFinish),
}

#[derive(Debug, Args)]
pub struct MessageRef {
    #[arg(value_parser = de::<MessageId>)]
    pub id: MessageId,
}

/// Text of a message step: `--body` or `--body-file`.
#[derive(Debug, Args)]
pub struct MessageBody {
    #[arg(
        long,
        required_unless_present = "body_file",
        conflicts_with = "body_file"
    )]
    pub body: Option<String>,
    /// Body file, `-` = stdin.
    #[arg(long)]
    pub body_file: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct MessageText {
    #[arg(value_parser = de::<MessageId>)]
    pub id: MessageId,
    #[command(flatten)]
    pub text: MessageBody,
}

#[derive(Debug, Args)]
pub struct MessageFinish {
    #[arg(value_parser = de::<MessageId>)]
    pub id: MessageId,
    #[command(flatten)]
    pub text: MessageBody,
    /// Item the message led to (repeatable); each must exist.
    #[arg(long = "item", value_parser = de::<ItemId>)]
    pub items: Vec<ItemId>,
}

/// `pernix chat` (Help chats, R7). Reads also take `--json`; every write sends a key.
#[derive(Debug, Subcommand)]
pub enum Chat {
    /// Set up Help: folder, Orca entry, first question. `--status` reads its state. Human; foreman
    /// with `--quote`. GET /api/help, POST /api/help/setup
    Setup(ChatSetup),
    /// Start a chat; with a first question from the text or stdin (`-`). POST /api/chats
    New(ChatNew),
    /// Ask a question in a chat; text or stdin (`-`). POST /api/chats/{id}/messages
    Send(ChatSend),
    /// Chats, newest change first; `--archived` lists archived ones. GET /api/chats
    List(ChatList),
    /// Entries of a chat, newest last; `--before` reads older ones. GET /api/chats/{id}
    Read(ChatRead),
    /// Search titles and messages; `--archived` searches archived chats too. GET /api/chats/search
    Search(ChatSearch),
    /// Archive a chat (stops its running answer). POST /api/chats/{id}/archive
    Archive(ChatRef),
    /// Make an archived chat active. POST /api/chats/{id}/activate
    Activate(ChatRef),
    /// Stop the running answer of a chat. POST /api/chats/{id}/stop
    Stop(ChatRef),
    /// Ask the newest question again. POST /api/chats/{id}/again
    Again(ChatRef),
    /// Delete an archived chat; asks unless `--yes`. DELETE /api/chats/{id}
    Delete(ChatDelete),
    /// Change the agent of a chat from its next question on. PUT /api/chats/{id}/agent
    Agent(ChatAgent),
    /// The answer of Help, from the help agent of the chat; text from stdin only. POST /api/chats/{id}/reply
    Reply(ChatReply),
}

#[derive(Debug, Args)]
pub struct ChatRef {
    /// The chat (`ch_...`).
    pub chat: String,
}

/// The agent of a chat, with model and effort.
#[derive(Debug, Args)]
pub struct ChatAgentArgs {
    /// `claude`, `opencode`, `antigravity` or `codex`.
    #[arg(long, value_parser = de::<AgentName>)]
    pub agent: AgentName,
    /// Absent: the agent's own default model.
    #[arg(long, value_parser = de::<ModelName>, requires = "agent")]
    pub model: Option<ModelName>,
    /// Absent: the agent's own default effort.
    #[arg(long, value_parser = de::<Effort>, requires = "agent")]
    pub effort: Option<Effort>,
}

#[derive(Debug, Args)]
pub struct ChatSetup {
    /// Set up with this agent (stored as the "Help chats" setting).
    #[arg(long, value_parser = de::<AgentName>, conflicts_with = "status")]
    pub agent: Option<AgentName>,
    /// Absent: the agent's own default model.
    #[arg(long, value_parser = de::<ModelName>, requires = "agent", conflicts_with = "status")]
    pub model: Option<ModelName>,
    /// Absent: the agent's own default effort.
    #[arg(long, value_parser = de::<Effort>, requires = "agent", conflicts_with = "status")]
    pub effort: Option<Effort>,
    /// Print the state of Help and the agents that can run it.
    #[arg(long, conflicts_with_all = ["agent", "quote"])]
    pub status: bool,
    /// The human's words, verbatim: needed by the foreman.
    #[arg(long, conflicts_with = "status")]
    pub quote: Option<String>,
}

#[derive(Debug, Args)]
pub struct ChatNew {
    #[command(flatten)]
    pub agent: ChatAgentOpt,
    /// The first question; `-` reads it from stdin. Without it the chat starts empty.
    pub text: Option<String>,
}

/// The optional agent of a new chat.
#[derive(Debug, Args)]
pub struct ChatAgentOpt {
    /// Agent of the chat; absent: the "Help chats" setting.
    #[arg(long, value_parser = de::<AgentName>)]
    pub agent: Option<AgentName>,
    /// Absent: the agent's own default model.
    #[arg(long, value_parser = de::<ModelName>, requires = "agent")]
    pub model: Option<ModelName>,
    /// Absent: the agent's own default effort.
    #[arg(long, value_parser = de::<Effort>, requires = "agent")]
    pub effort: Option<Effort>,
}

#[derive(Debug, Args)]
pub struct ChatSend {
    pub chat: String,
    /// The question; `-` reads it from stdin.
    pub text: String,
}

#[derive(Debug, Args)]
pub struct ChatList {
    #[arg(long)]
    pub archived: bool,
}

#[derive(Debug, Args)]
pub struct ChatRead {
    pub chat: String,
    /// Entries numbered below this one.
    #[arg(long)]
    pub before: Option<u32>,
}

#[derive(Debug, Args)]
pub struct ChatSearch {
    /// Part of a word, any case.
    pub words: String,
    #[arg(long)]
    pub archived: bool,
}

#[derive(Debug, Args)]
pub struct ChatDelete {
    pub chat: String,
    /// Delete without asking. Needed when there is no terminal to ask on.
    #[arg(long)]
    pub yes: bool,
}

#[derive(Debug, Args)]
pub struct ChatAgent {
    pub chat: String,
    #[command(flatten)]
    pub agent: ChatAgentArgs,
}

#[derive(Debug, Args)]
pub struct ChatReply {
    pub chat: String,
    /// The question this answer is for (its entry number).
    #[arg(long)]
    pub question: u32,
    /// A short line while the answer is still being worked out.
    #[arg(long)]
    pub note: bool,
    /// `page:<path>`, `item:<id>` or `file:<path>[:<line>]`; repeatable.
    #[arg(long = "source", value_name = "kind:value")]
    pub sources: Vec<String>,
    /// Item the answer shows as a card (repeatable).
    #[arg(long = "item", value_parser = de::<ItemId>)]
    pub items: Vec<ItemId>,
}

/// Exactly one reply mark on a thread post (the group holds no other argument).
#[derive(Debug, Args)]
#[group(id = "reply", required = true, multiple = false)]
pub struct ReplyMark {
    /// The post asks the human something: a question, an approval, a choice. The thread
    /// waits for their reply until they post in it or it is resolved.
    #[arg(long)]
    pub needs_reply: bool,
    /// The post asks the human nothing: a status, a result, or an answer to their question.
    /// No reply is due.
    #[arg(long)]
    pub no_reply: bool,
}

#[derive(Debug, Args)]
pub struct PostArgs {
    #[arg(
        long,
        required_unless_present = "body_file",
        conflicts_with = "body_file"
    )]
    pub body: Option<String>,
    /// Body file, `-` = stdin.
    #[arg(long)]
    pub body_file: Option<PathBuf>,
    #[command(flatten)]
    pub reply: ReplyMark,
    #[arg(long, value_parser = de::<ItemId>)]
    pub cite: Vec<ItemId>,
    /// PNG, JPEG, GIF or WebP (repeatable).
    #[arg(long)]
    pub image: Vec<PathBuf>,
}

#[derive(Debug, Args)]
pub struct ThreadOpen {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// Thread title, 1-120 chars after trim, no control chars.
    #[arg(long)]
    pub title: Option<String>,
    #[command(flatten)]
    pub post: PostArgs,
}

#[derive(Debug, Args)]
pub struct ThreadReply {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<ThreadId>)]
    pub thread: ThreadId,
    #[command(flatten)]
    pub post: PostArgs,
}

#[derive(Debug, Args)]
pub struct ThreadResolve {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<ThreadId>)]
    pub thread: ThreadId,
    #[arg(long)]
    pub note: Option<String>,
}

#[derive(Debug, Args)]
pub struct ThreadRef {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<ThreadId>)]
    pub thread: ThreadId,
}

#[derive(Debug, Args)]
pub struct ThreadRead {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<ThreadId>)]
    pub thread: ThreadId,
    /// Mark read up to this post (default: the newest).
    #[arg(long, value_parser = de::<PostId>)]
    pub up_to: Option<PostId>,
}

#[derive(Debug, Subcommand)]
pub enum Doc {
    /// POST /api/items/{id}/commands
    Upload(DocUpload),
    /// POST /api/items/{id}/commands
    Submit(DocRef),
    /// POST /api/items/{id}/commands
    Approve(DocApprove),
    /// POST /api/items/{id}/commands
    Decide(DocDecide),
}

#[derive(Debug, Args)]
pub struct DocRef {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<DocKind>)]
    pub doc: DocKind,
}

#[derive(Debug, Args)]
pub struct DocUpload {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<DocKind>)]
    pub doc: DocKind,
    pub path: PathBuf,
}

/// Answers an open doc decision (R7.4): exactly one of `--fits` and `--matters`.
#[derive(Debug, Args)]
pub struct DocDecide {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<DocKind>)]
    pub doc: DocKind,
    /// The doc still fits the changed doc: its approval stays.
    #[arg(long, conflicts_with = "matters", required_unless_present = "matters")]
    pub fits: bool,
    /// The doc does not fit: it goes back to draft and needs a new approval.
    #[arg(long, conflicts_with = "fits", required_unless_present = "fits")]
    pub matters: bool,
    /// Why. Required; a refusal (exit 10) when blank or missing.
    #[arg(long)]
    pub reason: Option<String>,
}

#[derive(Debug, Args)]
pub struct DocApprove {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<DocKind>)]
    pub doc: DocKind,
    /// Hash reviewed; default = the doc's current hash.
    #[arg(long, value_parser = de::<ContentHash>)]
    pub hash: Option<ContentHash>,
    /// verbal or auto-approve; required inside an Orca terminal, else `cli`.
    #[arg(long, value_parser = de::<Via>)]
    pub via: Option<Via>,
    #[arg(long)]
    pub quote: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Review {
    /// Upload the report and record the verdict. POST /api/items/{id}/commands
    Record(ReviewRecord),
}

#[derive(Debug, Args)]
pub struct ReviewRecord {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    pub path: PathBuf,
    #[arg(long, value_parser = de::<Verdict>)]
    pub verdict: Verdict,
    /// The head SHA you reviewed; refused unless it is the open round's head.
    #[arg(long, value_parser = de::<GitSha>)]
    pub head: GitSha,
    /// Finding count of this round (0-65535).
    #[arg(long)]
    pub findings: Option<u16>,
}

#[derive(Debug, Subcommand)]
pub enum Spike {
    /// Upload the report and record it. POST /api/items/{id}/commands
    Report(SpikeReport),
    /// Accept the report (foreman or human). POST /api/items/{id}/commands
    Accept(SpikeAccept),
}

#[derive(Debug, Args)]
pub struct SpikeReport {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    pub path: PathBuf,
}

#[derive(Debug, Args)]
pub struct SpikeAccept {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// Why no follow-up item is created.
    #[arg(long)]
    pub no_follow_up: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Qa {
    /// POST /api/items/{id}/commands
    Run(QaRun),
    /// POST /api/items/{id}/commands
    Waive(QaWaive),
}

#[derive(Debug, Args)]
pub struct QaRun {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    pub path: PathBuf,
    #[arg(long, value_parser = de::<GitSha>)]
    pub head: GitSha,
    /// `NAME=pass|blocked|fail:code|fail:case|fail:env` (repeatable).
    #[arg(long = "case")]
    pub cases: Vec<String>,
    /// `NAME=FOLLOWUP:REASON` (repeatable).
    #[arg(long = "waive")]
    pub waives: Vec<String>,
}

#[derive(Debug, Args)]
pub struct QaWaive {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    /// The run: its 0-based index in the item's QA runs (the first run is 0), or its report
    /// attachment id (`at_…`).
    #[arg(long, value_parser = run_ref)]
    pub run: RunRef,
    #[arg(long)]
    pub case: String,
    #[arg(long, value_parser = de::<ItemId>)]
    pub follow_up: ItemId,
    #[arg(long)]
    pub reason: String,
}

/// `qa waive --run`: a 0-based run index or a run report attachment id (PF24).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunRef {
    Index(u16),
    Attachment(AttachmentId),
}

fn run_ref(s: &str) -> Result<RunRef, String> {
    s.parse()
        .map(RunRef::Index)
        .or_else(|_| AttachmentId::parse(s).map(RunRef::Attachment))
        .map_err(|_| "expected a 0-based run index or a run attachment id (at_…)".to_owned())
}

#[derive(Debug, Subcommand)]
pub enum Pr {
    /// POST /api/items/{id}/commands
    GrantMerge(IdOnly),
    /// POST /api/items/{id}/commands
    RevokeMerge(IdOnly),
    /// POST /api/items/{id}/commands
    Ci(PrCi),
    /// POST /api/items/{id}/commands
    Conflict(Toggle),
    /// POST /api/items/{id}/commands
    Merged(IdSha),
    /// POST /api/items/{id}/commands
    Verdict(PrVerdictArgs),
    /// POST /api/items/{id}/commands
    Merge(IdOnly),
    /// POST /api/items/{id}/commands
    MergeRefused(PrMergeRefused),
}

#[derive(Debug, Args)]
pub struct PrMergeRefused {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long, value_parser = de::<GitSha>)]
    pub head: GitSha,
    #[arg(long)]
    pub message: String,
}

#[derive(Debug, Args)]
pub struct PrCi {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(long, value_parser = de::<GitSha>)]
    pub head: GitSha,
    /// `pending|green|red:own|red:infra|red:flake`.
    #[arg(long, value_parser = de::<Ci>)]
    pub ci: Ci,
}

#[derive(Debug, Args)]
pub struct PrVerdictArgs {
    #[arg(value_parser = de::<ItemId>)]
    pub id: ItemId,
    #[arg(value_parser = de::<PrVerdict>)]
    pub verdict: PrVerdict,
}

#[derive(Debug, Subcommand)]
pub enum Repo {
    /// POST /api/repos/push-policy
    Push(RepoPush),
    /// POST /api/repos/sync
    Sync(RepoArg),
    /// POST /api/repos/login
    Login(RepoLogin),
}

#[derive(Debug, Args)]
pub struct RepoArg {
    /// Orca repo id or unique repo name, as `pernix system` prints them.
    #[arg(value_parser = repo_key)]
    pub repo: RepoKey,
}

#[derive(Debug, Args)]
pub struct RepoPush {
    /// Orca repo id or unique repo name, as `pernix system` prints them.
    #[arg(value_parser = repo_key)]
    pub repo: RepoKey,
    /// on or off.
    #[arg(value_parser = on_off, action = clap::ArgAction::Set)]
    pub on: bool,
}

#[derive(Debug, Args)]
pub struct RepoLogin {
    /// Orca repo id or unique repo name, as `pernix system` prints them.
    #[arg(value_parser = repo_key)]
    pub repo: RepoKey,
    /// GitHub login; absent = resolved with `gh`.
    #[arg(long)]
    pub login: Option<String>,
    /// Machine name written with this clone's item files (`pernix.machine`); the daemon validates it.
    #[arg(long)]
    pub machine: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Logins {
    /// Own logins; none given = every gh account. PUT /api/logins
    Set(LoginsSet),
}

#[derive(Debug, Args)]
pub struct LoginsSet {
    pub logins: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum Session {
    /// End every UI session. DELETE /api/session
    Revoke,
}

#[derive(Debug, Subcommand)]
pub enum Orca {
    /// Queue an Orca read. POST /api/orca/read-now
    ReadNow,
}

#[derive(Debug, Subcommand)]
pub enum Daemon {
    /// Daemon health. GET /healthz
    Status,
    /// Install the binaries and register the daemon to start at login.
    Install {
        /// Directory holding the `pernix` and `pernixd` binaries to install.
        #[arg(long, value_name = "dir")]
        from: Option<PathBuf>,
        /// Skip, changing nothing, when `pernix daemon uninstall` left its marker.
        #[arg(long)]
        respect_uninstall: bool,
    },
    /// Remove the login service and installed binaries.
    Uninstall {
        /// Also delete the data directory contents Pernix owns; keeps install.lock and the uninstall marker.
        #[arg(long)]
        purge: bool,
    },
    /// Enable the login service and start the daemon.
    Start,
    /// Disable the login service and stop the daemon.
    Stop,
    /// Stop, then start the daemon.
    Restart,
}

#[derive(Debug, Args)]
pub struct OpenArgs {
    /// Print the URL only.
    #[arg(long)]
    pub no_browser: bool,
    /// Print a one-use pairing link for an added address, no browser.
    /// POST /api/settings/listen/pair
    #[arg(long, value_name = "addr")]
    pub addr: Option<String>,
}

/// `pernix watch` flags as given; every rule is checked by `watch::WatchOpts::validate`.
#[derive(Debug, Args)]
pub struct WatchArgs {
    #[arg(long = "item", value_name = "id")]
    pub items: Vec<String>,
    #[arg(long = "thread", value_name = "id:thread")]
    pub threads: Vec<String>,
    #[arg(long, action = clap::ArgAction::Count)]
    pub board: u8,
    #[arg(long, value_name = "key")]
    pub project: Vec<String>,
    #[arg(long, value_name = "key")]
    pub repo: Vec<String>,
    #[arg(long, action = clap::ArgAction::Count)]
    pub no_board: u8,
    #[arg(long, action = clap::ArgAction::Count)]
    pub drain: u8,
    #[arg(long, action = clap::ArgAction::Count)]
    pub agy: u8,
}

#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Markdown file, `-` = stdin.
    pub path: PathBuf,
    /// Item whose attachments images resolve against.
    #[arg(long, value_parser = de::<ItemId>)]
    pub item: Option<ItemId>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::{CaseOutcome, FailClass, RedCause, Stage};

    #[test]
    fn repo_hint_only_for_repo_args() {
        assert!(repo_key("a b").unwrap_err().contains("use the repo id"));
        assert!(!de::<ProjectKey>("a b").unwrap_err().contains("repo id"));
        assert!(
            !de::<pernix_model::MachineName>("a b")
                .unwrap_err()
                .contains("repo id")
        );
        assert_eq!(repo_key("r1").unwrap().as_str(), "r1");
    }

    #[test]
    fn de_enums_and_newtype_variants() {
        assert_eq!(de::<Status>("in-progress"), Ok(Status::InProgress));
        assert_eq!(de::<Ci>("green"), Ok(Ci::Green));
        assert_eq!(de::<Ci>("red:flake"), Ok(Ci::Red(RedCause::Flake)));
        assert_eq!(
            de::<CaseOutcome>("fail:env"),
            Ok(CaseOutcome::Fail(FailClass::Env))
        );
        assert_eq!(
            de::<WorktreeFate>("kept:dirty: tree"),
            Ok(WorktreeFate::Kept("dirty: tree".into()))
        );
        assert!(de::<Ci>("red:bogus").is_err());
        assert!(
            de::<Status>("nope")
                .unwrap_err()
                .contains("unknown variant")
        );
        let h = format!("sha256:{}", "ab".repeat(32));
        assert!(de::<ContentHash>(&h).is_ok());
        assert!(de::<RepoKey>("org/repo:main").is_ok());
        assert!(de::<ItemId>("it_0123456789").is_ok());
        assert!(de::<ItemId>("it_xyz").is_err());
    }

    #[test]
    fn de_sets() {
        assert_eq!(de_set::<DocSet>("none"), Ok(DocSet::NONE));
        assert_eq!(
            de_set::<DocSet>("design,tasks"),
            Ok(DocSet::NONE.with(DocKind::Design).with(DocKind::Tasks))
        );
        assert_eq!(de_set::<Skips>("qa"), Ok(Skips::NONE.with(Stage::Qa)));
        assert!(de_set::<Skips>("qa,bogus").is_err());
        assert_eq!(de_set_or_default("default"), Ok(None));
        assert_eq!(de_set_or_default("none"), Ok(Some(DocSet::NONE)));
        assert_eq!(
            de_set_or_default("design"),
            Ok(Some(DocSet::NONE.with(DocKind::Design)))
        );
        assert!(de_set_or_default("bogus").is_err());
    }

    #[test]
    fn small_parsers() {
        assert_eq!(lines("3"), Ok(LineRange { start: 3, end: 3 }));
        assert_eq!(lines("7-9"), Ok(LineRange { start: 7, end: 9 }));
        assert!(lines("9-7").is_err() && lines("0-1").is_err() && lines("a-b").is_err());
        assert_eq!(on_off("on"), Ok(true));
        assert!(on_off("yes").is_err());
        assert!(key(&"k".repeat(32)).is_ok());
        assert!(key(&"k".repeat(33)).is_err());
        assert!(key("").is_err() && key("a b").is_err());
        assert_eq!(or_none::<Effort>("none"), Ok(OrNone(None)));
        assert_eq!(or_none::<Effort>("low"), Ok(OrNone(Some(Effort::Low))));
        assert_eq!(
            or_none::<Effort>("xhigh"),
            Ok(OrNone(Effort::parse("xhigh")))
        );
        assert!(or_none::<Effort>("X-High").is_err());
    }

    fn args(a: &[&str]) -> Vec<OsString> {
        std::iter::once("pernix")
            .chain(a.iter().copied())
            .map(OsString::from)
            .collect()
    }

    #[test]
    fn usage_is_first_line_only() {
        for bad in [
            &["item", "move", "it_0123456789", "--to", "nope"][..],
            &["item", "show", "bogus"],
            &["--key", &"k".repeat(33), "system"],
            &["--bogus"],
            &[],
        ] {
            match parse(args(bad)) {
                Err(Stop::Usage(Usage(m))) => assert!(!m.contains('\n') && !m.is_empty(), "{m}"),
                other => panic!("{bad:?}: {other:?}"),
            }
        }
        assert!(matches!(parse(args(&["--help"])), Err(Stop::Help(_))));
        assert!(matches!(parse(args(&["item", "help"])), Err(Stop::Help(_))));
    }

    #[test]
    fn globals_anywhere() {
        let c = parse(args(&[
            "system",
            "--json",
            "--timeout",
            "5",
            "--key",
            "abc",
        ]))
        .unwrap();
        assert!(c.global.json);
        assert_eq!(c.global.timeout, 5);
        assert_eq!(c.global.key.as_deref(), Some("abc"));
        assert_eq!(parse(args(&["system"])).unwrap().global.timeout, 30);
        assert!(matches!(
            parse(args(&["--timeout", "0", "system"])),
            Err(Stop::Usage(_))
        ));
    }

    /// A thread post names its reply mark: exactly one of `--needs-reply` and `--no-reply`.
    #[test]
    fn thread_post_takes_exactly_one_reply_mark() {
        let forms: [&[&str]; 2] = [
            &["thread", "open", "it_0123456789"],
            &["thread", "reply", "it_0123456789", "th_0123456789"],
        ];
        for form in forms {
            for marks in [&[][..], &["--needs-reply", "--no-reply"][..]] {
                let argv: Vec<&str> = [form, &["--body", "x"], marks].concat();
                assert!(
                    matches!(parse(args(&argv)), Err(Stop::Usage(_))),
                    "{argv:?}"
                );
            }
            for mark in ["--needs-reply", "--no-reply"] {
                let argv: Vec<&str> = [form, &["--body", "x", mark]].concat();
                assert!(parse(args(&argv)).is_ok(), "{argv:?}");
            }
        }
    }

    #[test]
    fn purge_help_names_what_stays() {
        let Err(Stop::Help(h)) = parse(args(&["daemon", "uninstall", "--help"])) else {
            panic!("help")
        };
        assert!(
            h.contains("keeps install.lock and the uninstall marker")
                && !h.contains("Also delete the data directory."),
            "{h}"
        );
    }

    #[test]
    fn clap_tree_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
