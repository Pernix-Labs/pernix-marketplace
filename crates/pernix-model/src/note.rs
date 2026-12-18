//! Line-anchored annotation notes and request-changes submissions (R16).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::id::{AttachmentId, NoteId, SubmissionId};
use crate::time::Millis;

/// Draft while `sent` is None. `target` is the file version (R16.8); None = the item description.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: NoteId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub target: Option<AttachmentId>,
    pub number: u16,
    pub lines: LineRange,
    /// The marked words; on the description always set (the text the note was written on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<Box<str>>,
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
    /// None: the item description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub target: Option<AttachmentId>,
    pub notes: Box<[NoteId]>,
}

/// Source lines `start..=end` (1-based) of `src`, without the final newline.
pub fn excerpt(src: &str, r: LineRange) -> &str {
    let starts = || std::iter::once(0).chain(src.match_indices('\n').map(|(i, _)| i + 1));
    let at = |n: u32| {
        starts()
            .nth(usize::try_from(n.saturating_sub(1)).unwrap_or(usize::MAX))
            .unwrap_or(src.len())
    };
    let (a, b) = (at(r.start), at(r.end.saturating_add(1)).min(src.len()));
    src.get(a..b.max(a))
        .unwrap_or("")
        .trim_end_matches(['\n', '\r'])
}

/// Markdown line count: a final newline starts no line.
pub fn line_count(bytes: &[u8]) -> u32 {
    let n = bytes.iter().filter(|&&b| b == b'\n').count()
        + usize::from(bytes.last().is_some_and(|&b| b != b'\n'));
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `file` of a note view, event or note list on the item description.
pub const DESCRIPTION: &str = "description";
