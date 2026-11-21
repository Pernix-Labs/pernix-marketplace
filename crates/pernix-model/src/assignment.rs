//! Assignment records, one per dispatch attempt (R12).

use serde::{Deserialize, Serialize};

use crate::text::{DispatchId, GitSha, TaskId};
use crate::time::Millis;

/// Append-only; only `end`, `last_pushed`, `pause` and `worktree_fate` change (R12.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentRecord {
    pub dispatch: DispatchId,
    pub task: TaskId,
    pub worktree: Box<str>,
    /// Index into `Item.actors`.
    pub actor: u16,
    pub started: Millis,
    pub end: Option<AssignmentEnd>,
    pub last_pushed: Option<GitSha>,
    pub pause: Option<Pause>,
    pub worktree_fate: Option<WorktreeFate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentEnd {
    pub at: Millis,
    pub reason: EndReason,
    /// Set for `Failed`.
    pub cause: Option<Box<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EndReason {
    Done,
    Dropped,
    Failed,
    Superseded,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pause {
    pub at: Millis,
    pub sha: Option<GitSha>,
    pub note: Option<Box<str>>,
}

/// Cleanup result for one worktree (R11.7). `Kept` carries the reason.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorktreeFate {
    Removed,
    Kept(Box<str>),
}
