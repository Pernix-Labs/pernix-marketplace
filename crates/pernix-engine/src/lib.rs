//! Pernix engine: commands, event log, subscriptions, liveness.

pub mod board;
pub mod channels;
pub mod clock;
pub mod core;
pub mod derived;
pub mod events;
pub mod kind;
pub mod logins;
pub mod orca;
pub mod roots;
pub mod sched;
pub mod status;
pub mod verify;

pub use pernix_model as model;
pub use pernix_model::wire::CmdTag;

pub use crate::clock::{Clock, Entropy};
pub use crate::core::{Config, Core, CoreError, DataDir};

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-engine");
    }
}
