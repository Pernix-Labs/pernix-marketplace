//! Assignment records, one per dispatch attempt (R12).

use serde::{Deserialize, Serialize};

use crate::item::Item;
use crate::text::{DispatchId, GitSha, MachineName, TaskId};
use crate::time::Millis;

/// Append-only; only `end`, `last_pushed`, `pause` and `worktree_fate` change (R12.5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The computer that started the agent (`pernix.machine`); left out when unknown (R12.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<MachineName>,
}

impl Item {
    /// True when this computer judges the item: the newest record names `here`, names no
    /// computer, or the item has no record (R12.1, R12.5).
    pub fn home(&self, here: Option<&MachineName>) -> bool {
        match self.assignments.last().and_then(|r| r.machine.as_ref()) {
            None => true,
            Some(m) => here == Some(m),
        }
    }
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentEnd {
    pub at: Millis,
    pub reason: EndReason,
    /// Set for `Failed`.
    pub cause: Option<Box<str>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EndReason {
    Done,
    Dropped,
    Failed,
    Superseded,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pause {
    pub at: Millis,
    pub sha: Option<GitSha>,
    pub note: Option<Box<str>>,
}

/// Cleanup result for one worktree (R11.7). `Kept` carries the reason.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorktreeFate {
    Removed,
    Kept(Box<str>),
}
