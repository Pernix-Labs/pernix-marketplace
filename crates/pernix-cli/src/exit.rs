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

/// `pernix worker dispose | sweep | rm-worktree` (R12.8): the old `dispose-worker.sh` codes.
/// Worker commands never call the daemon, so 3-6 cannot be read as [`Local`] there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Worker {
    Done,
    /// Usage or environment, incl. `orca` not found or an archive step failed.
    Usage,
    OwnTerminal,
    /// A live (unsettled) dispatch holds the terminal or the dispatch itself is not settled.
    LiveDispatch,
    StillAlive,
    /// The worktree this dispatch created still hosts other unsettled dispatches.
    Occupied,
    /// The worktree's branch is not merged into the current branch; worktree kept.
    NotMerged,
}

impl Worker {
    pub const fn code(self) -> u8 {
        match self {
            Worker::Done => 0,
            Worker::Usage => 2,
            Worker::OwnTerminal => 3,
            Worker::LiveDispatch => 4,
            Worker::StillAlive => 5,
            Worker::Occupied => 6,
            Worker::NotMerged => 7,
        }
    }
}

/// `--help` text of every worker command (R12.8).
pub const WORKER_HELP: &str = "Exit codes (worst wins):
  0  done or nothing to do
  2  usage or environment (incl. orca not found, archive failed)
  3  refused: the caller's own terminal
  4  refused: a live dispatch holds the terminal, or the dispatch is not settled
  5  still alive after close, or worktree still present after rm: report the handle
  6  refused: the worktree this dispatch created is still occupied by unsettled dispatches
  7  refused: the worktree's branch is not merged into the current branch (worktree kept)";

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

    #[test]
    fn worker_codes() {
        for (w, want) in [
            (Worker::Done, 0),
            (Worker::Usage, 2),
            (Worker::OwnTerminal, 3),
            (Worker::LiveDispatch, 4),
            (Worker::StillAlive, 5),
            (Worker::Occupied, 6),
            (Worker::NotMerged, 7),
        ] {
            assert_eq!(w.code(), want, "{w:?}");
            assert!(
                WORKER_HELP.contains(&format!("\n  {want}  ")),
                "{w:?} not in help"
            );
        }
        // Worst wins: the order is the code order.
        assert!(Worker::Usage < Worker::OwnTerminal && Worker::Occupied < Worker::NotMerged);
    }
}
