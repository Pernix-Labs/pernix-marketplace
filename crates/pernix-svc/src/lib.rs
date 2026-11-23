//! Pernix OS service integration: paths, service definitions, the manager seam, install record.
//!
//! Real service managers exist only in builds made with `PERNIX_LIVE_SVC=1` (see `build.rs`);
//! every other build reaches managers through the recording fake or fails `NotLive`.

pub mod argv;
pub mod capture;
#[cfg(pernix_live_svc)]
mod exec;
pub mod fake;
pub mod manager;
pub mod owner;
pub mod paths;
pub mod record;
pub mod render;
pub mod version;

pub use fake::Fake;
pub use manager::{Def, Kind, Manager, Op, State, SvcError, select};
pub use paths::{Base, BinDir, Os};
pub use record::Record;
pub use render::Spec;

/// `true` only in a build made with `PERNIX_LIVE_SVC=1`.
pub const LIVE: bool = cfg!(pernix_live_svc);
