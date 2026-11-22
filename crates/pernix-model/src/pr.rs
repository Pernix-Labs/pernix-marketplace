//! PR sub-states (R11).

use serde::{Deserialize, Serialize};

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
    pub cleanup_done: bool,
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
