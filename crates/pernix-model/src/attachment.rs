//! Attachment metadata; bytes live in the store (R15).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::docs::DocKind;
use crate::id::{AttachmentId, PostId, ThreadId};
use crate::text::ContentHash;
use crate::time::Millis;

/// Image size limit, 10 MiB (R15.3, design 07).
pub const IMAGE_MAX: u64 = 10 * 1024 * 1024;
/// Non-image file size limit, 5 MiB (R15.3).
pub const FILE_MAX: u64 = 5 * 1024 * 1024;

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: AttachmentId,
    pub name: Box<str>,
    pub media: MediaType,
    pub size: u64,
    pub hash: ContentHash,
    /// Line count, Some for markdown (P3 counts).
    pub lines: Option<u32>,
    pub kind: AttachmentKind,
    pub origin: Origin,
    pub by: ActorRef,
    pub at: Millis,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaType {
    Png,
    Jpeg,
    Gif,
    Webp,
    Markdown,
    Other(Box<str>),
}

impl MediaType {
    pub const fn is_image(&self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::Gif | Self::Webp)
    }
}

/// R15.6. `ReviewReport(n)` is the report of round `n`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AttachmentKind {
    File,
    Image,
    SpecDoc(DocKind),
    ReviewReport(u16),
    QaCases,
    QaCaseReview,
    QaRun,
    SpikeReport,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Origin {
    Item,
    Post { thread: ThreadId, post: PostId },
}
