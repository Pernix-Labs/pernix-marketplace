//! Exit codes (R15).

use pernix_model::wire::{Error, ErrorDetail, ErrorKind, ExpertSaveCode};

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
    /// A write request from an expert terminal (experts D9): refused before it is sent.
    ExpertRun,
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
            // The refusal code of the daemon's rule errors (`ErrorKind::Rule`).
            Local::ExpertRun => 10,
        }
    }
}

/// `pernix expert` outcomes (experts "Components and interfaces", exit codes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expert {
    /// `ask` or `wait`: the answer is not in yet.
    Running,
    /// A person must answer in the expert's terminal.
    Waiting,
    /// `ask` without `--allow-changes` saw files change while the expert worked.
    ChangedFiles,
    /// The expert's agent, terminal or turn is gone: no answer.
    Unavailable,
    /// An expert save reached only some projects (expert-projects D10).
    Partial,
}

impl Expert {
    pub const fn code(self) -> u8 {
        match self {
            Expert::Running => 50,
            Expert::Waiting => 51,
            Expert::ChangedFiles => 52,
            Expert::Unavailable => 53,
            Expert::Partial => 54,
        }
    }
}

/// `--help` text of `pernix expert`.
pub const EXPERT_HELP: &str = "Exit codes:
  0   done, or every quote verified
  2   usage
  3   pernixd unreachable
  10  daemon or expert refusal (an expert can't change the board, can't ask an expert)
  13  verify: a quote is not verified
  50  running: the answer is not in yet; run the command in next
  51  waiting: a person must answer in the expert's terminal
  52  expert-changed-files: the expert changed files without --allow-changes
  53  expert-unavailable: the expert's agent or terminal is gone, the send failed, or the chat
      stopped
  54  partial: the save reached only some projects; run the same command with --key";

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

/// `pernix spec` outcomes (spec-engine "Refusals and exit codes").
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Spec {
    /// `spec validate`: the plan has errors.
    Invalid,
    /// `spec materialize`: warnings remain (drift needs a decision).
    Warnings,
    /// An Orca call failed or timed out, or a signal stopped the run; successes recorded.
    OrcaFailed,
    /// Orca tasks created, not recorded (task ids printed).
    NotRecorded,
    /// `spec event`: the coord escalated (rework cap).
    Escalated,
    /// `spec status`: work remains (incl. not materialized).
    WorkRemains,
}

impl Spec {
    pub const fn code(self) -> u8 {
        match self {
            Spec::Invalid => 30,
            Spec::Warnings => 31,
            Spec::OrcaFailed => 32,
            Spec::NotRecorded => 33,
            Spec::Escalated => 34,
            Spec::WorkRemains => 35,
        }
    }
}

/// `--help` text of every spec command.
pub const SPEC_HELP: &str = "Exit codes:
  0   done (validate: valid; status: every coord approved)
  2   usage
  3   pernixd unreachable
  5   file unreadable, or orca not found
  10-18  daemon refusal (10 rule, 15 bad request, 16 not found, 17 too large)
  30  validate: the plan is invalid
  31  materialize: warnings remain (drift needs a decision)
  32  an Orca call failed or timed out, or interrupted (successes recorded)
  33  Orca tasks created, not recorded (task ids printed)
  34  event: the coord escalated; the foreman decides
  35  status: work remains (incl. not materialized)";

/// `pernix migrate` outcomes beyond the shared codes (migrate D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Migrate {
    /// A request failed after at least one item was created; rerun to finish (R10.3).
    Partial,
}

impl Migrate {
    pub const fn code(self) -> u8 {
        match self {
            Migrate::Partial => 40,
        }
    }
}

/// `--help` text of `pernix migrate`.
pub const MIGRATE_HELP: &str = "Exit codes:
  0   done, skips, warnings and id collisions included
  2   usage, or a source inside the repo's .pernix/
  3   pernixd unreachable
  5   source path missing or unreadable
  10-18  daemon refusal before any item, charter or ruling was created (16, 18: repo not
         open; 16: pernixd too old for the charter and rulings)
  40  a request failed after items, the charter or rulings were created; rerun the same
      command to finish";

/// Exhaustive over `ErrorKind`. `ExpertSave` reads its code from the detail: see [`of_error`].
pub fn code(kind: ErrorKind) -> u8 {
    match kind {
        ErrorKind::ExpertSave => 10,
        ErrorKind::Rule => 10,
        ErrorKind::Store => 11,
        ErrorKind::Auth => 12,
        ErrorKind::NotVerified => 13,
        ErrorKind::ChannelNotAllowed => 14,
        ErrorKind::BadRequest => 15,
        ErrorKind::NotFound => 16,
        ErrorKind::TooLarge => 17,
        ErrorKind::DraftBusy => 18,
        ErrorKind::AgentMissing => 18,
        ErrorKind::AiHelpAgent => 18,
        ErrorKind::Unavailable => 18,
    }
}

/// Exit code of a daemon error. An expert save refusal reads its code from the detail: 18 when
/// nothing was saved or a project cannot be written now, else 10 (expert-projects D6).
pub fn of_error(e: &Error<'_>) -> u8 {
    match &e.detail {
        ErrorDetail::ExpertSave(r) => match r.code {
            ExpertSaveCode::NotWritable | ExpertSaveCode::NothingSaved => 18,
            _ => 10,
        },
        _ => code(e.kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::wire::ExpertSaveRefusal;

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
            (ErrorKind::DraftBusy, 18),
            (ErrorKind::AgentMissing, 18),
            (ErrorKind::AiHelpAgent, 18),
            (ErrorKind::Unavailable, 18),
            (ErrorKind::ExpertSave, 10),
        ] {
            assert_eq!(code(kind), want, "{kind:?}");
        }
    }

    #[test]
    fn expert_save_codes_read_detail() {
        for (code, want) in [
            (ExpertSaveCode::NothingSaved, 18),
            (ExpertSaveCode::NotWritable, 18),
            (ExpertSaveCode::NameTaken, 10),
            (ExpertSaveCode::NoProject, 10),
            (ExpertSaveCode::NoNewGlobal, 10),
            (ExpertSaveCode::NotInProject, 10),
        ] {
            let refusal = ExpertSaveRefusal {
                code,
                projects: vec![],
            };
            let e = Error {
                kind: ErrorKind::ExpertSave,
                detail: ErrorDetail::ExpertSave(refusal),
                message: "",
            };
            assert_eq!(of_error(&e), want, "{code:?}");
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
            (Local::ExpertRun, 10),
        ] {
            assert_eq!(l.code(), want, "{l:?}");
        }
        for (e, want) in [
            (Expert::Running, 50),
            (Expert::Waiting, 51),
            (Expert::ChangedFiles, 52),
            (Expert::Unavailable, 53),
            (Expert::Partial, 54),
        ] {
            assert_eq!(e.code(), want, "{e:?}");
            assert!(EXPERT_HELP.contains(&format!("\n  {want}  ")), "{e:?}");
        }
        assert_eq!(Start::StartFailed.code(), 20);
        assert_eq!(Start::StartedNotRecorded.code(), 21);
        assert_eq!(Start::LimitReached.code(), 22);
    }

    #[test]
    fn spec_codes() {
        for (s, want) in [
            (Spec::Invalid, 30),
            (Spec::Warnings, 31),
            (Spec::OrcaFailed, 32),
            (Spec::NotRecorded, 33),
            (Spec::Escalated, 34),
            (Spec::WorkRemains, 35),
        ] {
            assert_eq!(s.code(), want, "{s:?}");
            assert!(
                SPEC_HELP.contains(&format!("\n  {want}  ")),
                "{s:?} not in help"
            );
        }
        // Worst wins: the order is the code order.
        assert!(Spec::Warnings < Spec::OrcaFailed && Spec::OrcaFailed < Spec::NotRecorded);
    }

    #[test]
    fn migrate_codes() {
        assert_eq!(Migrate::Partial.code(), 40);
        assert!(MIGRATE_HELP.contains("\n  40  "), "40 not in help");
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
