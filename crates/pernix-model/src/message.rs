//! Foreman messages: what the human asks the foreman, its questions and answers, and its result
//! (foreman-messages C1, "Stored record").

use serde::{Deserialize, Serialize};

use crate::attachment::MediaType;
use crate::id::{ItemId, MessageId};
use crate::text::{ContentHash, IdemKey, ProjectKey};
use crate::time::Millis;

/// What a message asks for: a new item or a change to a setting.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MessageKind {
    NewItem,
    Settings,
}

/// Where a message stands. Derived by `Message::state`, never stored.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MessageState {
    Waiting,
    Question,
    Done,
}

/// An image on a message: the attachment metadata, the bytes live beside the record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageImage {
    pub name: Box<str>,
    pub media: MediaType,
    pub size: u64,
    pub hash: ContentHash,
}

/// A question the foreman asked, and the human's answer when given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageAsk {
    pub key: IdemKey,
    pub at: Millis,
    pub text: Box<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<MessageAnswer>,
}

/// The human's answer to one question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageAnswer {
    pub key: IdemKey,
    pub at: Millis,
    pub text: Box<str>,
}

/// The foreman's finish: its words and the items it created.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageResult {
    pub key: IdemKey,
    pub at: Millis,
    pub text: Box<str>,
    pub items: Vec<ItemId>,
}

/// One foreman message as stored in `messages/<id>/message.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub key: IdemKey,
    pub kind: MessageKind,
    pub at: Millis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectKey>,
    pub text: Box<str>,
    pub images: Vec<MessageImage>,
    pub asks: Vec<MessageAsk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<MessageResult>,
}

impl Message {
    /// `Done` with a result; `Question` when the last ask has no answer; else `Waiting`.
    pub fn state(&self) -> MessageState {
        if self.result.is_some() {
            MessageState::Done
        } else if self.asks.last().is_some_and(|a| a.answer.is_none()) {
            MessageState::Question
        } else {
            MessageState::Waiting
        }
    }
}
