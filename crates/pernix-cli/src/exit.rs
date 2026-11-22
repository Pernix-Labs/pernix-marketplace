//! Exit codes (R15).

use pernix_model::wire::ErrorKind;

/// Failures decided by the CLI itself.
#[allow(
    clippy::enum_variant_names,
    reason = "design name: local file or tool failure, exit 5"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Local {
    Usage,
    Unreachable,
    Protocol,
    Local,
    Internal,
}

impl Local {
    pub const fn code(self) -> u8 {
        match self {
            Local::Usage => 2,
            Local::Unreachable => 3,
            Local::Protocol => 4,
            Local::Local => 5,
            Local::Internal => 1,
        }
    }
}

/// Exhaustive over `ErrorKind`.
pub fn code(kind: ErrorKind) -> u8 {
    let _ = kind;
    todo!("task 5")
}
