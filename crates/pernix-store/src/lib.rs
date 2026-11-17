//! Pernix item storage: file format, worktree, index, sync.

// Dependency edges fixed by design.md "Dependencies"; used from tasks 3-4 on.
use serde as _;
use serde_json as _;
use sha2 as _;

// shortcut: the `allow(dead_code)` modules hold vocabulary without callers yet; drop each allow once its callers land.
mod attach;
mod crash;
mod error;
#[allow(dead_code)]
mod frontmatter;
mod git;
mod index;
mod item_io;
#[allow(dead_code)]
mod layout;
#[allow(dead_code)]
mod lines;
mod merge;
#[allow(dead_code)]
mod quarantine;
mod remote;
mod repo;
mod seal;
#[allow(dead_code)]
mod text;
mod worktree;

#[cfg(test)]
mod testutil;

pub use crash::CrashPoint;
pub use error::{Corruption, GitOp, StoreError};
pub use frontmatter::FmError;
pub use git::GitEnv;
pub use index::{Entry, Index, SealState, Who};
pub use remote::{
    DefaultPolicy, FetchJob, FetchResult, PushJob, PushPolicy, PushResult, RemoteInfo,
};
pub use repo::{Due, Outcome, Repo, RepoOpts, Staged};

/// Thin convenience for P5: the open repos and one index over them (design "Public API").
pub struct Store {
    pub repos: Vec<Repo>,
    pub index: Index,
}

impl Store {
    /// Scans every repo into one index (R14.1); scan errors come back beside it.
    pub fn new(repos: Vec<Repo>) -> (Self, Vec<StoreError>) {
        let (index, errors) = Index::scan(&repos.iter().collect::<Vec<_>>());
        (Self { repos, index }, errors)
    }
}

/// Integration-test access to item file I/O.
#[doc(hidden)]
pub mod testing {
    pub use crate::item_io::{Persisted, load_dir, save_dir};
}

#[cfg(test)]
mod tests {
    use crate::testutil::{Clock, Rng, SEEDS, Scratch};

    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-store");
    }

    #[test]
    fn scratch_is_isolated() {
        let s = Scratch::new();
        let repo = s.repo("r");
        assert_eq!(
            s.ok(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "main\n"
        );
        assert_eq!(s.ok(&repo, &["config", "user.name"]), "Scratch\n");
        // Global and system config are the empty scratch files.
        assert!(
            !s.git(&repo, &["config", "--global", "user.name"])
                .status
                .success()
        );
        let (clear, vars) = s.env();
        assert!(clear);
        assert!(!vars.iter().any(|(k, _)| {
            let k = k.to_string_lossy();
            k == "CLAUDE_CONFIG_DIR" || k.starts_with("ORCA_")
        }));
        let bare = s.bare("remote.git");
        let clone = s.clone(&bare, "c");
        assert_eq!(
            s.ok(&clone, &["config", "user.email"]),
            "scratch@example.invalid\n"
        );
        let root = s.root.clone();
        drop(s);
        assert!(!root.exists());
    }

    #[test]
    fn clock_and_rng() {
        let mut c = Clock(pernix_model::Millis(10));
        assert_eq!(c.tick(5), pernix_model::Millis(15));
        assert_eq!(c.now(), pernix_model::Millis(15));
        let draw = |seed| {
            let mut r = Rng(seed);
            (r.next_u64(), r.below(7))
        };
        for seed in SEEDS {
            assert_eq!(draw(seed), draw(seed));
            assert!(draw(seed).1 < 7);
        }
    }
}
