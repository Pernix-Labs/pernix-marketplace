//! In-memory index from a cold scan of every `item.md` frontmatter (R14). Implemented by task 10.

use pernix_model::{Dependency, Item, ItemId, ItemType, Millis, RepoKey, SealCheck, Skips, Status};

use crate::error::StoreError;
use crate::repo::Repo;

/// Board summary of every item of every opened repo.
#[derive(Debug, Default)]
pub struct Index {}

/// One indexed item. `repo`, `project`, `login`, `agent`, `model` and agent handles are interned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: ItemId,
    pub repo: u16,
    pub project: u16,
    pub login: u16,
    pub ty: ItemType,
    pub status: Status,
    pub skips: Skips,
    pub seal: SealState,
    pub assignee: Who,
    pub agent: Option<u32>,
    pub model: Option<u32>,
    pub status_since: Millis,
    pub wrote: Millis,
    pub rev: u32,
    pub title: Box<str>,
    pub deps: Box<[Dependency]>,
    /// Unreadable item (R13.4).
    pub error: Option<Box<StoreError>>,
}

/// Seal state of an indexed item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SealState {
    /// Non-terminal, no `seal` file.
    Open,
    /// Sealed, not yet verified.
    Unchecked,
    Checked(SealCheck, Millis),
}

/// `Assignee` with an interned agent handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    None,
    Human,
    Agent(u32),
}

#[allow(clippy::unused_self)] // shortcut: stub signatures, task 10 fills them
impl Index {
    /// R14.1, R14.5.
    pub fn scan(_repos: &[&Repo]) -> (Self, Vec<StoreError>) {
        todo!("task 10")
    }

    /// Seal checks after readiness (NFR).
    pub fn verify_seals(&mut self, _repos: &[&Repo], _now: Millis) {
        todo!("task 10")
    }

    /// R14.6.
    pub fn refresh(&mut self, _repo: &Repo, _ids: &[ItemId]) {
        todo!("task 10")
    }

    /// After a save, no disk read.
    pub fn put(&mut self, _repo: &Repo, _item: &Item) {
        todo!("task 10")
    }

    pub fn len(&self) -> u32 {
        todo!("task 10")
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, _ix: u32) -> &Entry {
        todo!("task 10")
    }

    pub fn index(&self, _id: ItemId) -> Option<u32> {
        todo!("task 10")
    }

    pub fn repo_key(&self, _e: &Entry) -> &RepoKey {
        todo!("task 10")
    }
}
