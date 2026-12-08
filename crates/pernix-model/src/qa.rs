//! QA phases, run reports and waivers (R10).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::id::{AttachmentId, ItemId};
use crate::review::Verdict;
use crate::text::GitSha;
use crate::time::Millis;

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QaPhase {
    #[default]
    Cases,
    Execution,
    /// View only (R8-1): the item skips QA; never stored.
    Skipped,
}

/// QA sub-state. `rejections`/`overrides` drive the round cap (design D11).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QaState {
    pub phase: QaPhase,
    pub case_author: Option<ActorRef>,
    pub cases: Option<AttachmentId>,
    pub case_review: Option<(ActorRef, Verdict)>,
    pub runs: Vec<RunReport>,
    pub rejections: u8,
    pub overrides: u8,
    pub held_since: Option<Millis>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub case_reviews: Vec<CaseReview>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub attachment: AttachmentId,
    pub by: ActorRef,
    pub head: GitSha,
    pub at: Millis,
    pub cases: Box<[CaseResult]>,
}

/// One case of a run. `case` is the case path or name.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseResult {
    pub case: Box<str>,
    pub outcome: CaseOutcome,
    pub waiver: Option<Waiver>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaseOutcome {
    Pass,
    Fail(FailClass),
    Blocked,
}

/// Where a FAIL routes (R10.4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FailClass {
    Code,
    Case,
    Env,
}

/// Waiver needs a reason and an existing follow-up item (R10.7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiver {
    pub reason: Box<str>,
    pub follow_up: ItemId,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseReview {
    pub case: Box<str>,
    pub verdict: Verdict,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub note: Option<Box<str>>,
}
