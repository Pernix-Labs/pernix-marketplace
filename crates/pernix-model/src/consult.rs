//! Consultation record (experts D6, D11): the lines of `items/<id>/consultations.jsonl`.
//! A consultation is a session of turns; a turn is `started`, `sent`, maybe `stop`, `ended`.

use serde::{Deserialize, Serialize};

use crate::actor::Actor;
use crate::id::{ConsultId, ProjectEventId};
use crate::role_agent::RoleAgent;
use crate::text::{ContentHash, Handle, MachineName};
use crate::time::Millis;

/// Bytes of one question (D6 store guard).
pub const QUESTION_MAX: usize = 1024 * 1024;
/// UTF-16 units of `lastAssistantMessage` Orca gives at most (a JavaScript string length); an
/// answer this long is `cut` (D6).
pub const ORCA_ANSWER_CAP: usize = 8000;

/// Which expert a turn asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExpertRef {
    /// Id of the project expert's add event.
    Project(ProjectEventId),
    /// A machine's global expert (`settings.json`); the `machine` of the line names where.
    Global,
}

/// A `--file` the question names (D8): no text, only what identifies the version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsultFile {
    pub name: Box<str>,
    pub bytes: u64,
    pub sha256: ContentHash,
}

/// One dirty or untracked file of the worktree (D3); `sha256` None = deleted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitFile {
    pub path: Box<str>,
    pub sha256: Option<ContentHash>,
}

/// `git status --porcelain=v2` of the asker's worktree just before the send (D3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitSnapshot {
    /// The worktree root it was read in: an end compares only a snapshot of the same root
    /// (review DATA-5). Empty in a line from before it.
    #[serde(default)]
    pub root: Box<str>,
    pub files: Vec<GitFile>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FailReason {
    /// The expert's terminal is gone from a good `terminal.list` read (D6a 4).
    Closed,
    Stopped,
    /// The question did not reach the expert. After a failed `terminal send` a live terminal
    /// stays for the next question (review R2-4); after a lost question (expert-agents D9a) it is
    /// closed.
    NotSent,
    /// Orca's row ended the turn with no text (expert-agents D8); the terminal stays open.
    NoAnswer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TurnOutcome {
    /// `a` is the expert's last message; `cut` when it is `ORCA_ANSWER_CAP` long.
    Answered {
        a: Box<str>,
        cut: bool,
    },
    Failed {
        reason: FailReason,
    },
}

/// One line of `consultations.jsonl` (D11).
#[allow(clippy::large_enum_variant)] // a session holds few lines; `Started` is the common one
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "line",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ConsultLine {
    Started {
        id: ConsultId,
        turn: u32,
        at: Millis,
        by: Actor,
        expert: ExpertRef,
        /// Id of the expert's last add or edit event; None in a global line from before
        /// global-experts D5.
        rev: Option<ProjectEventId>,
        name: Box<str>,
        agent: RoleAgent,
        machine: MachineName,
        terminal: Handle,
        q: Box<str>,
        files: Vec<ConsultFile>,
    },
    Sent {
        id: ConsultId,
        turn: u32,
        /// `submit.enteredAt` of the `terminal send` receipt (D6a 1).
        sent_at: Millis,
        git: Option<GitSnapshot>,
    },
    Stop {
        id: ConsultId,
        turn: u32,
        at: Millis,
        by: Actor,
    },
    Ended {
        id: ConsultId,
        turn: u32,
        at: Millis,
        outcome: TurnOutcome,
        ms: u64,
        /// None when no reader saw the send's snapshot (D3).
        changed_while_working: Option<Vec<Box<str>>>,
        /// One `ask` process saw both the send and the end.
        whole_wait: bool,
    },
}

/// The body of `POST /api/items/{id}/consultations`: what the CLI knows. pernixd fills the
/// rest of a `started` line itself (`by`, `machine`, `name`, `rev`, `agent`) from the caller
/// and the expert `expert` names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "line",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ConsultPost {
    Started {
        id: ConsultId,
        turn: u32,
        at: Millis,
        expert: ExpertRef,
        /// `rev` of the start view: required for a global expert, it tells pernixd which one
        /// (global-experts D5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<ProjectEventId>,
        terminal: Handle,
        q: Box<str>,
        files: Vec<ConsultFile>,
    },
    Sent {
        id: ConsultId,
        turn: u32,
        sent_at: Millis,
        git: Option<GitSnapshot>,
    },
    Ended {
        id: ConsultId,
        turn: u32,
        at: Millis,
        outcome: TurnOutcome,
        ms: u64,
        changed_while_working: Option<Vec<Box<str>>>,
        whole_wait: bool,
    },
}

impl ConsultPost {
    pub const fn id(&self) -> ConsultId {
        match self {
            Self::Started { id, .. } | Self::Sent { id, .. } | Self::Ended { id, .. } => *id,
        }
    }

    pub const fn turn(&self) -> u32 {
        match self {
            Self::Started { turn, .. } | Self::Sent { turn, .. } | Self::Ended { turn, .. } => {
                *turn
            }
        }
    }

    /// The `Idempotency-Key` suffix of this line kind.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Started { .. } => "started",
            Self::Sent { .. } => "sent",
            Self::Ended { .. } => "ended",
        }
    }
}

impl ConsultLine {
    pub const fn id(&self) -> ConsultId {
        match self {
            Self::Started { id, .. }
            | Self::Sent { id, .. }
            | Self::Stop { id, .. }
            | Self::Ended { id, .. } => *id,
        }
    }

    pub const fn turn(&self) -> u32 {
        match self {
            Self::Started { turn, .. }
            | Self::Sent { turn, .. }
            | Self::Stop { turn, .. }
            | Self::Ended { turn, .. } => *turn,
        }
    }
}
