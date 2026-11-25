//! Comment threads and posts (R14).

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::id::{AttachmentId, ItemId, PostId, ThreadId};
use crate::time::Millis;

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub id: ThreadId,
    pub opened_by: ActorRef,
    pub at: Millis,
    pub state: ThreadState,
    pub posts: Vec<Post>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<Box<str>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum ThreadState {
    Open,
    Resolved {
        by: ActorRef,
        at: Millis,
        note: Option<Box<str>>,
    },
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    pub id: PostId,
    pub author: ActorRef,
    pub at: Millis,
    pub body: Box<str>,
    pub needs_reply: bool,
    pub images: Box<[AttachmentId]>,
    pub cites: Box<[ItemId]>,
}
