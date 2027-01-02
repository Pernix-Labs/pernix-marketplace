//! Pernix engine: commands, event log, subscriptions, liveness.

pub mod board;
pub mod catalog;
pub mod channels;
pub mod chats;
pub mod ci;
pub mod clock;
pub mod consult;
pub mod core;
pub mod dag;
pub mod derived;
pub mod events;
mod expert_all;
pub mod expert_run;
mod expert_save;
mod expert_sync;
pub mod help;
pub mod identity;
pub mod item_experts;
pub mod journal;
pub mod kind;
pub mod lease;
pub mod listen;
pub mod liveness;
pub mod logins;
pub mod messages;
pub mod meter;
pub mod migrate;
pub mod orca;
pub mod pause;
pub mod project;
pub mod prompt;
pub mod quiet;
pub mod reads;
pub mod roots;
pub mod sched;
pub mod settings;
pub mod status;
pub mod verify;
pub mod waits;
pub mod watch;

pub use pernix_model as model;
pub use pernix_model::wire::CmdTag;
/// The daemon wiring reads the reader and the repos section without its own `pernix-orca` edge.
pub use pernix_orca;
/// The api reads the agent matrix and spawn rule without its own `pernix-rules` edge.
pub use pernix_rules as rules;

pub use crate::clock::{Clock, Entropy};
pub use crate::core::{Config, Core, CoreError, DataDir};

use std::path::Path;

use pernix_model::ItemId;
use pernix_orca::{OrcaState, Reason};
use pernix_store::StoreError;

/// Item and path a store error names, for `wire::StoreErrorView` (`pernix-api` has no store edge).
pub fn store_error_at(e: &StoreError) -> (Option<ItemId>, Option<&Path>) {
    match e {
        StoreError::Sealed { item }
        | StoreError::FrontmatterTooLarge { item, .. }
        | StoreError::NotFound { item }
        | StoreError::LateForSealed { item, .. }
        | StoreError::Lww { item, .. }
        | StoreError::Tampered { item }
        | StoreError::NotTampered { item }
        | StoreError::Unclean { item, .. }
        | StoreError::SealSourceMissing { item }
        | StoreError::RestoreIncomplete { item }
        | StoreError::DuplicateItem { id: item, .. } => (Some(*item), None),
        StoreError::ForeignEdit { item, .. } => (*item, None),
        StoreError::NotARepo { path }
        | StoreError::BareRepo { path }
        | StoreError::PathOccupied { path, .. }
        | StoreError::DataFolderTwin { path, .. }
        | StoreError::BranchCheckedOutElsewhere { path, .. }
        | StoreError::IndexBrokenFolderGone { path, .. }
        | StoreError::Corrupt { path, .. }
        | StoreError::MergeKeptBoth { path }
        | StoreError::Io { path, .. } => (None, Some(path)),
        _ => (None, None),
    }
}

/// Orca counts as running unless discovery found no runtime (peer `OrcaHint.running`).
pub fn orca_running(state: &OrcaState) -> bool {
    !matches!(
        state,
        OrcaState::Unavailable {
            reason: Reason::DiscoveryMissing | Reason::DiscoveryInvalid,
            ..
        }
    )
}

#[cfg(test)]
mod testutil;

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-engine");
    }
}
