//! Spec DAG state, history changes, commands and refusals (spec-engine design "Data Models").

use serde::{Deserialize, Serialize};

use core::fmt;

use crate::id::AttachmentId;
use crate::item::Effort;
use crate::text::{
    AgentName, ContentHash, GitSha, InlineStr, ModelName, TaskId, TextError, TextField,
};
use crate::time::Millis;

/// Task coordinate `^[0-9]+(\.[0-9]+)*$`, at most 32 bytes. Compared as a string (R1.4).
pub type Coord = InlineStr<32>;

/// Refusals reuse `TextField::Body` (no new `TextField` member).
pub fn parse_coord(s: &str) -> Result<Coord, TextError> {
    let field = TextField::Body;
    if s.len() > 32 {
        return Err(TextError::TooLong { field, max: 32 });
    }
    let ok = !s.is_empty()
        && s.split('.')
            .all(|seg| !seg.is_empty() && seg.bytes().all(|c| c.is_ascii_digit()));
    if !ok {
        return Err(TextError::Shape { field });
    }
    InlineStr::new(s).ok_or(TextError::Shape { field })
}

/// The item's materialized DAG (`state.json` key `dag`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dag {
    /// Tasks version materialized from (R6.6 pin).
    pub from: AttachmentId,
    /// Its approval hash.
    pub hash: ContentHash,
    pub at: Millis,
    /// Document order of the last materialize; removed coords kept.
    pub coords: Vec<DagCoord>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DagCoord {
    pub coord: Coord,
    pub title: Box<str>,
    pub task: TaskId,
    pub replaced: Box<[TaskId]>,
    pub pick: Pick,
    pub verify: VerifyMode,
    /// `Isolation: worktree`.
    pub isolation: bool,
    pub spec_hash: u64,
    pub removed: bool,
    pub rounds: Vec<Round>,
    pub rework: u8,
    pub rework_task: Option<TaskId>,
    pub approved: bool,
    pub escalated: Option<Millis>,
    /// Overrides; rework cap = 2 + grants.
    pub grants: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub agent: AgentName,
    pub model: Option<ModelName>,
    pub effort: Option<Effort>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VerifyMode {
    Standard,
    None,
    Custom(Box<str>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Round {
    pub sha: GitSha,
    pub verify_task: Option<TaskId>,
    pub verdict: Option<DagVerdict>,
    pub at: Millis,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DagVerdict {
    Approve,
    Reject,
}

/// History payload of `Op::Dag`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum DagChange {
    Materialized {
        from: AttachmentId,
        created: u16,
        replaced: u16,
        orphaned: u16,
        unchanged: u16,
        warned: u16,
    },
    /// `verify_task` None = `Verify: none`, approved.
    Round {
        coord: Coord,
        round: u16,
        sha: GitSha,
        verify_task: Option<TaskId>,
    },
    Verdict {
        coord: Coord,
        round: u16,
        verdict: DagVerdict,
        requests: Option<Box<str>>,
    },
    Rework {
        coord: Coord,
        n: u8,
        task: TaskId,
    },
    Escalated {
        coord: Coord,
        rejects: u8,
    },
    Override {
        coord: Coord,
        reason: Box<str>,
    },
}

/// Payload of `CommandKind::Dag`. The web sends only `Override` (spec-engine D6, project-store D11).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum DagCommand {
    /// Record phase only (lease-gated).
    #[cfg_attr(feature = "ts", ts(skip))]
    Materialize(Box<MaterializeResult>),
    #[cfg_attr(feature = "ts", ts(skip))]
    Round {
        coord: Coord,
        sha: GitSha,
        verify_task: Option<TaskId>,
    },
    #[cfg_attr(feature = "ts", ts(skip))]
    Verdict {
        coord: Coord,
        verdict: DagVerdict,
        requests: Option<Box<str>>,
        rework_task: Option<TaskId>,
    },
    Override {
        coord: Coord,
        reason: Box<str>,
    },
}

/// The DAG a materialize record commits, with the counts of its history event (R5.11).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializeResult {
    pub dag: Dag,
    pub created: u16,
    pub replaced: u16,
    pub orphaned: u16,
    pub unchanged: u16,
    pub warned: u16,
}

/// DAG rule refusals (design "Refusals and exit codes").
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum DagRefusal {
    Busy {
        until: Millis,
    },
    RestartPending,
    NotMaterialized,
    UnknownCoord {
        coord: Coord,
    },
    CoordRemoved {
        coord: Coord,
    },
    CoordEscalated {
        coord: Coord,
    },
    NotEscalated {
        coord: Coord,
    },
    NoRound {
        coord: Coord,
    },
    RequestsMissing,
    VerifyNone {
        coord: Coord,
    },
    /// `first` holds at most 20 issues.
    TasksInvalid {
        errors: u16,
        first: Box<[TaskIssue]>,
    },
    LeaseLost,
    PlanChanged,
}

impl fmt::Display for DagRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy { until } => write!(
                f,
                "DAG busy: another pernix spec command holds it (until {} ms)",
                until.0
            ),
            Self::RestartPending => f.write_str("restart in progress; rerun after it records"),
            Self::NotMaterialized => f.write_str("no DAG yet; run pernix spec materialize"),
            Self::UnknownCoord { coord } => write!(f, "no coord {coord}"),
            Self::CoordRemoved { coord } => write!(f, "coord {coord} was removed from Tasks"),
            Self::CoordEscalated { coord } => {
                write!(f, "coord {coord} is escalated; the foreman decides")
            }
            Self::NotEscalated { coord } => write!(f, "coord {coord} is not escalated"),
            Self::NoRound { coord } => {
                write!(f, "coord {coord} has no verify round; run impl-done first")
            }
            Self::RequestsMissing => {
                f.write_str("a reject needs the verifier's change requests (--requests-file)")
            }
            Self::VerifyNone { coord } => {
                write!(f, "coord {coord} has Verify: none; nothing to verify")
            }
            Self::TasksInvalid { errors, .. } => {
                write!(f, "Tasks is not a valid DAG ({errors} errors)")
            }
            Self::LeaseLost => f.write_str("DAG lease lost before record"),
            Self::PlanChanged => f.write_str("approved Tasks changed between check and record"),
        }
    }
}

/// One validator finding (`pernix spec validate --json`, `TasksInvalid`).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskIssue {
    #[cfg_attr(feature = "ts", ts(inline))]
    pub level: IssueLevel,
    pub line: Option<u32>,
    pub coord: Option<Coord>,
    pub message: Box<str>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IssueLevel {
    Error,
    Warn,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coord_shape() {
        for ok in ["1", "2.1", "10.3.4", "007"] {
            assert_eq!(parse_coord(ok).unwrap().as_str(), ok);
        }
        for bad in [
            "",
            ".",
            "1.",
            ".1",
            "1..2",
            "a",
            "1.a",
            "1 2",
            &"1".repeat(33),
        ] {
            assert!(parse_coord(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn wire_forms() {
        let r = DagRefusal::UnknownCoord {
            coord: parse_coord("2.1").unwrap(),
        };
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, r#"{"unknown-coord":{"coord":"2.1"}}"#);
        assert_eq!(serde_json::from_str::<DagRefusal>(&json).unwrap(), r);
        assert_eq!(
            serde_json::to_string(&VerifyMode::Custom("x".into())).unwrap(),
            r#"{"custom":"x"}"#
        );
        assert!(!r.to_string().contains('\n'));
    }
}
