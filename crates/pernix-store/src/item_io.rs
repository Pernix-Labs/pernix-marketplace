//! Item load (all files of one item dir) and save by snapshot diff (R2-R5, R7, D6).
//! Implemented by task 7.

use std::path::{Path, PathBuf};

use pernix_model::{Item, Millis};

use crate::error::StoreError;

/// What the store last wrote for one item: append-only line counts and snapshot hashes (D6).
#[derive(Debug, Default)]
pub struct Persisted {}

/// Loads every file of item dir `dir`.
pub fn load_dir(_dir: &Path) -> Result<(Item, Persisted), StoreError> {
    todo!("task 7")
}

/// Writes what changed since `p` into `dir` via temp files in `staging`; returns the paths written.
pub fn save_dir(
    _dir: &Path,
    _item: &Item,
    _p: &mut Persisted,
    _staging: &Path,
    _now: Millis,
) -> Result<Vec<PathBuf>, StoreError> {
    todo!("task 7")
}
