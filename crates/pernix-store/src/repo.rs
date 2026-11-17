//! `Repo`: open, store lock, intents, recovery, foreign scan, save, commit, due times,
//! fetch/merge/push folding (R6-R13, D2, D3, D11, D16). Implemented by tasks 8 and 9.

use std::fs::File;
use std::path::{Path, PathBuf};

use pernix_model::{AttachmentId, ContentHash, Item, ItemId, MediaType, Millis, SealCheck};

use crate::crash::CrashPoint;
use crate::error::StoreError;
use crate::git::GitEnv;
use crate::remote::{FetchJob, FetchResult, PushJob, PushPolicy, PushResult};

/// How to open one repo.
pub struct RepoOpts<'a> {
    /// Any path inside any worktree of the repo.
    pub path: &'a Path,
    /// Used only when `pernix.user` is unset (R7.2).
    pub login: Option<&'a str>,
    /// DC3; `pernix.user` is always added.
    pub own_logins: &'a [&'a str],
    pub policy: &'a dyn PushPolicy,
    /// Env overrides; tests inject scratch HOME etc.
    pub git: GitEnv,
    /// Test fault injection: abort at this point.
    #[doc(hidden)]
    pub crash_at: Option<CrashPoint>,
}

/// One opened repo; holds the store lock for its lifetime (D11).
#[derive(Debug)]
pub struct Repo {}

/// Attachment bytes staged by `Repo::stage`; feeds `NewAttachment`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub size: u64,
    pub hash: ContentHash,
    pub lines: Option<u32>,
}

/// When the caller should run each operation next (R9.1, R10.1, R11.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Due {
    pub commit: Option<Millis>,
    pub push: Option<Millis>,
    pub fetch: Millis,
}

/// Result of a commit, merge or push: changed items and reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub changed: Vec<ItemId>,
    pub reports: Vec<StoreError>,
}

#[allow(clippy::needless_pass_by_value, clippy::unused_self)] // shortcut: stub signatures, task 8 and 9 fill them
impl Repo {
    /// R6, R7, D16.
    pub fn open(_o: &RepoOpts<'_>, _now: Millis) -> Result<(Self, Vec<StoreError>), StoreError> {
        todo!("task 8")
    }

    pub fn login(&self) -> &str {
        todo!("task 8")
    }

    /// `<main checkout>/.pernix`.
    pub fn data_dir(&self) -> &Path {
        todo!("task 8")
    }

    pub fn item_dir(&self, _id: ItemId) -> Option<PathBuf> {
        todo!("task 8")
    }

    /// R5; fills the `Persisted` cache.
    pub fn load(&mut self, _id: ItemId) -> Result<Item, StoreError> {
        todo!("task 8")
    }

    /// R4.1-4.2.
    pub fn stage(&mut self, _bytes: &[u8], _media: &MediaType) -> Result<Staged, StoreError> {
        todo!("task 8")
    }

    /// Writes a new item under the own dir (R7.4).
    pub fn create(&mut self, _item: &Item, _now: Millis) -> Result<(), StoreError> {
        todo!("task 8")
    }

    /// R7.5, R8, R12.3.
    pub fn save(&mut self, _item: &Item, _now: Millis) -> Result<(), StoreError> {
        todo!("task 8")
    }

    /// R4.6.
    pub fn open_attachment(&self, _item: ItemId, _at: AttachmentId) -> Result<File, StoreError> {
        todo!("task 8")
    }

    pub fn seal_check(&self, _id: ItemId, _now: Millis) -> Result<(SealCheck, Millis), StoreError> {
        todo!("task 8")
    }

    pub fn due(&self) -> Due {
        todo!("task 8")
    }

    pub fn commit(&mut self, _now: Millis) -> Result<Outcome, StoreError> {
        todo!("task 8")
    }

    /// `None`: no `origin`.
    pub fn fetch_job(&self) -> Option<FetchJob> {
        todo!("task 9")
    }

    pub fn merge_fetched(&mut self, _r: FetchResult, _now: Millis) -> Result<Outcome, StoreError> {
        todo!("task 9")
    }

    /// `None`: policy forbids or nothing ahead.
    pub fn push_job(&self) -> Option<PushJob> {
        todo!("task 9")
    }

    pub fn record_push(&mut self, _r: PushResult, _now: Millis) -> Result<Outcome, StoreError> {
        todo!("task 9")
    }

    /// Commit, fetch, merge, push; at most 3 race retries.
    pub fn sync(&mut self, _now: Millis) -> Result<Outcome, StoreError> {
        todo!("task 9")
    }

    /// Writes `pernix.push` to local git config (DC2).
    pub fn set_push(&mut self, _on: bool) -> Result<(), StoreError> {
        todo!("task 9")
    }
}
