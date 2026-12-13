//! Pernix OS service integration: paths, service definitions, the manager seam, install record.
//!
//! Real service managers exist only in builds made with `PERNIX_LIVE_SVC=1` (see `build.rs`);
//! every other build reaches managers through the recording fake or fails `NotLive`.

pub mod argv;
pub mod capture;
#[cfg(pernix_live_svc)]
mod exec;
pub mod fake;
pub mod kill;
pub mod lock;
pub mod log;
pub mod manager;
pub mod owner;
pub mod paths;
pub mod proc;
pub mod purge;
pub mod record;
pub mod render;
pub mod selfdel;
pub mod stop;
pub mod swap;
#[cfg(test)]
mod testutil;
pub mod version;

pub use fake::Fake;
pub use kill::{Killed, NotProven, kill_proven};
pub use lock::{Busy, InstallLock, Instance, InstanceError, InstanceRec, LockError};
pub use log::{LOG_MAX, Logger};
pub use manager::{Def, Kind, Manager, Op, State, SvcError, select};
pub use paths::{Base, BinDir, Os};
pub use record::Record;
pub use render::Spec;
pub use stop::{Bounds, OpError, Stopped, Target};
pub use swap::{Daemon, Faults, Identity, Plan, StopErr, install};

/// `true` only in a build made with `PERNIX_LIVE_SVC=1`.
pub const LIVE: bool = cfg!(pernix_live_svc);
