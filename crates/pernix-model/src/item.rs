//! The item and its scalar fields (R2, R7).

use serde::{Deserialize, Serialize};

use crate::actor::{ActorRef, AgentActor};
use crate::assignment::AssignmentRecord;
use crate::attachment::Attachment;
use crate::dag::Dag;
use crate::docs::{DocKind, DocSet, DocState};
use crate::history::{Event, History, Op};
use crate::id::{AttachmentId, ItemId};
use crate::note::{Note, Submission};
use crate::pr::PrState;
use crate::qa::QaState;
use crate::review::ReviewState;
use crate::status::{Category, ItemType, Priority, Size, Skips, Status};
use crate::text::{AgentName, GitSha, InlineStr, ModelName, ProjectKey, RepoKey};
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
    /// None = not set (an item from before priority existed has none).
    pub priority: Option<Priority>,
    /// Stored size. None = not set; see `size_resolved`.
    pub size: Option<Size>,
    pub category: Option<Category>,
    pub assignee: Assignee,
    pub deps: Vec<Dependency>,
    pub skips: Skips,
    /// Spec and Task. None = Use default (auto-approve-default D1).
    pub auto_approve: Option<DocSet>,
    /// None = Use default (auto-merge-default D1), Spec and Task (R9).
    pub auto_merge: Option<bool>,
    /// Task only. None = QA need undeclared. Always None on Spec and Spike.
    pub needs_qa: Option<bool>,
    /// Spike only. Boxed: 8 B on the other types.
    pub spike: Option<Box<SpikeState>>,
    /// Spec and Task, indexed by `DocKind` (a Task uses the test-cases slot only). Boxed: 8 B on a Spike.
    pub docs: Option<Box<[DocState; 4]>>,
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
    /// Spec DAG, None until materialized. Boxed: 8 B on items without one.
    pub dag: Option<Box<Dag>>,
}

impl Item {
    /// Stored size; a Task without one is Tiny (R5.2).
    pub fn size_resolved(&self) -> Option<Size> {
        self.size
            .or_else(|| (self.ty == ItemType::Task).then_some(Size::Tiny))
    }

    /// The newest priority event that set the current value was by the human or carries a quote (R2.3).
    /// `to` must match: after a merge the history's last line may belong to the value that lost.
    /// Newest is by event time, then later position: a merge appends the other clone's lines.
    pub fn priority_human_set(&self) -> bool {
        self.history
            .as_slice()
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match &e.op {
                Op::Priority { to, quote, .. } if Some(*to) == self.priority => {
                    Some(((e.at, i), e.actor == ActorRef::Human || quote.is_some()))
                }
                _ => None,
            })
            .max_by_key(|(newest, _)| *newest)
            .is_some_and(|(_, human)| human)
    }

    /// The newest event `pick` takes: by event time, then later position. A merge appends the
    /// other computer's lines, so file order is not time order.
    pub fn newest(&self, pick: impl Fn(&Op) -> bool) -> Option<&Event> {
        self.history
            .as_slice()
            .iter()
            .filter(|e| pick(&e.op))
            .max_by_key(|e| (e.at, e.seq))
    }

    /// Own value, else `default`, for every type (R9.1).
    pub fn auto_merge_resolved(&self, default: bool) -> bool {
        self.auto_merge.unwrap_or(default)
    }

    /// An item without its own value: its resolved value changes with the default.
    pub fn follows_default(&self) -> bool {
        self.auto_merge.is_none()
    }

    /// Own set, else the type's docs (default On) or none. Spec: all four, Task: test cases,
    /// Spike: always none (auto-approve-default D5, R3.6).
    pub fn auto_approve_resolved(&self, default: bool) -> DocSet {
        let all = match self.ty {
            ItemType::Spike => return DocSet::NONE,
            ItemType::Task => DocSet::NONE.with(DocKind::TestCases),
            ItemType::Spec => DocSet::ALL,
        };
        match self.auto_approve {
            Some(s) => s,
            None if default => all,
            None => DocSet::NONE,
        }
    }

    /// A Spec or Task without its own Auto Approve set: its resolved set changes with the default.
    pub fn approve_follows_default(&self) -> bool {
        self.ty != ItemType::Spike && self.auto_approve.is_none()
    }
}

/// Spike report and its acceptance. A new report clears `accepted`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpikeState {
    pub report: Option<AttachmentId>,
    pub accepted: Option<SpikeAccept>,
}

/// `no_follow_up` is the reason no follow-up item is created.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpikeAccept {
    pub by: ActorRef,
    pub at: Millis,
    pub no_follow_up: Option<Box<str>>,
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

// Effort value Orca lists for a model (ruling R-3b): 1-16 bytes `[a-z0-9-]`. `low`, `medium`,
// `high` always parse to their named variant, never `Other`. Plain comments: a doc comment
// would land in the generated `Effort.ts`.
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export_to = "web/src/api/", type = "string")
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effort {
    Low,
    Medium,
    High,
    Other(OtherEffort),
}

/// Private field: only `Effort::parse` builds one, so it never holds `low`, `medium` or `high`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OtherEffort(InlineStr<16>);

impl Effort {
    /// `None` unless 1-16 bytes of `[a-z0-9-]`.
    pub fn parse(s: &str) -> Option<Self> {
        let ok = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-';
        if s.is_empty() || !s.bytes().all(ok) {
            return None;
        }
        Some(match s {
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            _ => Self::Other(OtherEffort(InlineStr::new(s)?)),
        })
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Other(v) => v.0.as_str(),
        }
    }
}

impl Serialize for Effort {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Effort {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = <std::borrow::Cow<'de, str>>::deserialize(d)?;
        Self::parse(&s)
            .ok_or_else(|| serde::de::Error::custom("invalid effort: 1-16 bytes of [a-z0-9-]"))
    }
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
    /// Done without a pull request, by the human or the foreman on the human's word (T19).
    ClosedWithoutPr,
}
