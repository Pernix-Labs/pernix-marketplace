//! Code Review rounds (R9).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::id::AttachmentId;
use crate::text::GitSha;
use crate::time::Millis;

/// Report verdict for a review round or a QA case review.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Pass,
    ChangesRequested,
}

/// Code Review sub-state. `rejections`/`overrides` drive the round cap (design D11).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewState {
    pub rounds: Vec<ReviewRound>,
    pub rejections: u8,
    pub overrides: u8,
    pub held_since: Option<Millis>,
    pub last_reviewed: Option<GitSha>,
}

/// Round `n` reviews `from..to` (`from` = None means branch base).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRound {
    pub n: u16,
    pub from: Option<GitSha>,
    pub to: GitSha,
    pub report: Option<AttachmentId>,
    pub reviewer: Option<ActorRef>,
    pub verdict: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub findings: Option<u16>,
}
