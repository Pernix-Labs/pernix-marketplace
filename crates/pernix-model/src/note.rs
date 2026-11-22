//! Line-anchored annotation notes and request-changes submissions (R16).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::id::{AttachmentId, NoteId, SubmissionId};
use crate::time::Millis;

/// Draft while `sent` is None. `target` is the file version (R16.8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: NoteId,
    pub target: AttachmentId,
    pub number: u16,
    pub lines: LineRange,
    pub body: Box<str>,
    pub author: ActorRef,
    pub at: Millis,
    pub sent: Option<SubmissionId>,
}

/// 1-based inclusive, `start <= end <= lines`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRange {
    pub start: u32,
    pub end: u32,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    pub id: SubmissionId,
    pub by: ActorRef,
    pub at: Millis,
    pub target: AttachmentId,
    pub notes: Box<[NoteId]>,
}
