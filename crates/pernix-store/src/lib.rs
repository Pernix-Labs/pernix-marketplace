//! Pernix item storage: file format, worktree, index, sync.

pub mod assist;
mod attach;
pub mod child;
mod crash;
mod error;
mod frontmatter;
pub mod gh;
mod git;
mod index;
mod item_io;
mod layout;
mod lines;
mod merge;
mod project;
mod quarantine;
mod rejoin;
mod remote;
mod repo;
mod seal;
mod text;
mod worktree;

#[cfg(test)]
mod testutil;

pub use attach::{stage, staged, staged_path, sweep};
pub use crash::CrashPoint;
pub use error::{Corruption, GitOp, StoreError};
pub use frontmatter::FmError;
pub use git::GitEnv;
#[cfg(feature = "seams")]
pub use git::seam_short_busy_ladder;
pub use index::{Entry, Index, SealState, Who};
pub use layout::validate_login;
pub use project::{expert_from_json, expert_to_json};
pub use remote::{
    DefaultPolicy, FetchJob, FetchResult, HelperCmd, PROMPTING, Prompting, PushJob, PushPolicy,
    PushResult, RemoteInfo,
};
#[cfg(feature = "seams")]
pub use repo::seam_on_lock_wait;
pub use repo::{Begin, Due, Opening, Outcome, Repo, RepoOpts, Staged, StoreLock};
pub use text::{legacy_one_off, parse_utc_seconds};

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

/// Every (coord, task id) of a `dag` record lost to last-writer-wins (`Op::Lww` loser
/// `state.json`) and absent from the current `Item.dag`: coord task, replaced, verify and
/// rework tasks, first seen order, no duplicates (spec-engine ruling a, storage half).
pub fn lost_dag_tasks(
    item: &pernix_model::Item,
) -> Vec<(pernix_model::Coord, pernix_model::TaskId)> {
    fn ids(c: &pernix_model::DagCoord) -> impl Iterator<Item = pernix_model::TaskId> + '_ {
        let rounds = c.rounds.iter().filter_map(|r| r.verify_task);
        std::iter::once(c.task)
            .chain(c.replaced.iter().copied())
            .chain(rounds)
            .chain(c.rework_task)
    }
    let known: std::collections::HashSet<_> = item
        .dag
        .iter()
        .flat_map(|d| &d.coords)
        .flat_map(ids)
        .collect();
    let mut out = Vec::new();
    for e in item.history.as_slice() {
        let pernix_model::Op::Lww(loss) = &e.op else {
            continue;
        };
        // A loser text this build cannot read holds no record it could re-create; skip it.
        let Ok(Some(dag)) = lines::read_state_dag(loss.state.as_bytes()) else {
            continue;
        };
        for c in &dag.coords {
            for t in ids(c) {
                if !known.contains(&t) && !out.contains(&(c.coord, t)) {
                    out.push((c.coord, t));
                }
            }
        }
    }
    out
}

/// Integration-test access to item file I/O.
#[doc(hidden)]
pub mod testing {
    pub use crate::item_io::{
        Persisted, append_consult, append_expert_assign, append_start_blocked, load_consults,
        load_dir, load_expert_assigns, load_start_blocked_lines, save_dir,
    };

    /// Git children spawned by this process so far (work counts in perf tests).
    pub fn git_spawns() -> u64 {
        crate::git::SPAWNS.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Report switch of the time and memory ceilings: a rows file path, set only by
    /// `.github/workflows/perf.yml` (hosted runners measure, the dev Mac enforces).
    const REPORT: &str = "PERNIX_PERF_REPORT";

    /// True when time and memory misses are reported instead of failing. Counts ignore it.
    pub fn reporting() -> bool {
        std::env::var_os(REPORT).is_some_and(|v| !v.is_empty())
    }

    /// Appends `row, value, max, unit` (tab-separated) to the report file when reporting.
    pub fn report(row: &str, value: f64, max: f64, unit: &str) {
        use std::io::Write;
        let Some(path) = std::env::var_os(REPORT).filter(|v| !v.is_empty()) else {
            return;
        };
        let line = format!("{row}\t{value:.4}\t{max:.4}\t{unit}\n");
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut f| f.write_all(line.as_bytes()))
            .expect("PERNIX_PERF_REPORT row");
    }

    /// Milliseconds of `d`, for `report`.
    pub fn ms(d: std::time::Duration) -> f64 {
        d.as_secs_f64() * 1e3
    }

    /// MiB of `bytes`, for `report`.
    pub fn mib(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 20)
    }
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
    fn copy_of_rewrites_a_root_that_prefixes_the_copy_root() {
        let n = |s: &Scratch| -> u32 {
            let name = s.root.file_name().unwrap().to_string_lossy().into_owned();
            name.rsplit('-').next().unwrap().parse().unwrap()
        };
        let paths = |s: &Scratch| {
            let canon = s.root.canonicalize().unwrap();
            format!("{}\n{}\n", canon.display(), s.root.display())
        };
        let mut template = Scratch::new();
        while n(&template) == 0 {
            template = Scratch::new();
        }
        let t = n(&template).to_string();
        std::fs::write(template.root.join("paths"), paths(&template)).unwrap();
        // On macOS the canonical root `/private/var/...-<t>` holds the native one `/var/...-<t>`, so
        // the copy `...-<t>N` must not be rewritten twice.
        loop {
            let copy = Scratch::copy_of(&template);
            let c = n(&copy).to_string();
            if c.len() > t.len() && c.starts_with(&t) {
                let got = std::fs::read_to_string(copy.root.join("paths")).unwrap();
                assert_eq!(got, paths(&copy));
                break;
            }
        }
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
