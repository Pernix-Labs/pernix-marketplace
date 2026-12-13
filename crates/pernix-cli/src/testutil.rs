//! Scratch dirs shared by this crate's unit tests.

use std::ops::Deref;
use std::path::{Path, PathBuf};

/// Fresh empty dir `pcl-<tag>-<random>` under the temp dir, removed on drop. Derefs to `Path`.
/// Keep it alive until every use of it, and every thread or child that uses it, has ended.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(tag: &str) -> Scratch {
        // Random, not the pid: see `spawn::tests::spawn_sites`.
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).unwrap();
        let dir = std::env::temp_dir().join(format!("pcl-{tag}-{:016x}", u64::from_le_bytes(r)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
