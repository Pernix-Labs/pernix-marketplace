//! Line-anchored annotation notes and request-changes submissions (R16).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::id::{AttachmentId, NoteId, SubmissionId};
use crate::time::Millis;

/// Draft while `sent` is None. `target` is the file version (R16.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    pub id: SubmissionId,
    pub by: ActorRef,
    pub at: Millis,
    pub target: AttachmentId,
    pub notes: Box<[NoteId]>,
}
