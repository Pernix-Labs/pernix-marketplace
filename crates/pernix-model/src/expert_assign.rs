//! Expert assignment on an item (it_6ecb454421 D1, D2, D5, D8, D12): the lines of
//! `items/<id>/experts.jsonl`, the body that writes them, and the item view.

use serde::{Deserialize, Serialize};

use crate::actor::Actor;
use crate::docs::DocKind;
use crate::history::Channel;
use crate::id::ProjectEventId;
use crate::role_agent::AgentRole;
use crate::text::{AgentName, IdemKey, MachineName, ModelName};
use crate::time::Millis;

/// Where an assignment applies (D12, R1.2).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemPart {
    Whole,
    Requirements,
    Design,
    TestCases,
    Tasks,
}

/// One line of `items/<id>/experts.jsonl` (D2). Name and agent unit are kept beside the id, plus
/// the computer of a global or local expert, so another computer can show the row without a lookup (D4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "line",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ExpertAssignLine {
    Assigned {
        key: IdemKey,
        at: Millis,
        by: Actor,
        channel: Channel,
        expert: ProjectEventId,
        name: Box<str>,
        agent: AgentName,
        /// Absent: the agent's default, or a line of an older pernixd.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<ModelName>,
        part: ItemPart,
        /// The computer of a global or a local expert; absent for an expert in git.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        computer: Option<MachineName>,
        /// Absent: not required (required-consult D1).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        required: bool,
    },
    /// `from` is the expert the row held before; the row moves to `expert`.
    Changed {
        key: IdemKey,
        at: Millis,
        by: Actor,
        channel: Channel,
        from: ProjectEventId,
        from_name: Box<str>,
        expert: ProjectEventId,
        name: Box<str>,
        agent: AgentName,
        /// Absent: the agent's default, or a line of an older pernixd.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<ModelName>,
        part: ItemPart,
        /// The computer of a global or a local expert; absent for an expert in git.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        computer: Option<MachineName>,
        /// Absent: not required (required-consult D1).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        required: bool,
        /// The mark the row had before this line (for History).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        was_required: bool,
    },
    Unassigned {
        key: IdemKey,
        at: Millis,
        by: Actor,
        channel: Channel,
        expert: ProjectEventId,
        name: Box<str>,
    },
    /// The record of a doc approved while a required expert had no answer (required-consult D6).
    /// It carries the approval's key. The names are kept, so later changes do not alter it.
    ApprovedWithout {
        key: IdemKey,
        at: Millis,
        by: Actor,
        channel: Channel,
        doc: DocKind,
        experts: Vec<MissingExpert>,
    },
}

/// An expert a doc waits for without an answer, with the name it had (required-consult D4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingExpert {
    pub expert: ProjectEventId,
    pub name: Box<str>,
}

/// The experts one doc waits for without an answer, of the item view (required-consult D4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingExperts {
    pub doc: DocKind,
    pub experts: Vec<MissingExpert>,
}

/// The body of `POST /api/items/{id}/experts` (D2): what the caller asks. pernixd fills the
/// rest of a line (`by`, `channel`, names, agent) itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ExpertAssignPost {
    Assign {
        expert: ProjectEventId,
        part: ItemPart,
        /// Absent: not required (required-consult R1.1).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        required: bool,
    },
    Change {
        from: ProjectEventId,
        to: ProjectEventId,
        part: ItemPart,
        /// Absent: keep the mark the row has (required-consult R1.2).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        required: Option<bool>,
    },
    Unassign {
        expert: ProjectEventId,
    },
}

/// Whether an assigned expert's row is live, or why not (D5): its project removed it, this
/// computer removed the global expert, or the global expert lives only on another computer.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExpertRowState {
    Here,
    RemovedProject,
    RemovedComputer,
    OnlyOn,
}

/// How often an assigned expert was asked, and by whom last (R3.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpertAsked {
    pub count: u32,
    pub last_by: Option<Actor>,
    pub last_role: Option<AgentRole>,
    pub last_at: Option<Millis>,
}

/// An assigned row of the item view (R3.3, R2.1, D4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignedExpert {
    pub expert: ProjectEventId,
    pub name: Box<str>,
    /// "Ask it about".
    pub description: Box<str>,
    pub agent: Box<str>,
    /// None = the agent's own default, or a removed expert.
    pub model: Option<ModelName>,
    pub part: ItemPart,
    pub by: Actor,
    pub at: Millis,
    pub state: ExpertRowState,
    /// The computer an `only-on` expert lives on, as its assignment line stored it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub computer: Option<Box<str>>,
    pub asked: ExpertAsked,
    pub required: bool,
    /// An answered question to this expert on the item, any part (required-consult Q1).
    pub answered: bool,
}

/// The word of the item that matched an expert, and whether the title or the description holds
/// it (R4.3). `place` is `title` or `description`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestReason {
    pub word: Box<str>,
    #[serde(rename = "in")]
    pub place: Box<str>,
}

/// A suggested expert of the item view (R4). Never stored (R4.6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedExpert {
    pub expert: ProjectEventId,
    pub name: Box<str>,
    pub agent: Box<str>,
    pub reason: SuggestReason,
}

/// An expert the person can assign to this item (R3.4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpertChoice {
    pub expert: ProjectEventId,
    pub name: Box<str>,
    pub agent: Box<str>,
    /// None = the agent's own default.
    pub model: Option<ModelName>,
}

/// `GET /api/items/{id}/experts` (design "Data and wire changes").
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemExperts {
    pub assigned: Vec<AssignedExpert>,
    pub suggested: Vec<SuggestedExpert>,
    pub choices: Vec<ExpertChoice>,
    /// The parts this item has, in the order the UI offers them.
    pub parts: Vec<ItemPart>,
}
