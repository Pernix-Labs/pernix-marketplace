//! The item and its scalar fields (R2, R7).

use serde::{Deserialize, Serialize};

use crate::actor::{ActorRef, AgentActor};
use crate::assignment::AssignmentRecord;
use crate::attachment::Attachment;
use crate::docs::{DocSet, DocState};
use crate::history::History;
use crate::id::ItemId;
use crate::note::{Note, Submission};
use crate::pr::PrState;
use crate::qa::QaState;
use crate::review::ReviewState;
use crate::status::{ItemType, Skips, Status};
use crate::text::{AgentName, GitSha, ModelName, ProjectKey, RepoKey};
use crate::thread::Thread;
use crate::time::Millis;

/// One board item. Collections are in time order (design "Item").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: ItemId,
    pub ty: ItemType,
    pub status: Status,
    pub status_since: Millis,
    pub title: Box<str>,
    pub description: Box<str>,
    pub project: ProjectKey,
    pub repo: RepoKey,
    pub agent: Option<AgentName>,
    pub model: Option<ModelName>,
    pub effort: Option<Effort>,
    pub assignee: Assignee,
    pub deps: Vec<Dependency>,
    pub skips: Skips,
    /// Spec only.
    pub auto_approve: DocSet,
    pub auto_merge: bool,
    /// Spec only, indexed by `DocKind`. Boxed so a One-Off pays 8 B.
    pub docs: Option<Box<[DocState; 3]>>,
    pub branch: Option<Box<str>>,
    pub head: Option<GitSha>,
    pub review: ReviewState,
    pub qa: QaState,
    pub pr: Option<PrState>,
    pub assignments: Vec<AssignmentRecord>,
    pub attachments: Vec<Attachment>,
    pub threads: Vec<Thread>,
    pub notes: Vec<Note>,
    pub submissions: Vec<Submission>,
    /// Intern table for `ActorRef::Agent(i)`, append-only (design D6).
    pub actors: Vec<AgentActor>,
    pub created_by: ActorRef,
    pub human_go: bool,
    pub relates_to: Box<[ItemId]>,
    pub outcome: Option<Outcome>,
    pub history: History,
    pub start_request: Option<StartRequest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartRequest {
    pub by: ActorRef,
    pub at: Millis,
    /// Restart of the open assignment (Q7 b1).
    pub restart: bool,
}

/// `Agent(i)` indexes `Item.actors`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Assignee {
    #[default]
    None,
    Human,
    Agent(u16),
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effort {
    Low,
    Medium,
    High,
}

/// `isBlockedBy` edge (R7.1). Resolved when `target` is Done.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub target: ItemId,
    pub until: Until,
    pub added_at: Millis,
}

/// Which of this item's moves the edge gates (requirements D1).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Until {
    #[default]
    Start,
    Implement,
    Merge,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Merged,
    Report,
    Dropped,
    Superseded(ItemId),
}
