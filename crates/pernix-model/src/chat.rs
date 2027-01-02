//! Help chats (design sections 3 and 4): the wire types of the chat routes and events, the refusal
//! codes, and the types of `chat.json` and the entry files. Pure values, no I/O.

use core::fmt;

use serde::{Deserialize, Serialize};

use crate::id::{Id, ItemId, Kind};
use crate::role_agent::RoleAgent;
use crate::text::{AgentName, Handle};
use crate::time::Millis;
use crate::wire::WaitKind;

/// `GET /api/help`: what Help is doing now, read by every page and by the CLI (R3.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpView {
    #[cfg_attr(feature = "ts", ts(inline))]
    pub state: HelpState,
    pub agent: Option<AgentName>,
    /// Only while `state` is `waiting`.
    pub terminal: Option<Handle>,
    pub reason: Option<Box<str>>,
    pub text: Box<str>,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub agents: Vec<HelpAgent>,
}

/// The state of Help. `unsupported` only on Windows, never stored. `terminal` is only set in
/// `waiting`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HelpState {
    Unsupported,
    NotSetUp,
    Starting,
    Waiting,
    Ready,
    NoAgent,
}

/// One agent of `HELP_CHAT_AGENTS` and whether it can run Help now.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpAgent {
    pub agent: AgentName,
    pub usable: bool,
    pub reason: Option<Box<str>>,
    /// Set when Pernix can't check the sign-in; the agent may still be chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub note: Option<Box<str>>,
}

/// One chat in a list. `terminal` and `wait` belong to the newest turn and are set only while it
/// waits at the computer.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatHead {
    pub id: ChatId,
    pub title: Box<str>,
    pub archived_at: Option<Millis>,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub opened_by: Author,
    pub agent: RoleAgent,
    pub created_at: Millis,
    pub changed_at: Millis,
    pub last_entry: u32,
    /// State of the newest turn; null while the chat has no turn.
    #[cfg_attr(feature = "ts", ts(inline))]
    pub state: Option<TurnState>,
    pub wait: Option<WaitKind>,
    pub terminal: Option<Handle>,
    pub new_answer: bool,
}

/// `GET /api/chats/{id}`: the head, then the entries oldest first. `earlier` says older entries
/// exist; load them with `before=<first n>`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    pub chat: ChatHead,
    pub earlier: bool,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub entries: Vec<ChatEntry>,
}

/// One entry of a chat: a turn or a change of agent.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ChatEntry {
    Turn(Turn),
    Agent {
        n: u32,
        at: Millis,
        #[cfg_attr(feature = "ts", ts(inline))]
        from: RoleAgent,
        #[cfg_attr(feature = "ts", ts(inline))]
        to: RoleAgent,
    },
}

/// One question and its answer, or its failure (file `n`, kind `turn`).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub n: u32,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub question: ChatQuestion,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub state: TurnState,
    /// Waits for a free terminal.
    pub queued: bool,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub notes: Vec<ChatNote>,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub answer: Option<ChatAnswer>,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub reason: Option<NoAnswerReason>,
    /// The sentence for the person.
    pub detail: Option<Box<str>>,
    pub wait: Option<WaitKind>,
    pub terminal: Option<Handle>,
}

/// The states of a turn. `waiting-to-start`, `working` and `waiting-at-computer` run.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TurnState {
    WaitingToStart,
    Working,
    WaitingAtComputer,
    Answered,
    Stopped,
    NoAnswer,
}

/// Why a turn got no answer.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoAnswerReason {
    AgentMissing,
    NotSignedIn,
    CouldNotStart,
    Ended,
    TerminalClosed,
    OrcaUnreachable,
    ComputerRestarted,
    NoText,
    HelpNotReady,
}

/// The question of a turn. `again` is the entry number asked again, null for a new question.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatQuestion {
    #[cfg_attr(feature = "ts", ts(inline))]
    pub by: Author,
    pub at: Millis,
    pub text: Box<str>,
    pub again: Option<u32>,
}

/// A note the agent sent while it worked on the question.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatNote {
    pub at: Millis,
    pub text: Box<str>,
}

/// The answer of a turn. `html` is empty in the file; the API fills it from `text` when it answers.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAnswer {
    #[cfg_attr(feature = "ts", ts(inline))]
    pub by: Author,
    pub agent: RoleAgent,
    pub at: Millis,
    pub text: Box<str>,
    pub html: Box<str>,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub taken: Option<Taken>,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub sources: Vec<ChatSource>,
    pub items: Vec<ItemId>,
}

/// What of the answer was taken from the last message of the agent (R9.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Taken {
    LastMessage,
    LastMessageCut,
}

/// A source of an answer, as stored and sent. `label` of a `file` is the text to show.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ChatSource {
    Page {
        path: Box<str>,
    },
    Item {
        id: ItemId,
    },
    File {
        path: Box<str>,
        line: Option<u32>,
        label: Box<str>,
    },
}

/// A source in the body of `reply`: no `label`, the service makes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ReplySource {
    Page { path: Box<str> },
    Item { id: ItemId },
    File { path: Box<str>, line: Option<u32> },
}

/// `POST /api/chats/{id}/reply` (CLI only): the answer of the help agent of the chat. `question`
/// is the entry number `n`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChatReply {
    pub question: u32,
    pub note: bool,
    pub text: Box<str>,
    pub sources: Vec<ReplySource>,
    pub items: Vec<ItemId>,
}

/// Who wrote a question or an answer. An unknown `kind` reads as another agent (R1.8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Author {
    Human,
    Help,
    #[serde(other)]
    Other,
}

/// A hit of a search. `where` names the part of the chat that matched.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub chat: ChatId,
    pub title: Box<str>,
    pub archived: bool,
    pub changed_at: Millis,
    pub archived_at: Option<Millis>,
    #[serde(rename = "where")]
    #[cfg_attr(feature = "ts", ts(inline))]
    pub place: HitWhere,
    pub entry: Option<u32>,
    pub snippet: Box<str>,
}

/// The part of a chat a search hit matched.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HitWhere {
    Title,
    Question,
    Note,
    Answer,
}

/// Event `chat` on the UI stream: one change of a chat.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatEvent {
    pub chat: ChatId,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub change: ChatChange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub entry: Option<u32>,
}

/// What changed in a chat (`ChatEvent.change`). A new `wait` is a `turn` change.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChatChange {
    Created,
    Turn,
    Title,
    Agent,
    Archived,
    Active,
    Seen,
    Deleted,
}

/// Event `help` on the UI stream: Help changed; the page rereads `GET /api/help`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpEvent {}

/// Kind marker of `ch_` ids (`<ch_ + 10 hex>`, as the message id).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChatK {}

impl Kind for ChatK {
    const PREFIX: &'static str = "ch";
}

/// `ch_` id of a help chat.
pub type ChatId = Id<ChatK>;

/// A refused chat action. Its `code` is the refusal's text key; `help-not-ready` carries the
/// state of Help (R3.3). The statuses are in `pernix-api`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum ChatRefusal {
    TurnRuns,
    NoTurn,
    NotRepeatable,
    Late,
    NotArchived,
    HelpNotReady { help: Box<HelpView> },
    AgentUnusable { reason: Box<str> },
    OrcaUnreachable,
    Windows,
    BadSource { reason: Box<str> },
    ReadOnly,
}

impl fmt::Display for ChatRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TurnRuns => f.write_str("An answer is running. You can stop it."),
            Self::NoTurn => f.write_str("No answer is running."),
            Self::NotRepeatable => f.write_str(
                "Only the newest question can be asked again, and only after it stopped or got no answer.",
            ),
            Self::Late => f.write_str("This answer is over. Ask a new question."),
            Self::NotArchived => f.write_str("Archive the chat before you delete it."),
            Self::HelpNotReady { .. } => f.write_str("Help isn't ready. Run: pernix chat setup"),
            Self::AgentUnusable { reason } => write!(f, "Help can't run on this agent: {reason}."),
            Self::OrcaUnreachable => f.write_str("Pernix can't reach Orca. Open Orca and try again."),
            Self::Windows => f.write_str("Help doesn't work on Windows yet."),
            Self::BadSource { reason } => f.write_str(reason),
            Self::ReadOnly => f.write_str("Help can't do this. Only the person can."),
        }
    }
}

/// `<data>/chats/<ch_id>/chat.json`: the head of a chat as stored (section 4). Unknown fields are
/// ignored on read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatFile {
    pub v: u32,
    pub id: ChatId,
    pub title: Box<str>,
    /// How the title was made, e.g. `first-words`.
    pub title_by: Box<str>,
    pub opened_by: Author,
    pub created_at: Millis,
    pub archived_at: Option<Millis>,
    pub agent: RoleAgent,
    /// Entry number the human has seen last.
    pub seen: u32,
    pub key: Box<str>,
    /// Fingerprint of the request that made the chat; a retry with the same key must match it.
    #[serde(default, skip_serializing_if = "unset")]
    pub fp: Box<str>,
    /// Time of the newest change of the head; missing in files written before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_at: Option<Millis>,
}

/// `<data>/chats/<ch_id>/000001.json`: one entry as stored, a turn or a change of agent
/// (section 4). `wait` is stored with the state, so it survives a restart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum EntryFile {
    Turn(Box<TurnFile>),
    Agent(AgentFile),
}

/// A stored turn (section 4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnFile {
    pub v: u32,
    pub n: u32,
    pub key: Box<str>,
    pub question: ChatQuestion,
    pub state: TurnState,
    /// Set once the question went to a terminal.
    pub sent: Option<SentFile>,
    pub tries: u32,
    pub notes: Vec<ChatNote>,
    pub answer: Option<ChatAnswer>,
    pub reason: Option<NoAnswerReason>,
    pub detail: Option<Box<str>>,
    pub wait: Option<WaitKind>,
    /// Fingerprint of the question's request; a retry with the same key must match it.
    #[serde(default, skip_serializing_if = "unset")]
    pub fp: Box<str>,
    /// Time of the newest change of the turn; missing in files written before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_at: Option<Millis>,
    /// Keys of the notes and the answer, with the fingerprint of each request (R14.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<ReplyKeyFile>,
}

/// The key of one note or answer of a turn, and the fingerprint of its request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyKeyFile {
    pub key: Box<str>,
    pub fp: Box<str>,
}

/// Where and when a question was sent. `boot` is the computer's boot id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SentFile {
    pub at: Millis,
    pub handle: Handle,
    pub boot: Box<str>,
}

/// A stored change of agent (section 4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFile {
    pub v: u32,
    pub n: u32,
    pub key: Box<str>,
    pub at: Millis,
    pub from: RoleAgent,
    pub to: RoleAgent,
    /// Fingerprint of the request that made the change; a retry with the same key must match it.
    #[serde(default, skip_serializing_if = "unset")]
    pub fp: Box<str>,
}

/// Unset text in a stored file is left out of it, so files written without it read back the same.
fn unset(s: &str) -> bool {
    s.is_empty()
}
