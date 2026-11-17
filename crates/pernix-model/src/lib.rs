//! Pernix domain model: ids, items, statuses, events and wire DTOs.
//!
//! Pure value types. No I/O, no clock, no RNG, no third-party normal dependency.

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

pub mod actor;
pub mod id;
pub mod status;
pub mod text;
pub mod time;

pub use actor::{Actor, ActorRef, AgentActor, Role, RoleSet};
pub use id::{AttachmentId, Id, IdError, ItemId, NoteId, PostId, SubmissionId, ThreadId};
pub use status::{ItemType, Skips, Stage, Status, StatusSet};
pub use text::{
    AgentName, ContentHash, DispatchId, GitSha, Handle, IdemKey, InlineStr, ModelName, ProjectKey,
    RepoKey, TaskId, TextError, TextField,
};
pub use time::Millis;

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-model");
    }
}
