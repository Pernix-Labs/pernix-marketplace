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
    /// `pernix watch` replaced by another watch of the same key.
    Replaced,
    /// Install lock held by another live process.
    Locked,
}

impl Local {
    pub const fn code(self) -> u8 {
        match self {
            Local::Usage => 2,
            Local::Unreachable => 3,
            Local::Protocol => 4,
            Local::Local => 5,
            Local::Internal => 1,
            Local::Replaced => 6,
            Local::Locked => 75,
        }
    }
}

/// `pernix item start` outcomes after the check phase (D8), and the limit refusal (D17).
#[allow(clippy::enum_variant_names, reason = "design names (D8)")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// `worker-start` failed, timed out or returned a bad receipt; nothing recorded.
    StartFailed,
    /// A worker started but its record phase failed; board not updated.
    StartedNotRecorded,
    /// Refused at the in-progress item limit (D17); nothing started.
    LimitReached,
}

impl Start {
    pub const fn code(self) -> u8 {
        match self {
            Start::StartFailed => 20,
            Start::StartedNotRecorded => 21,
            Start::LimitReached => 22,
        }
    }
}

/// Exhaustive over `ErrorKind`.
pub fn code(kind: ErrorKind) -> u8 {
    match kind {
        ErrorKind::Rule => 10,
        ErrorKind::Store => 11,
        ErrorKind::Auth => 12,
        ErrorKind::NotVerified => 13,
        ErrorKind::ChannelNotAllowed => 14,
        ErrorKind::BadRequest => 15,
        ErrorKind::NotFound => 16,
        ErrorKind::TooLarge => 17,
        ErrorKind::Unavailable => 18,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_kind_codes() {
        for (kind, want) in [
            (ErrorKind::Rule, 10),
            (ErrorKind::Store, 11),
            (ErrorKind::Auth, 12),
            (ErrorKind::NotVerified, 13),
            (ErrorKind::ChannelNotAllowed, 14),
            (ErrorKind::BadRequest, 15),
            (ErrorKind::NotFound, 16),
            (ErrorKind::TooLarge, 17),
            (ErrorKind::Unavailable, 18),
        ] {
            assert_eq!(code(kind), want, "{kind:?}");
        }
    }

    #[test]
    fn local_codes() {
        for (l, want) in [
            (Local::Internal, 1),
            (Local::Usage, 2),
            (Local::Unreachable, 3),
            (Local::Protocol, 4),
            (Local::Local, 5),
            (Local::Replaced, 6),
            (Local::Locked, 75),
        ] {
            assert_eq!(l.code(), want, "{l:?}");
        }
        assert_eq!(Start::StartFailed.code(), 20);
        assert_eq!(Start::StartedNotRecorded.code(), 21);
        assert_eq!(Start::LimitReached.code(), 22);
    }
}
