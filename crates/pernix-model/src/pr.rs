//! PR sub-states (R11).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::text::GitSha;
use crate::time::Millis;

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrState {
    pub number: u32,
    pub head: GitSha,
    pub ci: Ci,
    pub ci_at: Millis,
    pub conflict: bool,
    pub verdict: PrVerdict,
    pub verdict_at: Option<Millis>,
    /// Time H granted merge permission. None = not granted or revoked.
    pub permission: Option<Millis>,
    pub merged: Option<GitSha>,
    /// When the PR closed without a merge (Done without a PR, T19). Set by the CI loop, cleared
    /// when the PR opens again; a new PR entry (re-entering PR) starts without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub closed_at: Option<Millis>,
    pub cleanup_done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub checks: Option<Box<[Check]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub run_url: Option<Box<str>>,
    /// `item.head` when the verdict was recorded (R8.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub verdict_head: Option<GitSha>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub merge_request: Option<MergeRequest>,
    /// GitHub's last refusal; cleared by any R8.7 input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub merge_refused: Option<Box<MergeRefusal>>,
}

/// `pernix pr merge` (R8.2).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRequest {
    pub by: ActorRef,
    pub at: Millis,
}

/// A merge the daemon tried and GitHub (or setup) refused (R8.7, R8.8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRefusal {
    pub at: Millis,
    pub head: GitSha,
    pub message: Box<str>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: Box<str>,
    pub state: CheckState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub url: Option<Box<str>>,
    pub at: Millis,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CheckState {
    Pass,
    Fail,
    Running,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ci {
    Pending,
    Green,
    Red(RedCause),
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RedCause {
    Own,
    Infra,
    Flake,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrVerdict {
    Pending,
    Changes,
    Approved,
}
