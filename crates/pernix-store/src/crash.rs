//! Test fault injection: abort the process at a named point of a write, commit, merge or push (R17.6).

/// Where a crash test kills the store.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashPoint {
    AfterTmpWrite,
    AfterRename,
    AfterUpdateIndex,
    AfterCommitTree,
    AfterMergeUpdateRef,
    BeforeWorktreeReadTree,
    PushSpawned,
    BeforeFolderRename,
    AfterFolderRename,
}

/// Aborts the process when `armed` is `here`.
pub(crate) fn hit(armed: Option<CrashPoint>, here: CrashPoint) {
    if armed == Some(here) {
        std::process::abort();
    }
}
